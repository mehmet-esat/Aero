//! The browser window: state, messages, and keeping CEF views in place.

use crate::adfilter::AdFilter;
use crate::downloads::{self, Downloads};
use crate::extensions::{self, Extension, Extensions};
use crate::frame;
use crate::home::{self, Home};
use crate::import;
use crate::permissions::{self, Choice, Permissions};
use crate::settings::{Backdrop, ClockFont, SearchEngine, Settings, TabLayout};
use crate::sync::{self, Place, Sync};
use crate::translate::{Keyed, Service};
use crate::update::{self, State as UpdateState, Update};
use crate::wallpaper::{self, Picture};
use crate::{secret, site_icons, split, strip, theme};
use aero_adblock::Guard;
use aero_core::engine::{Busy, Engine, EngineEvent, MemoryUse, PermissionAnswer, PopupKind, Reading, ViewShape};
use aero_core::filter::{Danger, site_of};
use aero_core::geometry::{PhysRect, logical_to_physical};
use aero_core::ids::{GroupId, TabId};
use aero_core::lang::{self, Language, tr, tr_with};
use aero_core::omnibox::{Resolved, resolve, search_url};
use aero_core::permission::Permission;
use aero_core::shortcuts::{Mods, Shortcut, shortcut, vk};
use aero_core::sleep::{TabActivity, tabs_to_sleep};
use aero_core::tabs::{SETTINGS_URL, TabState, Tabs};
use aero_core::translate::google_original;
use aero_core::zoom::{Zoom, zoom_level, zoom_step};
use crate::engines::Engines;
use aero_engine::process_tree_private_bytes;
use aero_store::{Bookmark, HistoryEntry, SessionGroup, SessionTab, Store};
use iced::widget::operation;
use iced::{Size, Task, keyboard, window};
use std::collections::{HashMap, HashSet};
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub mod windows;

pub const ADDRESS_ID: &str = "address";
pub const NEWTAB_SEARCH_ID: &str = "newtab-search";
pub const FIND_ID: &str = "find";
pub const GROUP_NAME_ID: &str = "group-name";
pub const HISTORY_ID: &str = "history";
const MAX_SUGGESTIONS: usize = 6;
/// Settings key prefixes: sites the user put on the new-tab page (address and
/// name) and took off it.
const HOME_PIN: &str = "home.pin.";
const HOME_HIDE: &str = "home.hide.";
const MAX_HISTORY: usize = 100;
/// Settings key prefix; the rest of the key is the site.
const ADBLOCK_OFF: &str = "adblock.disabled.";
const ZOOM: &str = "zoom.";
/// Settings key prefix; the rest is the service, the value its locked key.
const TRANSLATE_KEY: &str = "translate.key.";
/// How the reading view looks, in its own words.
const READER_LOOK: &str = "reader.look";
/// The version that ran last.
const VERSION_SEEN: &str = "version.seen";
/// There while the first setup has not been gone through.
const SETUP: &str = "setup.due";

/// Per-tab UI state that the tab list itself does not hold.
#[derive(Default, Clone)]
pub struct TabView {
    pub loading: bool,
    pub can_back: bool,
    pub can_forward: bool,
    /// What stands in the page's place: an address, and why it is not there.
    pub error: Option<(String, Trouble)>,
    /// How much of the page has loaded, from 0 to 1.
    pub progress: f32,
    pub icon: Option<iced::widget::image::Handle>,
    /// The site it was given by.
    pub icon_of: Option<String>,
    /// Requests blocked on the current page.
    pub blocked: u32,
    /// The page makes a sound right now.
    pub sound: bool,
    pub muted: bool,
    /// The page's language, if it could be told.
    pub lang: String,
    /// The page has been translated in place.
    pub translated: bool,
    pub reader: Reading,
    /// The current page still has to be written to the history. Waits for the
    /// load to finish, so addresses that fail never get there.
    visit_due: bool,
    /// Last address written to the history, so a reload is not a new visit.
    visited: String,
    /// The title belongs to the current page, not the one before it.
    titled: bool,
    /// When the user last left the tab, or it was opened in the background.
    left: Option<Instant>,
    /// The site whose zoom the view was last given.
    zoomed: Option<String>,
}

impl TabView {
    fn opened() -> TabView {
        TabView { left: Some(Instant::now()), ..Default::default() }
    }

    /// A warning stands in the place of its page.
    pub fn is_dangerous(&self) -> bool {
        matches!(self.error, Some((_, Trouble::Danger(..))))
    }
}

#[derive(Clone, Debug)]
pub enum Trouble {
    Failed(String),
    /// The address and title of the page that is still there behind the warning.
    Danger(Danger, Option<(String, String)>),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Panel {
    Menu,
    /// What is the user's own (the round button).
    Profile,
    Personalize,
    /// Actions for one tab (right click).
    Tab(TabId),
    /// Name, colour and what can be done with a tab group.
    Group(GroupId),
    /// Content blocking on the current site.
    Site,
    Downloads,
    Bookmarks,
    History,
    /// Actions for one site on the new-tab page, by address.
    HomeSite(String),
    /// A field to add a site to the new-tab page.
    AddSite,
    /// The installed extensions.
    Extensions,
    /// What takes how much memory.
    Memory,
    /// Asks whether to add the extension in `Aero::offered`.
    AddExtension,
    /// Closing would cut off downloads.
    Quit,
    /// A new version of Aero.
    Update,
}

/// What the bar about Aero itself says.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum News {
    /// A new version was found, see `Aero::update`.
    Update,
    /// This is the first start of this version.
    Updated,
    /// The last run ended with an error in our own code, see `report`.
    Crashed,
}

/// The popup of an extension, open below the toolbar.
pub struct Popup {
    pub tab: TabId,
    size: (f32, f32),
}

/// Views from here on are popups of extensions, not tabs.
const FIRST_POPUP: u64 = 1 << 63;

/// The find bar.
#[derive(Default)]
pub struct Find {
    pub text: String,
    pub count: u32,
    pub active: u32,
    /// Has been sent to the first match.
    entered: bool,
}

/// What all windows of one Aero have in common. Each holds it, and `windows.rs` sees to
/// it that they all hold the same.
#[derive(Clone)]
pub struct Common {
    pub settings: Settings,
    /// The engine the next start is to use, see `Settings::windows_engine`.
    pub windows_engine: bool,
    /// Sites whose icon was saved in this run.
    pub icons_saved: HashSet<String>,
    /// Sites whose open page was asked for its large icon in this run.
    pub icons_read: HashSet<String>,
    /// Sites that were asked for their icon in this run.
    pub icons_asked: HashSet<String>,
    pub own_picture: Option<Picture>,
    pub extensions: Extensions,
    /// Other browsers to take bookmarks and history from.
    pub others: Vec<import::Source>,
    pub update: UpdateState,
    pub update_looked: Option<Instant>,
    /// The user asked for the update that is being downloaded.
    pub update_asked: bool,
    pub news: Option<News>,
    /// How the last import went.
    pub imported: Option<Result<String, String>>,
    /// Another browser is being read.
    pub importing: bool,
    pub clock: String,
    pub date: String,
    /// Memory of all of Aero's processes, as of the last look.
    pub memory: u64,
    /// The same, by tab. Only while the user looks at it.
    pub usage: Option<MemoryUse>,
    pub sync: Sync,
    /// Tabs that could not be put to sleep when the user wanted it.
    pub stays_awake: HashMap<TabId, Busy>,
    pub downloads: Downloads,
    pub bookmarks: Vec<Bookmark>,
    /// Two letters of the Windows user name.
    pub initials: String,
    pub user: String,
    /// Percent per site; sites at 100 % are left out.
    pub zoom: HashMap<String, u32>,
    /// The chosen translation service has its key.
    pub has_key: bool,
    pub reader_look: String,
}

impl Deref for Aero {
    type Target = Common;

    fn deref(&self) -> &Common {
        &self.common
    }
}

impl DerefMut for Aero {
    fn deref_mut(&mut self) -> &mut Common {
        Rc::make_mut(&mut self.common)
    }
}

/// One window.
pub struct Aero {
    /// Its number, the same from beginning to end.
    key: u64,
    common: Rc<Common>,
    /// No other window is there, so all of Aero closes with this one.
    alone: bool,
    /// There are other windows to move a tab to.
    pub several: bool,
    /// How it begins, until it is there.
    start: Option<windows::Start>,
    /// Its only tab holds it in the user's hand.
    carried: bool,
    pub engine: Engines,
    store: Rc<Store>,
    /// The profile's own store, in a private window; only for bookmarks.
    shared: Option<Rc<Store>>,
    /// A private window is an Aero of its own beside the other, with its cookies
    /// and its store in memory.
    pub private: bool,
    pub filter: Arc<AdFilter>,
    pub window: Option<window::Id>,
    pub hwnd: Option<isize>,
    pub scale: f32,
    pub size: Size,
    pub tabs: Tabs,
    pub views: HashMap<TabId, TabView>,
    pub created: HashSet<TabId>,
    pub address: String,
    pub editing: bool,
    pub newtab_query: String,
    pub home: Home,
    pub picture_error: Option<String>,
    /// The address being typed for a new site on the new-tab page.
    pub site_input: String,
    pub panel: Option<Panel>,
    /// The panel that was closed and is folding up.
    pub leaving: Option<Panel>,
    /// The picture on the new-tab page before the one that is fading in.
    pub backdrop_before: Option<Backdrop>,
    /// The step of the first setup, over the whole window.
    pub setup: Option<usize>,
    /// How much of the panel there is so far: the page leaves a gap for it.
    panel_rect: Option<(Panel, (f32, f32, f32, f32))>,
    /// Where the tabs are in the strip, and on their way to.
    pub tracks: strip::Tracks,
    /// Unpacked and waiting for the user's yes.
    pub offered: Option<Extension>,
    /// An extension is on its way from the store.
    pub fetching: bool,
    pub popup: Option<Popup>,
    popups: u64,
    closing: bool,
    pub suggestions: Vec<HistoryEntry>,
    pub suggestion: Option<usize>,
    /// Counts the reasons to bring the wallpaper to a new size; only the last one does.
    resized: u32,
    /// The tab shown last, and the one beside it, to notice when the user leaves them.
    shown: Vec<TabId>,
    pub find: Option<Find>,
    /// What was searched for last, offered again.
    find_text: String,
    /// Shift is held.
    shift: bool,
    pub permissions: Permissions,
    /// What the history panel shows, and what it is searched for.
    pub history: Vec<HistoryEntry>,
    pub history_query: String,
    pub maximized: bool,
    /// The tab that fills the screen.
    pub fullscreen: Option<TabId>,
    /// Where the window was before full screen: left, top, width, height.
    before_fullscreen: Option<[i32; 4]>,
    /// Shows how to leave full screen, for the first seconds.
    fullscreen_hint: Option<Instant>,
    /// "Clear history" was pressed once and waits for the second press.
    pub clear_asked: bool,
    /// The same for what the second engine has stored.
    pub wipe_asked: bool,
    /// The same for the passwords saved there.
    pub passwords_asked: bool,
    /// Something the user asked for did not work; shown above the page.
    pub notice: Option<String>,
    /// The key being typed for a translation service.
    pub key_input: String,
    /// A site typed into the settings, for the second engine.
    pub compat_input: String,
    /// A page whose video Aero's own engine cannot play.
    pub cannot_play: Option<CannotPlay>,
    /// A page that would send its form again, and whether it was to come past the cache.
    resend: Option<(TabId, bool)>,
    /// Sites it was said of and the user wants to hear no more, until Aero ends.
    cannot_play_told: HashSet<String>,
    /// The page, not the shell, has the keyboard.
    pub page_focus: bool,
    /// `false` with `--open-urls`: such a run leaves the saved session alone.
    keep_session: bool,
    profile: PathBuf,
    session_dirty: bool,
    session_save_pending: bool,
}

