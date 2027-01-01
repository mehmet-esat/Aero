//! One page: its window, its WebView2, and what that reports.

use crate::thread::PAGE_CLASS;
use crate::{Shared, cdp, download, extensions, icons, keys, menu, permission, rules, world};
use aero_core::compat::changes_engine;
use aero_core::engine::{Busy, EngineEvent, PopupKind, ViewShape};
use aero_core::filter::ResourceKind;
use aero_core::geometry::PhysRect;
use aero_core::ids::TabId;
use aero_core::popup::{Disposition, PopupRequest, classify_popup};
use aero_core::shortcuts::Shortcut;
use aero_core::translate::Translator;
use aero_core::zoom::{Wheel, Zoom};
use serde_json::json;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::Win32::Foundation::{E_FAIL, HWND, RECT};
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRoundRectRgn, DeleteObject, HGDIOBJ, RGN_DIFF, SetWindowRgn};
use windows::Win32::System::Com::IStream;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetWindowRect, HWND_TOP, IsChild, SW_HIDE, SW_SHOWNA, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER,    SetParent, SetWindowPos, ShowWindow, WHEEL_DELTA, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_NOPARENTNOTIFY,
};
use windows::core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR, Result, w};

pub struct View {
    pub tab: TabId,
    host: HWND,
    /// `None` until WebView2 has made it. What is asked for before is kept below.
    page: RefCell<Option<(ICoreWebView2Controller, ICoreWebView2)>>,
    /// A page was asked for and is not there yet.
    making: Cell<bool>,
    url: RefCell<String>,
    /// Counts where it was sent, and once more when it leaves for there.
    way: Cell<u32>,
    /// `leave` has sent the page off, and it has not started yet.
    bound: Cell<bool>,
    /// The navigation under way or the last one; 0 if Aero itself has refused it.
    course: Cell<u64>,
    /// WebView2 shows a page of its own: there was no answer, or an empty one that failed.
    blank: Cell<bool>,
    /// What was said of the page that failed, as long as nothing else is shown.
    trouble: RefCell<Option<EngineEvent>>,
    /// The page asks whether it may be left.
    asks: Cell<bool>,
    /// Counts the attempts to close the tab, see `ask_to_close`.
    closing: Cell<u32>,
    bounds: Cell<PhysRect>,
    visible: Cell<bool>,
    zoom: Cell<f64>,
    muted: Cell<bool>,
    focus: Cell<bool>,
    loading: Cell<bool>,
    /// A page was shown; before that there is only an empty window.
    committed: Cell<bool>,
    /// Where the page is going or is, redirects included.
    pub from: RefCell<String>,
    /// The link that is about to open: its address, whether the user wants it behind this
    /// page, and when that was said.
    link: RefCell<Option<(String, bool, Instant)>>,
    /// How far down the first page begins, after a sleep.
    pub scroll: Cell<i32>,
    /// The page going to be shown is the answer to a form.
    sending: Cell<bool>,
    /// The page shown is.
    pub sent: Cell<bool>,
    /// Counts the documents, for answers that come after the next one.
    pub document: Cell<u32>,
    /// Where our scripts run in this document, see `world.rs`.
    pub world: Cell<Option<i64>>,
    pub translator: RefCell<Option<Arc<dyn Translator>>>,
    pub rules: rules::AllGiven,
    /// The popup of an extension, with the script that makes it feel at home.
    popup: Option<Popup>,
    blocked: Cell<u32>,
    reported: Cell<Option<Instant>>,
    wheel: RefCell<Wheel>,
    find: RefCell<Option<ICoreWebView2Find>>,
    /// Where the window was on the screen when the page last heard of it.
    place: Cell<(i32, i32)>,
    pub capturing: Cell<bool>,
    pub downloads: Cell<u32>,
    /// Closed for the user, kept only until its downloads are done.
    retired: Cell<bool>,
}

enum Env {
    None,
    /// The views that wait for it are those without a page.
    Coming,
    Ready(ICoreWebView2Environment),
}

thread_local! {
    static VIEWS: RefCell<HashMap<TabId, Rc<View>>> = RefCell::default();
    static ENV: RefCell<Env> = const { RefCell::new(Env::None) };
}

/// A text WebView2 hands over; empty if it fails.
pub fn text(get: impl FnOnce(*mut PWSTR) -> Result<()>) -> String {
    let mut p = PWSTR::null();
    match get(&mut p) {
        Ok(()) => take_pwstr(p),
        Err(_) => String::new(),
    }
}

pub fn flag(get: impl FnOnce(*mut BOOL) -> Result<()>) -> bool {
    let mut b = BOOL(0);
    get(&mut b).is_ok() && b.as_bool()
}

pub fn get(tab: TabId) -> Option<Rc<View>> {
    VIEWS.with_borrow(|v| v.get(&tab).cloned())
}

pub fn any_page() -> Option<ICoreWebView2> {
    all().iter().find_map(|v| v.page())
}

pub fn env() -> Option<ICoreWebView2Environment> {
    ENV.with_borrow(|e| if let Env::Ready(env) = e { Some(env.clone()) } else { None })
}

fn all() -> Vec<Rc<View>> {
    VIEWS.with_borrow(|v| v.values().cloned().collect())
}

#[derive(Clone)]
pub struct Popup {
    pub script: String,
    /// The same for the extension's background script, see `background.js`.
    pub background: String,
}

pub fn create(shared: &Arc<Shared>, tab: TabId, parent: isize, rect: PhysRect, url: String, popup: Option<Popup>) {
    // SAFETY: the class is registered on this thread; a stale parent only makes it fail.
    let host = unsafe {
        CreateWindowExW(
            WS_EX_NOPARENTNOTIFY, PAGE_CLASS, None, WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
            rect.x, rect.y, rect.w, rect.h, Some(HWND(parent as _)), None, None, None,
        )
    };
    let Ok(host) = host else {
        shared.live.fetch_sub(1, Ordering::SeqCst);
        shared.send(EngineEvent::Closed { tab });
        return;
    };
    let view = View {
        tab,
        host,
        page: RefCell::default(),
        making: Cell::new(false),
        url: RefCell::new(url),
        way: Cell::new(0),
        bound: Cell::new(false),
        course: Cell::new(0),
        blank: Cell::new(false),
        trouble: RefCell::default(),
        asks: Cell::new(false),
        closing: Cell::new(0),
        bounds: Cell::new(rect),
        visible: Cell::new(false),
        zoom: Cell::new(1.0),
        muted: Cell::new(false),
        focus: Cell::new(false),
        loading: Cell::new(false),
        committed: Cell::new(false),
        from: RefCell::default(),
        link: RefCell::default(),
        scroll: Cell::default(),
        sending: Cell::default(),
        sent: Cell::default(),
        document: Cell::new(0),
        world: Cell::new(None),
        translator: RefCell::default(),
        rules: RefCell::default(),
        popup,
        blocked: Cell::new(0),
        reported: Cell::new(None),
        wheel: RefCell::default(),
        find: RefCell::default(),
        place: Cell::default(),
        capturing: Cell::new(false),
        downloads: Cell::new(0),
        retired: Cell::new(false),
    };
    // Nobody shows a popup separately.
    let popup = view.popup.is_some();
    VIEWS.with_borrow_mut(|v| v.insert(tab, Rc::new(view)));
    if let Some(v) = get(tab).filter(|_| popup) {
        v.set_visible(true);
    }
    fill(shared, tab);
}

