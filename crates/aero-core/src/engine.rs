//! The contract between the shell and a web engine. Only `aero-engine` knows CEF;
//! everything else talks through these types.

use crate::compat::CompatSites;
use crate::geometry::PhysRect;
use crate::filter::{Danger, RequestFilter};
use crate::ids::TabId;
use crate::permission::Permission;
use crate::shortcuts::Shortcut;
use crate::translate::Translator;
use std::path::PathBuf;
use std::sync::Arc;

/// Why a page may not be put to sleep.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Busy {
    /// Camera or microphone is on.
    Call,
    Download,
    /// Half-written text, or the page itself objects.
    Text,
    Sound,
    NoAnswer,
}

/// Where the memory goes, in bytes.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct MemoryUse {
    /// Tabs that share a process are given equal parts of it.
    pub tabs: Vec<(TabId, u64)>,
    pub extensions: u64,
    /// The window, the graphics, the network and all else.
    pub own: u64,
}

impl MemoryUse {
    pub fn total(&self) -> u64 {
        self.tabs.iter().map(|(_, bytes)| bytes).sum::<u64>() + self.extensions + self.own
    }
}

/// An extension that should work.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WantedExtension {
    pub id: String,
    pub version: String,
    pub folder: PathBuf,
    /// Its files changed, although its version did not.
    pub fresh: bool,
}

/// How a page-initiated open should be shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PopupKind {
    Tab { foreground: bool },
    /// On the same screen as the page it comes from.
    Beside,
    Window { w: i32, h: i32 },
}

/// Which part of a page view is shown, in physical pixels: a rounded rectangle
/// the size of the view, minus an optional rounded hole where shell UI drawn
/// beneath the view shows through.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ViewShape {
    pub w: i32,
    pub h: i32,
    pub radius: i32,
    /// Relative to the view's own origin, with its corner radius.
    pub hole: Option<(PhysRect, i32)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DownloadState {
    Running,
    /// All here, but the engine asks whether to keep a file it does not know.
    Held,
    Done,
    Canceled,
    Failed,
}

