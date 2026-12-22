//! The browser window: state, messages, and keeping CEF views in place.

use crate::adfilter::AdFilter;
use crate::settings::{Settings, TabLayout};
use crate::{theme, view};
use aero_core::engine::{Engine, EngineEvent, PopupKind, ViewShape};
use aero_core::filter::site_of;
use aero_core::geometry::{PhysRect, logical_to_physical};
use aero_core::ids::TabId;
use aero_core::omnibox::{Resolved, resolve};
use aero_core::shortcuts::{Mods, Shortcut, shortcut, vk};
use aero_core::sleep::{TabActivity, tabs_to_sleep};
use aero_core::tabs::{TabState, Tabs};
use aero_engine::{CefEngine, process_tree_private_bytes};
use aero_store::{HistoryEntry, SessionTab, Store};
use iced::futures::SinkExt;
use iced::widget::operation;
use iced::{Size, Subscription, Task, event, keyboard, mouse, window};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const SEARCH: &str = "https://www.google.com/search?q={q}";
pub const ADDRESS_ID: &str = "address";
pub const NEWTAB_SEARCH_ID: &str = "newtab-search";
const MAX_SUGGESTIONS: usize = 6;
/// Settings key prefix; the rest of the key is the site.
const ADBLOCK_OFF: &str = "adblock.disabled.";

/// Per-tab UI state that the tab list itself does not hold.
#[derive(Default, Clone)]
pub struct TabView {
    pub loading: bool,
    pub can_back: bool,
    pub can_forward: bool,
    pub error: Option<(String, String)>,
    /// Requests blocked on the current page.
    pub blocked: u32,
    /// The current page still has to be written to the history. Waits for the
    /// load to finish, so addresses that fail never get there.
    visit_due: bool,
    /// Last address written to the history, so a reload is not a new visit.
    visited: String,
    /// The title belongs to the current page, not the one before it.
    titled: bool,
    /// When the user last left the tab, or it was opened in the background.
    left: Option<Instant>,
}