pub struct CannotPlay {
    pub tab: TabId,
    pub site: String,
    /// The site is on the list of the second engine now; otherwise the user is asked.
    pub moved: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    WindowOpened(window::Id),
    GotHwnd(isize),
    Scale(f32),
    Resized(Size),
    Engine(EngineEvent),
    AddressInput(String),
    AddressSubmit,
    NewTabInput(String),
    NewTabSubmit,
    /// Opens the typed text, whatever is picked in the list below it.
    NewTabTyped,
    Open(String),
    Back,
    Forward,
    ReloadOrStop,
    Retry,
    NewTab,
    CloseTab(TabId),
    TabPressed(TabId),
    /// The tab or group in hand belongs to another place now.
    Moved(u64, strip::Target),
    /// Shows a tab beside the active one; the active one itself gets a new tab.
    ShowBeside(TabId),
    EndSplit(TabId),
    SwapSides(TabId),
    /// The left page's part of the width.
    Share(f32),
    ShareChosen,
    /// One of two pages side by side was clicked.
    PanePressed(TabId),
    NewGroup(TabId),
    JoinGroup(TabId, GroupId),
    LeaveGroup(TabId),
    GroupPressed(GroupId),
    /// Let go again; hides or shows its tabs if it was not moved.
    GroupReleased(GroupId),
    CollapseGroup(GroupId, bool),
    GroupName(GroupId, String),
    GroupColor(GroupId, u8),
    NewTabInGroup(GroupId),
    DissolveGroup(GroupId),
    CloseGroup(GroupId),
    Duplicate(TabId),
    /// All but this one and the pinned ones.
    CloseOthers(TabId),
    ShellPressed,
    AddressFocused(bool),
    WindowFocused,
    Shortcut(Shortcut),
    MoveSuggestion(isize),
    OpenSuggestion(usize),
    Pin(TabId, bool),
    ReopenTab,
    SetBlocking(String, bool),
    /// The site of this address goes to the second engine, or back; a tab that shows it
    /// follows at once.
    SetCompat(String, bool, Option<TabId>),
    CompatInput(String),
    CompatAdd,
    SetCompatAuto(bool),
    SetWindowsEngine(bool),
    CannotPlayClose,
    /// The form is to be sent again, or not.
    Resend(bool),
    SaveSession,
    NewWindow,
    /// A tab was pulled out of its strip: where the mouse is, and how far that is from
    /// the tab's beginning.
    TornOff(TabId, iced::Point, f32),
    ToNewWindow(TabId),
    ToOtherWindow(TabId),
    /// The last tab has gone to another window.
    CloseEmpty,
    TogglePanel(Panel),
    ClosePanel,
    PanelAt(iced::Rectangle),
    /// A closed panel has folded up.
    PanelGone,
    /// The picture on the new-tab page has faded in.
    BackdropShown,
    /// Goes to a step of the first setup.
    SetupStep(usize),
    SetupNext,
    SetupDone,
    OpenSetup,
    /// Sites have given their icons.
    IconsFetched,
    Mute(TabId, bool),
    ClearSite(String),
    SetLayout(TabLayout),
    SetSleepMinutes(u32),
    SetMemoryLimit(u32),
    SetSearch(SearchEngine),
    SetRestore(bool),
    SetAdblock(bool),
    SetGuard(bool),
    /// Away from a dangerous page, or to it all the same.
    LeaveDanger,
    OpenAnyway,
    SetBackdrop(Backdrop),
    SetDim(u8),
    SetAccent(Option<String>),
    PickPicture,
    /// `None`: the dialog was closed without a choice.
    PicturePicked(Option<Result<Picture, String>>),
    SetHomeSites(bool),
    SetHomeClock(bool),
    SetClockFont(ClockFont),
    SiteInput(String),
    SiteAdd,
    PinSite(String, String),
    HideSite(String),
    SetClock(bool),
    ChooseDefaultBrowser,
    HistoryInput(String),
    ForgetVisit(String),
    ClearHistory,
    WipeCompat,
    WipePasswords,
    OpenSettings,
    /// At this part of them.
    OpenSettingsAt(&'static str),
    FindInput(String),
    FindSubmit,
    FindStep(bool),
    FindClose,
    FindFocused(bool),
    Shift(bool),
    ZoomReset,
    ToggleBookmark,
    /// From the bookmarks panel, which stays open.
    DropBookmark(i64),
    OpenInTab(String),
    /// One of Chromium's own pages, in a tab in front.
    OpenOwn(String),
    Minimize,
    Maximize,
    CancelDownload(u32),
    /// The engine's own list, where a file it does not know is kept or deleted.
    ReviewDownloads,
    ShowDownload(PathBuf),
    ClearDownloads,
    Answer(u64, Choice),
    ForgetPermission(Permission, String),
    /// Translates the page, or puts the original back.
    Translate,
    SetTranslator(Service),
    SetTranslateTo(&'static str),
    SetLanguage(&'static Language),
    KeyInput(String),
    KeySave,
    KeyForget,
    CloseNotice,
    /// Of the full screen that began then; a later one keeps its own.
    HideFullscreenHint(Instant),
    QuitAnyway,
    /// Gets an extension from the store, by its id.
    FetchExtension(String),
    PickExtension,
    ExtensionReady(Option<Result<Extension, String>>),
    InstallExtension,
    SwitchExtension(String, bool),
    RemoveExtension(String),
    /// Opens an extension's popup, or else its options.
    UseExtension(String),
    ExtensionOptions(String),
    ExtensionUpdates(Vec<Extension>),
    Restart,
    Import(import::Source),
    SetAutoUpdate(bool),
    CloseNews,
    LookForUpdate,
    UpdateLooked(Result<Option<Update>, String>),
    /// Installs the update that was found, once it is downloaded, and starts Aero again.
    InstallUpdate,
    UpdateLoaded(Result<PathBuf, String>),
    Imported(String, Option<Result<Arc<import::Found>, String>>),
    Tick,
    SleepTick,
    SleepMeasured(u64),
    Measured(u64),
    MeasureTabs,
    /// Keeping in step with other computers, see `sync.rs`.
    SyncPick,
    SyncFolder(Option<PathBuf>),
    SyncInput(String),
    SyncPassword,
    SyncNow,
    SyncRead(Option<Result<sync::Found, String>>),
    SyncWritten(Option<Result<(), String>>),
    SyncOff,
    /// One tab, because the user says so.
    SleepNow(TabId),
    SleepOthers,
    PreparePicture(u32),
    CloseRequested,
    FinishClose,
}

/// Aero should start again once it has closed.
pub static RESTART: AtomicBool = AtomicBool::new(false);

/// The installer to start once Aero has closed.
pub static INSTALL: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Aero closes to start again, with or without an update.
fn is_starting_again() -> bool {
    RESTART.load(Ordering::Relaxed) || INSTALL.lock().is_ok_and(|i| i.is_some())
}

fn look_for_update() -> Task<Message> {
    in_background(update::look).map(|r| Message::UpdateLooked(r.unwrap_or(Ok(None))))
}

/// Runs something slow on a thread of its own.
fn in_background<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Task<Option<T>> {
    let (done, result) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || done.send(work()));
    Task::perform(result, Result::ok)
}

/// The memory of all of Aero. Asking every process takes longer than a frame.
fn measure(tell: fn(u64) -> Message) -> Task<Message> {
    in_background(|| process_tree_private_bytes(std::process::id())).map(move |bytes| tell(bytes.unwrap_or(0)))
}

/// Hands the engine's event receiver to the subscription stream.
static EVENTS: OnceLock<Mutex<Option<Receiver<EngineEvent>>>> = OnceLock::new();

/// Title-bar and taskbar icon; the exe's own icon comes from `scripts/build.ps1`.
fn window_icon() -> Option<window::Icon> {
    let png = include_bytes!("../assets/logo/aero-64.png");
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    window::icon::from_rgba(img.into_raw(), w, h).ok()
}

impl Aero {
    fn new(
        engine: Engines,
        profile: PathBuf,
        private: bool,
        open_urls: Vec<String>,
        open: Vec<String>,
    ) -> (Self, Task<Message>) {
        let first = !profile.join("aero.db").exists();
        let (mut store, trouble) = match Store::open_or_renew(&profile.join("aero.db")) {
            Ok((store, aside)) => (store, aside.map(Ok)),
            Err(e) => {
                eprintln!("aero.db: {e}; this run keeps no history");
                (Store::open_in_memory().expect("SQLite works in memory"), Some(Err(e)))
            }
        };
        let mut shared = None;
        if private {
            let copy = store.private_copy(permissions::PREFIX).expect("SQLite works in memory");
            shared = Some(std::mem::replace(&mut store, copy));
        }
        if first && !private {
            let _ = store.set_setting(SETUP, "1");
        }
        let settings = Settings::load(&store, &profile);
        let off = store.settings_with_prefix(ADBLOCK_OFF).unwrap_or_default();
        let off = off.into_iter().map(|(site, _)| site).collect();
        let filter = AdFilter::start(profile.join("adblock"), Guard::new(profile.join("guard")), off);
        filter.set_enabled(settings.adblock);
        filter.guard.set_enabled(settings.guard);
        filter.guard.keep_fresh();
        engine.set_filter(filter.clone());
        engine.set_download_dir(downloads::folder(&store));
        engine.set_compat(settings.second_sites());
        let permissions = Permissions::load(&store, &engine);
        let bookmarks = shared.as_ref().unwrap_or(&store).bookmarks().unwrap_or_default();
        let zoom = store.settings_with_prefix(ZOOM).unwrap_or_default();
        let zoom = zoom.into_iter().filter_map(|(site, p)| Some((site, p.parse().ok()?))).collect();

        let mut tabs = Tabs::default();
        for u in &open_urls {
            let url = match resolve(u, settings.search.template()) {
                Some(Resolved::Url(x) | Resolved::Search(x)) => x,
                None => continue,
            };
            tabs.open(Some(url), true);
        }
        let keep_session = open_urls.is_empty();
        if keep_session && (settings.restore_session || crate::cli::Cli::from_env().restart_after.is_some()) {
            restore_session(&mut tabs, store.load_session().unwrap_or_default(), store.load_groups().unwrap_or_default());
        }
        for o in &open {
            if let Some(Resolved::Url(u) | Resolved::Search(u)) = resolve(o, settings.search.template()) {
                tabs.open(Some(u), true);
            }
        }
        if tabs.active().is_none() {
            tabs.open(None, true);
        }
        // Not over something the user or a test wanted to see.
        let empty = open_urls.is_empty() && open.is_empty();
        let setup = (empty && !private && store.get_setting(SETUP).ok().flatten().is_some()).then_some(0);
        let version = env!("CARGO_PKG_VERSION");
        let updated = !first && !private && store.get_setting(VERSION_SEEN).ok().flatten().is_some_and(|v| v != version);
        let _ = store.set_setting(VERSION_SEEN, version);
        let views = tabs.iter().map(|t| (t.id, TabView::opened())).collect();
        let own_picture = wallpaper::load(&profile);
        let sync = if private { Sync::default() } else { Sync::load(&store) };
        let user = std::env::var("USERNAME").unwrap_or_default();
        let common = Common {
            windows_engine: settings.windows_engine,
            settings,
            icons_saved: HashSet::new(),
            icons_asked: HashSet::new(),
            icons_read: HashSet::new(),
            own_picture,
            extensions: Extensions::load(if private { Path::new("") } else { &profile }),
            others: if private { Vec::new() } else { import::sources() },
            update: UpdateState::default(),
            update_looked: None,
            update_asked: false,
            news: match () {
                _ if private => None,
                _ if crate::report::crashed() => Some(News::Crashed),
                _ => updated.then_some(News::Updated),
            },
            imported: None,
            importing: false,
            clock: clock_text(),
            date: date_text(),
            memory: 0,
            usage: None,
            sync,
            stays_awake: HashMap::new(),
            downloads: Downloads::default(),
            bookmarks,
            initials: initials(&user),
            user,
            zoom,
            has_key: false,
            reader_look: String::new(),
        };
        let mut me = Aero {
            shared: shared.map(Rc::new),
            private,
            views,
            setup,
            permissions,
            keep_session,
            ..Aero::empty(0, tabs, Rc::new(common), engine, Rc::new(store), filter, profile)
        };
        me.notice = trouble.map(|t| match t {
            Ok(aside) => tr_with("Aero's own data was damaged, so it begins anew. The old file is still there: {0}", &[&aside.display()]),
            Err(e) => tr_with("Aero cannot save anything until it is started again: {0}", &[&e]),
        });
        me.has_key = me.translate_key().is_some();
        me.reader_look = me.store.get_setting(READER_LOOK).ok().flatten().unwrap_or_default();
        me.apply_theme();
        me.load_home();
        let updates = me.update_extensions();
        let icons = me.fetch_icons();
        (me, Task::batch([updates, icons]))
    }

    /// A window with these tabs, before anything has happened in it.
    fn empty(
        key: u64,
        tabs: Tabs,
        common: Rc<Common>,
        engine: Engines,
        store: Rc<Store>,
        filter: Arc<AdFilter>,
        profile: PathBuf,
    ) -> Aero {
        Aero {
            key,
            common,
            alone: true,
            several: false,
            start: None,
            carried: false,
            engine,
            store,
            shared: None,
            private: false,
            filter,
            window: None,
            hwnd: None,
            scale: 1.0,
            size: Size::new(1280.0, 820.0),
            tabs,
            views: HashMap::new(),
            created: HashSet::new(),
            address: String::new(),
            editing: false,
            newtab_query: String::new(),
            home: Home::default(),
            picture_error: None,
            site_input: String::new(),
            panel: None,
            leaving: None,
            backdrop_before: None,
            setup: None,
            panel_rect: None,
            tracks: strip::Tracks::default(),
            offered: None,
            fetching: false,
            popup: None,
            popups: FIRST_POPUP + key * windows::NUMBERS,
            closing: false,
            suggestions: Vec::new(),
            suggestion: None,
            resized: 0,
            shown: Vec::new(),
            find: None,
            find_text: String::new(),
            shift: false,
            permissions: Permissions::default(),
            history: Vec::new(),
            history_query: String::new(),
            maximized: false,
            fullscreen: None,
            before_fullscreen: None,
            fullscreen_hint: None,
            clear_asked: false,
            wipe_asked: false,
            passwords_asked: false,
            notice: None,
            key_input: String::new(),
            compat_input: String::new(),
            cannot_play: None,
            resend: None,
            cannot_play_told: HashSet::new(),
            page_focus: false,
            keep_session: true,
            profile,
            session_dirty: false,
            session_save_pending: false,
        }
    }

    /// The name of a text field: iced looks for it in all windows.
    pub fn field(&self, name: &str) -> iced::widget::Id {
        format!("{name}-{}", self.key).into()
    }

    pub fn active_id(&self) -> Option<TabId> {
        self.tabs.active().map(|t| t.id)
    }

    pub fn active_view(&self) -> TabView {
        self.active_id().and_then(|id| self.views.get(&id).cloned()).unwrap_or_default()
    }

    /// The site shown in the active tab, if it is a web page.
    pub fn active_site(&self) -> Option<String> {
        self.tabs.active().and_then(|t| site_of(&t.url))
    }

    /// Zoom of the active page in percent.
    pub fn active_zoom(&self) -> u32 {
        let url = self.tabs.active().filter(|t| t.state.is_web()).map(|t| zoom_key(&t.url));
        url.and_then(|k| self.zoom.get(&k).copied()).unwrap_or(100)
    }

    pub fn active_bookmark(&self) -> Option<&Bookmark> {
        let tab = self.tabs.active().filter(|t| t.state.is_web())?;
        self.bookmarks.iter().find(|b| b.url == tab.url)
    }

    /// What a page on the screen wants to be allowed.
    pub fn asked(&self) -> Option<&permissions::Ask> {
        let active = self.active_id();
        let beside = active.and_then(|id| self.tabs.partner(id));
        self.permissions.current(active).or_else(|| self.permissions.current(beside))
    }

    pub fn is_narrow(&self) -> bool {
        self.size.width < theme::NARROW_W
    }

    /// Where the page area starts, below the toolbar.
    pub fn page_origin(&self) -> (f32, f32) {
        match self.settings.tab_layout {
            TabLayout::Top => (theme::PAGE_PAD, theme::STRIP_H + theme::NAV_H),
            TabLayout::Left => (theme::RAIL_W, theme::NAV_H),
        }
    }

    /// The logical rectangle the web page occupies, matching `view::page_area`.
    pub fn page_rect(&self) -> (f32, f32, f32, f32) {
        if self.fullscreen.is_some() {
            return (0.0, 0.0, self.size.width, self.size.height);
        }
        let (left, top) = self.page_origin();
        let bars = self.news.is_some() as u32
            + self.notice.is_some() as u32
            + self.cannot_play_here().is_some() as u32
            + self.asks_resend() as u32
            + (self.store_offer().is_some() || self.shows_restart()) as u32
            + self.find.is_some() as u32
            + self.asked().is_some() as u32;
        let top = top + bars as f32 * theme::BAR_H;
        // +1: inside the section's 1 px border.
        let x = left + 1.0;
        let y = top + 1.0;
        let w = self.size.width - left - theme::PAGE_PAD - 2.0;
        let h = self.size.height - top - theme::PAGE_PAD - 2.0;
        (x, y, w, h)
    }

    /// The tabs on the screen from left to right, and where their pages go.
    pub fn panes(&self) -> Vec<(TabId, (f32, f32, f32, f32))> {
        let Some(active) = self.active_id() else { return Vec::new() };
        let all = self.page_rect();
        let Some(s) = self.tabs.split(active).filter(|_| self.fullscreen.is_none()) else { return vec![(active, all)] };
        // Inside a frame that is wider than one page's.
        const EDGE: f32 = 2.0;
        let (x, y, w, h) = (all.0 - 1.0, all.1 - 1.0, all.2 + 2.0, all.3 + 2.0);
        let (left, right) = split::widths(w, s.share);
        let inside = |x, w: f32| (x + EDGE, y + EDGE, w - 2.0 * EDGE, h - 2.0 * EDGE);
        vec![(s.left, inside(x, left)), (s.right, inside(x + right, w - right))]
    }

    fn rect_of(&self, tab: TabId) -> PhysRect {
        let (x, y, w, h) = self.panes().iter().find(|p| p.0 == tab).map_or_else(|| self.page_rect(), |p| p.1);
        logical_to_physical(x, y, w, h, self.scale as f64)
    }

    /// Shows the CEF views of the tabs on the screen and hides all others.
    /// An error page is drawn by iced, so the view hides for that.
    fn sync_views(&self) {
        let panes = self.panes();
        for id in &self.created {
            let show = panes.iter().any(|p| p.0 == *id)
                && self.setup.is_none()
                && self.views.get(id).is_some_and(|v| v.error.is_none());
            if show {
                let rect = self.rect_of(*id);
                self.engine.set_bounds(*id, rect);
                self.engine.set_shape(*id, self.shape(rect));
            }
            self.engine.set_visible(*id, show);
        }
        if let (Some(p), Some((x, y, w, h))) = (&self.popup, self.popup_rect()) {
            let r = logical_to_physical(x, y, w, h, self.scale as f64);
            self.engine.set_bounds(p.tab, r);
            let radius = (theme::POPUP_RADIUS * self.scale).round() as i32;
            self.engine.set_shape(p.tab, ViewShape { w: r.w, h: r.h, radius, hole: None });
        }
    }

    /// Where an extension's popup goes: at the right, below the toolbar.
    fn popup_rect(&self) -> Option<(f32, f32, f32, f32)> {
        let (w, h) = self.popup.as_ref()?.size;
        let (left, top) = self.page_origin();
        let w = w.min(self.size.width - left - 2.0 * theme::POPUP_GAP);
        let h = h.min(self.size.height - top - 2.0 * theme::POPUP_GAP);
        Some((self.size.width - theme::PAGE_PAD - theme::POPUP_GAP - w, top + theme::POPUP_GAP, w, h))
    }

    /// The extension the store's page in front is about, if Aero lacks it.
    pub fn store_offer(&self) -> Option<&str> {
        let tab = self.tabs.active().filter(|t| t.state.is_web() && !self.private)?;
        extensions::in_store(&tab.url).filter(|id| self.extensions.get(id).is_none())
    }

    /// The store's page in front is about an extension that starts with the next Aero.
    pub fn shows_restart(&self) -> bool {
        let tab = self.tabs.active().filter(|t| t.state.is_web() && !self.private);
        let e = tab.and_then(|t| extensions::in_store(&t.url)).and_then(|id| self.extensions.get(id));
        !self.extensions.setting() && e.is_some_and(|e| e.on && !self.extensions.working().any(|w| w.id == e.id))
    }

    /// The toolbar has a button for extensions.
    pub fn shows_puzzle(&self) -> bool {
        !self.extensions.list.is_empty()
    }

    /// Closes the panel; it folds up while everything else goes on.
    fn drop_panel(&mut self) {
        if let Some(p) = self.panel.take() {
            self.leaving = Some(p);
        }
    }

    fn close_popup(&mut self) {
        if let Some(p) = self.popup.take() {
            self.engine.close_tab(p.tab);
            self.sync_views();
        }
    }

    fn open_popup(&mut self, page: &str) {
        let Some(hwnd) = self.hwnd else { return };
        let url = self.tabs.active().map(|t| t.url.clone()).unwrap_or_default();
        self.drop_panel();
        self.close_popup();
        self.popups += 1;
        self.popup = Some(Popup { tab: TabId(self.popups), size: theme::POPUP_START });
        if let Some((x, y, w, h)) = self.popup_rect() {
            let rect = logical_to_physical(x, y, w, h, self.scale as f64);
            self.engine.open_extension_popup(TabId(self.popups), hwnd, rect, page, &url);
        }
        self.sync_views();
        self.engine.focus(TabId(self.popups));
    }

    fn on_popup(&mut self, tab: TabId, ev: EngineEvent) -> Task<Message> {
        let ours = self.popup.as_ref().is_some_and(|p| p.tab == tab);
        match ev {
            EngineEvent::ExtensionPopupSize { w, h, .. } if ours => {
                if let Some(p) = &mut self.popup {
                    p.size = (w as f32, h as f32);
                }
                self.sync_views();
            }
            EngineEvent::OpenRequested { url, .. } => {
                self.close_popup();
                return self.open_tab(Some(url), true);
            }
            EngineEvent::PermissionAsked { id, .. } => self.engine.answer_permission(id, PermissionAnswer::Dismiss),
            EngineEvent::Shortcut { key, .. } => return self.on_shortcut(key),
            EngineEvent::Crashed { .. } if ours => self.close_popup(),
            EngineEvent::Closed { .. } => {
                if ours {
                    self.popup = None;
                    self.sync_views();
                }
                return self.finish_if_closed();
            }
            _ => {}
        }
        Task::none()
    }

    /// Asks the store for newer versions; they work from the next start on.
    fn update_extensions(&mut self) -> Task<Message> {
        let old = self.extensions.due_updates();
        if old.is_empty() {
            return Task::none();
        }
        let profile = self.profile.clone();
        in_background(move || old.iter().filter_map(|e| extensions::update(e, &profile)).collect())
            .map(|new| Message::ExtensionUpdates(new.unwrap_or_default()))
    }

    /// Looks for a newer Aero soon after the start and then every few hours.
    fn update_due(&mut self) -> Task<Message> {
        let busy = matches!(self.update, UpdateState::Looking | UpdateState::Loading(_) | UpdateState::Ready(..));
        let soon = self.update_looked.is_some_and(|at| at.elapsed() < update::EVERY);
        if self.private || busy || soon || !update::possible() {
            return Task::none();
        }
        self.update_looked = Some(Instant::now());
        look_for_update()
    }

    fn load_update(&mut self, u: Update) -> Task<Message> {
        let profile = self.profile.clone();
        self.update = UpdateState::Loading(u.clone());
        in_background(move || update::download(&u, &profile))
            .map(|r| Message::UpdateLoaded(r.unwrap_or_else(|| Err(tr("The update could not be downloaded.").into()))))
    }

    /// Shows the bar about Aero itself.
    fn tell(&mut self, news: Option<News>) {
        self.news = news;
        self.sync_views();
    }

    /// The window has another size: when it stays so, the wallpaper follows.
    fn prepare_soon(&mut self) -> Task<Message> {
        self.resized += 1;
        let n = self.resized;
        Task::perform(tokio::time::sleep(Duration::from_millis(700)), move |()| Message::PreparePicture(n))
    }

    /// Reading the wallpaper takes several frames, so it is done before the
    /// next new tab needs it, and not while that tab opens.
    fn prepare_picture(&self) {
        let shown = self.tabs.active().is_some_and(|t| t.state == TabState::NewTab) || self.setup.is_some();
        let Some(picture) = home::full_picture(self, self.settings.backdrop).filter(|_| !shown) else { return };
        let (_, _, w, h) = self.page_rect();
        let size = ((w * self.scale).ceil() as u32 + 3, (h * self.scale).ceil() as u32 + 3);
        std::thread::spawn(move || iced_tiny_skia::prepare(&picture, size));
    }

    /// Asks the sites on the new-tab page that have no icon yet, or a small one, for theirs.
    fn fetch_icons(&mut self) -> Task<Message> {
        if self.private || !self.settings.home_sites || self.setup.is_some() {
            return Task::none();
        }
        let missing = self.home.sites.iter().filter(|s| crate::icons::site_mark(&s.url).is_none() && site_icons::is_public(&s.url));
        let missing = missing.filter_map(|s| Some((site_of(&s.url)?, s.url.clone())));
        let new = |(site, _): &(String, String)| !self.home.icons.get(site).is_some_and(site_icons::is_sharp) && !self.icons_asked.contains(site);
        let missing: Vec<_> = missing.filter(new).collect();
        if missing.is_empty() {
            return Task::none();
        }
        self.icons_asked.extend(missing.iter().map(|(site, _)| site.clone()));
        let profile = self.profile.clone();
        in_background(move || {
            std::thread::scope(|all| {
                for (site, url) in &missing {
                    let profile = &profile;
                    all.spawn(move || {
                        if let Some(icon) = site_icons::fetch(url)
                            && let Err(e) = site_icons::save_better(profile, site, &icon)
                        {
                            eprintln!("site icons: {e}");
                        }
                    });
                }
            });
        })
        .map(|_| Message::IconsFetched)
    }

    /// Whether it went well, also if the icon that is there stays.
    fn save_icon(&mut self, site: &str, icon: &image::RgbaImage) -> bool {
        match site_icons::save_better(&self.profile, site, icon) {
            Ok(true) => _ = self.home.icons.remove(site),
            Ok(false) => {}
            Err(e) => {
                eprintln!("site icons: {e}");
                return false;
            }
        }
        true
    }

    /// After a change to the list of extensions.
    fn extensions_changed(&mut self, done: Result<(), String>) {
        self.notice = done.err();
        self.set_extensions();
        self.sync_views();
    }

    /// Tells Chromium of a change to the extensions.
    fn set_extensions(&mut self) {
        if let Some(want) = self.extensions.wanted() {
            self.engine.set_extensions(want);
        }
    }

    /// Where the suggestion list goes, in window coordinates: below the address
    /// field and just as wide.
    pub fn suggestions_rect(&self) -> Option<(f32, f32, f32, f32)> {
        if self.suggestions.is_empty() {
            return None;
        }
        let left = if self.settings.tab_layout == TabLayout::Left { theme::RAIL_W } else { 0.0 };
        let x = left + theme::ADDR_LEFT;
        let avatar = if self.is_narrow() { 0.0 } else { theme::AVATAR_W };
        let puzzle = if self.shows_puzzle() { theme::PUZZLE_W } else { 0.0 };
        let update = if self.update.new_version().is_some() { theme::UPDATE_W } else { 0.0 };
        let caption = if self.settings.tab_layout == TabLayout::Left { theme::NAV_CAPTION_W } else { 0.0 };
        let w = self.size.width - x - theme::ADDR_RIGHT - avatar - puzzle - update - caption;
        let h = self.suggestions.len() as f32 * theme::SUGGEST_ROW_H + 2.0 * theme::SUGGEST_PAD;
        Some((x, self.page_origin().1 + 1.0, w, h))
    }

    /// Where the "press Esc" note goes over a full-screen page.
    pub fn hint_rect(&self) -> Option<(f32, f32, f32, f32)> {
        let x = (self.size.width - theme::HINT_W) / 2.0;
        (self.fullscreen.is_some() && self.fullscreen_hint.is_some()).then_some((x, theme::HINT_TOP, theme::HINT_W, theme::HINT_H))
    }

    /// The page's rounded corners, and the gap a panel or the suggestion list shows through.
    fn shape(&self, page: PhysRect) -> ViewShape {
        let px = |v: f32| (v * self.scale).round() as i32;
        let full = self.fullscreen.is_some();
        // Not the place of the panel before.
        let panel = |p: &Option<Panel>| {
            let at = self.panel_rect.as_ref().filter(|(of, _)| p.as_ref() == Some(of));
            at.map(|(_, r)| *r).filter(|(_, _, _, h)| *h > 0.0)
        };
        let (over, over_radius) = if full {
            (self.hint_rect(), theme::HINT_RADIUS)
        } else if self.panel.is_some() {
            (panel(&self.panel), theme::PANEL_RADIUS)
        } else if self.popup.is_some() {
            (self.popup_rect(), theme::POPUP_RADIUS)
        } else if self.suggestions.is_empty() {
            (panel(&self.leaving), theme::PANEL_RADIUS)
        } else {
            (self.suggestions_rect(), theme::SUGGEST_RADIUS)
        };
        let hole = over.map(|(x, y, w, h)| {
            let r = logical_to_physical(x, y, w, h, self.scale as f64);
            (PhysRect { x: r.x - page.x, y: r.y - page.y, ..r }, px(over_radius))
        });
        let radius = if full { 0 } else { px(theme::PAGE_RADIUS - 1.0) };
        ViewShape { w: page.w, h: page.h, radius, hole }
    }

    fn close_suggestions(&mut self) {
        self.suggestion = None;
        if !self.suggestions.is_empty() {
            self.suggestions.clear();
            self.sync_views();
        }
    }

    /// Drops what was typed: the address field shows the current page again.
    fn reset_address(&mut self) {
        self.editing = false;
        self.address = self.tabs.active().map(|t| t.url.clone()).unwrap_or_default();
        self.close_suggestions();
    }

    fn focus_page(&mut self) {
        let showing = self.panel.is_none()
            && self.active_view().error.is_none()
            && self.tabs.active().is_some_and(|t| t.state == TabState::Live);
        if let Some(id) = self.active_id().filter(|_| showing) {
            self.page_focus = true;
            self.engine.focus(id);
        }
    }

    /// Takes the keyboard back from the page's own window.
    fn focus_shell(&mut self) {
        self.page_focus = false;
        if let Some(h) = self.hwnd
            && !aero_engine::NEVER_FOCUS.load(std::sync::atomic::Ordering::Relaxed)
        {
            unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(h as _) };
        }
    }

    fn focus_address(&mut self) -> Task<Message> {
        self.focus_shell();
        Task::batch([operation::focus(self.field(ADDRESS_ID)), operation::select_all(self.field(ADDRESS_ID))])
    }

    /// Opens what was typed, as an address or a search.
    fn go(&mut self, typed: &str) -> Task<Message> {
        match resolve(typed, self.settings.search.template()) {
            Some(Resolved::Url(u) | Resolved::Search(u)) => self.navigate_active(u),
            None => Task::none(),
        }
    }

    fn navigate_active(&mut self, url: String) -> Task<Message> {
        if url == SETTINGS_URL {
            return self.open_settings();
        }
        let Some(id) = self.active_id() else { return Task::none() };
        if let Some(t) = self.tabs.get_mut(id) {
            t.url = url.clone();
            t.state = TabState::Live;
        }
        let v = self.views.entry(id).or_default();
        v.error = None;
        v.loading = true;
        self.address = url.clone();
        self.editing = false;
        self.drop_panel();
        self.suggestion = None;
        self.suggestions.clear();
        self.session_dirty = true;
        self.ensure_view(id, &url);
        self.sync_views();
        self.focus_page();
        Task::none()
    }

    fn open_settings(&mut self) -> Task<Message> {
        let there = self.tabs.iter().find(|t| t.state == TabState::Settings).map(|t| t.id);
        if let Some(id) = there {
            self.tabs.activate(id);
        } else if let Some(t) = self.active_id().and_then(|id| self.tabs.get_mut(id)).filter(|t| t.state == TabState::NewTab) {
            t.url = SETTINGS_URL.into();
            t.state = TabState::Settings;
        } else {
            return self.open_tab(Some(SETTINGS_URL.into()), true);
        }
        self.show_active()
    }

    /// Creates the tab's CEF view on first use; later calls just navigate.
    fn ensure_view(&mut self, id: TabId, url: &str) {
        let Some(hwnd) = self.hwnd else { return };
        if self.created.insert(id) {
            self.engine.create_tab(id, hwnd, self.rect_of(id), url);
        } else {
            self.engine.navigate(id, url);
        }
    }

    fn show_active(&mut self) -> Task<Message> {
        let Some(tab) = self.tabs.active().cloned() else { return Task::none() };
        let shown: Vec<TabId> = [Some(tab.id), self.tabs.partner(tab.id)].into_iter().flatten().collect();
        let before = std::mem::replace(&mut self.shown, shown.clone());
        for id in before.iter().filter(|id| !shown.contains(id)) {
            if let Some(v) = self.views.get_mut(id) {
                v.left = Some(Instant::now());
            }
        }
        if let Some(before) = before.first().filter(|id| **id != tab.id) {
            self.close_find(*before);
        }
        let window = if self.fullscreen.is_some_and(|id| id != tab.id) { self.leave_fullscreen() } else { Task::none() };
        self.permissions.shown(tab.id);
        self.clear_asked = false;
        self.wipe_asked = false;
        self.passwords_asked = false;
        self.address = tab.url.clone();
        self.editing = false;
        self.drop_panel();
        self.close_popup();
        self.suggestion = None;
        self.suggestions.clear();
        self.session_dirty = true;
        for id in shown {
            let asleep = |t: &&mut aero_core::tabs::Tab| t.state.is_web() && !self.created.contains(&id);
            if let Some(t) = self.tabs.get_mut(id).filter(asleep) {
                t.state = TabState::Live;
                let url = t.url.clone();
                self.ensure_view(id, &url);
            }
        }
        self.sync_views();
        if tab.state.is_web() {
            self.focus_page();
            return window;
        }
        self.focus_shell();
        if tab.state == TabState::NewTab {
            self.newtab_query.clear();
            self.load_home();
        }
        if tab.state != TabState::NewTab {
            return window;
        }
        let icons = self.fetch_icons();
        Task::batch([window.chain(operation::focus(self.field(NEWTAB_SEARCH_ID))), icons])
    }

    fn open_find(&mut self) -> Task<Message> {
        let Some(id) = self.active_page() else { return Task::none() };
        self.drop_panel();
        if self.find.is_none() {
            let text = self.find_text.clone();
            if !text.is_empty() {
                self.engine.find(id, &text, true, false);
            }
            self.find = Some(Find { text, ..Default::default() });
        }
        self.sync_views();
        self.focus_find()
    }

    fn focus_find(&mut self) -> Task<Message> {
        self.focus_shell();
        Task::batch([operation::focus(self.field(FIND_ID)), operation::select_all(self.field(FIND_ID))])
    }

    /// Ends the search on `tab`, where the bar was opened.
    fn close_find(&mut self, tab: TabId) {
        if let Some(f) = self.find.take() {
            self.find_text = f.text;
            self.engine.stop_find(tab);
            self.sync_views();
        }
    }

    fn step_find(&mut self, forward: bool) -> Task<Message> {
        match (&self.find, self.active_id()) {
            (Some(f), Some(id)) if !f.text.is_empty() => self.engine.find(id, &f.text, forward, true),
            (None, _) => return self.open_find(),
            _ => {}
        }
        Task::none()
    }

    fn zoom(&mut self, z: Zoom) {
        let Some(tab) = self.tabs.active().filter(|t| t.state.is_web()) else { return };
        let (id, key) = (tab.id, zoom_key(&tab.url));
        let percent = zoom_step(self.active_zoom(), z);
        let setting = format!("{ZOOM}{key}");
        let saved = if percent == 100 {
            self.zoom.remove(&key);
            self.store.remove_setting(&setting)
        } else {
            self.zoom.insert(key, percent);
            self.store.set_setting(&setting, &percent.to_string())
        };
        if let Err(e) = saved {
            eprintln!("settings: {e}");
        }
        self.engine.set_zoom(id, zoom_level(percent));
    }

    /// Gives a page that has just come to a new site that site's zoom.
    fn apply_zoom(&mut self, tab: TabId, url: &str) {
        let key = zoom_key(url);
        let percent = self.zoom.get(&key).copied().unwrap_or(100);
        let v = self.views.entry(tab).or_default();
        if v.zoomed.as_ref() != Some(&key) {
            v.zoomed = Some(key);
            self.engine.set_zoom(tab, zoom_level(percent));
        }
    }

    fn toggle_bookmark(&mut self) {
        let done = if let Some(b) = self.active_bookmark() {
            self.bookmark_store().remove_bookmark(b.id)
        } else if let Some(t) = self.tabs.active().filter(|t| t.state.is_web()) {
            let title = if t.title.is_empty() { &t.url } else { &t.title };
            self.bookmark_store().add_bookmark(&t.url, title).map(|_| ())
        } else {
            return;
        };
        self.bookmarks_changed(done);
    }

    fn bookmarks_changed(&mut self, done: aero_store::Result<()>) {
        if let Err(e) = done {
            eprintln!("bookmarks: {e}");
        }
        self.bookmarks = self.bookmark_store().bookmarks().unwrap_or_default();
    }

    fn bookmark_store(&self) -> &Store {
        self.shared.as_ref().unwrap_or(&self.store)
    }

    /// Opens a private window, or brings the open one to the front.
    fn open_private(&mut self) {
        let start = || {
            let mut aero = std::process::Command::new(std::env::current_exe()?);
            aero.arg("--profile").arg(&self.profile).arg("--private");
            if let Some((x, y)) = crate::cli::Cli::from_env().test_window {
                aero.arg("--test-window").arg(format!("{x},{y}"));
            }
            aero.spawn()
        };
        if let Err(e) = start() {
            self.notice = Some(tr_with("The private window could not be opened: {0}", &[&e]));
        }
    }

    /// The dangerous address the active tab warns of, and the page behind the warning.
    pub fn in_danger(&self) -> Option<(String, Option<(String, String)>)> {
        match self.active_view().error {
            Some((url, Trouble::Danger(_, behind))) => Some((url, behind)),
            _ => None,
        }
    }

    /// Whether the page shown waits for the user before it sends its form again.
    pub fn asks_resend(&self) -> bool {
        self.resend.is_some_and(|(tab, _)| self.active_id() == Some(tab))
    }

    /// The active tab, if its page is there and not an error page.
    /// What to say about the video of the page shown.
    pub fn cannot_play_here(&self) -> Option<&CannotPlay> {
        let c = self.cannot_play.as_ref().filter(|c| self.active_id() == Some(c.tab))?;
        let url = &self.tabs.get(c.tab)?.url;
        (site_of(url).as_deref() == Some(&c.site)).then_some(c)
    }

    pub fn active_page(&self) -> Option<TabId> {
        self.active_id().filter(|id| self.created.contains(id) && self.active_view().error.is_none())
    }

    /// Fills the screen with a tab's page, as the page or F11 asked.
    fn enter_fullscreen(&mut self, tab: TabId) -> Task<Message> {
        let Some(id) = self.window else { return Task::none() };
        self.close_find(tab);
        self.drop_panel();
        self.fullscreen = Some(tab);
        let now = Instant::now();
        self.fullscreen_hint = Some(now);
        self.before_fullscreen = self.hwnd.and_then(normal_rect);
        self.sync_views();
        let hide = Task::perform(tokio::time::sleep(Duration::from_secs(3)), move |()| Message::HideFullscreenHint(now));
        Task::batch([window::set_mode(id, window::Mode::Fullscreen), hide])
    }

    /// Another start of Aero: open what it was given here and come to the front.
    fn relaunched(&mut self, args: Vec<String>) -> Task<Message> {
        if self.closing {
            return Task::none();
        }
        self.end_setup();
        // `--profile <dir>`: Chromium separates the folder from its switch.
        let open: Vec<String> = args.into_iter().filter(|a| Path::new(a) != self.profile).collect();
        let mut tasks = vec![self.leave_fullscreen()];
        for o in open {
            if let Some(Resolved::Url(u) | Resolved::Search(u)) = resolve(&o, self.settings.search.template()) {
                tasks.push(self.open_tab(Some(u), true));
            }
        }
        if let Some(h) = self.hwnd {
            raise(h);
        }
        Task::batch(tasks)
    }

    fn translate_key(&self) -> Option<String> {
        let kept = self.store.get_setting(&format!("{TRANSLATE_KEY}{}", self.settings.translator.name())).ok()??;
        secret::unlock(&kept)
    }

    /// The page is a translation: in place, or Google's copy of it.
    pub fn is_translated(&self) -> bool {
        self.active_view().translated || self.tabs.active().is_some_and(|t| google_original(&t.url).is_some())
    }

    /// Whether to offer a translation in the address bar.
    pub fn is_foreign(&self) -> bool {
        let v = self.active_view();
        v.error.is_none() && !v.lang.is_empty() && v.lang != self.settings.translate_to
    }

    fn translate(&mut self) -> Task<Message> {
        self.drop_panel();
        let Some(id) = self.active_page() else {
            self.sync_views();
            return Task::none();
        };
        self.notice = None;
        self.sync_views();
        let url = self.tabs.get(id).map(|t| t.url.clone()).unwrap_or_default();
        if let Some(original) = google_original(&url) {
            return self.navigate_active(original);
        }
        let v = self.views.entry(id).or_default();
        if std::mem::take(&mut v.translated) {
            self.engine.undo_translation(id);
            self.read_again(id);
            return Task::none();
        }
        let (service, target) = (self.settings.translator, self.settings.translate_to);
        let key = match service {
            Service::Google => String::new(),
            _ => match self.translate_key() {
                Some(key) => key,
                None => return self.open_settings(),
            },
        };
        self.views.entry(id).or_default().translated = true;
        self.engine.translate(id, Arc::new(Keyed { service, key, target: target.into() }));
        Task::none()
    }

    /// Whether the page has something to read, and is shown that way.
    pub fn reading(&self) -> Option<bool> {
        let v = self.active_view();
        match v.reader {
            Reading::Possible => v.error.is_none().then_some(false),
            Reading::Open => v.error.is_none().then_some(true),
            _ => None,
        }
    }

    /// The page's text has changed under the reading view.
    fn read_again(&self, tab: TabId) {
        if self.views.get(&tab).is_some_and(|v| v.reader == Reading::Open) {
            self.engine.set_reader(tab, Some(&self.reader_look));
        }
    }

    fn apply_theme(&self) {
        let named = self.settings.accent.as_ref().and_then(|a| theme::ACCENTS.iter().find(|(n, _)| n == a));
        theme::set_accent(match (named, self.settings.backdrop, &self.own_picture) {
            (Some((_, hex)), ..) => *hex,
            (None, Backdrop::Own, Some(p)) => p.accent,
            (None, b, _) => b.accent(),
        });
    }

    /// Reads what the new-tab page lists.
    fn load_home(&mut self) {
        let pins = self.store.settings_with_prefix(HOME_PIN).unwrap_or_default();
        let hidden = self.store.settings_with_prefix(HOME_HIDE).unwrap_or_default();
        let top = self.store.most_visited(300).unwrap_or_default();
        let sites = home::sites(&pins, &hidden.into_iter().map(|(site, _)| site).collect(), &top);
        // An icon already read is taken over: read again, it would be decoded again, too.
        let mut known = std::mem::take(&mut self.home.icons);
        let icons = sites.iter().filter_map(|s| site_of(&s.url));
        let icons = icons.filter_map(|s| Some((s.clone(), known.remove(&s).or_else(|| site_icons::load(&self.profile, &s))?)));
        self.home = Home { icons: icons.collect(), sites, ..Default::default() };
    }

    fn end_setup(&mut self) {
        if self.setup.take().is_some() {
            self.keep(SETUP, None);
            self.sync_views();
        }
    }

    /// Icons tell which sites were visited: only those in the history or on the new-tab page stay.
    fn forget_icons(&mut self) {
        if self.private {
            return;
        }
        let pins = self.store.settings_with_prefix(HOME_PIN).unwrap_or_default();
        let visited = self.store.most_visited(i32::MAX as usize).unwrap_or_default();
        let keep = pins.iter().map(|(url, _)| url).chain(visited.iter().map(|e| &e.url)).filter_map(|url| site_of(url)).collect();
        if let Err(e) = site_icons::keep_only(&self.profile, &keep) {
            eprintln!("site icons: {e}");
        }
        self.icons_saved.retain(|site| keep.contains(site));
        self.icons_read.retain(|site| keep.contains(site));
        self.load_home();
    }

    /// Keeps a setting that has no field in `Settings`.
    fn keep(&self, key: &str, value: Option<&str>) {
        let done = match value {
            Some(v) => self.store.set_setting(key, v),
            None => self.store.remove_setting(key),
        };
        if let Err(e) = done {
            eprintln!("settings: {e}");
        }
    }

    fn load_history(&mut self) {
        let found = match self.history_query.trim() {
            "" => self.store.recent(MAX_HISTORY),
            q => self.store.suggest(q, MAX_HISTORY),
        };
        self.history = found.unwrap_or_default();
    }

    fn leave_fullscreen(&mut self) -> Task<Message> {
        let Some(tab) = self.fullscreen.take() else { return Task::none() };
        self.engine.exit_fullscreen(tab);
        self.sync_views();
        let Some(id) = self.window else { return Task::none() };
        let back = window::set_mode(id, window::Mode::Windowed);
        match self.before_fullscreen.take() {
            Some(rect) => back.chain(window::run(id, move |w| place_window(hwnd_of(w), rect)).discard()),
            None => back,
        }
    }

    /// Pages came or went: answers given for one visit may be over.
    fn end_visits(&mut self) {
        let open = self.tabs.iter().filter(|t| self.created.contains(&t.id)).map(|t| t.url.as_str());
        self.permissions.end_visits(&self.store, &self.engine, open);
    }

    fn open_tab(&mut self, url: Option<String>, foreground: bool) -> Task<Message> {
        let id = self.tabs.open(url, foreground);
        self.opened(id, foreground)
    }

    fn opened(&mut self, id: TabId, foreground: bool) -> Task<Message> {
        self.session_dirty = true;
        self.views.insert(id, TabView::opened());
        if foreground {
            self.show_active()
        } else {
            if let Some(t) = self.tabs.get(id).cloned()
                && t.state == TabState::Live
            {
                self.ensure_view(id, &t.url);
                self.sync_views();
            }
            Task::none()
        }
    }

    /// The strip has another order; the pages stay as they are.
    fn tabs_changed(&mut self) -> Task<Message> {
        self.session_dirty = true;
        self.handle(Message::ClosePanel)
    }

    /// A loaded tab goes once its page has closed: the page may ask to stay.
    fn close_tab(&mut self, id: TabId) -> Task<Message> {
        if self.created.contains(&id) {
            self.engine.close_tab(id);
            return if self.panel.is_some() { self.handle(Message::ClosePanel) } else { Task::none() };
        }
        self.remove_tab(id)
    }

    fn remove_tab(&mut self, id: TabId) -> Task<Message> {
        self.views.remove(&id);
        self.tracks.forget(id.0);
        if self.shown.first() == Some(&id) {
            self.close_find(id);
        }
        let was_active = self.active_id() == Some(id);
        let last = self.tabs.close(id).is_none();
        self.end_visits();
        if last {
            // Closing the last tab leaves a fresh new-tab page, like the design.
            return self.open_tab(None, true);
        }
        if was_active {
            return self.show_active();
        }
        // The page in front and a half-typed address stay as they are.
        self.session_dirty = true;
        self.handle(Message::ClosePanel)
    }

    /// The password for a new folder is asked for twice, for one in use only once.
    fn sync_password(&mut self) -> Task<Message> {
        let sync = &mut self.sync;
        let Some(chosen) = &mut sync.chosen else { return Task::none() };
        let typed = std::mem::take(&mut sync.input);
        sync.error = None;
        if sync.busy {
            return Task::none();
        } else if typed.chars().count() < sync::SHORTEST {
            sync.error = Some(tr_with("The password needs at least {0} characters.", &[&sync::SHORTEST]));
            return Task::none();
        } else if !chosen.joins {
            match chosen.first.take() {
                None => {
                    chosen.first = Some(typed);
                    return Task::none();
                }
                Some(first) if first != typed => {
                    sync.error = Some(tr("The two passwords are not the same. Start again.").into());
                    return Task::none();
                }
                Some(_) => {}
            }
        }
        let device = self.store.get_setting(sync::DEVICE).ok().flatten().or_else(sync::new_device);
        let Some(device) = device else { return Task::none() };
        self.keep(sync::DEVICE, Some(&device));
        self.sync.place = self.sync.chosen.as_ref().map(|c| Place::new(c.folder.clone(), device, typed));
        self.sync_now()
    }

    fn sync_now(&mut self) -> Task<Message> {
        let Some(place) = self.sync.place.clone().filter(|_| !self.sync.busy) else { return Task::none() };
        self.sync.busy = true;
        let seen = self.sync.seen.clone();
        in_background(move || place.read(seen)).map(Message::SyncRead)
    }

    /// Takes in what the others have, then writes what they do not know yet.
    fn sync_merge(&mut self, found: sync::Found) -> Task<Message> {
        // Switched off meanwhile.
        let Some(place) = self.sync.place.clone() else { return Task::none() };
        if let Some(chosen) = self.sync.chosen.take() {
            if chosen.joins
                && let Err(e) = self.store.yield_settings()
            {
                eprintln!("sync: {e}");
            }
            let secret = secret::lock(&place.password);
            self.keep(sync::SECRET, secret.as_deref());
            self.keep(sync::FOLDER, Some(&place.folder.to_string_lossy()));
        }
        if let Some((theirs, seen)) = found {
            match self.store.merge(&theirs) {
                Ok(true) => self.changed_elsewhere(),
                Ok(false) => {}
                Err(e) => {
                    self.sync.fail(tr_with("What came in could not be saved: {0}", &[&e]));
                    return Task::none();
                }
            }
            self.sync.seen = Some(seen);
        }
        let ours = sync::ours(&self.store);
        if self.sync.is_new(&ours) {
            return in_background(move || place.write(&ours)).map(Message::SyncWritten);
        }
        self.sync_done();
        Task::none()
    }

    fn sync_done(&mut self) {
        self.sync.busy = false;
        self.sync.error = None;
        self.sync.last = Some(clock_text());
    }

    /// Bookmarks and settings came from another computer.
    fn changed_elsewhere(&mut self) {
        self.settings = Settings::load(&self.store, &self.profile);
        self.filter.set_enabled(self.settings.adblock);
        let off = self.store.settings_with_prefix(ADBLOCK_OFF).unwrap_or_default();
        self.filter.set_off(off.into_iter().map(|(site, _)| site).collect());
        let zoom = self.store.settings_with_prefix(ZOOM).unwrap_or_default();
        self.zoom = zoom.into_iter().filter_map(|(site, p)| Some((site, p.parse().ok()?))).collect();
        self.reader_look = self.store.get_setting(READER_LOOK).ok().flatten().unwrap_or_default();
        self.has_key = self.translate_key().is_some();
        self.bookmarks_changed(Ok(()));
        self.apply_theme();
        self.load_home();
        self.sync_views();
    }

    /// The loaded tabs that are not on the screen.
    pub fn can_sleep(&self) -> Vec<TabId> {
        self.tabs.iter().map(|t| t.id).filter(|id| self.created.contains(id) && !self.tabs.is_shown(*id)).collect()
    }

    /// Lets tabs the user has not looked at for a while give their memory back.
    fn sleep_unused_tabs(&mut self) {
        let now = Instant::now();
        let activity: Vec<TabActivity> = self
            .tabs
            .iter()
            .map(|t| TabActivity {
                id: t.id,
                last_active: *self.views.entry(t.id).or_default().left.get_or_insert(now),
                is_active: self.tabs.is_shown(t.id),
                pinned: t.pinned,
                sleeping: !self.created.contains(&t.id),
            })
            .collect();
        for id in tabs_to_sleep(&activity, now, self.memory, &self.settings.sleep_policy()) {
            // A tab the engine finds in use goes to the back of the queue.
            if let Some(v) = self.views.get_mut(&id) {
                v.left = Some(now);
            }
            self.engine.sleep_tab(id, false);
        }
    }

    fn reopen_tab(&mut self) -> Task<Message> {
        match self.tabs.reopen_closed() {
            Some(id) => {
                self.views.insert(id, TabView::opened());
                self.show_active()
            }
            None => Task::none(),
        }
    }

    fn reload(&mut self, fresh: bool) -> Task<Message> {
        if self.active_view().error.is_some() {
            return self.retry();
        } else if let Some(id) = self.active_id().filter(|id| self.created.contains(id)) {
            self.engine.reload(id, fresh);
        }
        Task::none()
    }

    fn retry(&mut self) -> Task<Message> {
        match self.tabs.active().cloned() {
            Some(t) => self.navigate_active(t.url),
            None => Task::none(),
        }
    }

    fn on_shortcut(&mut self, s: Shortcut) -> Task<Message> {
        if self.setup.is_some() {
            return Task::none();
        }
        if self.fullscreen.is_some() && !matches!(s, Shortcut::Zoom(_) | Shortcut::Reload | Shortcut::Bookmark) {
            let window = self.leave_fullscreen();
            return if matches!(s, Shortcut::Escape | Shortcut::FullScreen) { window } else { window.chain(self.on_shortcut(s)) };
        }
        match s {
            Shortcut::NewTab => return self.open_tab(None, true),
            Shortcut::NewWindow => return Task::done(Message::NewWindow),
            Shortcut::NewPrivate => {
                self.drop_panel();
                self.sync_views();
                self.open_private();
            }
            Shortcut::CloseTab => {
                if let Some(id) = self.active_id() {
                    return self.close_tab(id);
                }
            }
            Shortcut::ReopenTab => return self.reopen_tab(),
            Shortcut::NextTab | Shortcut::PrevTab => {
                self.tabs.step(s == Shortcut::NextTab);
                return self.show_active();
            }
            Shortcut::SelectTab(_) | Shortcut::LastTab => {
                let id = match s {
                    Shortcut::SelectTab(i) => self.tabs.iter().filter(|t| !self.tabs.is_hidden(t)).nth(i),
                    _ => self.tabs.iter().rfind(|t| !self.tabs.is_hidden(t)),
                }
                .map(|t| t.id);
                if let Some(id) = id {
                    self.tabs.activate(id);
                    return self.show_active();
                }
            }
            Shortcut::FocusAddress => {
                self.drop_panel();
                self.sync_views();
                return self.focus_address();
            }
            Shortcut::Find => return self.open_find(),
            Shortcut::FindStep { forward } => return self.step_find(forward),
            Shortcut::Zoom(z) => self.zoom(z),
            Shortcut::Bookmark => self.toggle_bookmark(),
            Shortcut::Downloads => return self.update(Message::TogglePanel(Panel::Downloads)),
            Shortcut::History => return self.update(Message::TogglePanel(Panel::History)),
            Shortcut::Print | Shortcut::DevTools | Shortcut::FullScreen | Shortcut::Reader => {
                if let Some(id) = self.active_page() {
                    match s {
                        Shortcut::Print => self.engine.print(id),
                        Shortcut::DevTools => self.engine.open_dev_tools(id),
                        Shortcut::Reader => {
                            self.drop_panel();
                            self.notice = None;
                            self.sync_views();
                            let open = self.reading() == Some(true);
                            self.engine.set_reader(id, (!open).then_some(&self.reader_look));
                        }
                        _ => return self.enter_fullscreen(id),
                    }
                }
            }
            Shortcut::Reload => return self.reload(false),
            Shortcut::ReloadFresh => return self.reload(true),
            Shortcut::Back => return self.update(Message::Back),
            Shortcut::Forward => return self.update(Message::Forward),
            Shortcut::Escape => {
                if self.popup.is_some() {
                    self.close_popup();
                } else if self.panel.is_some() {
                    return self.update(Message::ClosePanel);
                } else if self.editing {
                    self.reset_address();
                    // The field drops its own focus on Escape.
                    return self.focus_address();
                } else if self.find.is_some() {
                    return self.update(Message::FindClose);
                } else if let Some(id) = self.active_id().filter(|_| self.active_view().loading) {
                    self.engine.stop(id);
                } else if !self.newtab_query.is_empty() && self.tabs.active().is_some_and(|t| t.state == TabState::NewTab) {
                    return self.handle(Message::NewTabInput(String::new()));
                }
            }
        }
        Task::none()
    }

    /// Writes the tab's current page to the history once, if it is due.
    fn record_visit(&mut self, id: TabId) {
        let (Some(v), Some(t)) = (self.views.get_mut(&id), self.tabs.get(id)) else { return };
        if !std::mem::take(&mut v.visit_due) || self.private || v.error.is_some() || site_of(&t.url).is_none() {
            return;
        }
        v.visited = t.url.clone();
        let title = if v.titled { t.title.as_str() } else { "" };
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        if let Err(e) = self.store.add_visit(&t.url, title, now) {
            eprintln!("history: {e}");
        }
    }

    /// What `windows.rs` writes down of this window's tabs.
    fn session(&self) -> (Vec<SessionTab>, Vec<SessionGroup>) {
        let active = self.active_id();
        let is_new = |id| self.tabs.get(id).is_none_or(|t| t.state == TabState::NewTab);
        let tabs = self
            .tabs
            .iter()
            .filter(|t| t.state != TabState::NewTab)
            .map(|t| SessionTab {
                url: t.url.clone(),
                title: t.title.clone(),
                pinned: t.pinned,
                active: Some(t.id) == active,
                group: t.group.map(|g| g.0 as i64),
                share: self.tabs.split(t.id).filter(|s| s.left == t.id && !is_new(s.right)).map(|s| (s.share * 100.0).round() as u8),
            })
            .collect();
        let groups = self.tabs.groups().iter().map(|g| SessionGroup {
            id: g.id.0 as i64,
            name: g.name.clone(),
            color: g.color,
            collapsed: g.collapsed,
        });
        (tabs, groups.collect())
    }

    pub fn update(&mut self, msg: Message) -> Task<Message> {
        let task = self.handle(msg);
        // Changes come in bursts (a load changes address and title several
        // times), so the session is written at most every two seconds.
        if self.session_dirty && !self.session_save_pending {
            self.session_dirty = false;
            self.session_save_pending = true;
            let later = Task::perform(tokio::time::sleep(Duration::from_secs(2)), |()| Message::SaveSession);
            return Task::batch([task, later]);
        }
        task
    }

    fn handle(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::WindowOpened(id) => {
                self.window = Some(id);
                return Task::batch([
                    window::run(id, |w| hwnd_of(w)).map(Message::GotHwnd),
                    window::scale_factor(id).map(Message::Scale),
                    window::size(id).map(Message::Resized),
                ]);
            }
            Message::GotHwnd(h) => {
                self.hwnd = Some(h);
                allow_child_views(h);
                frame::install(h);
                if let Some(at) = crate::cli::Cli::from_env().test_window {
                    test_window(h, at);
                }
                let show = self.window.map_or_else(Task::none, |id| window::set_mode(id, window::Mode::Windowed));
                let show = show.chain(self.arrive(h));
                let new = |t: &&aero_core::tabs::Tab| t.state == TabState::Live && !self.created.contains(&t.id);
                let live = self.tabs.iter().filter(new).filter(|t| Some(t.id) != self.active_id());
                for t in live.cloned().collect::<Vec<_>>() {
                    self.ensure_view(t.id, &t.url);
                }
                return Task::batch([show, self.show_active()]);
            }
            Message::Scale(s) => {
                self.scale = s;
                self.sync_views();
            }
            Message::Resized(s) => {
                self.size = s;
                self.maximized = self.hwnd.is_some_and(frame::is_maximized);
                self.sync_views();
                return self.prepare_soon();
            }
            Message::Engine(ev) => return self.on_engine(ev),
            Message::AddressInput(s) => {
                self.suggestions = self.store.suggest(&s, MAX_SUGGESTIONS).unwrap_or_default();
                self.suggestion = None;
                self.address = s;
                self.editing = true;
                self.sync_views();
            }
            Message::MoveSuggestion(step) => {
                let on_home = !self.editing && self.tabs.active().is_some_and(|t| t.state == TabState::NewTab);
                let (list, pick) = if on_home {
                    (self.home.found.len(), &mut self.home.pick)
                } else {
                    (self.suggestions.len(), &mut self.suggestion)
                };
                // One extra stop, with nothing selected: the typed text itself.
                let n = list as isize + 1;
                let at = pick.map_or(0, |i| i as isize + 1);
                *pick = ((at + step).rem_euclid(n) as usize).checked_sub(1);
            }
            Message::OpenSuggestion(i) => {
                if let Some(e) = self.suggestions.get(i) {
                    return self.navigate_active(e.url.clone());
                }
            }
            Message::AddressSubmit => {
                if let Some(i) = self.suggestion {
                    return self.handle(Message::OpenSuggestion(i));
                }
                let typed = self.address.clone();
                return self.go(&typed);
            }
            Message::NewTabInput(s) => {
                self.home.found = self.store.suggest(&s, home::MAX_PAGES).unwrap_or_default();
                self.home.pick = None;
                self.newtab_query = s;
            }
            Message::NewTabSubmit => {
                if let Some(e) = self.home.pick.and_then(|i| self.home.found.get(i)) {
                    return self.navigate_active(e.url.clone());
                }
                return self.handle(Message::NewTabTyped);
            }
            Message::NewTabTyped => {
                let q = std::mem::take(&mut self.newtab_query);
                return self.go(&q);
            }
            Message::Open(url) => return self.navigate_active(url),
            Message::Back => {
                if self.in_danger().is_some() {
                    return self.handle(Message::LeaveDanger);
                }
                if let Some(id) = self.active_id() {
                    self.engine.go_back(id);
                }
            }
            Message::Forward => {
                if let Some(id) = self.active_id() {
                    self.engine.go_forward(id);
                }
            }
            Message::ReloadOrStop => {
                if let Some(id) = self.active_id().filter(|id| self.created.contains(id)) {
                    if self.active_view().loading {
                        self.engine.stop(id);
                    } else {
                        self.engine.reload(id, false);
                    }
                }
            }
            Message::Retry => return self.retry(),
            Message::LeaveDanger => {
                let (Some(id), Some((_, behind))) = (self.active_id(), self.in_danger()) else { return Task::none() };
                let Some((url, title)) = behind else {
                    let new = self.open_tab(None, true);
                    return Task::batch([new, self.close_tab(id)]);
                };
                if let Some(v) = self.views.get_mut(&id) {
                    v.error = None;
                }
                if let Some(t) = self.tabs.get_mut(id) {
                    (t.url, t.title) = (url.clone(), title);
                }
                self.address = url;
                self.editing = false;
                self.session_dirty = true;
                self.sync_views();
                self.focus_page();
            }
            Message::OpenAnyway => {
                if let Some((url, _)) = self.in_danger() {
                    self.filter.guard.allow(&url);
                    return self.navigate_active(url);
                }
            }
            Message::NewTab => return self.open_tab(None, true),
            Message::CloseTab(id) => return self.close_tab(id),
            Message::TabPressed(id) => {
                self.tracks.hold(id.0);
                self.tabs.activate(id);
                return self.show_active();
            }
            Message::Moved(id, to) => {
                if self.tabs.group(GroupId(id)).is_some() {
                    self.tabs.move_group_before(GroupId(id), to.before);
                } else {
                    self.tabs.move_before(TabId(id), to.before, to.group);
                }
                self.session_dirty = true;
            }
            Message::ShowBeside(id) => {
                let Some(active) = self.active_id() else { return Task::none() };
                let is_new = |id| self.tabs.get(id).is_none_or(|t| t.state == TabState::NewTab);
                if id != active {
                    // The new-tab page exists once, so not twice at a time.
                    if !(is_new(id) && is_new(active)) {
                        self.tabs.set_side_by_side(active, id, 0.5);
                    }
                } else if !is_new(active) {
                    let new = self.tabs.open(None, true);
                    self.views.insert(new, TabView::opened());
                    self.tabs.set_side_by_side(active, new, 0.5);
                }
                return self.show_active();
            }
            Message::EndSplit(id) => {
                self.tabs.end_split(id);
                return self.show_active();
            }
            Message::SwapSides(id) => {
                self.tabs.swap_sides(id);
                return self.show_active();
            }
            Message::Share(share) => {
                if let Some(id) = self.active_id() {
                    self.tabs.set_share(id, share);
                    self.sync_views();
                }
            }
            Message::ShareChosen => self.session_dirty = true,
            Message::PanePressed(id) => {
                self.tabs.activate(id);
                return self.show_active();
            }
            Message::NewGroup(id) => {
                let used = |c: &u8| self.tabs.groups().iter().filter(|g| g.color == *c).count();
                let color = (0..theme::GROUPS.len() as u8).min_by_key(used).unwrap_or(0);
                if let Some(g) = self.tabs.new_group(id, String::new(), color) {
                    self.session_dirty = true;
                    self.drop_panel();
                    self.panel = Some(Panel::Group(g));
                    self.sync_views();
                    self.focus_shell();
                    return operation::focus(self.field(GROUP_NAME_ID));
                }
            }
            Message::JoinGroup(id, group) => {
                self.tabs.join(id, group);
                return self.tabs_changed();
            }
            Message::LeaveGroup(id) => {
                self.tabs.leave_group(id);
                return self.tabs_changed();
            }
            Message::GroupPressed(id) => self.tracks.hold(id.0),
            Message::GroupReleased(id) => {
                if !self.tracks.was_moved()
                    && let Some(g) = self.tabs.group(id)
                {
                    return self.handle(Message::CollapseGroup(id, !g.collapsed));
                }
            }
            Message::CollapseGroup(id, on) => {
                let before = self.active_id();
                self.tabs.set_collapsed(id, on);
                self.session_dirty = true;
                if let Some(now) = self.active_id().filter(|_| self.active_id() != before) {
                    self.views.entry(now).or_insert_with(TabView::opened);
                    return self.show_active();
                }
                return self.handle(Message::ClosePanel);
            }
            Message::GroupName(id, name) => {
                if let Some(g) = self.tabs.group_mut(id) {
                    g.name = name;
                    self.session_dirty = true;
                }
            }
            Message::GroupColor(id, color) => {
                if let Some(g) = self.tabs.group_mut(id) {
                    g.color = color;
                    self.session_dirty = true;
                }
            }
            Message::NewTabInGroup(group) => {
                let id = self.tabs.open(None, true);
                self.tabs.join(id, group);
                return self.opened(id, true);
            }
            Message::DissolveGroup(id) => {
                self.tabs.dissolve(id);
                return self.tabs_changed();
            }
            Message::CloseGroup(id) => {
                let tabs: Vec<TabId> = self.tabs.in_group(id).map(|t| t.id).collect();
                // Another tab comes to the front first, so that not each of these does.
                let mut all = vec![self.handle(Message::CollapseGroup(id, true))];
                all.extend(tabs.into_iter().map(|id| self.close_tab(id)));
                return Task::batch(all);
            }
            Message::Duplicate(id) => {
                let Some(url) = self.tabs.get(id).map(|t| t.url.clone()) else { return Task::none() };
                let new = self.tabs.open_from(id, url, true);
                return self.opened(new, true);
            }
            Message::CloseOthers(id) => {
                let others: Vec<TabId> = self.tabs.iter().filter(|t| t.id != id && !t.pinned).map(|t| t.id).collect();
                self.tabs.activate(id);
                let mut all = vec![self.show_active(), self.handle(Message::ClosePanel)];
                all.extend(others.into_iter().map(|id| self.close_tab(id)));
                return Task::batch(all);
            }
            // Clicking one of our text fields does not by itself take the
            // keyboard away from the page's window.
            Message::ShellPressed => {
                self.close_popup();
                if self.page_focus {
                    return Task::batch([
                        operation::is_focused(self.field(ADDRESS_ID)).map(Message::AddressFocused),
                        operation::is_focused(self.field(FIND_ID)).map(Message::FindFocused),
                    ]);
                }
            }
            Message::FindFocused(true) => return self.focus_find(),
            Message::FindFocused(false) => {}
            Message::AddressFocused(true) => return self.focus_address(),
            Message::AddressFocused(false) => {}
            Message::WindowFocused => {
                if self.page_focus {
                    self.focus_page();
                }
            }
            Message::Shortcut(s) => return self.on_shortcut(s),
            Message::Pin(id, pinned) => {
                self.tabs.set_pinned(id, pinned);
                self.session_dirty = true;
                return self.handle(Message::ClosePanel);
            }
            Message::ReopenTab => return self.reopen_tab(),
            Message::SetBlocking(site, on) => {
                self.filter.set_on(&site, on);
                let key = format!("{ADBLOCK_OFF}{site}");
                let saved = if on { self.store.remove_setting(&key) } else { self.store.set_setting(&key, "1") };
                if let Err(e) = saved {
                    eprintln!("settings: {e}");
                }
                self.drop_panel();
                self.sync_views();
                return self.reload(true);
            }
            Message::SetCompat(url, on, tab) => {
                self.settings.choose_engine(&url, on);
                self.cannot_play = None;
                self.settings.save(&self.store);
                self.engine.set_compat(self.settings.second_sites());
                if let Some(id) = tab {
                    self.drop_panel();
                    if self.created.contains(&id) {
                        self.engine.navigate(id, &url);
                    }
                    self.sync_views();
                }
            }
            Message::CompatInput(t) => self.compat_input = t,
            Message::CompatAdd => {
                if !aero_core::compat::CompatSites::takes(&self.compat_input) {
                    // Left there: it is no address of a site.
                    return Task::none();
                }
                let typed = std::mem::take(&mut self.compat_input);
                return self.handle(Message::SetCompat(typed, !self.settings.windows_engine, None));
            }
            Message::SetCompatAuto(on) => {
                self.settings.compat_auto = on;
                self.settings.save(&self.store);
            }
            Message::SetWindowsEngine(on) => {
                self.windows_engine = on;
                crate::settings::choose_windows_engine(&self.store, on);
            }
            Message::Resend(yes) => {
                if let Some((tab, fresh)) = self.resend.take().filter(|_| yes) {
                    self.engine.resend(tab, fresh);
                }
                self.sync_views();
            }
            Message::CannotPlayClose => {
                if let Some(c) = self.cannot_play.take() {
                    self.cannot_play_told.insert(c.site);
                }
                self.sync_views();
            }
            Message::CloseEmpty => return self.quit(),
            // `windows.rs` sees to these.
            Message::SaveSession | Message::NewWindow | Message::TornOff(..) | Message::ToNewWindow(_) | Message::ToOtherWindow(_) => {}
            Message::TogglePanel(p) => {
                let downloads = p == Panel::Downloads;
                if self.panel.as_ref() == Some(&p) {
                    self.drop_panel();
                } else {
                    self.leaving = None;
                    self.panel = Some(p);
                }
                self.picture_error = None;
                self.close_popup();
                if self.panel == Some(Panel::Memory) {
                    self.stays_awake.clear();
                    self.engine.measure_tabs();
                }
                if self.panel == Some(Panel::History) {
                    self.history_query.clear();
                    self.load_history();
                }
                if self.panel.is_some() {
                    // The next click into the page takes it back, which closes the panel.
                    self.focus_shell();
                }
                if self.panel == Some(Panel::Bookmarks) {
                    // A private window may have added some, or the other way round.
                    self.bookmarks_changed(Ok(()));
                }
                if downloads {
                    self.downloads.unseen = false;
                }
                self.close_suggestions();
                self.sync_views();
                if self.panel == Some(Panel::Menu) {
                    return measure(Message::Measured);
                }
                if self.panel == Some(Panel::History) {
                    return operation::focus(self.field(HISTORY_ID));
                }
                if self.panel == Some(Panel::AddSite) {
                    self.site_input.clear();
                    return operation::focus(self.field(home::SITE_ID));
                }
            }
            Message::PanelAt(r) => {
                let p = self.panel.as_ref().or(self.leaving.as_ref());
                self.panel_rect = p.map(|p| (p.clone(), (r.x, r.y, r.width, r.height)));
                self.sync_views();
            }
            Message::PanelGone => {
                self.leaving = None;
                // What only a panel showed.
                if self.panel != Some(Panel::AddExtension) {
                    self.offered = None;
                }
                if self.panel != Some(Panel::History) {
                    self.history = Vec::new();
                }
                self.sync_views();
            }
            Message::BackdropShown => self.backdrop_before = None,
            Message::SetupStep(step) => self.setup = Some(step.min(crate::setup::steps(self).len() - 1)),
            Message::SetupNext => match self.setup {
                Some(at) if at + 1 < crate::setup::steps(self).len() => self.setup = Some(at + 1),
                Some(_) => return self.handle(Message::SetupDone),
                None => {}
            },
            Message::SetupDone => {
                self.end_setup();
                self.load_home();
                if self.extensions.restart_due() || lang::restart_due() {
                    return self.handle(Message::Restart);
                }
                return self.show_active();
            }
            Message::OpenSetup => {
                self.drop_panel();
                self.imported = None;
                self.setup = Some(0);
                self.sync_views();
            }
            Message::IconsFetched => {
                let icons = self.home.sites.iter().filter_map(|s| site_of(&s.url));
                let icons = icons.filter_map(|s| Some((s.clone(), site_icons::load(&self.profile, &s)?))).collect();
                self.home.icons = icons;
            }
            Message::Mute(id, on) => {
                if let Some(v) = self.views.get_mut(&id) {
                    v.muted = on;
                    self.engine.set_muted(id, on);
                }
                if self.panel == Some(Panel::Tab(id)) {
                    return self.handle(Message::ClosePanel);
                }
            }
            Message::ClearSite(site) => {
                if let Some(id) = self.active_page() {
                    self.engine.clear_site(id, &site);
                }
                return self.handle(Message::ClosePanel);
            }
            Message::ClosePanel => {
                if self.panel == Some(Panel::Downloads) {
                    self.downloads.unseen = false;
                }
                self.drop_panel();
                RESTART.store(false, Ordering::Relaxed);
                *INSTALL.lock().unwrap() = None;
                self.sync_views();
            }
            Message::SetLayout(l) => {
                self.settings.tab_layout = l;
                self.tracks = strip::Tracks::default();
                self.settings.save(&self.store);
                self.drop_panel();
                self.sync_views();
            }
            Message::SetSleepMinutes(m) => {
                self.settings.sleep_minutes = m;
                self.settings.save(&self.store);
            }
            Message::SetMemoryLimit(mb) => {
                self.settings.memory_mb = mb;
                self.settings.save(&self.store);
            }
            Message::SetSearch(e) => {
                self.settings.search = e;
                self.settings.save(&self.store);
            }
            Message::SetRestore(on) => {
                self.settings.restore_session = on;
                self.settings.save(&self.store);
            }
            Message::SetAdblock(on) => {
                self.settings.adblock = on;
                self.settings.save(&self.store);
                self.filter.set_enabled(on);
            }
            Message::SetGuard(on) => {
                self.settings.guard = on;
                self.settings.save(&self.store);
                self.filter.guard.set_enabled(on);
            }
            Message::SetBackdrop(b) => {
                let before = std::mem::replace(&mut self.settings.backdrop, b);
                // The user's own picture may just have been replaced by another.
                self.backdrop_before = Some(before).filter(|old| *old != b);
                self.settings.save(&self.store);
                self.apply_theme();
            }
            Message::SetDim(d) => {
                self.settings.dim = d;
                self.settings.save(&self.store);
            }
            Message::SetAccent(name) => {
                self.settings.accent = name;
                self.settings.save(&self.store);
                self.apply_theme();
            }
            Message::PickPicture => {
                let profile = self.profile.clone();
                let kinds = "Resimler\0*.jpg;*.jpeg;*.png;*.webp;*.bmp\0";
                return in_background(move || {
                    wallpaper::choose(tr("Choose a wallpaper"), kinds).map(|f| wallpaper::import(&f, &profile))
                })
                .map(|r| Message::PicturePicked(r.flatten()));
            }
            Message::PicturePicked(None) => {}
            Message::PicturePicked(Some(Err(e))) => self.picture_error = Some(e),
            Message::PicturePicked(Some(Ok(p))) => {
                self.own_picture = Some(p);
                self.picture_error = None;
                return self.handle(Message::SetBackdrop(Backdrop::Own));
            }
            Message::SetHomeSites(on) => {
                self.settings.home_sites = on;
                self.settings.save(&self.store);
            }
            Message::SetHomeClock(on) => {
                self.settings.home_clock = on;
                self.settings.save(&self.store);
            }
            Message::SetClockFont(f) => {
                self.settings.clock_font = f;
                self.settings.save(&self.store);
            }
            Message::SiteInput(s) => self.site_input = s,
            Message::SiteAdd => {
                // A plain word is not a search here but a site: "eksisozluk" is not enough to know which.
                if let Some(Resolved::Url(url)) = resolve(&self.site_input, self.settings.search.template()) {
                    self.site_input.clear();
                    let top = self.store.most_visited(300).unwrap_or_default();
                    let site = site_of(&url).unwrap_or_default();
                    let titles = top.iter().filter(|e| site_of(&e.url).as_deref() == Some(&site)).map(|e| e.title.as_str());
                    let name = home::site_name(&site, titles);
                    self.keep(&format!("{HOME_HIDE}{site}"), None);
                    self.keep(&format!("{HOME_PIN}{url}"), Some(&name));
                    self.load_home();
                    let icons = self.fetch_icons();
                    if self.panel == Some(Panel::AddSite) {
                        return Task::batch([icons, self.handle(Message::ClosePanel)]);
                    }
                    return icons;
                }
            }
            Message::PinSite(url, name) => {
                self.keep(&format!("{HOME_PIN}{url}"), Some(&name));
                self.load_home();
                return self.handle(Message::ClosePanel);
            }
            Message::HideSite(url) => {
                self.keep(&format!("{HOME_PIN}{url}"), None);
                if let Some(site) = site_of(&url) {
                    self.keep(&format!("{HOME_HIDE}{site}"), Some("1"));
                }
                self.load_home();
                return self.handle(Message::ClosePanel);
            }
            Message::SetClock(on) => {
                self.settings.clock = on;
                self.settings.save(&self.store);
            }
            Message::ChooseDefaultBrowser => open_default_apps(),
            Message::HistoryInput(q) => {
                self.history_query = q;
                self.load_history();
            }
            Message::ForgetVisit(url) => {
                if let Err(e) = self.store.remove_visit(&url) {
                    eprintln!("history: {e}");
                }
                self.history.retain(|h| h.url != url);
                self.forget_icons();
            }
            Message::ClearHistory => {
                if self.clear_asked {
                    if let Err(e) = self.store.clear_history() {
                        eprintln!("history: {e}");
                    }
                    self.forget_icons();
                }
                self.clear_asked = !self.clear_asked;
            }
            Message::WipeCompat => {
                if self.wipe_asked {
                    self.engine.wipe_second();
                }
                self.wipe_asked = !self.wipe_asked;
            }
            Message::WipePasswords => {
                if self.passwords_asked {
                    self.engine.wipe_passwords();
                }
                self.passwords_asked = !self.passwords_asked;
            }
            Message::OpenSettings => return self.open_settings(),
            Message::OpenSettingsAt(part) => {
                let (list, part) = (self.field(crate::settings_page::LIST), self.field(part));
                return self.open_settings().chain(crate::reveal::reveal(list, part));
            }
            Message::FindInput(text) => {
                let Some(id) = self.active_id() else { return Task::none() };
                if text.is_empty() {
                    self.engine.stop_find(id);
                } else {
                    self.engine.find(id, &text, true, false);
                }
                self.find = Some(Find { text, ..Default::default() });
            }
            Message::FindSubmit => return self.step_find(!self.shift),
            Message::FindStep(forward) => return self.step_find(forward),
            Message::FindClose => {
                if let Some(id) = self.active_id() {
                    self.close_find(id);
                    self.focus_page();
                }
            }
            Message::Shift(on) => self.shift = on,
            Message::ZoomReset => self.zoom(Zoom::Reset),
            Message::ToggleBookmark => self.toggle_bookmark(),
            Message::DropBookmark(id) => {
                let done = self.bookmark_store().remove_bookmark(id);
                self.bookmarks_changed(done);
            }
            Message::OpenInTab(url) => {
                self.drop_panel();
                return self.open_tab(Some(url), false);
            }
            Message::OpenOwn(url) => {
                self.drop_panel();
                return self.open_tab(Some(url.to_string()), true);
            }
            Message::Minimize => return self.window.map_or_else(Task::none, |id| window::minimize(id, true)),
            Message::Maximize => return self.window.map_or_else(Task::none, window::toggle_maximize),
            Message::CancelDownload(id) => self.engine.cancel_download(id),
            Message::ReviewDownloads => {
                self.drop_panel();
                // It lies over a page of WebView2.
                let fits = |a: &Self, id: TabId| a.created.contains(&id) && a.engine.is_second(id) && a.views.get(&id).is_some_and(|v| v.error.is_none());
                let here = self.active_id().filter(|id| fits(self, *id));
                let near = || self.tabs.iter().map(|t| t.id).find(|id| fits(self, *id));
                let (id, task) = match here.or_else(near) {
                    Some(id) => {
                        self.tabs.activate(id);
                        (id, self.show_active())
                    }
                    None => {
                        let id = self.tabs.open(Some("about:blank".into()), true);
                        (id, self.opened(id, true))
                    }
                };
                self.engine.review_downloads(id);
                return task;
            }
            Message::ShowDownload(path) => downloads::show_in_folder(&path),
            Message::ClearDownloads => self.downloads.clear_finished(),
            Message::Answer(id, choice) => {
                self.permissions.choose(&self.store, &self.engine, id, choice);
                self.sync_views();
                self.focus_page();
            }
            Message::ForgetPermission(kind, origin) => {
                self.permissions.forget(&self.store, &self.engine, kind, &origin);
            }
            Message::Translate => return self.translate(),
            Message::SetTranslator(t) => {
                self.settings.translator = t;
                self.settings.save(&self.store);
                self.key_input.clear();
                self.has_key = self.translate_key().is_some();
            }
            Message::SetLanguage(l) => {
                let st = &mut self.settings;
                // Unless the user has chosen another one for pages.
                if st.translate_to == st.language.code {
                    st.translate_to = l.code;
                }
                st.language = l;
                lang::set(l);
                self.settings.save(&self.store);
                self.date = date_text();
                self.load_home();
            }
            Message::SetTranslateTo(code) => {
                self.settings.translate_to = code;
                self.settings.save(&self.store);
            }
            Message::KeyInput(k) => self.key_input = k,
            Message::KeySave => {
                let typed = std::mem::take(&mut self.key_input);
                if let Some(locked) = Some(typed.trim()).filter(|k| !k.is_empty()).and_then(secret::lock) {
                    self.keep(&format!("{TRANSLATE_KEY}{}", self.settings.translator.name()), Some(&locked));
                }
                self.has_key = self.translate_key().is_some();
            }
            Message::KeyForget => {
                self.keep(&format!("{TRANSLATE_KEY}{}", self.settings.translator.name()), None);
                self.has_key = false;
            }
            Message::CloseNotice => {
                self.notice = None;
                self.sync_views();
            }
            Message::HideFullscreenHint(of) if self.fullscreen_hint != Some(of) => {}
            Message::HideFullscreenHint(_) => {
                self.fullscreen_hint = None;
                self.sync_views();
            }
            Message::QuitAnyway => {
                self.drop_panel();
                return self.quit();
            }
            Message::FetchExtension(id) if !self.fetching => {
                self.fetching = true;
                let profile = self.profile.clone();
                return in_background(move || extensions::fetch(&id, &profile)).map(Message::ExtensionReady);
            }
            Message::FetchExtension(_) => {}
            Message::PickExtension => {
                let profile = self.profile.clone();
                return in_background(move || {
                    let file = wallpaper::choose(tr("Choose the manifest.json file in the folder of the extension"), "manifest.json\0manifest.json\0")?;
                    Some(extensions::from_folder(&file, &profile))
                })
                .map(|r| Message::ExtensionReady(r.flatten()));
            }
            Message::ExtensionReady(got) => {
                self.fetching = false;
                match got {
                    Some(Ok(e)) => {
                        self.offered = Some(e);
                        self.leaving = None;
                        self.panel = Some(Panel::AddExtension);
                    }
                    Some(Err(e)) => self.notice = Some(e),
                    None => {}
                }
                self.sync_views();
            }
            Message::InstallExtension => {
                if let Some(e) = self.offered.take() {
                    let done = self.extensions.add(e);
                    self.panel = done.is_ok().then_some(Panel::Extensions);
                    self.leaving = None;
                    self.extensions_changed(done);
                }
            }
            Message::SwitchExtension(id, on) => {
                let done = self.extensions.switch(&id, on);
                self.extensions_changed(done);
            }
            Message::RemoveExtension(id) => {
                let done = self.extensions.remove(&id);
                self.extensions_changed(done);
            }
            Message::UseExtension(id) => {
                if let Some(e) = self.extensions.get(&id).cloned() {
                    match &e.popup {
                        Some(page) => self.open_popup(&e.page(page)),
                        None => return self.handle(Message::ExtensionOptions(id)),
                    }
                }
            }
            Message::ExtensionOptions(id) => {
                let page = self.extensions.get(&id).and_then(|e| Some(e.page(e.options.as_deref()?)));
                if let Some(page) = page {
                    return self.open_tab(Some(page), true);
                }
            }
            Message::ExtensionUpdates(new) => {
                for e in new {
                    // Removed in the meantime, perhaps.
                    if self.extensions.get(&e.id).is_some()
                        && let Err(e) = self.extensions.add(e)
                    {
                        eprintln!("{e}");
                    }
                }
                self.set_extensions();
            }
            Message::Restart => {
                RESTART.store(true, Ordering::Relaxed);
                return self.handle(Message::CloseRequested);
            }
            Message::Import(from) => {
                let (profile, name) = (self.profile.clone(), from.name.clone());
                self.imported = Some(Ok(tr_with("Reading {0}...", &[&name])));
                self.importing = true;
                return in_background(move || import::read(&from, &profile).map(Arc::new))
                    .map(move |found| Message::Imported(name.clone(), found));
            }
            Message::Imported(name, found) => {
                self.importing = false;
                let found = found.unwrap_or_else(|| Err(tr_with("{0} could not be read.", &[&name])));
                self.imported = Some(found.and_then(|f| {
                    let done = self.store.import(&f.bookmarks, &f.history);
                    let (marks, pages) = done.map_err(|e| tr_with("{0} could not be imported: {1}", &[&name, &e]))?;
                    let mut new = 0;
                    for e in &f.extensions {
                        self.extensions.add(e.clone())?;
                        new += 1;
                    }
                    let mut said = tr_with(
                        "Imported from {0}: new bookmarks {1}, new pages {2}, new extensions {3}.",
                        &[&name, &marks, &pages, &new],
                    );
                    if new > 0 {
                        said = said + " " + tr("The settings inside the extensions are not imported.");
                    }
                    if !f.left_out.is_empty() {
                        let old = tr_with("Old extensions that Chromium no longer runs were left out: {0}.", &[&f.left_out.join(", ")]);
                        said = said + " " + &old;
                    }
                    Ok(said)
                }));
                self.set_extensions();
                self.bookmarks_changed(Ok(()));
                self.load_home();
                return self.fetch_icons();
            }
            Message::Tick => {
                let (clock, date) = (clock_text(), date_text());
                if self.clock != clock {
                    (self.clock, self.date) = (clock, date);
                }
                if self.panel == Some(Panel::Menu) {
                    return measure(Message::Measured);
                }
            }
            Message::SleepTick => return self.update_due(),
            Message::SleepMeasured(bytes) => {
                if self.memory != bytes {
                    self.memory = bytes;
                }
                self.sleep_unused_tabs();
            }
            Message::Measured(bytes) => self.memory = bytes,
            Message::MeasureTabs => self.engine.measure_tabs(),
            Message::SyncPick => {
                return in_background(|| sync::pick_folder(tr("The folder for the sync files"))).map(|f| Message::SyncFolder(f.flatten()));
            }
            Message::SyncFolder(None) => {}
            Message::SyncFolder(Some(folder)) => {
                self.sync.input.clear();
                match sync::choose(&folder) {
                    Ok(chosen) => (self.sync.chosen, self.sync.error) = (Some(chosen), None),
                    Err(e) => self.sync.error = Some(tr_with("This folder cannot be used: {0}", &[&e])),
                }
            }
            Message::SyncInput(t) => self.sync.input = t,
            Message::SyncPassword => return self.sync_password(),
            Message::SyncNow => return self.sync_now(),
            Message::SyncRead(found) => {
                return match found.unwrap_or_else(|| Err(tr("The sync was interrupted.").into())) {
                    Ok(found) => self.sync_merge(found),
                    Err(why) => {
                        self.sync.fail(why);
                        if self.sync.chosen.is_some() {
                            // Not switched on yet: another password may be the right one.
                            self.sync.place = None;
                        }
                        Task::none()
                    }
                };
            }
            Message::SyncWritten(done) => match done.unwrap_or_else(|| Err(tr("The sync was interrupted.").into())) {
                Ok(()) => self.sync_done(),
                Err(why) => self.sync.fail(why),
            },
            Message::SyncOff => {
                for key in [sync::FOLDER, sync::SECRET] {
                    self.keep(key, None);
                }
                self.sync = Sync::default();
            }
            Message::SleepNow(id) => {
                self.stays_awake.remove(&id);
                self.engine.sleep_tab(id, true);
                if self.panel == Some(Panel::Tab(id)) {
                    return self.handle(Message::ClosePanel);
                }
            }
            Message::SleepOthers => {
                self.stays_awake.clear();
                for id in self.can_sleep() {
                    self.engine.sleep_tab(id, true);
                }
            }
            Message::PreparePicture(n) if n == self.resized => self.prepare_picture(),
            Message::PreparePicture(_) => {}
            Message::SetAutoUpdate(on) => {
                self.settings.auto_update = on;
                self.settings.save(&self.store);
                if let (true, UpdateState::Found(u)) = (on, &self.update) {
                    return self.load_update(u.clone());
                }
            }
            Message::CloseNews => self.tell(None),
            Message::LookForUpdate => {
                self.update_looked = Some(Instant::now());
                self.update = UpdateState::Looking;
                return look_for_update();
            }
            Message::UpdateLooked(Ok(Some(u))) => {
                let known = self.update == UpdateState::Found(u.clone());
                if self.settings.auto_update {
                    return self.load_update(u);
                }
                self.update = UpdateState::Found(u);
                if !known {
                    self.tell(Some(News::Update));
                }
            }
            Message::UpdateLooked(Ok(None)) => {
                self.update = UpdateState::Current;
                let profile = self.profile.clone();
                std::thread::spawn(move || update::tidy(&profile));
            }
            // Said only where the user asked; else the next look may do better.
            Message::UpdateLooked(Err(e)) => {
                if self.update == UpdateState::Looking {
                    self.update = UpdateState::Failed(e);
                }
            }
            Message::InstallUpdate => match &self.update {
                UpdateState::Ready(_, installer) => {
                    *INSTALL.lock().unwrap() = Some(installer.clone());
                    return self.handle(Message::CloseRequested);
                }
                UpdateState::Found(u) => {
                    let u = u.clone();
                    self.update_asked = true;
                    self.tell(None);
                    return self.load_update(u);
                }
                _ => {}
            },
            Message::UpdateLoaded(Ok(installer)) => {
                if let UpdateState::Loading(u) = &self.update {
                    self.update = UpdateState::Ready(u.clone(), installer);
                    if std::mem::take(&mut self.update_asked) {
                        return self.handle(Message::InstallUpdate);
                    }
                    self.tell(Some(News::Update));
                }
            }
            Message::UpdateLoaded(Err(e)) => {
                if std::mem::take(&mut self.update_asked) {
                    self.notice = Some(e.clone());
                    self.sync_views();
                }
                self.update = UpdateState::Failed(e);
            }
            Message::CloseRequested => {
                let all = self.alone || is_starting_again();
                if all && self.downloads.running() > 0 && !self.closing {
                    self.panel = Some(Panel::Quit);
                    self.sync_views();
                    return Task::none();
                }
                return self.quit();
            }
            Message::FinishClose => {
                return match self.window.take() {
                    Some(id) => window::close(id),
                    None => Task::none(),
                };
            }
        }
        Task::none()
    }

