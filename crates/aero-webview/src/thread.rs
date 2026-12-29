//! The thread WebView2 lives on. Work is handed over through a window of its own:
//! messages to a thread get lost while a menu or a dialog is open.

use crate::{Shared, view};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetStockObject, HBRUSH, WHITE_BRUSH};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG, PostMessageW, RegisterClassW,
    SetTimer, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_TIMER, WNDCLASSW,
};
use windows::core::{PCWSTR, w};

type Job = Box<dyn FnOnce(&Arc<Shared>) + Send>;

/// Class of the windows the pages lie in.
pub const PAGE_CLASS: PCWSTR = w!("AeroWebView");
const JOBS_CLASS: PCWSTR = w!("AeroWebViewJobs");
const WORK: u32 = WM_APP + 1;

#[derive(Default)]
pub struct Jobs {
    waiting: Mutex<VecDeque<Job>>,
    started: AtomicBool,
    window: AtomicIsize,
}

impl Jobs {
    /// Dropped if there never was a page: then there is nothing to do it to.
    pub fn post(&self, job: impl FnOnce(&Arc<Shared>) + Send + 'static) {
        if !self.started.load(Ordering::SeqCst) {
            return;
        }
        self.waiting.lock().unwrap_or_else(|e| e.into_inner()).push_back(Box::new(job));
        self.wake();
    }

    fn wake(&self) {
        let window = self.window.load(Ordering::SeqCst);
        if window != 0 {
            // SAFETY: the window lives as long as the process.
            let _ = unsafe { PostMessageW(Some(HWND(window as _)), WORK, WPARAM(0), LPARAM(0)) };
        }
    }

    fn next(&self) -> Option<Job> {
        self.waiting.lock().unwrap_or_else(|e| e.into_inner()).pop_front()
    }
}

thread_local! {
    static SHARED: std::cell::OnceCell<Arc<Shared>> = const { std::cell::OnceCell::new() };
}

pub fn start(shared: &Arc<Shared>) {
    if shared.jobs.started.swap(true, Ordering::SeqCst) {
        return;
    }
    let shared = shared.clone();
    std::thread::Builder::new().name("webview".into()).spawn(move || run(shared)).expect("a thread can be started");
}

fn run(shared: Arc<Shared>) {
    // SAFETY: plain Win32 calls with valid pointers; the procedures match the type.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let instance = GetModuleHandleW(None).unwrap_or_default().into();
        let jobs = WNDCLASSW { lpfnWndProc: Some(on_job), hInstance: instance, lpszClassName: JOBS_CLASS, ..Default::default() };
        // White like an empty page.
        let page = WNDCLASSW {
            lpfnWndProc: Some(on_page),
            hInstance: instance,
            lpszClassName: PAGE_CLASS,
            hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
            ..Default::default()
        };
        RegisterClassW(&jobs);
        RegisterClassW(&page);
        SHARED.with(|s| s.set(shared.clone()).ok());
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0), JOBS_CLASS, None, WINDOW_STYLE(0), 0, 0, 0, 0,
            Some(HWND_MESSAGE), None, Some(instance), None,
        );
        let Ok(window) = window else {
            eprintln!("webview: no window for its thread");
            return;
        };
        shared.jobs.window.store(window.0 as isize, Ordering::SeqCst);
        // For what came before there was a window.
        shared.jobs.wake();
        // Pages are told by nobody that Aero's window was moved, see `view::followed`.
        SetTimer(Some(window), 1, 400, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn on_job(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WORK => {
            if let Some(shared) = SHARED.with(|s| s.get().cloned()) {
                while let Some(job) = shared.jobs.next() {
                    job(&shared);
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            view::followed();
            crate::download::look();
            crate::keys::watch_middle();
            LRESULT(0)
        }
        // SAFETY: passed on as it came.
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

unsafe extern "system" fn on_page(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: passed on as it came.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}