/// A download as it stands now; the same `id` is reported again as it goes on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Download {
    pub id: u32,
    pub path: PathBuf,
    pub received: u64,
    /// `None` if the server does not say.
    pub total: Option<u64>,
    pub state: DownloadState,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PermissionAnswer {
    Allow,
    Deny,
    /// Closed without an answer; the page may ask again.
    Dismiss,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Reading {
    /// Nothing to read here.
    #[default]
    No,
    Possible,
    Open,
    /// It looked like it, but no text was found.
    Nothing,
}

/// Events the engine reports to the shell, in order, on one channel.
#[derive(Clone, PartialEq, Debug)]
pub enum EngineEvent {
    AddressChanged { tab: TabId, url: String },
    TitleChanged { tab: TabId, title: String },
    LoadingState { tab: TabId, loading: bool, can_back: bool, can_forward: bool },
    /// How much of the page has loaded, from 0 to 1.
    Progress { tab: TabId, done: f32 },
    /// The icon of the page at `page`, as straight RGBA.
    Favicon { tab: TabId, page: String, w: u32, h: u32, rgba: Vec<u8> },
    /// The `<link>` tags of the page at `page` that name icons.
    IconLinks { tab: TabId, page: String, links: String },
    /// One of the files asked for with [`Engine::read_icons`].
    IconFile { tab: TabId, page: String, file: Vec<u8> },
    OpenRequested { opener: TabId, url: String, kind: PopupKind },
    /// The user picked "search for this" on selected text.
    SearchRequested { opener: TabId, text: String },
    /// Aero was started again with this profile; `args` are the addresses given.
    Relaunched { args: Vec<String> },
    LoadError { tab: TabId, url: String, code: i32, text: String },
    /// A page, not an error page, starts to show.
    LoadStart { tab: TabId },
    /// Also comes after `LoadError`, for the engine's own error page.
    LoadEnd { tab: TabId, http_status: i32 },
    Fullscreen { tab: TabId, on: bool },
    /// The page started to make a sound, or stopped.
    Sound { tab: TabId, on: bool },
    Crashed { tab: TabId },
    /// A page from the lists of dangerous ones was not opened. `from` is the page
    /// the tab still shows, if it shows any.
    Dangerous { tab: TabId, url: String, danger: Danger, from: Option<String> },
    /// Nor was a file from there loaded.
    DownloadRefused { tab: TabId, url: String },
    /// A browser shortcut was pressed while a page had the keyboard.
    Shortcut { tab: TabId, key: Shortcut },
    /// A page is on its way to a site the other engine shows, and was held back. Only
    /// whoever holds both engines hears this.
    ChangesEngine { tab: TabId, url: String },
    /// A video on the page stays empty because this engine lacks its format. `main`: it
    /// is what the page is about.
    CannotPlay { tab: TabId, main: bool },
    /// The page came from a form that was sent: loading it anew would send that again.
    /// Nothing happens until [`Engine::resend`].
    AsksResend { tab: TabId, fresh: bool },
    /// The user moved the keyboard focus into the page.
    PageFocused { tab: TabId },
    /// Requests the filter has blocked on the tab's current page so far.
    Blocked { tab: TabId, count: u32 },
    /// The view is gone: the tab was closed, by the user or by its page.
    Closed { tab: TabId },
    /// Said before `Slept`: the addresses behind the page, the oldest first, and how far
    /// down it was. Whoever makes the view again takes both back.
    Rests { tab: TabId, past: Vec<String>, scroll: i32 },
    /// The view is gone after [`Engine::sleep_tab`]; the tab itself stays.
    Slept { tab: TabId },
    /// The page stays, although the user asked for it to sleep.
    StaysAwake { tab: TabId, why: Busy },
    /// The answer to [`Engine::measure_tabs`].
    Memory(MemoryUse),
    /// The language of a loaded page as two letters; empty if it cannot be told.
    Language { tab: TabId, code: String },
    /// Everything asked for so far is translated, or `error` says why not.
    Translated { tab: TabId, error: Option<String> },
    /// Whether the page can be shown as nothing but text, or is.
    Reader { tab: TabId, state: Reading },
    /// How the user wants the text to look, in the reading view's own words. Only
    /// good for giving it back to [`Engine::set_reader`].
    ReaderLook { tab: TabId, look: String },
    /// The store's own "add" button was pressed on an extension's page.
    StoreButton { tab: TabId },
    PopupClosed,
    /// The answer to [`Engine::set_extensions`]: id and version of all that work now,
    /// where that is known, and what went wrong.
    ExtensionsSet { working: Option<Vec<(String, String)>>, error: Option<String> },
    /// Matches of the current search. `active` counts from 1; 0 means that none
    /// is selected yet. `done` once the whole page has been searched.
    FindResult { tab: TabId, count: u32, active: u32, done: bool },
    Download(Download),
    /// A page waits for [`Engine::answer_permission`].
    PermissionAsked { tab: TabId, id: u64, origin: String, kinds: Vec<Permission> },
    /// An extension opened a tab without the user asking a page for it.
    ExtensionTab { url: String },
    /// How large an extension's popup wants to be, in its own pixels.
    ExtensionPopupSize { tab: TabId, w: u32, h: u32 },
    /// The question no longer matters: the page has gone.
    PermissionGone { id: u64 },
}

impl EngineEvent {
    /// The tab an event is about, if it is about one.
    pub fn tab(&self) -> Option<TabId> {
        use EngineEvent::*;
        match self {
            AddressChanged { tab, .. }
            | TitleChanged { tab, .. }
            | LoadingState { tab, .. }
            | Progress { tab, .. }
            | Favicon { tab, .. }
            | IconLinks { tab, .. }
            | IconFile { tab, .. }
            | OpenRequested { opener: tab, .. }
            | SearchRequested { opener: tab, .. }
            | LoadError { tab, .. }
            | LoadStart { tab }
            | LoadEnd { tab, .. }
            | Fullscreen { tab, .. }
            | Sound { tab, .. }
            | Crashed { tab }
            | Dangerous { tab, .. }
            | DownloadRefused { tab, .. }
            | PageFocused { tab }
            | ChangesEngine { tab, .. }
            | CannotPlay { tab, .. }
            | AsksResend { tab, .. }
            | Shortcut { tab, .. }
            | Blocked { tab, .. }
            | Closed { tab }
            | Slept { tab }
            | Rests { tab, .. }
            | StaysAwake { tab, .. }
            | Language { tab, .. }
            | Translated { tab, .. }
            | Reader { tab, .. }
            | ReaderLook { tab, .. }
            | StoreButton { tab }
            | FindResult { tab, .. }
            | ExtensionPopupSize { tab, .. }
            | PermissionAsked { tab, .. } => Some(*tab),
            Relaunched { .. } | ExtensionTab { .. } | ExtensionsSet { .. } | Memory(_) | PopupClosed | Download(_) | PermissionGone { .. } => None,
        }
    }

    /// The same event about another tab.
    pub fn for_tab(mut self, to: TabId) -> EngineEvent {
        if let Some(tab) = self.tab_mut() {
            *tab = to;
        }
        self
    }

    fn tab_mut(&mut self) -> Option<&mut TabId> {
        use EngineEvent::*;
        match self {
            AddressChanged { tab, .. }
            | TitleChanged { tab, .. }
            | LoadingState { tab, .. }
            | Progress { tab, .. }
            | Favicon { tab, .. }
            | IconLinks { tab, .. }
            | IconFile { tab, .. }
            | OpenRequested { opener: tab, .. }
            | SearchRequested { opener: tab, .. }
            | LoadError { tab, .. }
            | LoadStart { tab }
            | LoadEnd { tab, .. }
            | Fullscreen { tab, .. }
            | Sound { tab, .. }
            | Crashed { tab }
            | Dangerous { tab, .. }
            | DownloadRefused { tab, .. }
            | PageFocused { tab }
            | ChangesEngine { tab, .. }
            | CannotPlay { tab, .. }
            | AsksResend { tab, .. }
            | Shortcut { tab, .. }
            | Blocked { tab, .. }
            | Closed { tab }
            | Slept { tab }
            | Rests { tab, .. }
            | StaysAwake { tab, .. }
            | Language { tab, .. }
            | Translated { tab, .. }
            | Reader { tab, .. }
            | ReaderLook { tab, .. }
            | StoreButton { tab }
            | FindResult { tab, .. }
            | ExtensionPopupSize { tab, .. }
            | PermissionAsked { tab, .. } => Some(tab),
            Relaunched { .. } | ExtensionTab { .. } | ExtensionsSet { .. } | Memory(_) | PopupClosed | Download(_) | PermissionGone { .. } => None,
        }
    }
}

/// Commands the shell sends to the engine. Every call is non-blocking; results
/// arrive later as [`EngineEvent`]s.
pub trait Engine: Send + Sync {
    /// `parent_hwnd` is the native window the tab's view becomes a child of.
    fn create_tab(&self, tab: TabId, parent_hwnd: isize, rect: PhysRect, url: &str);
    /// The popup of an extension, for the page at `page`. It is a view like a
    /// tab's and is closed like one.
    fn open_extension_popup(&self, tab: TabId, parent_hwnd: isize, rect: PhysRect, url: &str, page: &str);
    /// Puts the tab's view into another of our windows. Its page goes on as it is.
    fn move_tab(&self, tab: TabId, parent_hwnd: isize);
    fn navigate(&self, tab: TabId, url: &str);
    fn go_back(&self, tab: TabId);
    fn go_forward(&self, tab: TabId);
    /// `fresh` skips the cache, whose files never pass the request filter.
    fn reload(&self, tab: TabId, fresh: bool);
    /// Loads the page anew although that sends its form again.
    fn resend(&self, tab: TabId, fresh: bool) {
        self.reload(tab, fresh);
    }
    fn stop(&self, tab: TabId);
    fn set_bounds(&self, tab: TabId, rect: PhysRect);
    fn set_visible(&self, tab: TabId, visible: bool);
    /// Closes the tab's view, then reports `Closed`. The page may first ask the
    /// user to stay; a second call forces a page that does not react.
    fn close_tab(&self, tab: TabId);
    /// How far down the page the tab is about to show begins.
    fn scroll_to(&self, _tab: TabId, _y: i32) {}
    /// Releases the tab's view to save memory, then reports `Slept`. Does
    /// nothing if its page is in use: sound, camera, unsaved input. With `asked`
    /// it is the user who wants it: sound does not count, and a page that stays
    /// is reported.
    fn sleep_tab(&self, tab: TabId, asked: bool);
    /// Finds out how much memory each tab takes, and reports `Memory`.
    fn measure_tabs(&self);
    /// `next` moves on from the current match, otherwise a new search starts.
    fn find(&self, tab: TabId, text: &str, forward: bool, next: bool);
    fn stop_find(&self, tab: TabId);
    fn set_zoom(&self, tab: TabId, level: f64);
    /// Translates the page's texts in place, and what it adds later.
    fn translate(&self, tab: TabId, by: Arc<dyn Translator>);
    fn undo_translation(&self, tab: TabId);
    /// Shows the page's text without all that is around it, or the page again.
    fn set_reader(&self, tab: TabId, look: Option<&str>);
    /// Has these extensions work and no others, without a restart.
    fn set_extensions(&self, want: Vec<WantedExtension>);
    fn exit_fullscreen(&self, tab: TabId);
    fn set_muted(&self, tab: TabId, muted: bool);
    /// Reads the files at `urls`, icons the page at `page` names.
    fn read_icons(&self, _tab: TabId, _page: String, _urls: Vec<String>) {}
    /// Deletes the cookies of `site` and what the tab's page has stored, then
    /// loads the page anew.
    fn clear_site(&self, tab: TabId, site: &str);
    fn print(&self, tab: TabId);
    /// Opens Chromium's developer tools in a window of their own.
    fn open_dev_tools(&self, tab: TabId);
    fn set_download_dir(&self, dir: PathBuf);
    fn cancel_download(&self, id: u32);
    /// Shows the engine's own list over a page, for files that are [`DownloadState::Held`].
    fn review_downloads(&self, _tab: TabId) {}
    fn answer_permission(&self, id: u64, answer: PermissionAnswer);
    /// Drops an answer the engine itself remembers for `origin`.
    fn forget_permission(&self, origin: &str, kind: Permission);
    /// Gives the page the keyboard. Call on the thread that owns the parent window.
    fn focus(&self, tab: TabId);
    fn set_shape(&self, tab: TabId, shape: ViewShape);
    /// Installs the content blocker for all tabs.
    fn set_filter(&self, filter: Arc<dyn RequestFilter>);
    /// The sites that belong to the second engine.
    fn set_compat(&self, sites: CompatSites);
}