/// Gives a window its page, once there is an environment to make it in.
fn fill(shared: &Arc<Shared>, tab: TabId) {
    let env = ENV.with_borrow_mut(|e| match e {
        Env::Ready(env) => Some(env.clone()),
        Env::Coming => None,
        Env::None => {
            *e = Env::Coming;
            None
        }
    });
    let made = match env {
        Some(env) => make_page(shared, tab, &env),
        None => make_env(shared),
    };
    if let Err(e) = made {
        failed(shared, tab, &e);
    }
}

fn failed(shared: &Shared, tab: TabId, e: &windows::core::Error) {
    let Some(v) = get(tab) else { return };
    let url = v.url.borrow().clone();
    v.set_loading(shared, false);
    shared.send(EngineEvent::LoadError { tab, url, code: e.code().0, text: format!("WebView2: {}", e.message()) });
}

fn make_env(shared: &Arc<Shared>) -> Result<()> {
    if ENV.with_borrow(|e| matches!(e, Env::Coming)) && shared.process.load(Ordering::SeqCst) == u32::MAX {
        return Ok(());
    }
    // Marks that it was asked for; the real number follows with the first page.
    shared.process.store(u32::MAX, Ordering::SeqCst);
    let options = CoreWebView2EnvironmentOptions::default();
    let extensions = shared.extensions.lock().unwrap_or_else(|e| e.into_inner()).is_some();
    // SAFETY: not shared with anyone yet.
    unsafe {
        options.set_language(shared.options.language.clone());
        options.set_are_browser_extensions_enabled(extensions);
    }
    let options: ICoreWebView2EnvironmentOptions = options.into();
    let folder = HSTRING::from(shared.options.folder.as_os_str());
    let s = shared.clone();
    let done = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |result, env| {
        s.process.store(0, Ordering::SeqCst);
        let env = result.and_then(|()| env.ok_or_else(|| E_FAIL.into()));
        let waiting = all().into_iter().filter(|v| v.page.borrow().is_none());
        match env {
            Ok(env) => {
                ENV.set(Env::Ready(env));
                waiting.for_each(|v| fill(&s, v.tab));
                forget_env(&s);
            }
            Err(e) => {
                ENV.set(Env::None);
                waiting.for_each(|v| failed(&s, v.tab, &e));
            }
        }
        Ok(())
    }));
    // SAFETY: valid pointers; the handler keeps itself alive.
    let asked = unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &folder, &options, &done) };
    if asked.is_err() {
        shared.process.store(0, Ordering::SeqCst);
        ENV.set(Env::None);
    }
    asked
}

/// Without a page there is no need for WebView2's processes: they end with it.
fn forget_env(shared: &Shared) {
    if VIEWS.with_borrow(|v| v.is_empty()) && ENV.with_borrow(|e| matches!(e, Env::Ready(_))) {
        ENV.set(Env::None);
        extensions::forget();
        shared.process.store(0, Ordering::SeqCst);
    }
}

fn make_page(shared: &Arc<Shared>, tab: TabId, env: &ICoreWebView2Environment) -> Result<()> {
    // One on its way goes to the newest address by itself.
    let Some(v) = get(tab).filter(|v| !v.making.replace(true)) else { return Ok(()) };
    let s = shared.clone();
    let done = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |result, controller| {
        let made = result.and_then(|()| controller.ok_or_else(|| E_FAIL.into()));
        let Some(v) = get(tab) else {
            // Closed in the meantime.
            if let Ok(c) = made {
                // SAFETY: a plain call.
                unsafe { c.Close()? };
            }
            forget_env(&s);
            return Ok(());
        };
        v.making.set(false);
        if let Err(e) = made.and_then(|c| dress(&s, &v, c)) {
            failed(&s, tab, &e);
        }
        Ok(())
    }));
    // SAFETY: valid pointers; the handler keeps itself alive.
    let asked = unsafe {
        env.cast::<ICoreWebView2Environment10>().and_then(|env| {
            let options = env.CreateCoreWebView2ControllerOptions()?;
            options.SetIsInPrivateModeEnabled(shared.options.private)?;
            env.CreateCoreWebView2ControllerWithOptions(v.host, &options, &done)
        })
    };
    if asked.is_err() {
        v.making.set(false);
    }
    asked
}

/// Catches up with what was asked of the page before it was there.
fn dress(shared: &Arc<Shared>, v: &Rc<View>, controller: ICoreWebView2Controller) -> Result<()> {
    // SAFETY: plain calls with valid pointers.
    unsafe {
        let page = controller.CoreWebView2()?;
        let mut process = 0;
        page.BrowserProcessId(&mut process)?;
        shared.process.store(process, Ordering::SeqCst);
        let settings = page.Settings()?;
        settings.SetIsStatusBarEnabled(false)?;
        // Aero zooms itself, see `WHEEL`.
        settings.SetIsZoomControlEnabled(false)?;
        // It asks before it keeps one. Off by default.
        settings.cast::<ICoreWebView2Settings4>()?.SetIsPasswordAutosaveEnabled(shared.is_main() && !shared.options.private)?;
        listen(shared, v.tab, &controller, &page)?;
        controller.SetZoomFactor(v.zoom.get())?;
        page.cast::<ICoreWebView2_8>()?.SetIsMuted(v.muted.get())?;
        controller.SetIsVisible(v.visible.get())?;
        v.page.replace(Some((controller, page.clone())));
        v.fit();
        if v.focus.take() {
            v.focus();
        }
        wipe_due(shared);
        let (s, tab) = (shared.clone(), v.tab);
        let of = page.clone();
        extensions::before(shared, &page, Box::new(move || {
            let Some(v) = get(tab) else { return };
            // Not inside the calls: `navigate` writes to the same cell.
            let url = v.url.borrow().clone();
            let Some(Popup { script, background }) = v.popup.clone() else { return navigate(&s, tab, url) };
            // Other scripts of ours do not run in the pages of extensions.
            cdp::call(&of, "Page.enable", &json!({}), |_| {});
            // The page may only be asked for once the script is known.
            let extension = url.split('/').nth(2).unwrap_or_default().to_string();
            let p = of.clone();
            cdp::call(&of, "Page.addScriptToEvaluateOnNewDocument", &json!({ "source": script }), move |_| {
                cdp::in_background(&p, &extension, background, move || navigate(&s, tab, url));
            });
        }));
        Ok(())
    }
}