    /// Releases the window's CEF browsers before it goes away, all of them with the last
    /// window. The event loop must keep running meanwhile: destroying a CEF child sends
    /// messages to this window's thread.
    fn quit(&mut self) -> Task<Message> {
        if self.closing {
            return Task::none();
        }
        self.closing = true;
        if self.alone
            && let Some(place) = self.sync.place.clone().filter(|_| !self.sync.busy && self.sync.chosen.is_none())
        {
            let ours = sync::ours(&self.store);
            if self.sync.is_new(&ours)
                && let Err(e) = place.write(&ours)
            {
                eprintln!("sync: {e}");
            }
        }
        let Some(id) = self.window else { return Task::done(Message::FinishClose) };
        let hide = window::set_mode::<Message>(id, window::Mode::Hidden);
        if self.alone {
            self.engine.close_all();
        } else {
            self.close_popup();
            self.engine.close_window(self.hwnd.unwrap_or_default(), self.created.iter().copied().collect());
        }
        if self.is_closed() {
            return hide.chain(Task::done(Message::FinishClose));
        }
        let timeout = Task::perform(tokio::time::sleep(Duration::from_secs(3)), |()| Message::FinishClose);
        Task::batch([hide, timeout])
    }

    /// None of its pages are left.
    fn is_closed(&self) -> bool {
        if self.alone { self.engine.live_count() == 0 } else { self.created.is_empty() }
    }

