//! The second engine: the WebView2 that comes with Windows. It has H.264, AAC and copy
//! protection, which Aero's own Chromium lacks. It shows everything, or, if the user
//! chose the other one, the sites that need those.
//!
//! Threading: WebView2 wants a thread with a message loop. It gets its own, started
//! with the first page; every command is posted there, every callback becomes an
//! [`EngineEvent`]. With the last page all its processes end.

mod cdp;
mod download;
mod extensions;
mod icons;
mod keys;
mod menu;
mod permission;
mod rules;
mod thread;
mod view;
mod world;

use aero_core::compat::CompatSites;
use aero_core::engine::{Engine, EngineEvent, PermissionAnswer, ViewShape, WantedExtension};
use aero_core::filter::RequestFilter;
use aero_core::geometry::PhysRect;
use aero_core::ids::TabId;
use aero_core::permission::Permission;
use aero_core::translate::Translator;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, RwLock};

/// Permission questions from here have numbers from this on, those from CEF lower ones.
pub const FIRST_ASK: u64 = 1 << 40;
/// The same for downloads.
pub const FIRST_DOWNLOAD: u32 = 1 << 31;

pub struct Options {
    /// For cookies and the rest. Not shared with the other engine.
    pub folder: PathBuf,
    /// Keeps all that only in memory.
    pub private: bool,
    /// Like `en-US`.
    pub language: String,
    /// What works from the first page on. `None`: the other engine has the extensions.
    pub extensions: Option<Vec<WantedExtension>>,
    /// For tests: pages never take the keyboard.
    pub never_focus: &'static AtomicBool,
}

pub(crate) struct Shared {
    pub options: Options,
    tx: Mutex<Sender<EngineEvent>>,
    filter: RwLock<Option<Arc<dyn RequestFilter>>>,
    pub sites: RwLock<CompatSites>,
    pub downloads: Mutex<PathBuf>,
    /// See [`Options::extensions`]; as the shell wants them now.
    pub extensions: Mutex<Option<Vec<WantedExtension>>>,
    /// Views asked for and not gone yet.
    pub live: AtomicUsize,
    /// WebView2's main process, 0 if there is none.
    pub process: AtomicU32,
    pub jobs: thread::Jobs,
}

impl Shared {
    /// A file that says that the data of the sites is to go.
    pub fn wipe_mark(&self) -> PathBuf {
        self.options.folder.join("aero-wipe")
    }

    /// The same for the saved passwords.
    pub fn passwords_mark(&self) -> PathBuf {
        self.options.folder.join("aero-wipe-passwords")
    }

    /// WebView2 is the engine of all pages, not only of a few sites.
    pub fn is_main(&self) -> bool {
        self.extensions.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    pub fn send(&self, ev: EngineEvent) {
        let _ = self.tx.lock().unwrap_or_else(|e| e.into_inner()).send(ev);
    }

    pub fn filter(&self) -> Option<Arc<dyn RequestFilter>> {
        self.filter.read().ok()?.clone()
    }
}

/// Cheap to clone; all clones drive the same pages.
#[derive(Clone)]
pub struct WebViewEngine {
    shared: Arc<Shared>,
}

/// The version Windows has, if it has one. Windows 11 always does.
pub fn version() -> Option<String> {
    use webview2_com::Microsoft::Web::WebView2::Win32::GetAvailableCoreWebView2BrowserVersionString;
    use webview2_com::take_pwstr;
    use windows::core::{PCWSTR, PWSTR};
    let mut text = PWSTR::null();
    // SAFETY: the pointer is valid; `take_pwstr` frees the text.
    unsafe {
        GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut text).ok()?;
        Some(take_pwstr(text)).filter(|v| !v.is_empty())
    }
}

impl WebViewEngine {
    /// Costs nothing until the first page.
    pub fn new(mut options: Options, tx: Sender<EngineEvent>) -> Self {
        Self {
            shared: Arc::new(Shared {
                extensions: Mutex::new(options.extensions.take()),
                options,
                tx: Mutex::new(tx),
                filter: RwLock::default(),
                sites: RwLock::default(),
                downloads: Mutex::default(),
                live: AtomicUsize::new(0),
                process: AtomicU32::new(0),
                jobs: thread::Jobs::default(),
            }),
        }
    }

