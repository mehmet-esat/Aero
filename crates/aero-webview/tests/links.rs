//! Where a link opens: the user's middle click leaves the page in front.

mod common;

use aero_core::engine::{Engine, EngineEvent, PopupKind};
use common::{Browser, TAB, page};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

fn answer(path: &str) -> Option<String> {
    let big = "style='position:fixed;inset:0;border:0;width:100%;height:100%'";
    match path {
        "/plain" => page(&format!("<title>plain</title><a href=/to {big}>a</a>")),
        "/blank" => page(&format!("<title>blank</title><a href=/to target=_blank {big}>a</a>")),
        "/named" => page(&format!("<title>named</title><a href=/to target=other rel=opener {big}>a</a>")),
        "/script" => page(&format!("<title>script</title><button onclick=\"window.open('/to')\" {big}>a</button>")),
        "/frame" => page(&format!("<title>frame</title><iframe {big}></iframe><script>const f=document.querySelector('iframe');f.src='http://127.0.0.1:'+location.port+'/blank'</script>")),
        _ => page("<title>other</title>"),
    }
}

unsafe extern "system" fn find(h: HWND, all: LPARAM) -> BOOL {
    let mut class = [0; 64];
    // SAFETY: the caller's list outlives the call.
    unsafe {
        let n = GetClassNameW(h, &mut class) as usize;
        if String::from_utf16_lossy(&class[..n]) == "Chrome_RenderWidgetHostHWND" {
            (*(all.0 as *mut Vec<HWND>)).push(h);
        }
    }
    true.into()
}

const LEFT: (u32, u32, usize) = (WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
const MIDDLE: (u32, u32, usize) = (WM_MBUTTONDOWN, WM_MBUTTONUP, 0x10);
const CONTROL: usize = 8;

/// Clicks on the link that fills `path`; the button is up again when it opens.
fn click(b: &Browser, path: &str, (down, up, button): (u32, u32, usize), keys: usize) -> Option<PopupKind> {
    b.engine.navigate(TAB, &b.at(path));
    b.hear(Duration::from_secs(20), |ev| matches!(ev, EngineEvent::LoadEnd { .. }).then_some(()))?;
    b.hear(Duration::from_millis(800), |_| None::<()>);
    let mut all: Vec<HWND> = Vec::new();
    // SAFETY: `all` outlives the call.
    unsafe {
        let _ = EnumChildWindows(Some(b.window), Some(find), LPARAM(&raw mut all as isize));
        for h in all {
            let at = LPARAM(50 << 16 | 50);
            let _ = PostMessageW(Some(h), down, WPARAM(button | keys), at);
            let _ = PostMessageW(Some(h), up, WPARAM(keys), at);
        }
    }
    b.hear(Duration::from_secs(5), |ev| match ev {
        EngineEvent::OpenRequested { kind, .. } => Some(kind),
        _ => None,
    })
}

#[test]
fn a_middle_click_leaves_the_page_in_front() {
    let Some(b) = Browser::new(answer) else { return };
    b.open("first");
    // SAFETY: our own window, below all others.
    let _ = unsafe { SetWindowPos(b.window, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW) };
    b.engine.set_visible(TAB, true);
    b.hear(Duration::from_secs(20), |ev| matches!(ev, EngineEvent::LoadEnd { .. }).then_some(())).unwrap();
    let mut wrong = Vec::new();
    for (path, how, keys, foreground) in [
        ("plain", MIDDLE, 0, false),
        ("plain", LEFT, CONTROL, false),
        ("blank", MIDDLE, 0, false),
        ("blank", LEFT, CONTROL, false),
        ("blank", LEFT, 0, true),
        ("named", LEFT, 0, true),
        ("script", LEFT, 0, true),
        // A middle click in a frame of another site is only told by the real button.
        ("frame", LEFT, 0, true),
    ] {
        let kind = click(&b, path, how, keys);
        if kind != Some(PopupKind::Tab { foreground }) {
            wrong.push((path, how.0, keys, kind));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
