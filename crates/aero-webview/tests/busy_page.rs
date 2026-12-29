//! A page that hangs must not keep the user from going elsewhere.

use aero_core::engine::{Engine, EngineEvent};
use aero_core::filter::{PageRules, RequestFilter, ResourceKind};
use aero_core::geometry::PhysRect;
use aero_core::ids::TabId;
use aero_webview::{Options, WebViewEngine};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

static NEVER_FOCUS: AtomicBool = AtomicBool::new(true);

struct Rules;

impl RequestFilter for Rules {
    fn should_block(&self, _: &str, _: &str, _: ResourceKind) -> bool {
        false
    }
    fn page_rules(&self, _: &str, _: &str) -> PageRules {
        PageRules { script: "window.ruled = true".into(), ..Default::default() }
    }
    fn hide(&self, _: &str, _: &str, _: &[&str], _: &[&str]) -> Vec<String> {
        Vec::new()
    }
}

/// Every page says in its title whether the rules came before its own code.
fn serve(mut s: TcpStream) {
    let mut asked = [0; 8192];
    while let Ok(n @ 1..) = s.read(&mut asked) {
        let busy = asked[..n].starts_with(b"GET /busy");
        let hang = if busy { "onload=()=>setTimeout(()=>{const t=Date.now();while(Date.now()-t<5000);},100)" } else { "" };
        let name = if busy { "busy" } else { "plain" };
        let body = format!("<script>document.title='{name} '+!!window.ruled;{hang}</script>");
        let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{body}", body.len());
    }
}

/// The title that begins with `name`, and how long it took.
fn title(rx: &mpsc::Receiver<EngineEvent>, name: &str) -> (String, Duration) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20) {
        let mut msg = MSG::default();
        // SAFETY: a valid pointer.
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            // SAFETY: as it came.
            unsafe { DispatchMessageW(&msg) };
        }
        if let Ok(EngineEvent::TitleChanged { title, .. }) = rx.recv_timeout(Duration::from_millis(5))
            && title.starts_with(name)
        {
            return (title, start.elapsed());
        }
    }
    panic!("no page {name}");
}

#[test]
fn a_page_that_hangs_can_be_left() {
    if aero_webview::version().is_none() {
        return eprintln!("skipped: no WebView2 here");
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || listener.incoming().flatten().for_each(|s| _ = std::thread::spawn(move || serve(s))));
    let folder = std::env::temp_dir().join(format!("aero-busy-{}", std::process::id()));
    let (tx, rx) = mpsc::channel();
    let options = Options { folder: folder.clone(), private: false, language: "en-US".into(), extensions: Some(Vec::new()), never_focus: &NEVER_FOCUS };
    let engine = WebViewEngine::new(options, tx);
    engine.set_filter(Arc::new(Rules));
    // SAFETY: a plain window of this thread.
    let window = unsafe {
        let style = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
        CreateWindowExW(style, w!("STATIC"), None, WS_POPUP | WS_CLIPCHILDREN, 0, 0, 400, 300, None, None, None, None).unwrap()
    };
    let (tab, at) = (TabId(1), |host: &str, path: &str| format!("http://{host}.localhost:{port}/{path}"));
    engine.create_tab(tab, window.0 as isize, PhysRect { x: 0, y: 0, w: 400, h: 300 }, &at("one", "busy"));
    assert_eq!(title(&rx, "busy").0, "busy true");
    std::thread::sleep(Duration::from_millis(600));
    engine.navigate(tab, &at("two", ""));
    let (said, took) = title(&rx, "plain");
    engine.close_all();
    std::thread::sleep(Duration::from_millis(500));
    let _ = std::fs::remove_dir_all(folder);
    println!("{said}, {took:?}");
    assert!(took < Duration::from_secs(2), "left only after {took:?}");
}