    pub fn live_count(&self) -> usize {
        self.shared.live.load(Ordering::SeqCst)
    }

    /// WebView2's main process; the others are its children.
    pub fn process(&self) -> Option<u32> {
        Some(self.shared.process.load(Ordering::SeqCst)).filter(|p| *p != 0)
    }

    /// Closes these pages without asking them.
    pub fn close_tabs(&self, tabs: Vec<TabId>) {
        self.post(move |s| tabs.iter().for_each(|t| view::close(s, *t, false)));
    }

    /// Only WebView2 can sort out what it has stored: now, or before its next page, even
    /// if that is after a restart.
    fn wipe_marked(&self, mark: &std::path::Path) {
        let marked = std::fs::create_dir_all(&self.shared.options.folder).and_then(|()| std::fs::write(mark, ""));
        if let Err(e) = marked {
            eprintln!("webview: its data could not be deleted: {e}");
        }
        thread::start(&self.shared);
        self.post(view::wipe_due);
    }

    /// Deletes every saved password.
    pub fn wipe_passwords(&self) {
        self.wipe_marked(&self.shared.passwords_mark());
    }

    /// Deletes all it has stored, from every site: cookies, history, cache.
    pub fn wipe(&self) {
        if self.shared.is_main() {
            // Passwords and extensions lie there, too.
            return self.wipe_marked(&self.shared.wipe_mark());
        }
        if self.process().is_some() {
            return self.post(|_| view::wipe());
        }
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            // Processes that have just ended may hold the files a moment longer.
            for _ in 0..10 {
                if shared.process.load(Ordering::SeqCst) != 0 {
                    return shared.jobs.post(|_| view::wipe());
                }
                match std::fs::remove_dir_all(&shared.options.folder) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => std::thread::sleep(std::time::Duration::from_millis(300)),
                    _ => return,
                }
            }
            eprintln!("webview: its data could not be deleted");
        });
    }

    pub fn close_all(&self) {
        self.post(view::close_all);
    }

    fn post(&self, job: impl FnOnce(&Arc<Shared>) + Send + 'static) {
        self.shared.jobs.post(job);
    }

    fn with(&self, tab: TabId, f: impl FnOnce(&view::View) + Send + 'static) {
        self.post(move |_| {
            if let Some(v) = view::get(tab) {
                f(&v);
            }
        });
    }
}

impl Engine for WebViewEngine {
    fn create_tab(&self, tab: TabId, parent_hwnd: isize, rect: PhysRect, url: &str) {
        self.shared.live.fetch_add(1, Ordering::SeqCst);
        thread::start(&self.shared);
        let url = url.to_string();
        self.post(move |s| view::create(s, tab, parent_hwnd, rect, url, None));
    }

    fn open_extension_popup(&self, tab: TabId, parent_hwnd: isize, rect: PhysRect, url: &str, page: &str) {
        self.shared.live.fetch_add(1, Ordering::SeqCst);
        thread::start(&self.shared);
        // What Rust escapes in a string, it writes the way JavaScript does.
        let script = include_str!("../../aero-engine/src/extension_popup.js").replace("PAGE", &format!("{page:?}"));
        // There the popup tells its size on the console.
        let script = script.replace("console.debug.bind(console)", "m => window.chrome.webview.postMessage(m)");
        let background = include_str!("background.js").replace("PAGE, POPUP", &format!("{page:?}, {url:?}"));
        let url = url.to_string();
        self.post(move |s| view::create(s, tab, parent_hwnd, rect, url, Some(view::Popup { script, background })));
    }

    fn move_tab(&self, tab: TabId, parent_hwnd: isize) {
        self.with(tab, move |v| v.set_parent(parent_hwnd));
    }

    fn navigate(&self, tab: TabId, url: &str) {
        let url = url.to_string();
        self.post(move |s| view::navigate(s, tab, url));
    }

    fn go_back(&self, tab: TabId) {
        self.with(tab, |v| v.go(false));
    }

    fn go_forward(&self, tab: TabId) {
        self.with(tab, |v| v.go(true));
    }

    fn reload(&self, tab: TabId, fresh: bool) {
        self.post(move |s| {
            let Some(v) = view::get(tab) else { return };
            if v.sent.get() {
                s.send(EngineEvent::AsksResend { tab, fresh });
            } else {
                v.reload(fresh);
            }
        });
    }