/// `wheel.js` of the other engine, with another way to report.
const WHEEL: &str = concat!(
    include_str!("../../aero-engine/src/wheel.js"),
    "(turned => window.chrome?.webview?.postMessage('aero.wheel ' + turned));"
);

/// Of the other engine as well: the store's button asks Aero for the extension.
const STORE: &str = concat!(
    "if(self===top&&location.origin==='https://chromewebstore.google.com')",
    include_str!("../../aero-engine/src/store.js"),
    "(()=>window.chrome?.webview?.postMessage('aero.store'));"
);

/// `add` one handler that finds its view again by the tab.
macro_rules! on {
    ($shared:ident, $tab:ident, $source:expr, $add:ident, $handler:ident, |$s:ident, $v:ident, $args:pat_param| $body:block) => {{
        let $s = $shared.clone();
        let mut token = 0;
        $source.$add(
            &$handler::create(Box::new(move |_, $args| {
                let Some($v) = get($tab) else { return Ok(()) };
                $body
                #[allow(unreachable_code)]
                Ok(())
            })),
            &mut token,
        )?;
    }};
}

/// SAFETY: call on the thread the page was made on.
unsafe fn listen(shared: &Arc<Shared>, tab: TabId, controller: &ICoreWebView2Controller, page: &ICoreWebView2) -> Result<()> {
    // SAFETY: valid pointers throughout; the handlers only run on this thread.
    unsafe {
        on!(shared, tab, page, add_NavigationStarting, NavigationStartingEventHandler, |s, v, args| {
            let Some(args) = args else { return Ok(()) };
            let url = text(|p| args.Uri(p));
            v.bound.set(false);
            v.course.set(0);
            if v.retired.get() {
                return Ok(());
            }
            if let Some(danger) = s.filter().and_then(|f| f.danger(&url)) {
                args.SetCancel(true)?;
                let from = v.committed.get().then(|| v.source()).filter(|u| !u.is_empty());
                s.send(EngineEvent::Dangerous { tab, url, danger, from });
                return Ok(());
            }
            let sends_form = args.RequestHeaders().is_ok_and(|h| flag(|b| h.Contains(w!("Content-Type"), b)));
            let sites = s.sites.read().map(|l| l.clone()).unwrap_or_default();
            if changes_engine(&sites, true, &v.from.borrow(), &url, sends_form) {
                args.SetCancel(true)?;
                s.send(EngineEvent::ChangesEngine { tab, url });
                return Ok(());
            }
            let mut course = 0;
            args.NavigationId(&mut course)?;
            v.course.set(course);
            v.sending.set(sends_form);
            rules::prepare(&s, &v, &url, false, Box::new(|| {}));
            *v.from.borrow_mut() = url;
            v.set_loading(&s, true);
            s.send(EngineEvent::Progress { tab, done: 0.1 });
        });
        on!(shared, tab, page, add_FrameNavigationStarting, NavigationStartingEventHandler, |s, v, args| {
            let (Some(args), Some(filter)) = (args, s.filter()) else { return Ok(()) };
            let url = text(|p| args.Uri(p));
            if filter.should_block(&url, &v.source(), ResourceKind::Document) {
                args.SetCancel(true)?;
                v.count_blocked(&s);
            } else if filter.danger(&url).is_some() {
                args.SetCancel(true)?;
            } else {
                rules::prepare(&s, &v, &url, true, Box::new(|| {}));
            }
        });
        on!(shared, tab, page, add_SourceChanged, SourceChangedEventHandler, |s, v, _args| {
            if !v.retired.get() {
                let url = v.source();
                *v.from.borrow_mut() = url.clone();
                s.send(EngineEvent::AddressChanged { tab, url });
            }
        });
        on!(shared, tab, page, add_ContentLoading, ContentLoadingEventHandler, |s, v, args| {
            v.blocked.set(0);
            v.document.set(v.document.get() + 1);
            v.world.set(None);
            v.capturing.set(false);
            v.find.take();
            permission::drop_asks(&s, tab);
            v.blank.set(args.is_some_and(|a| flag(|b| a.IsErrorPage(b))));
            if v.retired.get() || v.blank.get() {
                return Ok(());
            }
            v.committed.set(true);
            v.sent.set(v.sending.get());
            v.trouble.take();
            s.send(EngineEvent::LoadStart { tab });
            s.send(EngineEvent::Progress { tab, done: 0.4 });
        });
        let page2: ICoreWebView2_2 = page.cast()?;
        on!(shared, tab, page2, add_DOMContentLoaded, DOMContentLoadedEventHandler, |s, _v, _args| {
            s.send(EngineEvent::Progress { tab, done: 0.8 });
        });
        on!(shared, tab, page, add_NavigationCompleted, NavigationCompletedEventHandler, |s, v, args| {
            let Some(args) = args else { return Ok(()) };
            let (mut why, mut status, mut course) = (COREWEBVIEW2_WEB_ERROR_STATUS::default(), 0, 0);
            args.WebErrorStatus(&mut why)?;
            args.NavigationId(&mut course)?;
            let broken_off = why == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED || why == COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED;
            let now = v.course.get();
            if broken_off && (v.bound.get() || (now != 0 && now != course)) {
                // Another one has taken its place.
                return Ok(());
            }
            if v.retired.get() {
                return Ok(());
            }
            args.cast::<ICoreWebView2NavigationCompletedEventArgs2>()?.HttpStatusCode(&mut status)?;
            let fine = flag(|b| args.IsSuccess(b)) || (status >= 400 && !v.blank.get());
            if !fine && !broken_off {
                // Before the end of loading, with which the shell writes a visit down.
                let (url, text) = (v.from.borrow().clone(), if status >= 400 { format!("HTTP {status}") } else { reason(why).into() });
                let vague = text == VAGUE;
                v.failed(&s, EngineEvent::LoadError { tab, url, code: why.0, text });
                if vague {
                    name_trouble(&s, &v);
                }
            }
            let failed = broken_off && now != 0 && v.still_failed(&s);
            v.set_loading(&s, false);
            s.send(EngineEvent::Blocked { tab, count: v.blocked.get() });
            if fine {
                // Also for a page taken out of memory as it was, which loads no content.
                v.sent.set(v.sending.get());
                s.send(EngineEvent::LoadEnd { tab, http_status: status });
                if let y @ 1.. = v.scroll.take() {
                    v.run(&format!("({SCROLL})({y})"));
                }
                if v.popup.is_none() {
                    world::look(&s, &v);
                }
            } else if broken_off && now != 0 && !failed {
                v.still_here(&s);
            }
        });
        on!(shared, tab, page, add_HistoryChanged, HistoryChangedEventHandler, |s, v, _args| {
            v.report_loading(&s);
        });
        on!(shared, tab, page, add_DocumentTitleChanged, DocumentTitleChangedEventHandler, |s, v, _args| {
            if let Some(p) = v.page().filter(|_| !v.retired.get()) {
                s.send(EngineEvent::TitleChanged { tab, title: text(|t| p.DocumentTitle(t)) });
            }
        });
        on!(shared, tab, page, add_NewWindowRequested, NewWindowRequestedEventHandler, |s, v, args| {
            let Some(args) = args else { return Ok(()) };
            let url = text(|p| args.Uri(p));
            let size = args.WindowFeatures().ok().filter(|f| flag(|b| f.HasSize(b))).and_then(|f| {
                let (mut w, mut h) = (0, 0);
                (f.Width(&mut w).is_ok() && f.Height(&mut h).is_ok()).then_some((w as i32, h as i32))
            });
            let kind = classify_popup(PopupRequest {
                user_gesture: flag(|b| args.IsUserInitiated(b)),
                disposition: Disposition::NewForegroundTab,
                size,
                blank: url.is_empty() || url == "about:blank",
            });
            let dangerous = s.filter().and_then(|f| f.danger(&url)).is_some();
            // WebView2 opens its own small window, which stays connected to this page, as
            // signing in needs it.
            if !dangerous && matches!(kind, PopupKind::Window { .. }) {
                return Ok(());
            }
            args.SetHandled(true)?;
            let kind = if dangerous { PopupKind::Tab { foreground: true } } else { kind };
            if kind != (PopupKind::Tab { foreground: true }) || v.link.borrow().as_ref().is_some_and(|(of, ..)| *of == url) {
                open_link(&s, tab, url, kind);
                return Ok(());
            }
            // How it was clicked is told apart from this, and may come after it. Frames of
            // other sites do not say it at all.
            let s = s.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(60));
                s.jobs.post(move |s| open_link(s, tab, url, kind));
            });
        });
        cdp::on(page, "Page.frameRequestedNavigation", move |said| {
            if let (Some(v), "newTab", Some(url)) = (get(tab), said["disposition"].as_str().unwrap_or_default(), said["url"].as_str()) {
                *v.link.borrow_mut() = Some((url.to_string(), true, Instant::now()));
            }
        })?;
        cdp::on(page, "Page.windowOpen", move |said| {
            if let (Some(v), Some(url)) = (get(tab), said["url"].as_str()) {
                *v.link.borrow_mut() = Some((url.to_string(), false, Instant::now()));
            }
        })?;
        cdp::on(page, "Page.javascriptDialogOpening", move |said| {
            if let Some(v) = get(tab).filter(|_| said["type"] == "beforeunload") {
                v.asks.set(true);
            }
        })?;
        let s = shared.clone();
        cdp::on(page, "Page.javascriptDialogClosed", move |said| {
            let Some(v) = get(tab).filter(|v| v.asks.replace(false)) else { return };
            if said["result"] == false {
                // The user stays; WebView2 says nothing of it.
                v.bound.set(false);
                v.closing.set(v.closing.get() + 1);
                v.set_loading(&s, false);
                v.still_here(&s);
            }
        })?;
        cdp::call(page, "Page.enable", &json!({}), |_| {});
        on!(shared, tab, page, add_WindowCloseRequested, WindowCloseRequestedEventHandler, |s, _v, _args| {
            // Not from within its own report.
            s.jobs.post(move |s| close(s, tab, false));
        });
        on!(shared, tab, page, add_ContainsFullScreenElementChanged, ContainsFullScreenElementChangedEventHandler, |s, v, _args| {
            if let Some(p) = v.page() {
                s.send(EngineEvent::Fullscreen { tab, on: flag(|b| p.ContainsFullScreenElement(b)) });
            }
        });
        on!(shared, tab, page, add_ProcessFailed, ProcessFailedEventHandler, |s, v, args| {
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            if let Some(a) = args {
                a.ProcessFailedKind(&mut kind)?;
            }
            match kind {
                COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => {
                    // Every page of it is dead; `navigate` makes a new one.
                    v.page.take();
                    ENV.set(Env::None);
                    extensions::forget();
                    s.process.store(0, Ordering::SeqCst);
                    s.send(EngineEvent::Crashed { tab });
                }
                COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => s.send(EngineEvent::Crashed { tab }),
                _ => {}
            }
        });
        on!(shared, tab, page, add_PermissionRequested, PermissionRequestedEventHandler, |s, _v, args| {
            if let Some(args) = args {
                permission::requested(&s, tab, args)?;
            }
        });
        on!(shared, tab, page, add_WebMessageReceived, WebMessageReceivedEventHandler, |s, v, args| {
            // Any page can say these: it gets another size, or learns which selectors are
            // hidden. The others are only heard from where they belong.
            let said = args.map(|a| text(|p| a.TryGetWebMessageAsString(p))).unwrap_or_default();
            if let Some(question) = said.strip_prefix("aero.hide ") {
                rules::asked(&s, &v, question);
                return Ok(());
            }
            if said == "aero.store" && v.source().starts_with("https://chromewebstore.google.com/") {
                s.send(EngineEvent::StoreButton { tab });
                return Ok(());
            }
            let size = said.strip_prefix("aero-popup ").filter(|_| v.popup.is_some()).and_then(|m| m.split_once('x'));
            if let Some((Ok(w), Ok(h))) = size.map(|(w, h)| (w.parse(), h.parse())) {
                s.send(EngineEvent::ExtensionPopupSize { tab, w, h });
                return Ok(());
            }
            let Some(turned) = said.strip_prefix("aero.wheel ").and_then(|t| t.parse::<f64>().ok()) else { return Ok(()) };
            let scale = GetDpiForWindow(v.host).max(96) as f64 / 96.0;
            let steps = v.wheel.borrow_mut().turn(turned / (WHEEL_DELTA as f64 * scale));
            let z = if steps > 0 { Zoom::In } else { Zoom::Out };
            for _ in 0..steps.abs() {
                s.send(EngineEvent::Shortcut { tab, key: Shortcut::Zoom(z) });
            }
        });
        page.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(WHEEL), None)?;
        page.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(STORE), None)?;
        world::listen(shared, tab, page)?;
        menu::listen(shared, tab, page)?;
        if shared.extensions.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
            extensions::watch_windows(shared, page)?;
        }
        for kind in [
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING,
        ] {
            page.AddWebResourceRequestedFilter(w!("*"), kind)?;
        }
        on!(shared, tab, page, add_WebResourceRequested, WebResourceRequestedEventHandler, |s, v, args| {
            let (Some(args), Some(filter)) = (args, s.filter()) else { return Ok(()) };
            let mut kind = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
            args.ResourceContext(&mut kind)?;
            let kind = match kind {
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => ResourceKind::Script,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => ResourceKind::Image,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => ResourceKind::Xhr,
                _ => ResourceKind::Other,
            };
            let request = args.Request()?;
            let url = text(|p| request.Uri(p));
            if !filter.should_block(&url, &v.source(), kind) {
                return Ok(());
            }
            if let Some(env) = env() {
                args.SetResponse(&env.CreateWebResourceResponse(None, 403, w!("Blocked"), w!(""))?)?;
                v.count_blocked(&s);
            }
        });
        let page4: ICoreWebView2_4 = page.cast()?;
        on!(shared, tab, page4, add_DownloadStarting, DownloadStartingEventHandler, |s, v, args| {
            let Some(args) = args else { return Ok(()) };
            download::starting(&s, tab, &args)?;
            if !v.committed.get() && v.trouble.borrow().is_none() {
                // The tab was opened by a link that turned out to be a file.
                s.jobs.post(move |s| close(s, tab, false));
            }
        });
        let page9: ICoreWebView2_9 = page.cast()?;
        on!(shared, tab, page9, add_IsDefaultDownloadDialogOpenChanged, IsDefaultDownloadDialogOpenChangedEventHandler, |_s, v, _args| {
            if let Some(p) = v.page() {
                download::dialog_changed(tab, &p.cast()?);
            }
        });
        let page8: ICoreWebView2_8 = page.cast()?;
        on!(shared, tab, page8, add_IsDocumentPlayingAudioChanged, IsDocumentPlayingAudioChangedEventHandler, |s, v, _args| {
            s.send(EngineEvent::Sound { tab, on: v.sounds() });
        });
        let page15: ICoreWebView2_15 = page.cast()?;
        on!(shared, tab, page15, add_FaviconChanged, FaviconChangedEventHandler, |s, v, _args| {
            let Some(p) = v.page().and_then(|p| p.cast::<ICoreWebView2_15>().ok()) else { return Ok(()) };
            if text(|t| p.FaviconUri(t)).is_empty() {
                return Ok(());
            }
            let (of, s) = (v.source(), s.clone());
            icons::look(&s, tab, &p.cast()?, of.clone());
            let done = GetFaviconCompletedHandler::create(Box::new(move |result, stream| {
                result?;
                if let Some((w, h, rgba)) = stream.and_then(|s| picture(&s)) {
                    s.send(EngineEvent::Favicon { tab, page: of, w, h, rgba });
                }
                Ok(())
            }));
            p.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &done)?;
        });
        on!(shared, tab, controller, add_AcceleratorKeyPressed, AcceleratorKeyPressedEventHandler, |s, _v, args| {
            if let Some(args) = args {
                keys::pressed(&s, tab, &args)?;
            }
        });
        on!(shared, tab, controller, add_GotFocus, FocusChangedEventHandler, |s, _v, _args| {
            s.send(EngineEvent::PageFocused { tab });
        });
    }
    Ok(())
}

