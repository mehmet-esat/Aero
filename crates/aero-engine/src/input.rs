//! Keyboard shortcuts and Ctrl+wheel inside a page, and keyboard focus changes.

use crate::client::{Shared, is_popup, uf};
use aero_core::engine::EngineEvent;
use aero_core::ids::TabId;
use aero_core::shortcuts::{AfterPage, Mods, Shortcut, after_page, shortcut};
use aero_core::zoom::Zoom;
use cef::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{IsChild, WHEEL_DELTA};

// cef_event_flags_t
const SHIFT_DOWN: u32 = 1 << 1;
const CONTROL_DOWN: u32 = 1 << 2;
const ALT_DOWN: u32 = 1 << 3;

fn mods(e: &KeyEvent) -> Mods {
    let on = |flag| e.modifiers & flag != 0;
    Mods { ctrl: on(CONTROL_DOWN), shift: on(SHIFT_DOWN), alt: on(ALT_DOWN) }
}

wrap_keyboard_handler! {
    pub struct AeroKeyboard {
        shared: Arc<Shared>,
        tab: TabId,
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
            let Some(s) = shortcut(e.windows_key_code as u32, mods(e)) else { return 0 };
            // Leaving full screen must not depend on the page.
            if s == Shortcut::Escape
                && let Some(host) = browser.host().filter(|h| h.is_fullscreen() != 0)
            {
                host.exit_fullscreen(1);
                return 1;
            }
            self.shared.send(EngineEvent::Shortcut { tab: self.tab, key: s });
            // Pages use Escape themselves (dialogs, players), so they get it too.
            (s != Shortcut::Escape) as i32
        }

        /// The page had the key and did not use it.
        fn on_key_event(
            &self,
            browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: Option<&mut sys::MSG>,
        ) -> i32 {
            let Some(e) = event.filter(|e| e.type_ == KeyEventType::RAWKEYDOWN) else { return 0 };
            match after_page(e.windows_key_code as u32, mods(e)) {
                AfterPage::Chromium => return 0,
                AfterPage::ViewSource => {
                    if let Some(b) = browser.filter(|b| b.is_popup() == 0) {
                        crate::menu::view_source(&self.shared, self.tab, b);
                    }
                }
                AfterPage::Nothing => {}
            }
            1
        }
    }
}

/// For tests: focus brings a window to the front, over what the user is doing.
pub static NEVER_FOCUS: AtomicBool = AtomicBool::new(false);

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
            if NEVER_FOCUS.load(Ordering::Relaxed) {
                return 1;
            }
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

/// Name of the report from `wheel.js`.
const WHEEL: &str = "aero.wheel";

/// Runs in the renderer for every new page and frame.
pub fn watch_wheel(frame: &mut Frame, context: &mut V8Context) {
    let mut watch = None;
    context.eval(Some(&CefString::from(include_str!("wheel.js"))), None, 0, Some(&mut watch), Some(&mut None));
    let mut handler = AeroWheel::new(frame.clone());
    let send = v8_value_create_function(Some(&CefString::from("send")), Some(&mut handler));
    if let Some(watch) = watch.filter(|w| w.is_function() != 0) {
        watch.execute_function(None, Some(&[send]));
    }
}

wrap_v8_handler! {
    struct AeroWheel {
        frame: Frame,
    }

    impl V8Handler {
        fn execute(
            &self,
            _name: Option<&CefString>,
            _object: Option<&mut V8Value>,
            arguments: Option<&[Option<V8Value>]>,
            _retval: Option<&mut Option<V8Value>>,
            _exception: Option<&mut CefString>,
        ) -> i32 {
            let turned = arguments.and_then(|a| a.first()?.as_ref().map(|v| v.double_value())).unwrap_or(0.0);
            if let Some(mut m) = process_message_create(Some(&CefString::from(WHEEL))) {
                if let Some(list) = m.argument_list() {
                    list.set_double(0, turned);
                }
                self.frame.send_process_message(ProcessId::BROWSER, Some(&mut m));
            }
            1
        }
    }
}

/// Takes the renderer's report in the browser process.
pub fn on_wheel(shared: &Shared, tab: TabId, browser: &Browser, message: &mut ProcessMessage) -> bool {
    if uf(&message.name()) != WHEEL {
        return false;
    }
    let turned = message.argument_list().map_or(0.0, |l| l.double(0));
    let notches = turned / (WHEEL_DELTA as f64 * screen_scale(browser));
    let steps = shared.page_use(tab, |u| u.wheel.turn(notches));
    let z = if steps > 0 { Zoom::In } else { Zoom::Out };
    for _ in 0..steps.abs() {
        shared.send(EngineEvent::Shortcut { tab, key: Shortcut::Zoom(z) });
    }
    true
}

/// 1.5 on a screen set to 150 %.
fn screen_scale(browser: &Browser) -> f64 {
    let hwnd = browser.host().map_or(std::ptr::null_mut(), |h| h.window_handle().0 as HWND);
    // SAFETY: a stale or empty handle gives 0.
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 { 1.0 } else { dpi as f64 / 96.0 }
}

/// Whether Windows keyboard focus is in the browser's own window.
fn has_keyboard(browser: &Browser) -> bool {
    let Some(host) = browser.host() else { return false };
    let hwnd = host.window_handle().0 as HWND;
    unsafe { IsChild(hwnd, GetFocus()) != 0 }
}