    fn finish_if_closed(&self) -> Task<Message> {
        if self.closing && self.is_closed() {
            return Task::done(Message::FinishClose);
        }
        Task::none()
    }

    fn on_engine(&mut self, ev: EngineEvent) -> Task<Message> {
        if let Some(tab) = ev.tab().filter(|t| t.0 >= FIRST_POPUP) {
            return self.on_popup(tab, ev);
        }
        let gone = ev.tab().is_some_and(|id| self.tabs.get(id).is_none());
        if gone && !matches!(ev, EngineEvent::Closed { .. } | EngineEvent::Slept { .. }) {
            // Reported while the tab was closing.
            if let EngineEvent::PermissionAsked { id, .. } = ev {
                self.engine.answer_permission(id, PermissionAnswer::Dismiss);
            }
            return Task::none();
        }
        match ev {
            EngineEvent::Download(d) => {
                self.downloads.update(d);
                if self.panel == Some(Panel::Downloads) {
                    self.downloads.unseen = false;
                }
            }
            EngineEvent::FindResult { tab, count, active, done } if Some(tab) == self.active_id() => {
                if let Some(f) = self.find.as_mut().filter(|f| !f.text.is_empty()) {
                    (f.count, f.active) = (count, active);
                    if done && count > 0 && active == 0 && !std::mem::replace(&mut f.entered, true) {
                        // A new search only marks the matches; go to the first.
                        self.engine.find(tab, &f.text, true, true);
                    }
                }
            }
            EngineEvent::PermissionAsked { tab, id, origin, kinds } => {
                let page = self.tabs.get(tab).map(|t| t.url.clone()).unwrap_or_default();
                self.permissions.asked(&self.engine, id, tab, &origin, &page, kinds);
                // The question must be seen, and full screen has no place for it.
                let covered = self.fullscreen == Some(tab) && self.permissions.current(Some(tab)).is_some();
                self.sync_views();
                if covered {
                    return self.leave_fullscreen();
                }
            }
            EngineEvent::PermissionGone { id } => {
                self.permissions.asks.retain(|a| a.id != id);
                self.sync_views();
            }
            EngineEvent::Fullscreen { tab, on } => {
                if !on {
                    return if self.fullscreen == Some(tab) { self.leave_fullscreen() } else { Task::none() };
                }
                if self.fullscreen == Some(tab) {
                    // Already so with F11; the page now has the screen too.
                    return Task::none();
                }
                if !self.tabs.is_shown(tab) || self.closing {
                    self.engine.exit_fullscreen(tab);
                    return Task::none();
                }
                if Some(tab) != self.active_id() {
                    self.tabs.activate(tab);
                    let front = self.show_active();
                    return Task::batch([front, self.enter_fullscreen(tab)]);
                }
                return self.enter_fullscreen(tab);
            }
            EngineEvent::AddressChanged { tab, url } => {
                self.session_dirty = true;
                if let Some(t) = self.tabs.get_mut(tab) {
                    t.url = url.clone();
                }
                self.apply_zoom(tab, &url);
                self.end_visits();
                let v = self.views.entry(tab).or_default();
                // Not the tab's old address: typed by the user, the new one is there already.
                if v.icon_of != site_of(&url) {
                    v.icon = None;
                }
                v.titled = false;
                v.visit_due = v.visited != url;
                if !v.loading {
                    // A page that changed its own address (pushState).
                    self.record_visit(tab);
                }
                if Some(tab) == self.active_id() && !self.editing {
                    self.address = url;
                }
            }
            EngineEvent::TitleChanged { tab, title } => {
                self.session_dirty = true;
                if let Some(v) = self.views.get_mut(&tab) {
                    if let Some((_, Trouble::Danger(_, behind))) = &mut v.error {
                        // Of the page behind the warning.
                        if let Some((_, old)) = behind {
                            *old = title;
                        }
                        return Task::none();
                    }
                    v.titled = true;
                }
                if let Some(t) = self.tabs.get_mut(tab) {
                    if let Err(e) = self.store.set_title(&t.url, &title) {
                        eprintln!("history: {e}");
                    }
                    t.title = title;
                }
            }
            EngineEvent::LoadingState { tab, loading, can_back, can_forward } => {
                let v = self.views.entry(tab).or_default();
                v.loading = loading;
                v.can_back = can_back;
                v.can_forward = can_forward;
                if loading {
                    v.blocked = 0;
                    v.progress = 0.0;
                } else {
                    self.record_visit(tab);
                }
            }
            EngineEvent::LoadError { tab, url, text, .. } => {
                self.views.entry(tab).or_default().error = Some((url, Trouble::Failed(text)));
                self.sync_views();
            }
            EngineEvent::Dangerous { tab, url, danger, from } => {
                let Some(t) = self.tabs.get_mut(tab) else { return Task::none() };
                let mut title = std::mem::take(&mut t.title);
                t.url = url.clone();
                if Some(tab) == self.active_id() && !self.editing {
                    self.address = url.clone();
                }
                self.session_dirty = true;
                let v = self.views.entry(tab).or_default();
                v.loading = false;
                if let Some((_, Trouble::Danger(_, Some((_, old))))) = v.error.take() {
                    title = old;
                }
                v.error = Some((url, Trouble::Danger(danger, from.map(|from| (from, title)))));
                self.sync_views();
                if self.fullscreen == Some(tab) {
                    return self.leave_fullscreen();
                }
            }
            EngineEvent::DownloadRefused { url, .. } => {
                let site = site_of(&url).unwrap_or(url);
                self.notice = Some(tr_with("The file was not downloaded: {0} is on a list of sites that spread harmful files.", &[&site]));
                self.sync_views();
            }
            EngineEvent::Crashed { tab } => {
                let url = self.tabs.get(tab).map(|t| t.url.clone()).unwrap_or_default();
                self.views.entry(tab).or_default().error = Some((url, Trouble::Failed(tr("The page closed unexpectedly.").into())));
                self.sync_views();
                if self.fullscreen == Some(tab) {
                    return self.leave_fullscreen();
                }
            }
            EngineEvent::LoadStart { tab } => {
                if Some(tab) == self.active_id() {
                    self.close_find(tab);
                }
                if self.resend.take_if(|(asked, _)| *asked == tab).is_some() {
                    self.sync_views();
                }
                let v = self.views.entry(tab).or_default();
                v.lang.clear();
                v.translated = false;
                v.reader = Reading::No;
                v.sound = false;
                if v.muted {
                    // The view may be a new one, after a sleep.
                    self.engine.set_muted(tab, true);
                }
                let failed = v.error.take().is_some();
                if failed || self.notice.take().is_some() {
                    self.sync_views();
                }
            }
            EngineEvent::Sound { tab, on } => {
                if let Some(v) = self.views.get_mut(&tab) {
                    v.sound = on;
                }
            }
            EngineEvent::Blocked { tab, count } => {
                if let Some(v) = self.views.get_mut(&tab) {
                    v.blocked = count;
                }
            }
            EngineEvent::Shortcut { key, .. } => return self.on_shortcut(key),
            // The other one of two side by side was clicked.
            EngineEvent::PageFocused { tab } if Some(tab) != self.active_id() && self.tabs.is_shown(tab) && !self.closing => {
                self.tabs.activate(tab);
                return self.show_active();
            }
            EngineEvent::PageFocused { tab } if Some(tab) == self.active_id() => {
                self.page_focus = true;
                self.close_popup();
                // A click beside the panel.
                if self.panel.as_ref().is_some_and(|p| *p != Panel::Quit) {
                    return self.handle(Message::ClosePanel);
                }
                if self.editing {
                    self.reset_address();
                }
            }
            // Aero's own pages are not for sites to open.
            EngineEvent::OpenRequested { opener, url, kind: PopupKind::Tab { foreground } } if !url.starts_with("aero:") => {
                let id = self.tabs.open_from(opener, url, foreground);
                return self.opened(id, foreground);
            }
            EngineEvent::OpenRequested { opener, url, kind: PopupKind::Beside } if !url.starts_with("aero:") => {
                let id = self.tabs.open_from(opener, url, true);
                self.tabs.set_side_by_side(opener, id, 0.5);
                return self.opened(id, true);
            }
            EngineEvent::ExtensionTab { url } => return self.open_tab(Some(url), true),
            EngineEvent::ExtensionsSet { working, error } => {
                if let Some(e) = error {
                    self.notice = Some(tr_with("There was a problem with the extensions: {0}", &[&e]));
                }
                if let Some(want) = self.extensions.set(working) {
                    self.engine.set_extensions(want);
                }
                self.sync_views();
            }
            EngineEvent::SearchRequested { text, .. } => {
                return self.open_tab(Some(search_url(&text, self.settings.search.template())), true);
            }
            EngineEvent::Relaunched { args } => return self.relaunched(args),
            EngineEvent::Progress { tab, done } => {
                if let Some(v) = self.views.get_mut(&tab) {
                    v.progress = done;
                }
            }
            EngineEvent::Favicon { tab, page, w, h, rgba } => {
                let Some(icon) = image::RgbaImage::from_raw(w, h, rgba) else { return Task::none() };
                if let Some(v) = self.views.get_mut(&tab) {
                    v.icon = Some(site_icons::for_tab(&icon));
                    v.icon_of = site_of(&page);
                }
                // Once per run is enough to follow a site that changes its icon.
                if let Some(site) = site_of(&page).filter(|s| !self.private && !self.icons_saved.contains(s))
                    && self.save_icon(&site, &icon)
                {
                    self.icons_saved.insert(site);
                }
            }
            EngineEvent::IconLinks { tab, page, links } => {
                // Once per run, as above. Its own list: the small icon comes at another time.
                let urls = site_icons::named(&links, &page);
                if let Some(site) = site_of(&page).filter(|s| !self.private && !self.icons_read.contains(s))
                    && !urls.is_empty()
                {
                    self.icons_read.insert(site);
                    self.engine.read_icons(tab, page, urls);
                }
            }
            EngineEvent::IconFile { page, file, .. } => {
                if let (Some(site), false) = (site_of(&page), self.private)
                    && let Some(icon) = site_icons::decode(&file)
                {
                    self.save_icon(&site, &icon);
                }
            }
            EngineEvent::Closed { tab } => {
                let known = self.created.remove(&tab);
                if known && !self.closing {
                    return self.remove_tab(tab);
                }
                return self.finish_if_closed();
            }
            EngineEvent::Memory(all) => {
                self.memory = all.total();
                self.usage = Some(all);
            }
            EngineEvent::AsksResend { tab, fresh } => {
                self.resend = Some((tab, fresh));
                self.sync_views();
            }
            EngineEvent::CannotPlay { tab, main } => {
                let Some(url) = self.tabs.get(tab).map(|t| t.url.clone()) else { return Task::none() };
                let Some(site) = site_of(&url).filter(|_| self.settings.finds(&url)) else { return Task::none() };
                if self.cannot_play_told.contains(&site) {
                    return Task::none();
                }
                let task = if main { self.handle(Message::SetCompat(url, true, Some(tab))) } else { Task::none() };
                self.cannot_play = Some(CannotPlay { tab, site, moved: main });
                self.sync_views();
                return task;
            }
            EngineEvent::StaysAwake { tab, why } => {
                self.stays_awake.insert(tab, why);
            }
            EngineEvent::Slept { tab } => {
                self.created.remove(&tab);
                if let Some(v) = self.views.get_mut(&tab) {
                    let (visited, left, muted) = (std::mem::take(&mut v.visited), v.left, v.muted);
                    *v = TabView { visited, left, muted, ..Default::default() };
                }
                if let Some(t) = self.tabs.get_mut(tab) {
                    t.state = TabState::Sleeping;
                }
                self.end_visits();
                if !self.closing && self.tabs.is_shown(tab) {
                    // The user came back while it was closing.
                    return self.show_active();
                }
                return self.finish_if_closed();
            }
            EngineEvent::Language { tab, code } => {
                if let Some(v) = self.views.get_mut(&tab) {
                    v.lang = code;
                }
            }
            EngineEvent::Reader { tab, state } => {
                if let Some(v) = self.views.get_mut(&tab) {
                    v.reader = state;
                }
                if Some(tab) == self.active_id() && self.panel.is_none() {
                    match state {
                        Reading::Open => self.focus_page(),
                        Reading::Nothing => {
                            self.notice = Some(tr("No text to read was found on this page.").into());
                            self.sync_views();
                        }
                        _ => {}
                    }
                }
            }
            // It comes from the page's process, so nothing is made of it but giving it back.
            EngineEvent::ReaderLook { look, .. } if look.len() < 200 => {
                _ = self.store.set_setting(READER_LOOK, &look);
                self.reader_look = look;
            }
            EngineEvent::Translated { tab, error: None } => self.read_again(tab),
            EngineEvent::Translated { tab, error: Some(e) } => {
                if let Some(v) = self.views.get_mut(&tab) {
                    v.translated = false;
                }
                self.engine.undo_translation(tab);
                self.notice = Some(e);
                self.sync_views();
            }
            EngineEvent::StoreButton { tab } if Some(tab) == self.active_id() => {
                if let Some(id) = self.store_offer().map(str::to_string) {
                    return self.handle(Message::FetchExtension(id));
                }
                // Aero has it already; its settings show it.
                self.panel = Some(Panel::Extensions);
                self.sync_views();
            }
            EngineEvent::PopupClosed => return self.finish_if_closed(),
            _ => {}
        }
        Task::none()
    }
}