/// Reads a PNG of up to a megabyte.
fn picture(stream: &IStream) -> Option<(u32, u32, Vec<u8>)> {
    let mut png = Vec::new();
    let mut part = [0u8; 8192];
    loop {
        let mut read = 0;
        // SAFETY: the buffer is as long as said.
        unsafe { stream.Read(part.as_mut_ptr().cast(), part.len() as u32, Some(&mut read)) }.ok().ok()?;
        if read == 0 {
            break;
        }
        png.extend_from_slice(&part[..read as usize]);
        if png.len() > 1 << 20 {
            return None;
        }
    }
    let icon = image::load_from_memory_with_format(&png, image::ImageFormat::Png).ok()?.to_rgba8();
    let small = icon.width() <= 256 && icon.height() <= 256;
    small.then(|| (icon.width(), icon.height(), icon.into_raw()))
}

/// In the words Chromium uses, which the shell shows small below its own.
fn reason(why: COREWEBVIEW2_WEB_ERROR_STATUS) -> &'static str {
    match why {
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => "ERR_NAME_NOT_RESOLVED",
        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => "ERR_TIMED_OUT",
        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT => "ERR_CONNECTION_REFUSED",
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET => "ERR_CONNECTION_RESET",
        COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => "ERR_INTERNET_DISCONNECTED",
        COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED => "ERR_TOO_MANY_REDIRECTS",
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT => "ERR_CERT_COMMON_NAME_INVALID",
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED => "ERR_CERT_DATE_INVALID",
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED => "ERR_CERT_REVOKED",
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID => "ERR_CERT_INVALID",
        COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE => "ERR_CONNECTION_REFUSED",
        COREWEBVIEW2_WEB_ERROR_STATUS_ERROR_HTTP_INVALID_SERVER_RESPONSE => "ERR_EMPTY_RESPONSE",
        _ => VAGUE,
    }
}

