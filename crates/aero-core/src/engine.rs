//! The contract between the shell and a web engine. Only `aero-engine` knows CEF;
//! everything else talks through these types.

use crate::geometry::PhysRect;
use crate::ids::TabId;

/// How a page-initiated open should be shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PopupKind {
    Tab { foreground: bool },
    Window { w: i32, h: i32 },
}

/// Events the engine reports to the shell, in order, on one channel.
#[derive(Clone, PartialEq, Debug)]
pub enum EngineEvent {
    AddressChanged { tab: TabId, url: String },
    TitleChanged { tab: TabId, title: String },
    LoadingState { tab: TabId, loading: bool, can_back: bool, can_forward: bool },
    FaviconUrl { tab: TabId, url: String },
    OpenRequested { opener: TabId, url: String, kind: PopupKind },
    AudioState { tab: TabId, playing: bool },
    LoadError { tab: TabId, url: String, code: i32, text: String },
    LoadEnd { tab: TabId, http_status: i32 },
    Fullscreen { tab: TabId, on: bool },
    Crashed { tab: TabId },
    Closed { tab: TabId },
}

/// Commands the shell sends to the engine. Every call is non-blocking; results
/// arrive later as [`EngineEvent`]s.
pub trait Engine: Send + Sync {
    /// `parent_hwnd` is the native window the tab's view becomes a child of.
    fn create_tab(&self, tab: TabId, parent_hwnd: isize, rect: PhysRect, url: &str);
    fn navigate(&self, tab: TabId, url: &str);
    fn go_back(&self, tab: TabId);
    fn go_forward(&self, tab: TabId);
    fn reload(&self, tab: TabId);
    fn stop(&self, tab: TabId);
    fn set_bounds(&self, tab: TabId, rect: PhysRect);
    fn set_visible(&self, tab: TabId, visible: bool);
    fn close_tab(&self, tab: TabId);
    fn find(&self, tab: TabId, text: &str, forward: bool);
    fn stop_find(&self, tab: TabId);
    fn set_zoom(&self, tab: TabId, level: f64);
}