/// What a page's zoom is stored under: its site, or the kind of address.
fn zoom_key(url: &str) -> String {
    site_of(url).unwrap_or_else(|| url.split(':').next().unwrap_or_default().to_string())
}

/// Reopens the last session: only the tab that was active loads, the others
/// sleep until they are clicked.
fn restore_session(tabs: &mut Tabs, saved: Vec<SessionTab>, groups: Vec<SessionGroup>) {
    let mut active = None;
    let mut made: HashMap<i64, GroupId> = HashMap::new();
    let mut beside = Vec::new();
    let mut left = None;
    for t in saved {
        let id = tabs.restore(t.url, t.title, t.pinned);
        if let Some(g) = t.group.and_then(|g| groups.iter().find(|x| x.id == g)) {
            match made.get(&g.id) {
                Some(group) => tabs.join(id, *group),
                None => made.extend(tabs.new_group(id, g.name.clone(), g.color).map(|new| (g.id, new))),
            }
        }
        if let Some((left, share)) = left.take() {
            beside.push((left, id, share));
        }
        left = t.share.map(|share| (id, share as f32 / 100.0));
        if t.active {
            active = Some(id);
        }
    }
    for (left, right, share) in beside {
        tabs.set_side_by_side(left, right, share);
    }
    for (old, new) in made {
        if let Some(g) = tabs.group_mut(new) {
            g.collapsed = groups.iter().any(|g| g.id == old && g.collapsed);
        }
    }
    if let Some(id) = active {
        tabs.activate(id);
    }
}

