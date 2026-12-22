//! Keyboard shortcuts pressed inside a page, and keyboard focus changes.

use crate::client::{Shared, is_popup};
use aero_core::engine::EngineEvent;
use aero_core::ids::TabId;
use aero_core::shortcuts::{Mods, Shortcut, shortcut};
use cef::*;
use std::sync::Arc;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::IsChild;

// cef_event_flags_t
const SHIFT_DOWN: u32 = 1 << 1;
const CONTROL_DOWN: u32 = 1 << 2;
const ALT_DOWN: u32 = 1 << 3;

wrap_keyboard_handler! {
    pub struct AeroKeyboard {
        shared: Arc<Shared>,
    }

    impl KeyboardHandler {
        fn on_pre_key_event(
            &self,
            browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: Option<&mut sys::MSG>,
            _is_keyboard_shortcut: Option<&mut i32>,
        ) -> i32 {
            let Some(e) = event.filter(|e| e.type_ == KeyEventType::RAWKEYDOWN) else { return 0 };
            let Some(browser) = browser.filter(|b| b.is_popup() == 0) else { return 0 };
            let on = |flag| e.modifiers & flag != 0;
            let mods = Mods { ctrl: on(CONTROL_DOWN), shift: on(SHIFT_DOWN), alt: on(ALT_DOWN) };
            let Some(s) = shortcut(e.windows_key_code as u32, mods) else { return 0 };
            // Leaving full screen must not depend on the page.
            if s == Shortcut::Escape
                && let Some(host) = browser.host().filter(|h| h.is_fullscreen() != 0)
            {
                host.exit_fullscreen(1);
                return 1;
            }
            self.shared.send(EngineEvent::Shortcut(s));
            // Pages use Escape themselves (dialogs, players), so they get it too.
            (s != Shortcut::Escape) as i32
        }
    }
}

wrap_focus_handler! {
    pub struct AeroFocus {
        shared: Arc<Shared>,
        tab: TabId,
    }

    impl FocusHandler {
        fn on_set_focus(&self, browser: Option<&mut Browser>, source: FocusSource) -> i32 {
            // A page that starts loading must not grab the keyboard from the
            // address bar or from another tab; the shell calls `focus` itself.
            // Once the tab does have the keyboard the request must go through:
            // refusing it leaves the page without keys until it is clicked.
            let Some(b) = browser.filter(|b| b.is_popup() == 0) else { return 0 };
            (source == FocusSource::NAVIGATION && !has_keyboard(b)) as i32
        }

        fn on_got_focus(&self, browser: Option<&mut Browser>) {
            if !is_popup(browser) {
                self.shared.send(EngineEvent::PageFocused { tab: self.tab });
            }
        }
    }
}

/// Whether Windows keyboard focus is in the browser's own window.
fn has_keyboard(browser: &Browser) -> bool {
    let Some(host) = browser.host() else { return false };
    let hwnd = host.window_handle().0 as HWND;
    unsafe { IsChild(hwnd, GetFocus()) != 0 }
}