/// Said where WebView2 knows no reason.
const VAGUE: &str = "ERR_FAILED";

/// WebView2 often leaves the reason out, though its own page, which lies
/// hidden under Aero's, names it.
fn name_trouble(shared: &Arc<Shared>, v: &View) {
    let (Some(page), s, tab, course) = (v.page(), shared.clone(), v.tab, v.course.get()) else { return };
    let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, said| {
        let name = said.trim_matches('"');
        let Some(v) = get(tab).filter(|v| v.blank.get() && v.course.get() == course && name.starts_with("ERR_")) else { return Ok(()) };
        let old = v.trouble.borrow().clone();
        if let Some(EngineEvent::LoadError { url, code, .. }) = old {
            v.failed(&s, EngineEvent::LoadError { tab, url, code, text: name.into() });
        }
        Ok(())
    }));
    let look = w!("(document.body?.innerText.match(/ERR_[A-Z_]+/) ?? [''])[0]");
    // SAFETY: valid pointers.
    let _ = unsafe { page.ExecuteScript(look, &done) };
}

impl View {
    pub fn page(&self) -> Option<ICoreWebView2> {
        self.page.borrow().as_ref().map(|(_, p)| p.clone())
    }

    fn controller(&self) -> Option<ICoreWebView2Controller> {
        self.page.borrow().as_ref().map(|(c, _)| c.clone())
    }

    pub fn source(&self) -> String {
        // SAFETY: a valid pointer.
        self.page().map(|p| text(|t| unsafe { p.Source(t) })).unwrap_or_default()
    }

    fn sounds(&self) -> bool {
        let page = self.page().and_then(|p| p.cast::<ICoreWebView2_8>().ok());
        // SAFETY: a valid pointer.
        page.is_some_and(|p| flag(|b| unsafe { p.IsDocumentPlayingAudio(b) }))
    }

    fn set_loading(&self, shared: &Shared, on: bool) {
        self.loading.set(on);
        self.report_loading(shared);
    }

    /// The shell shows an address as soon as the user goes there. The page did not.
    fn failed(&self, shared: &Shared, what: EngineEvent) {
        *self.trouble.borrow_mut() = Some(what.clone());
        shared.send(what);
    }

