//! A page that is not left after all: the shell must hear where the tab still is.

mod common;

use aero_core::engine::{Engine, EngineEvent};
use common::{Browser, TAB, page};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, w};

/// How often the form arrived.
static SENT: AtomicU32 = AtomicU32::new(0);

fn answer(path: &str) -> Option<String> {
    match path {
        "/first" => page("<title>first</title>"),
        "/asks" => page("<title>asks</title><script>onclick=()=>document.title='clicked';onbeforeunload=e=>e.preventDefault()</script>"),
        "/form" => page("<title>form</title><form method=post action=/sent><input type=submit id=go></form><script>onload=()=>setTimeout(()=>go.click(),300)</script>"),
        "/sent" => page(&format!("<title>sent {}</title>", SENT.fetch_add(1, Ordering::SeqCst) + 1)),
        "/long" => page("<title>long</title><div style=height:5000px></div><script>setInterval(()=>{if(scrollY)document.title='at '+Math.round(scrollY)},100)</script>"),
        "/down" => page("<title>down</title><div style=height:5000px></div><script>onload=()=>{scrollTo(0,700);document.title='moved'}</script>"),
        "/nothing" => Some("HTTP/1.1 204 No Content\r\n\r\n".into()),
        "/file" => Some("HTTP/1.1 200 OK\r\nContent-Disposition: attachment; filename=a.txt\r\nContent-Length: 1\r\n\r\na".into()),
        "/empty" => Some("HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\n\r\n".into()),
        "/never" => None,
        "/hangs" => page("<title>hangs</title><script>setTimeout(()=>{for(;;);},300)</script>"),
        _ => page("<title>other</title>"),
    }
}

fn titled(b: &Browser, name: &str) {
    let there = b.hear(Duration::from_secs(20), |ev| matches!(ev, EngineEvent::TitleChanged { title, .. } if title == name).then_some(()));
    assert!(there.is_some(), "no page {name}");
    b.hear(Duration::from_millis(500), |_| None::<()>);
}

/// Goes to `path` and says what was heard last of the address and of loading.
fn after(b: &Browser, path: &str, then: impl FnOnce()) -> (Option<String>, Option<bool>) {
    b.engine.navigate(TAB, &b.at(path));
    let (mut address, mut loads) = (None, None);
    let mut note = |ev| {
        match ev {
            EngineEvent::AddressChanged { url, .. } => address = Some(url),
            EngineEvent::LoadingState { loading, .. } => loads = Some(loading),
            _ => {}
        }
        None::<()>
    };
    b.hear(Duration::from_millis(1500), &mut note);
    then();
    b.hear(Duration::from_millis(1500), &mut note);
    (address, loads)
}

#[test]
fn an_address_that_leads_nowhere_is_taken_back() {
    let Some(b) = Browser::new(answer) else { return };
    let downloads = std::env::temp_dir().join(format!("aero-stays-{}", std::process::id()));
    b.engine.set_download_dir(downloads.clone());
    b.open("first");
    titled(&b, "first");
    let here = (Some(b.at("first")), Some(false));
    let nothing = after(&b, "nothing", || {});
    let file = after(&b, "file", || {});
    let stopped = after(&b, "never", || b.engine.stop(TAB));
    drop(b);
    let _ = std::fs::remove_dir_all(downloads);
    assert_eq!((nothing, file, stopped), (here.clone(), here.clone(), here));
}

extern "system" fn find(h: HWND, to: LPARAM) -> BOOL {
    let mut class = [0; 64];
    // SAFETY: valid pointers; `to` is the caller's.
    unsafe {
        let n = GetClassNameW(h, &mut class) as usize;
        let found = &mut *(to.0 as *mut Vec<(HWND, String)>);
        found.push((h, String::from_utf16_lossy(&class[..n])));
    }
    true.into()
}

/// The shell writes a visit down when loading ends, and must know by then that it failed.
#[test]
fn a_failure_is_heard_before_the_end_of_loading() {
    let Some(b) = Browser::new(answer) else { return };
    b.open("first");
    titled(&b, "first");
    for (url, why) in [(b.at("empty"), "HTTP 500"), ("http://localhost:65432/".into(), "ERR_")] {
        b.engine.navigate(TAB, &url);
        let mut began = false;
        let first = b.hear(Duration::from_secs(10), |ev| match ev {
            EngineEvent::LoadError { url, text, .. } => Some((url, text)),
            EngineEvent::LoadingState { loading, .. } => {
                let ended = began && !loading;
                began |= loading;
                ended.then(|| ("loading ended".into(), String::new()))
            }
            _ => None,
        });
        assert!(first.as_ref().is_some_and(|(at, text)| *at == url && text.starts_with(why)), "{first:?}");
    }
    // WebView2 leaves this reason out; it is told as soon as it is found.
    let named = b.hear(Duration::from_secs(5), |ev| matches!(ev, EngineEvent::LoadError { text, .. } if text == "ERR_CONNECTION_REFUSED").then_some(()));
    assert!(named.is_some());
}