/// Keys pressed while the shell has the keyboard; pages report theirs through
/// `EngineEvent::Shortcut`.
fn shell_key(key: &keyboard::Key, m: keyboard::Modifiers) -> Option<Message> {
    use keyboard::key::Named;
    let code = match key.as_ref() {
        keyboard::Key::Named(Named::ArrowDown) => return Some(Message::MoveSuggestion(1)),
        keyboard::Key::Named(Named::ArrowUp) => return Some(Message::MoveSuggestion(-1)),
        keyboard::Key::Named(Named::Tab) => vk::TAB,
        keyboard::Key::Named(Named::Escape) => vk::ESCAPE,
        keyboard::Key::Named(Named::ArrowLeft) => vk::LEFT,
        keyboard::Key::Named(Named::ArrowRight) => vk::RIGHT,
        keyboard::Key::Named(Named::F3) => vk::F3,
        keyboard::Key::Named(Named::F4) => vk::F4,
        keyboard::Key::Named(Named::F5) => vk::F5,
        keyboard::Key::Named(Named::F9) => vk::F9,
        keyboard::Key::Named(Named::F11) => vk::F11,
        keyboard::Key::Named(Named::F12) => vk::F12,
        keyboard::Key::Character("+" | "=") => vk::PLUS,
        keyboard::Key::Character("-") => vk::MINUS,
        // The I key of a Turkish keyboard.
        keyboard::Key::Character("ı") => 'I' as u32,
        // Letters and digits: the virtual-key code is the upper-case character.
        keyboard::Key::Character(c) => c.chars().next().filter(char::is_ascii_alphanumeric)?.to_ascii_uppercase() as u32,
        _ => return None,
    };
    let mods = Mods { ctrl: m.control(), shift: m.shift(), alt: m.alt() };
    shortcut(code, mods).map(Message::Shortcut)
}