impl TabView {
    fn opened() -> TabView {
        TabView { left: Some(Instant::now()), ..Default::default() }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Panel {
    Menu,
    Personalize,
    /// Actions for one tab (right click).
    Tab(TabId),
    /// Content blocking on the current site.
    Site,
}

pub struct Aero {
    pub engine: CefEngine,
    store: Store,
    pub filter: Arc<AdFilter>,
    pub settings: Settings,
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
    pub panel: Option<Panel>,
    pub clock: String,
    closing: bool,
    pub suggestions: Vec<HistoryEntry>,
    pub suggestion: Option<usize>,
    /// The tab being dragged along the strip.
    pub drag: Option<TabId>,
    /// The tab shown last, to notice when the user leaves it.
    shown: Option<TabId>,
    /// Memory of all of Aero's processes, as of the last look.
    pub memory: u64,
    /// The page, not the shell, has the keyboard.
    page_focus: bool,
    /// `false` with `--open-urls`: such a run leaves the saved session alone.
    keep_session: bool,
    session_dirty: bool,
    session_save_pending: bool,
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
    Open(String),
    Back,
    Forward,
    ReloadOrStop,
    Retry,
    NewTab,
    CloseTab(TabId),
    TabPressed(TabId),
    TabEntered(TabId),
    MouseReleased,
    ShellPressed,
    AddressFocused(bool),
    WindowFocused,
    Shortcut(Shortcut),
    MoveSuggestion(isize),
    OpenSuggestion(usize),
    Pin(TabId, bool),
    ReopenTab,
    SetBlocking(String, bool),
    SaveSession,
    TogglePanel(Panel),
    ClosePanel,
    SetLayout(TabLayout),
    SetSleepMinutes(u32),
    SetMemoryLimit(u32),
    Tick,
    SleepTick,
    CloseRequested,
    FinishClose,
}

/// Hands the engine's event receiver to the subscription stream.
static EVENTS: OnceLock<Mutex<Option<Receiver<EngineEvent>>>> = OnceLock::new();

pub fn run(engine: CefEngine, events: Receiver<EngineEvent>, profile: PathBuf, open_urls: Vec<String>) -> iced::Result {
    EVENTS.get_or_init(|| Mutex::new(Some(events)));
    let boot = move || Aero::new(engine.clone(), profile.clone(), open_urls.clone());
    iced::application(boot, Aero::update, view::view)
        .title(|_: &Aero| "Aero".to_string())
        .subscription(Aero::subscription)
        .theme(|_: &Aero| iced::Theme::Dark)
        .style(|_, _| iced::theme::Style { background_color: theme::WINDOW_BG, text_color: iced::Color::WHITE })
        .default_font(iced::Font::with_name("Segoe UI"))
        .window(window::Settings {
            size: Size::new(1280.0, 820.0),
            min_size: Some(Size::new(560.0, 400.0)),
            exit_on_close_request: false,
            icon: window_icon(),
            ..Default::default()
        })
        .run()
}

/// Title-bar and taskbar icon; the exe's own icon comes from `build.rs`.
fn window_icon() -> Option<window::Icon> {
    let png = include_bytes!("../assets/logo/aero-64.png");
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    window::icon::from_rgba(img.into_raw(), w, h).ok()
}

impl Aero {
    fn new(engine: CefEngine, profile: PathBuf, open_urls: Vec<String>) -> (Self, Task<Message>) {
        let store = Store::open(&profile.join("aero.db")).or_else(|e| {
            eprintln!("aero.db: {e}; this run keeps no history");
            Store::open_in_memory()
        });
        let store = store.expect("SQLite works in memory");
        let settings = Settings::load(&store, &profile);
        let off = store.settings_with_prefix(ADBLOCK_OFF).unwrap_or_default();
        let filter = AdFilter::start(profile.join("adblock"), off.into_iter().map(|(site, _)| site).collect());
        engine.set_filter(filter.clone());

        let mut tabs = Tabs::default();
        for u in &open_urls {
            let url = match resolve(u, SEARCH) {
                Some(Resolved::Url(x) | Resolved::Search(x)) => x,
                None => continue,
            };
            tabs.open(Some(url), true);
        }
        let keep_session = open_urls.is_empty();
        if keep_session {
            restore_session(&mut tabs, store.load_session().unwrap_or_default());
        }
        if tabs.active().is_none() {
            tabs.open(None, true);
        }
        let views = tabs.iter().map(|t| (t.id, TabView::opened())).collect();
        let me = Aero {
            engine,
            store,
            filter,
            settings,
            window: None,
            hwnd: None,
            scale: 1.0,
            size: Size::new(1280.0, 820.0),
            tabs,
            views,
            created: HashSet::new(),
            address: String::new(),
            editing: false,
            newtab_query: String::new(),
            panel: None,
            clock: clock_text(),
            closing: false,
            suggestions: Vec::new(),
            suggestion: None,
            drag: None,
            shown: None,
            memory: 0,
            page_focus: false,
            keep_session,
            session_dirty: false,
            session_save_pending: false,
        };
        let open = window::oldest().and_then(|id| Task::done(Message::WindowOpened(id)));
        (me, open)
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            Subscription::run(engine_events),
            iced::time::every(Duration::from_secs(10)).map(|_| Message::Tick),
            iced::time::every(Duration::from_secs(30)).map(|_| Message::SleepTick),
            window::close_requests().map(|_| Message::CloseRequested),
            event::listen_with(|e, _, _| match e {
                iced::Event::Window(window::Event::Resized(s)) => Some(Message::Resized(s)),
                iced::Event::Window(window::Event::Rescaled(f)) => Some(Message::Scale(f)),
                iced::Event::Window(window::Event::Focused) => Some(Message::WindowFocused),
                iced::Event::Mouse(mouse::Event::ButtonPressed(_)) => Some(Message::ShellPressed),
                iced::Event::Mouse(mouse::Event::ButtonReleased(_)) => Some(Message::MouseReleased),
                iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                    shell_key(&key, modifiers)
                }
                _ => None,
            }),
        ])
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