    /// What is still here is a page that could not be opened.
    fn still_failed(&self, shared: &Shared) -> bool {
        let old = self.trouble.borrow().clone().filter(|_| self.blank.get() && !self.retired.get());
        let Some(e) = old else { return false };
        if let EngineEvent::LoadError { url, .. } = &e {
            *self.from.borrow_mut() = url.clone();
            shared.send(EngineEvent::AddressChanged { tab: self.tab, url: url.clone() });
        }
        shared.send(e);
        true
    }

    fn still_here(&self, shared: &Shared) {
        if self.still_failed(shared) {
            return;
        }
        let url = self.source();
        if self.committed.get() && !self.retired.get() && !url.is_empty() {
            *self.from.borrow_mut() = url.clone();
            shared.send(EngineEvent::AddressChanged { tab: self.tab, url });
        }
    }

    fn report_loading(&self, shared: &Shared) {
        if self.retired.get() {
            return;
        }
        let page = self.page();
        let can = |back: bool| {
            page.as_ref().is_some_and(|p| flag(|b| unsafe { if back { p.CanGoBack(b) } else { p.CanGoForward(b) } }))
        };
        let (can_back, can_forward) = (can(true), can(false));
        shared.send(EngineEvent::LoadingState { tab: self.tab, loading: self.loading.get(), can_back, can_forward });
    }

    /// As in the other engine, the shell hears at most four times a second.
    fn count_blocked(&self, shared: &Shared) {
        self.blocked.set(self.blocked.get() + 1);
        if self.reported.get().is_none_or(|t| t.elapsed() > Duration::from_millis(250)) {
            self.reported.set(Some(Instant::now()));
            shared.send(EngineEvent::Blocked { tab: self.tab, count: self.blocked.get() });
        }
    }

    pub fn set_parent(&self, parent: isize) {
        // SAFETY: a stale handle only makes the calls fail.
        unsafe {
            let _ = ShowWindow(self.host, SW_HIDE);
            let _ = SetParent(self.host, Some(HWND(parent as _)));
            if self.visible.get() {
                let _ = ShowWindow(self.host, SW_SHOWNA);
            }
        }
        self.moved();
    }

    pub fn set_bounds(&self, r: PhysRect) {
        self.bounds.set(r);
        // SAFETY: our own window.
        let _ = unsafe { SetWindowPos(self.host, None, r.x, r.y, r.w, r.h, SWP_NOZORDER | SWP_NOACTIVATE) };
        self.fit();
    }

    fn fit(&self) {
        let r = self.bounds.get();
        if let Some(c) = self.controller() {
            // SAFETY: a plain call.
            let _ = unsafe { c.SetBounds(RECT { left: 0, top: 0, right: r.w, bottom: r.h }) };
        }
        self.moved();
    }

    /// Lists and menus of a page open where it believes to be.
    fn moved(&self) {
        let mut r = RECT::default();
        // SAFETY: a valid pointer.
        let known = unsafe { GetWindowRect(self.host, &mut r) }.is_ok();
        if known && self.place.replace((r.left, r.top)) != (r.left, r.top)
            && let Some(c) = self.controller()
        {
            // SAFETY: a plain call.
            let _ = unsafe { c.NotifyParentWindowPositionChanged() };
        }
    }

    pub fn set_visible(&self, on: bool) {
        self.visible.set(on);
        // SAFETY: our own window and page.
        unsafe {
            if let Some(c) = self.controller() {
                let _ = c.SetIsVisible(on);
            }
            if on {
                let _ = SetWindowPos(self.host, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
            }
            let _ = ShowWindow(self.host, if on { SW_SHOWNA } else { SW_HIDE });
        }
    }

    pub fn set_shape(&self, s: ViewShape) {
        // Region edges are exclusive, hence the + 1.
        // SAFETY: Windows owns the region after a successful SetWindowRgn.
        unsafe {
            let region = CreateRoundRectRgn(0, 0, s.w + 1, s.h + 1, 2 * s.radius, 2 * s.radius);
            if let Some((r, radius)) = s.hole {
                let cut = CreateRoundRectRgn(r.x, r.y, r.x + r.w + 1, r.y + r.h + 1, 2 * radius, 2 * radius);
                CombineRgn(Some(region), Some(region), Some(cut), RGN_DIFF);
                let _ = DeleteObject(HGDIOBJ(cut.0));
            }
            if SetWindowRgn(self.host, Some(region), true) == 0 {
                let _ = DeleteObject(HGDIOBJ(region.0));
            }
        }
    }

    pub fn set_zoom(&self, level: f64) {
        let factor = 1.2f64.powf(level);
        self.zoom.set(factor);
        if let Some(c) = self.controller() {
            // SAFETY: a plain call.
            let _ = unsafe { c.SetZoomFactor(factor) };
        }
    }

    pub fn set_muted(&self, on: bool) {
        self.muted.set(on);
        if let Some(p) = self.page().and_then(|p| p.cast::<ICoreWebView2_8>().ok()) {
            // SAFETY: a plain call.
            let _ = unsafe { p.SetIsMuted(on) };
        }
    }

    pub fn focus(&self) {
        let Some(c) = self.controller() else {
            self.focus.set(true);
            return;
        };
        // SAFETY: plain calls.
        unsafe {
            if !IsChild(self.host, GetFocus()).as_bool() {
                let _ = c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }
        }
    }

    pub fn go(&self, forward: bool) {
        if let Some(p) = self.page() {
            // SAFETY: plain calls.
            let _ = unsafe { if forward { p.GoForward() } else { p.GoBack() } };
        }
    }

    pub fn reload(&self, fresh: bool) {
        if fresh {
            self.call("Page.reload", r#"{"ignoreCache":true}"#);
        } else if let Some(p) = self.page() {
            // SAFETY: a plain call.
            let _ = unsafe { p.Reload() };
        }
    }

    pub fn stop(&self) {
        if let Some(p) = self.page() {
            // SAFETY: a plain call.
            let _ = unsafe { p.Stop() };
        }
    }

    /// Asks Chromium directly, as its developer tools do.
    fn call(&self, method: &str, params: &str) {
        if let Some(p) = self.page() {
            // SAFETY: the texts outlive the call.
            let _ = unsafe { p.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(params), None) };
        }
    }

    fn run(&self, script: &str) {
        if let Some(p) = self.page() {
            // SAFETY: the text outlives the call.
            let _ = unsafe { p.ExecuteScript(&HSTRING::from(script), None) };
        }
    }

    pub fn exit_fullscreen(&self) {
        self.run("document.fullscreenElement && document.exitFullscreen()");
    }

    pub fn print(&self) {
        if let Some(p) = self.page().and_then(|p| p.cast::<ICoreWebView2_16>().ok()) {
            // SAFETY: a plain call.
            let _ = unsafe { p.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER) };
        }
    }

    pub fn open_dev_tools(&self) {
        if let Some(p) = self.page() {
            // SAFETY: a plain call.
            let _ = unsafe { p.OpenDevToolsWindow() };
        }
    }

    pub fn stop_find(&self) {
        if let Some(f) = self.find.take() {
            // SAFETY: a plain call.
            let _ = unsafe { f.Stop() };
        }
    }

