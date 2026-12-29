//! A window with one tab, and a site of this computer for it.

use aero_core::engine::{Engine, EngineEvent};
use aero_core::geometry::PhysRect;
use aero_core::ids::TabId;
use aero_webview::{Options, WebViewEngine};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

static NEVER_FOCUS: AtomicBool = AtomicBool::new(true);
pub const TAB: TabId = TabId(1);

pub struct Browser {
    pub engine: WebViewEngine,
    pub window: HWND,
    port: u16,
    folder: PathBuf,
    heard: mpsc::Receiver<EngineEvent>,
}

impl Browser {
    /// `answer` gives all of an answer to a path, or nothing for one that never comes.
    pub fn new(answer: impl Fn(&str) -> Option<String> + Copy + Send + 'static) -> Option<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        if aero_webview::version().is_none() {
            eprintln!("skipped: no WebView2 here");
            return None;
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut s in listener.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut asked = [0; 8192];
                    while let Ok(n @ 1..) = s.read(&mut asked) {
                        let asked = String::from_utf8_lossy(&asked[..n]);
                        let Some(said) = answer(asked.split(' ').nth(1).unwrap_or_default()) else { continue };
                        let _ = s.write_all(said.as_bytes());
                        if said.contains("Connection: close") {
                            // Long enough for the browser to have seen what there is.
                            std::thread::sleep(Duration::from_millis(800));
                            return;
                        }
                    }
                });
            }
        });
        let folder = std::env::temp_dir().join(format!("aero-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst)));
        let (tx, heard) = mpsc::channel();
        let options = Options { folder: folder.clone(), private: false, language: "en-US".into(), extensions: Some(Vec::new()), never_focus: &NEVER_FOCUS };
        let engine = WebViewEngine::new(options, tx);
        // SAFETY: a plain window of this thread.
        let window = unsafe {
            let style = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
            CreateWindowExW(style, w!("STATIC"), None, WS_POPUP | WS_CLIPCHILDREN, 0, 0, 400, 300, None, None, None, None).unwrap()
        };
        Some(Self { engine, window, port, folder, heard })
    }

    pub fn at(&self, path: &str) -> String {
        format!("http://localhost:{}/{path}", self.port)
    }

    pub fn open(&self, path: &str) {
        self.engine.create_tab(TAB, self.window.0 as isize, PhysRect { x: 0, y: 0, w: 400, h: 300 }, &self.at(path));
    }

    /// What `pick` finds first, or `None` if it does not come in time.
    pub fn hear<T>(&self, within: Duration, mut pick: impl FnMut(EngineEvent) -> Option<T>) -> Option<T> {
        let start = Instant::now();
        while start.elapsed() < within {
            let mut msg = MSG::default();
            // SAFETY: a valid pointer.
            while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                // SAFETY: as it came.
                unsafe { DispatchMessageW(&msg) };
            }
            if let Ok(ev) = self.heard.recv_timeout(Duration::from_millis(5))
                && let Some(found) = pick(ev)
            {
                return Some(found);
            }
        }
        None
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        self.engine.close_all();
        std::thread::sleep(Duration::from_millis(500));
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

pub fn page(body: &str) -> Option<String> {
    Some(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{body}", body.len()))
}
