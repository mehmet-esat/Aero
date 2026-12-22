//! Decides whether a page-opened window becomes a tab or a real popup.

use crate::engine::PopupKind;

/// How the page (or the user's click) asked for the new window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Disposition {
    CurrentTab,
    NewForegroundTab,
    NewBackgroundTab,
    NewPopup,
    NewWindow,
}

#[derive(Clone, Copy, Debug)]
pub struct PopupRequest {
    pub user_gesture: bool,
    pub disposition: Disposition,
    /// Size from `window.open` features, if the page gave one.
    pub size: Option<(i32, i32)>,
    /// Opened empty: the page fills it in through the returned window object.
    pub blank: bool,
}

const DEFAULT_SIZE: (i32, i32) = (520, 680);

/// Real popups keep `window.opener`, which sign-in windows depend on, so sized
/// and blank windows stay windows. Without a user gesture nothing may pop up.
pub fn classify_popup(r: PopupRequest) -> PopupKind {
    if !r.user_gesture || r.disposition == Disposition::NewBackgroundTab {
        return PopupKind::Tab { foreground: false };
    }
    if r.size.is_some() || r.blank || r.disposition == Disposition::NewPopup {
        let (w, h) = r.size.unwrap_or(DEFAULT_SIZE);
        return PopupKind::Window { w, h };
    }
    PopupKind::Tab { foreground: true }
}
