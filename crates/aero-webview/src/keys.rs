//! Aero's shortcuts while a page has the keyboard.

use aero_core::engine::EngineEvent;
use aero_core::ids::TabId;
use aero_core::shortcuts::{AfterPage, Mods, Shortcut, after_page, shortcut};
use crate::Shared;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use std::cell::Cell;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetKeyState, VIRTUAL_KEY, VK_CONTROL, VK_MBUTTON, VK_MENU, VK_SHIFT};

pub fn held(key: VIRTUAL_KEY) -> bool {
    // SAFETY: no pointers.
    unsafe { GetKeyState(key.0 as i32) < 0 }
}

/// As it is at this moment, whichever window the user is in. [`held`] only knows what this
/// thread has heard of.
fn held_now(key: VIRTUAL_KEY) -> bool {
    // SAFETY: no pointers.
    unsafe { GetAsyncKeyState(key.0 as i32) < 0 }
}

thread_local! {
    /// When the middle button was last seen pressed.
    static MIDDLE: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Called several times a second. A link opens when the button is up again.
pub fn watch_middle() {
    // SAFETY: no pointers. The lowest bit: pressed since the last call.
    if unsafe { GetAsyncKeyState(VK_MBUTTON.0 as i32) } != 0 {
        MIDDLE.set(Some(Instant::now()));
    }
}

/// Whether the user clicked so that a link opens behind the page.
pub fn clicked_behind() -> bool {
    watch_middle();
    held_now(VK_CONTROL) || MIDDLE.get().is_some_and(|t| t.elapsed() < Duration::from_millis(600))
}

/// With it a link comes to the front in any case.
pub fn wants_front() -> bool {
    held_now(VK_SHIFT)
}

/// Comes before the page sees the key.
pub fn pressed(shared: &Shared, tab: TabId, args: &ICoreWebView2AcceleratorKeyPressedEventArgs) -> windows::core::Result<()> {
    let (mut kind, mut key) = (COREWEBVIEW2_KEY_EVENT_KIND::default(), 0);
    // SAFETY: valid pointers.
    unsafe {
        args.KeyEventKind(&mut kind)?;
        args.VirtualKey(&mut key)?;
    }
    if !matches!(kind, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN | COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN) {
        return Ok(());
    }
    let mods = Mods { ctrl: held(VK_CONTROL), shift: held(VK_SHIFT), alt: held(VK_MENU) };
    let taken = match shortcut(key, mods) {
        Some(s) => {
            shared.send(EngineEvent::Shortcut { tab, key: s });
            // Pages use Escape themselves, and it ends their full screen.
            s != Shortcut::Escape
        }
        // Only what the browser itself would do with it: function keys also belong to pages,
        // but WebView2 cannot say afterwards whether the page used one.
        None => mods.ctrl && after_page(key, mods) != AfterPage::Chromium && opens_something(key),
    };
    // SAFETY: a plain call.
    unsafe { args.SetHandled(taken) }
}

/// Ctrl and one of these opens windows or pages of the browser's own.
fn opens_something(key: u32) -> bool {
    matches!(char::from_u32(key), Some('O' | 'U' | 'E' | 'K'))
}