    /// Cookies and what the page has stored, then the page anew.
    pub fn clear_site(&self) {
        let url = self.source();
        let Some(origin) = aero_core::permission::origin_of(&url) else { return };
        let Some(page) = self.page().and_then(|p| p.cast::<ICoreWebView2_2>().ok()) else { return };
        let tab = self.tab;
        // SAFETY: valid pointers; the handler runs on this thread.
        unsafe {
            let Ok(cookies) = page.CookieManager() else { return };
            let all = cookies.clone();
            let done = GetCookiesCompletedHandler::create(Box::new(move |result, list| {
                result?;
                if let Some(list) = list {
                    let mut count = 0;
                    list.Count(&mut count)?;
                    for i in 0..count {
                        all.DeleteCookie(&list.GetValueAtIndex(i)?)?;
                    }
                }
                if let Some(v) = get(tab) {
                    // An origin has neither quotes nor backslashes.
                    v.call("Storage.clearDataForOrigin", &format!(r#"{{"origin":"{origin}","storageTypes":"all"}}"#));
                    v.reload(true);
                }
                Ok(())
            }));
            let _ = cookies.GetCookies(&HSTRING::from(url), &done);
        }
    }
}

/// So long a page waits for its rules. WebView2 only says that it has them once the page
/// there now answers: a busy one takes seconds, one that hangs never does.
const PATIENCE: Duration = Duration::from_millis(150);

/// Off to where `navigate` sent it, unless it has left, was sent elsewhere or closed.
fn leave(shared: &Arc<Shared>, tab: TabId, way: u32) {
    let Some(v) = get(tab).filter(|v| v.way.get() == way) else { return };
    v.way.set(way + 1);
    // Its processes died meanwhile: the new page goes there by itself.
    let Some(page) = v.page() else { return fill(shared, tab) };
    let url = v.url.borrow().clone();
    v.bound.set(true);
    // SAFETY: the text outlives the call.
    if let Err(e) = unsafe { page.Navigate(&HSTRING::from(url)) } {
        failed(shared, tab, &e);
    }
}

/// Also brings back a page whose processes have died.
pub fn navigate(shared: &Arc<Shared>, tab: TabId, url: String) {
    let Some(v) = get(tab) else { return };
    *v.url.borrow_mut() = url.clone();
    let way = v.way.get() + 1;
    v.way.set(way);
    match v.page() {
        Some(_) => {
            let s = shared.clone();
            rules::prepare(shared, &v, &url, false, Box::new(move || leave(&s, tab, way)));
            if v.way.get() == way {
                let s = shared.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(PATIENCE);
                    s.jobs.post(move |s| leave(s, tab, way));
                });
            }
        }
        None => fill(shared, tab),
    }
}

/// So long a page has to say whether it wants to ask before it is closed.
const LAST_WORD: Duration = Duration::from_millis(700);

/// Closes a tab for the user, unless its page asks and the user stays.
pub fn ask_to_close(shared: &Arc<Shared>, tab: TabId) {
    let Some(v) = get(tab) else { return };
    // A page out of sight could not show its question.
    if v.page().is_none() || !v.committed.get() || !v.visible.get() || v.popup.is_some() || v.asks.get() {
        return close(shared, tab, false);
    }
    let turn = v.closing.get() + 1;
    v.closing.set(turn);
    // Ends in `WindowCloseRequested`.
    v.call("Page.close", "{}");
    let s = shared.clone();
    std::thread::spawn(move || {
        std::thread::sleep(LAST_WORD);
        s.jobs.post(move |s| {
            if get(tab).is_some_and(|v| v.closing.get() == turn && !v.asks.get()) {
                close(s, tab, false);
            }
        });
    });
}

pub fn close(shared: &Arc<Shared>, tab: TabId, slept: bool) {
    let Some(v) = get(tab) else { return };
    let ended = if slept { EngineEvent::Slept { tab } } else { EngineEvent::Closed { tab } };
    if v.downloads.get() > 0 {
        if !v.retired.replace(true) {
            // The page goes, its engine stays: closing it ends its downloads.
            v.set_visible(false);
            v.set_muted(true);
            // SAFETY: our own window; its parent may go before the download is done.
            let _ = unsafe { SetParent(v.host, None) };
            navigate(shared, tab, "about:blank".into());
            shared.send(ended);
        }
        return;
    }
    let told = v.retired.get();
    release(shared, tab);
    if !told {
        shared.send(ended);
    }
}

fn release(shared: &Arc<Shared>, tab: TabId) {
    let Some(v) = VIEWS.with_borrow_mut(|v| v.remove(&tab)) else { return };
    permission::drop_asks(shared, tab);
    v.stop_find();
    // SAFETY: our own window and page.
    unsafe {
        let _ = ShowWindow(v.host, SW_HIDE);
        if let Some((c, _)) = v.page.take() {
            let _ = c.Close();
        }
        let _ = DestroyWindow(v.host);
    }
    shared.live.fetch_sub(1, Ordering::SeqCst);
    forget_env(shared);
}

/// Aero ends: downloads do not hold it up.
pub fn close_all(shared: &Arc<Shared>) {
    for v in all() {
        release(shared, v.tab);
        if !v.retired.get() {
            shared.send(EngineEvent::Closed { tab: v.tab });
        }
    }
}

pub fn download_ended(shared: &Arc<Shared>, tab: TabId) {
    if get(tab).is_some_and(|v| v.retired.get() && v.downloads.get() == 0) {
        // Not from within the report of its own download.
        shared.jobs.post(move |s| close(s, tab, false));
    }
}

/// Goes down to where the user was. What comes in late makes the page longer, so it tries
/// for a while, unless the user moves.
const SCROLL: &str = "y => { let moved = false; const end = Date.now() + 4000; \
    for (const t of ['wheel', 'keydown', 'pointerdown']) addEventListener(t, () => moved = true, { once: true, capture: true, passive: true }); \
    (function go() { if (moved) return; scrollTo({ top: y, behavior: 'instant' }); if (scrollY < y - 2 && Date.now() < end) setTimeout(go, 200) })() }";

/// Lets the tab sleep once it is known what lies behind its page.
fn rest(shared: &Arc<Shared>, tab: TabId, scroll: i32) {
    let Some(page) = get(tab).and_then(|v| v.page()) else { return close(shared, tab, true) };
    let s = shared.clone();
    cdp::call(&page, "Page.getNavigationHistory", &serde_json::json!({}), move |said| {
        let now = said["currentIndex"].as_u64().unwrap_or(0) as usize;
        let past = said["entries"].as_array().into_iter().flatten().take(now);
        let past = past.filter_map(|e| e["url"].as_str()).filter(|u| u.starts_with("http")).map(String::from).collect();
        s.send(EngineEvent::Rests { tab, past, scroll });
        s.jobs.post(move |s| close(s, tab, true));
    });
}