/// Lets the CEF child windows show through the shell's own drawing. Note: the
/// shell uses iced's tiny-skia renderer; wgpu's flip-model swap chain covered
/// the CEF children no matter what (tested 2026-12-21).
fn allow_child_views(hwnd: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GWL_STYLE, GetWindowLongPtrW, SetWindowLongPtrW, WS_CLIPCHILDREN};
    unsafe {
        let style = GetWindowLongPtrW(hwnd as _, GWL_STYLE);
        SetWindowLongPtrW(hwnd as _, GWL_STYLE, style & !(WS_CLIPCHILDREN as isize));
    }
}

/// Shows the window for a test: at its place, without coming to the front. A script can
/// click by sending mouse messages, without moving the real pointer; Windows
/// would report that one as outside at once, so that report is dropped.
fn test_window(hwnd: isize, (x, y): (i32, i32)) {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GWL_EXSTYLE, GetWindowLongPtrW, HCBT_ACTIVATE, HWND_BOTTOM, SWP_NOACTIVATE, SWP_NOSIZE, SWP_SHOWWINDOW,
        SetWindowLongPtrW, SetWindowPos, SetWindowsHookExW, WH_CBT, WS_EX_NOACTIVATE,
    };
    const WM_MOUSELEAVE: u32 = 0x02A3;
    unsafe extern "system" fn filter(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
        // SAFETY: passes on what Windows gave us.
        if msg == WM_MOUSELEAVE { 0 } else { unsafe { DefSubclassProc(h, msg, w, l) } }
    }
    /// Refuses to be activated, whoever asks.
    unsafe extern "system" fn stay_back(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        // SAFETY: passes on what Windows gave us.
        if code == HCBT_ACTIVATE as i32 { 1 } else { unsafe { CallNextHookEx(std::ptr::null_mut(), code, w, l) } }
    }
    // SAFETY: our own window, on its own thread; the functions live as long as the program.
    unsafe {
        if !aero_engine::NEVER_FOCUS.swap(true, Ordering::Relaxed) {
            let thread = windows_sys::Win32::System::Threading::GetCurrentThreadId();
            SetWindowsHookExW(WH_CBT, Some(stay_back), std::ptr::null_mut(), thread);
        }
        SetWindowSubclass(hwnd as _, Some(filter), 1, 0);
        SetWindowLongPtrW(hwnd as _, GWL_EXSTYLE, GetWindowLongPtrW(hwnd as _, GWL_EXSTYLE) | WS_EX_NOACTIVATE as isize);
        SetWindowPos(hwnd as _, HWND_BOTTOM, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
}

/// The window's place on the screen; `None` while it is maximized.
fn normal_rect(hwnd: isize) -> Option<[i32; 4]> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsZoomed};
    let mut r = RECT::default();
    // SAFETY: Win32 calls on our own window with a valid out pointer.
    let ok = unsafe { IsZoomed(hwnd as _) == 0 && GetWindowRect(hwnd as _, &mut r) != 0 };
    ok.then_some([r.left, r.top, r.right - r.left, r.bottom - r.top])
}