    /// The logical rectangle the web page occupies, matching `view::page_area`.
    pub fn page_rect(&self) -> (f32, f32, f32, f32) {
        let (left, top) = match self.settings.tab_layout {
            TabLayout::Top => (theme::PAGE_PAD, theme::STRIP_H + theme::NAV_H),
            TabLayout::Left => (theme::RAIL_W, theme::NAV_H),
        };
        // +1: inside the section's 1 px border.
        let x = left + 1.0;
        let y = top + 1.0;
        let w = self.size.width - left - theme::PAGE_PAD - 2.0;
        let h = self.size.height - top - theme::PAGE_PAD - 2.0;
        (x, y, w, h)
    }

    /// Shows the active tab's CEF view in the page area and hides all others.
    /// A panel or an error page is drawn by iced, so the view hides for those.
    fn sync_views(&self) {
        let (x, y, w, h) = self.page_rect();
        let rect = logical_to_physical(x, y, w, h, self.scale as f64);
        let active = self.active_id();
        for id in &self.created {
            let show = Some(*id) == active
                && self.panel.is_none()
                && self.views.get(id).is_some_and(|v| v.error.is_none());
            if show {
                self.engine.set_bounds(*id, rect);
                self.engine.set_shape(*id, self.shape(rect));
            }
            self.engine.set_visible(*id, show);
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
        let w = self.size.width - x - theme::ADDR_RIGHT;
        let h = self.suggestions.len() as f32 * theme::SUGGEST_ROW_H + 2.0 * theme::SUGGEST_PAD;
        Some((x, self.page_rect().1, w, h))
    }

    /// The page's rounded corners, and the gap the suggestion list shows through.
    fn shape(&self, page: PhysRect) -> ViewShape {
        let px = |v: f32| (v * self.scale).round() as i32;
        let hole = self.suggestions_rect().map(|(x, y, w, h)| {
            let r = logical_to_physical(x, y, w, h, self.scale as f64);
            (PhysRect { x: r.x - page.x, y: r.y - page.y, ..r }, px(theme::SUGGEST_RADIUS))
        });
        ViewShape { w: page.w, h: page.h, radius: px(theme::PAGE_RADIUS - 1.0), hole }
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
        if let Some(h) = self.hwnd {
            unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(h as _) };
        }
    }

    fn focus_address(&mut self) -> Task<Message> {
        self.focus_shell();
        Task::batch([operation::focus(ADDRESS_ID), operation::select_all(ADDRESS_ID)])
    }

    fn navigate_active(&mut self, url: String) {
        let Some(id) = self.active_id() else { return };
        if let Some(t) = self.tabs.get_mut(id) {
            t.url = url.clone();
            t.state = TabState::Live;
        }
        let v = self.views.entry(id).or_default();
        v.error = None;
        v.loading = true;
        self.address = url.clone();
        self.editing = false;
        self.panel = None;
        self.suggestion = None;
        self.suggestions.clear();
        self.session_dirty = true;
        self.ensure_view(id, &url);
        self.sync_views();
        self.focus_page();
    }

    /// Creates the tab's CEF view on first use; later calls just navigate.
    fn ensure_view(&mut self, id: TabId, url: &str) {
        let Some(hwnd) = self.hwnd else { return };
        if self.created.insert(id) {
            let (x, y, w, h) = self.page_rect();
            self.engine.create_tab(id, hwnd, logical_to_physical(x, y, w, h, self.scale as f64), url);
        } else {
            self.engine.navigate(id, url);
        }
    }

    fn show_active(&mut self) -> Task<Message> {
        let Some(tab) = self.tabs.active().cloned() else { return Task::none() };
        if let Some(before) = self.shown.replace(tab.id).filter(|id| *id != tab.id)
            && let Some(v) = self.views.get_mut(&before)
        {
            v.left = Some(Instant::now());
        }
        self.address = tab.url.clone();
        self.editing = false;
        self.panel = None;
        self.suggestion = None;
        self.suggestions.clear();
        self.session_dirty = true;
        if tab.state != TabState::NewTab && !self.created.contains(&tab.id) {
            if let Some(t) = self.tabs.get_mut(tab.id) {
                t.state = TabState::Live;
            }
            self.ensure_view(tab.id, &tab.url);
        }
        self.sync_views();
        if tab.state == TabState::NewTab {
            self.focus_shell();
            operation::focus(NEWTAB_SEARCH_ID)
        } else {
            self.focus_page();
            Task::none()
        }
    }