/// Opens what a page asked for: behind it if the user clicked with the middle button or
/// with Ctrl, in front if the page itself wanted a new tab.
fn open_link(shared: &Shared, tab: TabId, url: String, kind: PopupKind) {
    let said = get(tab).and_then(|v| v.link.take()).filter(|(of, _, at)| *of == url && at.elapsed() < Duration::from_secs(2));
    let behind = said.is_some_and(|(_, behind, _)| behind) || keys::clicked_behind();
    let kind = match kind {
        PopupKind::Tab { foreground: true } => PopupKind::Tab { foreground: !behind || keys::wants_front() },
        other => other,
    };
    shared.send(EngineEvent::OpenRequested { opener: tab, url, kind });
}

/// Text the user has begun to write.
const WRITTEN: &str = "(() => { try { return [...document.querySelectorAll('textarea,input,[contenteditable=\"true\"],[contenteditable=\"\"]')].some(e => \
    e.isContentEditable ? e.textContent.trim() !== '' : /^(textarea|text|search|email|url|tel|number)$/.test(e.type) && e.value !== e.defaultValue) } catch { return false } })()";

pub fn sleep(shared: &Arc<Shared>, tab: TabId, asked: bool) {
    let Some(v) = get(tab) else { return };
    let busy = match () {
        _ if v.capturing.get() => Some(Busy::Call),
        _ if v.downloads.get() > 0 => Some(Busy::Download),
        _ if !asked && v.sounds() => Some(Busy::Sound),
        _ => None,
    };
    if let Some(why) = busy {
        if asked {
            shared.send(EngineEvent::StaysAwake { tab, why });
        }
        return;
    }
    let Some(page) = v.page() else {
        close(shared, tab, true);
        return;
    };
    let s = shared.clone();
    let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, said| {
        if said == "true" {
            if asked {
                s.send(EngineEvent::StaysAwake { tab, why: Busy::Text });
            }
        } else if asked || get(tab).is_some_and(|v| !v.visible.get()) {
            let scroll = said.parse().unwrap_or(0);
            s.jobs.post(move |s| rest(s, tab, scroll));
        }
        Ok(())
    }));
    // SAFETY: the text outlives the call.
    let _ = unsafe { page.ExecuteScript(&HSTRING::from(format!("{WRITTEN} || Math.round(scrollY)")), &done) };
}

pub fn find(shared: &Arc<Shared>, tab: TabId, what: &str, forward: bool, next: bool) {
    let Some(v) = get(tab) else { return };
    let running = v.find.borrow().clone();
    if let Some(f) = running.filter(|_| next) {
        // SAFETY: plain calls.
        let _ = unsafe { if forward { f.FindNext() } else { f.FindPrevious() } };
        return;
    }
    v.stop_find();
    if let Err(e) = start_find(shared, &v, what) {
        eprintln!("webview: find: {e}");
    }
}

fn start_find(shared: &Arc<Shared>, v: &View, what: &str) -> Result<()> {
    let (Some(env), Some(page)) = (env(), v.page()) else { return Ok(()) };
    let tab = v.tab;
    // SAFETY: valid pointers; the handlers run on this thread.
    unsafe {
        let options = env.cast::<ICoreWebView2Environment15>()?.CreateFindOptions()?;
        options.SetFindTerm(&HSTRING::from(what))?;
        options.SetShouldHighlightAllMatches(true)?;
        options.SetSuppressDefaultFindDialog(true)?;
        let find = page.cast::<ICoreWebView2_28>()?.Find()?;
        *v.find.borrow_mut() = Some(find.clone());
        let mut token = 0;
        let s = shared.clone();
        find.add_MatchCountChanged(&FindMatchCountChangedEventHandler::create(Box::new(move |_, _| { found(&s, tab); Ok(()) })), &mut token)?;
        let s = shared.clone();
        find.add_ActiveMatchIndexChanged(&FindActiveMatchIndexChangedEventHandler::create(Box::new(move |_, _| { found(&s, tab); Ok(()) })), &mut token)?;
        let s = shared.clone();
        find.Start(&options, &FindStartCompletedHandler::create(Box::new(move |_| { found(&s, tab); Ok(()) })))
    }
}

/// WebView2 goes to the first match by itself, so there always is one.
fn found(shared: &Shared, tab: TabId) {
    let Some(find) = get(tab).and_then(|v| v.find.borrow().clone()) else { return };
    let (mut count, mut active) = (0, 0);
    // SAFETY: valid pointers.
    unsafe {
        let _ = find.MatchCount(&mut count);
        let _ = find.ActiveMatchIndex(&mut active);
    }
    let count = count.max(0) as u32;
    let active = (active.max(1) as u32).min(count);
    shared.send(EngineEvent::FindResult { tab, count, active, done: true });
}

/// Every page shares one profile: one of them empties it, then all load anew.
pub fn wipe() {
    // SAFETY: valid pointers; the handler runs on this thread.
    let asked = all().iter().filter_map(|v| v.page()).any(|p| unsafe {
        let done = ClearBrowsingDataCompletedHandler::create(Box::new(|result| {
            all().iter().for_each(|v| v.reload(true));
            result
        }));
        p.cast::<ICoreWebView2_13>()
            .and_then(|p| p.Profile())
            .and_then(|p| p.cast::<ICoreWebView2Profile2>())
            .and_then(|p| p.ClearBrowsingDataAll(&done))
            .is_ok()
    });
    if !asked {
        eprintln!("webview: its data could not be deleted");
    }
}

/// Deletes what the sites have stored and the passwords, whichever is due.
pub fn wipe_due(shared: &Arc<Shared>) {
    let sites = COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE
        | COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE
        | COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY
        | COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY;
    wipe_kinds(shared.wipe_mark(), sites, true);
    wipe_kinds(shared.passwords_mark(), COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE, false);
}

fn wipe_kinds(mark: PathBuf, kinds: COREWEBVIEW2_BROWSING_DATA_KINDS, reload: bool) {
    let Some(page) = any_page().filter(|_| mark.exists()) else { return };
    let done = ClearBrowsingDataCompletedHandler::create(Box::new(move |result| {
        result?;
        let _ = std::fs::remove_file(&mark);
        all().iter().filter(|v| reload && v.committed.get()).for_each(|v| v.reload(true));
        Ok(())
    }));
    // SAFETY: valid pointers; the handler runs on this thread.
    let asked = unsafe {
        page.cast::<ICoreWebView2_13>()
            .and_then(|p| p.Profile())
            .and_then(|p| p.cast::<ICoreWebView2Profile2>())
            .and_then(|p| p.ClearBrowsingData(kinds, &done))
    };
    if let Err(e) = asked {
        eprintln!("webview: its data could not be deleted: {e}");
    }
}

/// Every so often: tells the pages when Aero's window was moved.
pub fn followed() {
    all().iter().filter(|v| v.visible.get()).for_each(|v| v.moved());
}