    fn scroll_to(&self, tab: TabId, y: i32) {
        self.with(tab, move |v| v.scroll.set(y));
    }

    fn resend(&self, tab: TabId, fresh: bool) {
        self.with(tab, move |v| v.reload(fresh));
    }

    fn stop(&self, tab: TabId) {
        self.with(tab, |v| v.stop());
    }

    fn set_bounds(&self, tab: TabId, rect: PhysRect) {
        self.with(tab, move |v| v.set_bounds(rect));
    }

    fn set_visible(&self, tab: TabId, visible: bool) {
        self.with(tab, move |v| v.set_visible(visible));
    }

    fn close_tab(&self, tab: TabId) {
        self.post(move |s| view::ask_to_close(s, tab));
    }

    fn sleep_tab(&self, tab: TabId, asked: bool) {
        self.post(move |s| view::sleep(s, tab, asked));
    }

    /// Whoever holds both engines adds these pages to what CEF reports.
    fn measure_tabs(&self) {}

    fn find(&self, tab: TabId, text: &str, forward: bool, next: bool) {
        let text = text.to_string();
        self.post(move |s| view::find(s, tab, &text, forward, next));
    }

    fn stop_find(&self, tab: TabId) {
        self.with(tab, |v| v.stop_find());
    }

    fn set_zoom(&self, tab: TabId, level: f64) {
        self.with(tab, move |v| v.set_zoom(level));
    }

    fn translate(&self, tab: TabId, by: Arc<dyn Translator>) {
        self.with(tab, move |v| world::translate(v, by));
    }

    fn undo_translation(&self, tab: TabId) {
        self.with(tab, world::undo_translation);
    }

    fn set_reader(&self, tab: TabId, look: Option<&str>) {
        let look = look.map(str::to_string);
        self.with(tab, move |v| world::set_reader(v, look));
    }

    fn set_extensions(&self, want: Vec<WantedExtension>) {
        *self.shared.extensions.lock().unwrap_or_else(|e| e.into_inner()) = Some(want.clone());
        // Also where there was no page yet, so that the shell hears of it.
        thread::start(&self.shared);
        self.post(move |s| extensions::change(s, want));
    }

    fn exit_fullscreen(&self, tab: TabId) {
        self.with(tab, |v| v.exit_fullscreen());
    }

    fn set_muted(&self, tab: TabId, muted: bool) {
        self.with(tab, move |v| v.set_muted(muted));
    }

    fn read_icons(&self, tab: TabId, page: String, urls: Vec<String>) {
        self.post(move |s| icons::read(s, tab, page, urls));
    }

    fn clear_site(&self, tab: TabId, _site: &str) {
        self.with(tab, |v| v.clear_site());
    }

    fn print(&self, tab: TabId) {
        self.with(tab, |v| v.print());
    }

    fn open_dev_tools(&self, tab: TabId) {
        self.with(tab, |v| v.open_dev_tools());
    }

    fn set_download_dir(&self, dir: PathBuf) {
        *self.shared.downloads.lock().unwrap_or_else(|e| e.into_inner()) = dir;
    }

    fn cancel_download(&self, id: u32) {
        self.post(move |_| download::cancel(id));
    }

    fn review_downloads(&self, tab: TabId) {
        self.post(move |_| download::review(tab));
    }

    fn answer_permission(&self, id: u64, answer: PermissionAnswer) {
        self.post(move |_| permission::answer(id, answer));
    }

    /// Nothing is remembered here, see `permission.rs`.
    fn forget_permission(&self, _origin: &str, _kind: Permission) {}

    fn focus(&self, tab: TabId) {
        if !self.shared.options.never_focus.load(Ordering::Relaxed) {
            self.with(tab, |v| v.focus());
        }
    }

    fn set_shape(&self, tab: TabId, shape: ViewShape) {
        self.with(tab, move |v| v.set_shape(shape));
    }

    fn set_filter(&self, filter: Arc<dyn RequestFilter>) {
        if let Ok(mut f) = self.shared.filter.write() {
            *f = Some(filter);
        }
    }

    fn set_compat(&self, sites: CompatSites) {
        if let Ok(mut s) = self.shared.sites.write() {
            *s = sites;
        }
    }
}