    fn open_tab(&mut self, url: Option<String>, foreground: bool) -> Task<Message> {
        let id = self.tabs.open(url, foreground);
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
        let was_active = self.active_id() == Some(id);
        if self.tabs.close(id).is_none() {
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

    /// Lets tabs the user has not looked at for a while give their memory back.
    fn sleep_unused_tabs(&mut self) {
        self.memory = process_tree_private_bytes(std::process::id());
        let (now, active) = (Instant::now(), self.active_id());
        let activity: Vec<TabActivity> = self
            .tabs
            .iter()
            .map(|t| TabActivity {
                id: t.id,
                last_active: *self.views.entry(t.id).or_default().left.get_or_insert(now),
                is_active: Some(t.id) == active,
                pinned: t.pinned,
                sleeping: !self.created.contains(&t.id),
            })
            .collect();
        for id in tabs_to_sleep(&activity, now, self.memory, &self.settings.sleep_policy()) {
            // A tab the engine finds in use goes to the back of the queue.
            if let Some(v) = self.views.get_mut(&id) {
                v.left = Some(now);
            }
            self.engine.sleep_tab(id);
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

    fn reload(&mut self, fresh: bool) {
        if self.active_view().error.is_some() {
            self.retry();
        } else if let Some(id) = self.active_id().filter(|id| self.created.contains(id)) {
            self.engine.reload(id, fresh);
        }
    }

    fn retry(&mut self) {
        if let Some(t) = self.tabs.active().cloned() {
            self.navigate_active(t.url);
        }
    }

    fn on_shortcut(&mut self, s: Shortcut) -> Task<Message> {
        match s {
            Shortcut::NewTab => return self.open_tab(None, true),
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
                    Shortcut::SelectTab(i) => self.tabs.iter().nth(i),
                    _ => self.tabs.iter().last(),
                }
                .map(|t| t.id);
                if let Some(id) = id {
                    self.tabs.activate(id);
                    return self.show_active();
                }
            }
            Shortcut::FocusAddress => {
                self.panel = None;
                self.sync_views();
                return self.focus_address();
            }
            Shortcut::Reload => self.reload(false),
            Shortcut::Back => return self.update(Message::Back),
            Shortcut::Forward => return self.update(Message::Forward),
            Shortcut::Escape => {
                if self.panel.is_some() {
                    return self.update(Message::ClosePanel);
                } else if self.editing {
                    self.reset_address();
                    // The field drops its own focus on Escape.
                    return self.focus_address();
                } else if let Some(id) = self.active_id().filter(|_| self.active_view().loading) {
                    self.engine.stop(id);
                }
            }
        }
        Task::none()
    }

    /// Writes the tab's current page to the history once, if it is due.
    fn record_visit(&mut self, id: TabId) {
        let (Some(v), Some(t)) = (self.views.get_mut(&id), self.tabs.get(id)) else { return };
        if !std::mem::take(&mut v.visit_due) || v.error.is_some() || site_of(&t.url).is_none() {
            return;
        }
        v.visited = t.url.clone();
        let title = if v.titled { t.title.as_str() } else { "" };
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        if let Err(e) = self.store.add_visit(&t.url, title, now) {
            eprintln!("history: {e}");
        }
    }

    fn save_session(&self) {
        if !self.keep_session {
            return;
        }
        let active = self.active_id();
        let tabs: Vec<SessionTab> = self
            .tabs
            .iter()
            .filter(|t| t.state != TabState::NewTab)
            .map(|t| SessionTab {
                url: t.url.clone(),
                title: t.title.clone(),
                pinned: t.pinned,
                active: Some(t.id) == active,
            })
            .collect();
        if let Err(e) = self.store.save_session(&tabs) {
            eprintln!("session: {e}");
        }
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
                let live = self.tabs.iter().filter(|t| t.state == TabState::Live && Some(t.id) != self.active_id());
                for t in live.cloned().collect::<Vec<_>>() {
                    self.ensure_view(t.id, &t.url);
                }
                return self.show_active();
            }
            Message::Scale(s) => {
                self.scale = s;
                self.sync_views();
            }
            Message::Resized(s) => {
                self.size = s;
                self.sync_views();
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
                // One extra stop, with nothing selected: the typed text itself.
                let n = self.suggestions.len() as isize + 1;
                let at = self.suggestion.map_or(0, |i| i as isize + 1);
                self.suggestion = ((at + step).rem_euclid(n) as usize).checked_sub(1);
            }
            Message::OpenSuggestion(i) => {
                if let Some(e) = self.suggestions.get(i) {
                    self.navigate_active(e.url.clone());
                }
            }
            Message::AddressSubmit => {
                if let Some(i) = self.suggestion {
                    return self.handle(Message::OpenSuggestion(i));
                }
                if let Some(Resolved::Url(u) | Resolved::Search(u)) = resolve(&self.address, SEARCH) {
                    self.navigate_active(u);
                }
            }
            Message::NewTabInput(s) => self.newtab_query = s,
            Message::NewTabSubmit => {
                let q = std::mem::take(&mut self.newtab_query);
                if let Some(Resolved::Url(u) | Resolved::Search(u)) = resolve(&q, SEARCH) {
                    self.navigate_active(u);
                }
            }
            Message::Open(url) => self.navigate_active(url),
            Message::Back => {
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
            Message::Retry => self.retry(),
            Message::NewTab => return self.open_tab(None, true),
            Message::CloseTab(id) => return self.close_tab(id),
            Message::TabPressed(id) => {
                self.drag = Some(id);
                self.tabs.activate(id);
                return self.show_active();
            }
            Message::TabEntered(over) => {
                if let Some(id) = self.drag.filter(|id| *id != over)
                    && let Some(at) = self.tabs.index(over)
                {
                    self.tabs.move_to(id, at);
                    self.session_dirty = true;
                }
            }
            Message::MouseReleased => self.drag = None,
            // Clicking one of our text fields does not by itself take the
            // keyboard away from the page's window.
            Message::ShellPressed => {
                if self.page_focus {
                    return operation::is_focused(ADDRESS_ID).map(Message::AddressFocused);
                }
            }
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
                self.panel = None;
                self.sync_views();
                self.reload(true);
            }
            Message::SaveSession => {
                self.session_save_pending = false;
                self.save_session();
            }
            Message::TogglePanel(p) => {
                self.panel = if self.panel == Some(p) { None } else { Some(p) };
                if self.panel == Some(Panel::Menu) {
                    self.memory = process_tree_private_bytes(std::process::id());
                }
                self.close_suggestions();
                self.sync_views();
            }
            Message::ClosePanel => {
                self.panel = None;
                self.sync_views();
            }
            Message::SetLayout(l) => {
                self.settings.tab_layout = l;
                self.settings.save(&self.store);
                self.panel = None;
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
            Message::Tick => self.clock = clock_text(),
            Message::SleepTick => self.sleep_unused_tabs(),
            Message::CloseRequested => {
                // Release every CEF browser before the window goes away. The
                // event loop must keep running meanwhile: destroying a CEF
                // child sends messages to this window's thread.
                if self.closing {
                    return Task::none();
                }
                self.closing = true;
                self.save_session();
                if let Some(id) = self.window {
                    let hide = window::set_mode::<Message>(id, window::Mode::Hidden);
                    self.engine.close_all();
                    if self.engine.live_count() == 0 {
                        return hide.chain(Task::done(Message::FinishClose));
                    }
                    let timeout = Task::perform(
                        async { tokio::time::sleep(Duration::from_secs(3)).await },
                        |_| Message::FinishClose,
                    );
                    return Task::batch([hide, timeout]);
                }
                return Task::done(Message::FinishClose);
            }
            Message::FinishClose => {
                return match self.window.take() {
                    Some(id) => window::close(id).chain(iced::exit()),
                    None => Task::none(),
                };
            }
        }
        Task::none()
    }

    fn finish_if_closed(&self) -> Task<Message> {
        if self.closing && self.engine.live_count() == 0 {
            return Task::done(Message::FinishClose);
        }
        Task::none()
    }

    fn on_engine(&mut self, ev: EngineEvent) -> Task<Message> {
        match ev {
            EngineEvent::AddressChanged { tab, url } => {
                self.session_dirty = true;
                if let Some(t) = self.tabs.get_mut(tab) {
                    t.url = url.clone();
                }
                let v = self.views.entry(tab).or_default();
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
                } else {
                    self.record_visit(tab);
                }
            }
            EngineEvent::LoadError { tab, url, text, .. } => {
                self.views.entry(tab).or_default().error = Some((url, text));
                self.sync_views();
            }
            EngineEvent::Crashed { tab } => {
                let url = self.tabs.get(tab).map(|t| t.url.clone()).unwrap_or_default();
                self.views.entry(tab).or_default().error = Some((url, "Sayfa beklenmedik şekilde kapandı.".into()));
                self.sync_views();
            }
            EngineEvent::LoadStart { tab } => {
                let v = self.views.entry(tab).or_default();
                if v.error.take().is_some() {
                    self.sync_views();
                }
            }
            EngineEvent::Blocked { tab, count } => {
                if let Some(v) = self.views.get_mut(&tab) {
                    v.blocked = count;
                }
            }
            EngineEvent::Shortcut(s) => return self.on_shortcut(s),
            EngineEvent::PageFocused { tab } if Some(tab) == self.active_id() => {
                self.page_focus = true;
                if self.editing {
                    self.reset_address();
                }
            }
            EngineEvent::OpenRequested { url, kind: PopupKind::Tab { foreground }, .. } => {
                return self.open_tab(Some(url), foreground);
            }
            EngineEvent::Closed { tab } => {
                let known = self.created.remove(&tab);
                if known && !self.closing {
                    return self.remove_tab(tab);
                }
                return self.finish_if_closed();
            }
            EngineEvent::Slept { tab } => {
                self.created.remove(&tab);
                if let Some(v) = self.views.get_mut(&tab) {
                    let (visited, left) = (std::mem::take(&mut v.visited), v.left);
                    *v = TabView { visited, left, ..Default::default() };
                }
                if let Some(t) = self.tabs.get_mut(tab) {
                    t.state = TabState::Sleeping;
                }
                if !self.closing && Some(tab) == self.active_id() {
                    // The user came back while it was closing.
                    return self.show_active();
                }
                return self.finish_if_closed();
            }
            EngineEvent::PopupClosed => return self.finish_if_closed(),
            _ => {}
        }
        Task::none()
    }
}

/// Reopens the last session: only the tab that was active loads, the others
/// sleep until they are clicked.
fn restore_session(tabs: &mut Tabs, saved: Vec<SessionTab>) {
    let mut active = None;
    for t in saved {
        let id = tabs.restore(t.url, t.title, t.pinned);
        if t.active {
            active = Some(id);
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
        keyboard::Key::Named(Named::F5) => vk::F5,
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

fn hwnd_of(w: &dyn window::Window) -> isize {
    use raw_window_handle::RawWindowHandle;
    match w.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

/// Forwards engine events (std channel, CEF threads) into iced.
fn engine_events() -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(64, async |output| {
        let rx = EVENTS.get().and_then(|m| m.lock().ok()?.take());
        if let Some(rx) = rx {
            std::thread::spawn(move || {
                let mut out = output;
                while let Ok(ev) = rx.recv() {
                    if iced::futures::executor::block_on(out.send(Message::Engine(ev))).is_err() {
                        break;
                    }
                }
            });
        }
        std::future::pending::<()>().await;
    })
}

fn clock_text() -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}
