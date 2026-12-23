//! Windows Chromium opens on its own. An extension that opens a tab gets a whole
//! Chromium window from Chromium, since it knows no other place for one. That
//! window stays out of sight; Aero opens its address as a tab.

use crate::ui_task::{on_ui, post_ui_after};
use aero_core::engine::EngineEvent;
use cef::*;
use std::cell::Cell;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HCBT_ACTIVATE, HHOOK, SetWindowsHookExW, UnhookWindowsHookEx, WH_CBT,
};

type Events = Arc<Mutex<Option<Sender<EngineEvent>>>>;

/// How long after a window is asked for it may still try to come to the front.
const GUARD_MS: i64 = 1500;

thread_local! {
    /// The hook on Chromium's UI thread, and for how many windows it is there.
    static GUARD: Cell<(HHOOK, u32)> = const { Cell::new((std::ptr::null_mut(), 0)) };
}

/// Makes a window invisible without hiding it, which Chromium would undo.
fn cloak(hwnd: HWND) {
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};
    let on = 1i32;
    // SAFETY: `on` outlives the call and is passed with its size.
    unsafe { DwmSetWindowAttribute(hwnd, DWMWA_CLOAK as u32, (&raw const on).cast(), size_of::<i32>() as u32) };
}

/// Keeps the new window from taking the keyboard.
unsafe extern "system" fn stay_back(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HCBT_ACTIVATE as i32 {
        return 1;
    }
    // SAFETY: passes on what Windows gave us.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, w, l) }
}

fn guard() {
    let (mut hook, count) = GUARD.get();
    if count == 0 {
        // SAFETY: the function lives as long as the program; removed below.
        hook = unsafe {
            let thread = windows_sys::Win32::System::Threading::GetCurrentThreadId();
            SetWindowsHookExW(WH_CBT, Some(stay_back), std::ptr::null_mut(), thread)
        };
    }
    GUARD.set((hook, count + 1));
    post_ui_after(GUARD_MS, || {
        let (hook, count) = GUARD.get();
        if count == 1 {
            // SAFETY: our own hook, on the thread that set it.
            unsafe { UnhookWindowsHookEx(hook) };
        }
        GUARD.set((hook, count - 1));
    });
}

/// For a window Chromium is about to open.
pub fn client(events: Events) -> Client {
    on_ui(guard);
    StrayClient::new(events)
}

wrap_client! {
    struct StrayClient {
        events: Events,
    }

    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(StrayLife::new())
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(StrayRequest::new(self.events.clone()))
        }
    }
}

wrap_life_span_handler! {
    struct StrayLife {}

    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            if let Some(host) = browser.and_then(|b| b.host()) {
                cloak(host.window_handle().0.cast());
                // One that never goes anywhere.
                post_ui_after(GUARD_MS, move || host.close_browser(1));
            }
        }
    }
}

wrap_request_handler! {
    struct StrayRequest {
        events: Events,
    }

    impl RequestHandler {
        fn on_before_browse(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: i32,
            _is_redirect: i32,
        ) -> i32 {
            if !frame.is_some_and(|f| f.is_main() != 0) {
                return 1;
            }
            let url = request.map(|r| CefString::from(&r.url()).to_string()).unwrap_or_default();
            let ours = ["https://", "http://", "chrome-extension://"].iter().any(|s| url.starts_with(s));
            if ours && let Some(tx) = self.events.lock().ok().and_then(|e| e.clone()) {
                let _ = tx.send(EngineEvent::ExtensionTab { url });
            }
            if let Some(host) = browser.and_then(|b| b.host()) {
                post_ui_after(0, move || host.close_browser(1));
            }
            1
        }
    }
}