/// The page the user has clicked on may ask before it is left.
fn open_and_click(b: &Browser) -> Vec<(HWND, String)> {
    b.open("asks");
    // SAFETY: our own window, below all others.
    let _ = unsafe { SetWindowPos(b.window, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW) };
    b.engine.set_visible(TAB, true);
    titled(b, "asks");
    let mut all: Vec<(HWND, String)> = Vec::new();
    // SAFETY: `all` outlives the calls.
    unsafe {
        let _ = EnumChildWindows(Some(b.window), Some(find), LPARAM(&raw mut all as isize));
        for (h, _) in all.iter().filter(|(_, c)| c == "Chrome_RenderWidgetHostHWND") {
            let at = LPARAM(50 << 16 | 50);
            let _ = PostMessageW(Some(*h), WM_LBUTTONDOWN, WPARAM(1), at);
            let _ = PostMessageW(Some(*h), WM_LBUTTONUP, WPARAM(0), at);
        }
    }
    titled(b, "clicked");
    all
}

/// Answers the question with "stay"; false if there is none.
fn stay(windows: &[(HWND, String)]) -> bool {
    let mut asked = false;
    // SAFETY: plain calls.
    unsafe {
        let mut pid = 0;
        let child = windows.iter().find(|(_, c)| c == "Chrome_WidgetWin_1").unwrap().0;
        GetWindowThreadProcessId(child, Some(&mut pid));
        let mut from = None;
        while let Ok(h) = FindWindowExW(None, from, w!("Chrome_WidgetWin_1"), None) {
            let mut of = 0;
            GetWindowThreadProcessId(h, Some(&mut of));
            if of == pid && IsWindowVisible(h).as_bool() {
                asked = true;
                let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            from = Some(h);
        }
    }
    asked
}

#[test]
fn a_page_the_user_stays_on_no_longer_loads() {
    let Some(b) = Browser::new(answer) else { return };
    let windows = open_and_click(&b);
    let mut asked = false;
    let said = after(&b, "other", || asked = stay(&windows));
    let here = b.at("asks");
    drop(b);
    assert!(asked, "no question");
    assert_eq!(said, (Some(here), Some(false)));
}

/// Whether the tab closes in time.
fn closes(b: &Browser, within: u64) -> bool {
    b.hear(Duration::from_millis(within), |ev| matches!(ev, EngineEvent::Closed { .. }).then_some(())).is_some()
}

#[test]
fn a_page_may_ask_before_its_tab_closes() {
    let Some(b) = Browser::new(answer) else { return };
    let windows = open_and_click(&b);
    b.engine.close_tab(TAB);
    let gone = closes(&b, 1500);
    let asked = stay(&windows);
    let gone = gone || closes(&b, 1500);
    // The next page has nothing to ask.
    b.engine.navigate(TAB, &b.at("first"));
    let asked_again = { b.hear(Duration::from_millis(1000), |_| None::<()>); stay(&windows) };
    drop(b);
    assert_eq!((asked, gone, asked_again), (true, false, true));
}

#[test]
fn a_page_with_nothing_to_ask_closes_at_once() {
    for path in ["first", "hangs"] {
        let Some(b) = Browser::new(answer) else { return };
        b.open(path);
        b.engine.set_visible(TAB, true);
        titled(&b, path);
        b.engine.close_tab(TAB);
        assert!(closes(&b, if path == "first" { 400 } else { 1500 }), "{path} does not close");
    }
}

#[test]
fn a_form_is_not_sent_again_without_asking() {
    let Some(b) = Browser::new(answer) else { return };
    b.open("form");
    titled(&b, "sent 1");
    let asks = |within| b.hear(within, |ev| matches!(ev, EngineEvent::AsksResend { tab: TAB, .. }).then_some(()));
    b.engine.reload(TAB, false);
    assert!(asks(Duration::from_secs(5)).is_some(), "nobody was asked");
    b.engine.reload(TAB, true);
    assert!(asks(Duration::from_secs(5)).is_some(), "nobody was asked past the cache");
    assert_eq!(SENT.load(Ordering::SeqCst), 1);
    b.engine.resend(TAB, false);
    titled(&b, "sent 2");
    b.engine.navigate(TAB, &b.at("first"));
    titled(&b, "first");
    b.engine.reload(TAB, false);
    assert!(asks(Duration::from_secs(2)).is_none(), "asked on a page without a form");
}

#[test]
fn a_tab_wakes_where_it_fell_asleep() {
    let Some(b) = Browser::new(answer) else { return };
    b.open("first");
    titled(&b, "first");
    b.engine.navigate(TAB, &b.at("down"));
    titled(&b, "moved");
    b.engine.sleep_tab(TAB, true);
    let rests = b.hear(Duration::from_secs(5), |ev| match ev {
        EngineEvent::Rests { past, scroll, .. } => Some((past, scroll)),
        _ => None,
    });
    assert_eq!(rests, Some((vec![b.at("first")], 700)));
    assert!(b.hear(Duration::from_secs(5), |ev| matches!(ev, EngineEvent::Slept { .. }).then_some(())).is_some());
    b.open("long");
    b.engine.scroll_to(TAB, 700);
    titled(&b, "at 700");
}

#[test]
fn a_tab_sent_elsewhere_while_its_page_is_made_goes_there() {
    let Some(b) = Browser::new(answer) else { return };
    b.open("other");
    // WebView2 takes a while for the first page; none of these may ask for one more.
    for _ in 0..100 {
        b.engine.navigate(TAB, &b.at("down"));
        b.hear(Duration::from_millis(10), |_| None::<()>);
    }
    b.engine.navigate(TAB, &b.at("first"));
    titled(&b, "first");
}