/// Brings the window to the front, also from the taskbar.
fn raise(hwnd: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow};
    // A test stays in the background.
    if aero_engine::NEVER_FOCUS.load(Ordering::Relaxed) {
        return;
    }
    // SAFETY: Win32 calls on our own window.
    unsafe {
        if IsIconic(hwnd as _) != 0 {
            ShowWindow(hwnd as _, SW_RESTORE);
        }
        SetForegroundWindow(hwnd as _);
    }
}

/// Windows lets only the user pick the default browser, on this page.
fn open_default_apps() {
    let page = "ms-settings:defaultapps?registeredAppUser=Aero";
    if let Err(e) = std::process::Command::new("explorer.exe").arg(page).spawn() {
        eprintln!("explorer: {e}");
    }
}

/// "ayşe yılmaz" gives "AY", "mehme" gives "ME".
fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let letters: String = match words[..] {
        [a, .., b] => a.chars().take(1).chain(b.chars().take(1)).collect(),
        _ => name.trim().chars().take(2).collect(),
    };
    letters.to_uppercase()
}

/// winit puts the window back itself, but too high by the height of a bar
/// docked at the top of the screen, a little more after every full screen.
fn place_window(hwnd: isize, [x, y, w, h]: [i32; 4]) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos};
    // SAFETY: Win32 call on our own window.
    unsafe { SetWindowPos(hwnd as _, std::ptr::null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE) };
}

fn hwnd_of(w: &dyn window::Window) -> isize {
    use raw_window_handle::RawWindowHandle;
    match w.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

/// Today as people write it in the language of the interface. Windows knows the names.
fn date_text() -> String {
    use windows_sys::Win32::Globalization::GetDateFormatEx;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (locale, date) = (wide(lang::current().locale), wide(lang::current().date));
    let mut out = [0u16; 80];
    // SAFETY: both texts end with a zero, and Windows is told how much fits into `out`.
    let n = unsafe {
        GetDateFormatEx(locale.as_ptr(), 0, std::ptr::null(), date.as_ptr(), out.as_mut_ptr(), out.len() as i32, std::ptr::null())
    };
    String::from_utf16_lossy(&out[..(n.max(1) - 1) as usize])
}

fn clock_text() -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyboard::key::Named;
    use keyboard::{Key, Modifiers};

    #[test]
    fn the_shell_knows_the_shortcuts_pages_know() {
        let (none, ctrl, shift) = (Modifiers::empty(), Modifiers::CTRL, Modifiers::SHIFT);
        for (key, mods, wanted) in [
            (Key::Named(Named::F9), none, Shortcut::Reader),
            (Key::Named(Named::F4), ctrl, Shortcut::CloseTab),
            (Key::Named(Named::F5), ctrl, Shortcut::ReloadFresh),
            (Key::Character("ı".into()), ctrl | shift, Shortcut::DevTools),
            (Key::Character("i".into()), ctrl | shift, Shortcut::DevTools),
        ] {
            let found = shell_key(&key, mods);
            assert!(matches!(&found, Some(Message::Shortcut(s)) if *s == wanted), "{key:?}: {found:?}");
        }
        assert!(shell_key(&Key::Named(Named::F4), Modifiers::ALT).is_none());
    }
}
