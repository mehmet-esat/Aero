//! CEF process bootstrap, initialization, shutdown and the `Engine` commands.

use crate::client::{AeroClient, Pending, Shared};
use crate::page_use::{AeroRenderer, sleep_if_unused};
use crate::ui_task::on_ui;
use aero_core::compat::CompatSites;
use aero_core::engine::{Engine, EngineEvent, PermissionAnswer, ViewShape, WantedExtension};
use aero_core::filter::RequestFilter;
use aero_core::geometry::PhysRect;
use aero_core::ids::TabId;
use aero_core::lang;
use aero_core::permission::Permission;
use cef::*;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{CombineRgn, CreateRoundRectRgn, DeleteObject, RGN_DIFF, SetWindowRgn};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IsWindowVisible,
    SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, ShowWindow, WS_CLIPCHILDREN,
    WS_CLIPSIBLINGS, WS_OVERLAPPEDWINDOW,
};

/// Chromium's major version, for the settings page.
pub const CHROMIUM: i32 = sys::CHROME_VERSION_MAJOR;

fn main_args() -> (MainArgs, Option<CommandLine>) {
    // Initialize the CEF API version before any other call.
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let args = args::Args::new();
    let cmd = args.as_cmd_line();
    (args.as_main_args().clone(), cmd)
}

/// Chromium's sandbox, set up by the bootstrap exe before our code is loaded.
pub struct Sandbox(*mut u8);

impl Sandbox {
    /// # Safety
    /// `info` must be the `sandbox_info` CEF's bootstrap passed to `RunWinMain`.
    pub unsafe fn from_bootstrap(info: *mut std::ffi::c_void) -> Self {
        Self(info.cast())
    }
}

/// CEF starts renderer, GPU and utility processes from this same exe with a
/// `--type=` switch. Call first thing in `main`: `Some(code)` means this is such
/// a sub-process, which has already run and must exit with `code`.
pub fn run_subprocess_if_needed(sandbox: &Sandbox) -> Option<i32> {
    let (main_args, cmd) = main_args();
    let is_sub = cmd.is_some_and(|c| c.has_switch(Some(&CefString::from("type"))) != 0);
    if !is_sub {
        return None;
    }
    let mut app = AeroApp::new(Arc::default(), Arc::default(), None);
    Some(execute_process(Some(&main_args), Some(&mut app), sandbox.0))
}

/// Adds to the list in a switch that may already have one.
fn add_to_switch(cl: &CommandLine, name: &str, value: &str, between: char) {
    let name = CefString::from(name);
    let before = CefString::from(&cl.switch_value(Some(&name))).to_string();
    let all = if before.is_empty() { value.to_string() } else { format!("{before}{between}{value}") };
    cl.append_switch_with_value(Some(&name), Some(&CefString::from(all.as_str())));
}

wrap_app! {
    struct AeroApp {
        ready: Arc<Mutex<Option<Sender<()>>>>,
        events: Arc<Mutex<Option<Sender<EngineEvent>>>>,
        // Folders of the extensions to load, separated by commas; `None` for no extensions at all.
        extensions: Option<String>,
    }

    impl App {
        fn on_before_command_line_processing(
            &self,
            _process_type: Option<&CefString>,
            command_line: Option<&mut CommandLine>,
        ) {
            let Some(cl) = command_line else { return };
            // Keeps Chromium from creating its own spare renderer ahead of time.
            cl.append_switch(Some(&CefString::from("disable-spare-renderer")));
            // `disable-extensions-except` would refuse all that are added later. What other
            // programs registered for Chrome (HKCU\Software\Google\Chrome\Extensions) is
            // kept out by a preference, see `prepare` in the shell. The last switch leaves
            // out "Gemini in Chrome", which CEF carries along. The PDF viewer stays.
            match &self.extensions {
                None => cl.append_switch(Some(&CefString::from("disable-extensions"))),
                Some(folders) if folders.is_empty() => {}
                Some(folders) => {
                    let load = CefString::from("load-extension");
                    cl.append_switch_with_value(Some(&load), Some(&CefString::from(folders.as_str())));
                }
            }
            cl.append_switch(Some(&CefString::from("disable-component-extensions-with-background-pages")));
            // From the fifth on, tabs of the same site share a process; different
            // sites never do. Saves about 14 % with eight tabs (docs/notes/memory.md).
            cl.append_switch_with_value(
                Some(&CefString::from("renderer-process-limit")),
                Some(&CefString::from("4")),
            );
            // The page just left stays loaded for two minutes, so that going back is
            // instant. Chromium keeps six for ten minutes: 200 MB after five sites.
            let back = "BackForwardCacheSize:cache_size/1/foreground_cache_size/1,\
                        BackForwardCacheTimeToLiveControl:time_to_live_seconds/120";
            add_to_switch(cl, "enable-features", back, ',');
            // The new way of drawing asks for 300 MB more and is no smoother here.
            // The rest only tells Google something and gives nothing back here: a question
            // about its AI search and one for the time at every start, and the outline of
            // every form (docs/notes/network.md).
            let off = "SkiaGraphite,AimEnabled,AimServerEligibilityEnabled,NetworkTimeServiceQuerying,\
                       AutofillServerCommunication";
            add_to_switch(cl, "disable-features", off, ',');
            // A playing video keeps up to 150 MB of itself otherwise. This is half a minute
            // of 4K; what Chromium itself uses on small devices.
            for (name, mb) in [("mse-video-buffer-size-limit-mb", "30"), ("mse-audio-buffer-size-limit-mb", "4")] {
                cl.append_switch_with_value(Some(&CefString::from(name)), Some(&CefString::from(mb)));
            }
            // 20 to 100 MB less on YouTube for 6 % slower scripts.
            add_to_switch(cl, "js-flags", "--optimize-for-size", ' ');
        }

        fn on_register_custom_schemes(&self, registrar: Option<&mut SchemeRegistrar>) {
            if let Some(r) = registrar {
                crate::rules::register_scheme(r);
            }
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(AeroBrowserProcess::new(self.ready.clone(), self.events.clone()))
        }

        fn render_process_handler(&self) -> Option<RenderProcessHandler> {
            Some(AeroRenderer::new())
        }
    }
}

wrap_browser_process_handler! {
    struct AeroBrowserProcess {
        ready: Arc<Mutex<Option<Sender<()>>>>,
        events: Arc<Mutex<Option<Sender<EngineEvent>>>>,
    }

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            if let Some(tx) = self.ready.lock().ok().and_then(|mut r| r.take()) {
                let _ = tx.send(());
            }
        }

        fn default_client(&self) -> Option<Client> {
            Some(crate::stray::client(self.events.clone()))
        }

        /// Another `aero.exe` was started with this profile. It hands over its
        /// command line and ends.
        fn on_already_running_app_relaunch(
            &self,
            command_line: Option<&mut CommandLine>,
            _current_directory: Option<&CefString>,
        ) -> i32 {
            let mut args = CefStringList::new();
            if let Some(c) = command_line {
                c.arguments(Some(&mut args));
            }
            if let Some(tx) = self.events.lock().ok().and_then(|e| e.clone()) {
                // Chromium passes the line on with its closing NUL.
                let args = args.into_iter().map(|a| a.trim_end_matches('\0').to_string()).collect();
                let _ = tx.send(EngineEvent::Relaunched { args });
            }
            1
        }
    }
}

/// The CEF engine. Cheap to clone; all clones drive the same browsers.
#[derive(Clone)]
pub struct CefEngine {
    shared: Arc<Shared>,
}

pub enum InitError {
    /// Aero already runs with this profile and has taken over the command line.
    AlreadyRunning,
    Failed(String),
}

impl From<String> for InitError {
    fn from(e: String) -> Self {
        InitError::Failed(e)
    }
}

/// Initializes CEF with its profile under `profile_dir` and waits until it is
/// ready to create browsers. `extensions` are folders of unpacked extensions to
/// start with. With `private`, Chromium runs no extensions, and keeps cookies, the
/// cache and what sites store only in memory.
pub fn init(
    profile_dir: &Path,
    extensions: &[PathBuf],
    private: bool,
    sandbox: &Sandbox,
) -> Result<(CefEngine, Receiver<EngineEvent>), InitError> {
    let (main_args, _) = main_args();
    let root = profile_dir.join("cef");
    // Not in the folder of a private window, which could not be deleted then.
    let log = if private { std::env::temp_dir().join("aero-private.log") } else { profile_dir.join("cef.log") };
    std::fs::create_dir_all(&root).map_err(|e| format!("profile dir: {e}"))?;

    if sandbox.0.is_null() {
        return Err("sandbox is missing; start aero.exe made by scripts/build.ps1".to_string().into());
    }

    // Aero keeps the open tabs itself. Because session cookies are kept too,
    // Chromium would open its own windows for them after a crash. A running
    // Aero has these files locked, so this does it no harm.
    for dir in ["Sessions", "Sessions_Encrypted"] {
        let _ = std::fs::remove_dir_all(root.join("Default").join(dir));
    }

    let (ready_tx, ready_rx) = mpsc::channel();
    let (tx, rx) = mpsc::channel();
    let extensions = extensions.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join(",");
    let extensions = (!private).then_some(extensions);
    let mut app = AeroApp::new(Arc::new(Mutex::new(Some(ready_tx))), Arc::new(Mutex::new(Some(tx.clone()))), extensions);
    let settings = Settings {
        no_sandbox: 0,
        multi_threaded_message_loop: 1,
        persist_session_cookies: 1,
        // Chromium's own dialogs and menus, and the language sites are asked for.
        locale: CefString::from(lang::current().chromium),
        accept_language_list: CefString::from(lang::current().accept().as_str()),
        root_cache_path: CefString::from(root.to_string_lossy().as_ref()),
        cache_path: CefString::from(root.join("Default").to_string_lossy().as_ref()),
        log_file: CefString::from(log.to_string_lossy().as_ref()),
        // The log names addresses, and stays open until the process ends.
        log_severity: if private { LogSeverity::DISABLE } else { LogSeverity::WARNING },
        // Also the canvas of every page that sets no background, so it must be white.
        background_color: 0xFFFF_FFFF,
        // A plain window; otherwise popups are whole Chromium windows with tabs.
        use_views_default_popup: 1,
        ..Default::default()
    };
    if initialize(Some(&main_args), Some(&settings), Some(&mut app), sandbox.0) != 1 {
        if get_exit_code() == Resultcode::NORMAL_EXIT_PROCESS_NOTIFIED.get_raw() {
            return Err(InitError::AlreadyRunning);
        }
        return Err("CEF initialize failed (see cef.log in the profile folder)".to_string().into());
    }
    ready_rx
        .recv_timeout(Duration::from_secs(15))
        .map_err(|_| "CEF context did not initialize in 15 s".to_string())?;

    // Chromium keeps a profile on the disk even without a `cache_path`; a
    // context without one is what is really only in memory.
    let context = private.then(|| request_context_create_context(Some(&RequestContextSettings::default()), None));
    if let Some(None) = context {
        return Err("no private context".to_string().into());
    }
    let shared = Arc::new(Shared::new(tx, context.flatten()));
    crate::rules::serve(shared.clone());
    crate::memory::keep_small();
    Ok((CefEngine { shared }, rx))
}

pub(crate) fn apply_bounds(browser: &Browser, r: PhysRect) {
    if let Some(host) = browser.host() {
        let hwnd = host.window_handle().0 as HWND;
        unsafe { SetWindowPos(hwnd, std::ptr::null_mut(), r.x, r.y, r.w, r.h, SWP_NOZORDER | SWP_NOACTIVATE) };
    }
}

/// Moves a tab's window from one of our windows to another.
pub(crate) fn set_parent(hwnd: isize, parent: isize) {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GW_CHILD, GW_HWNDNEXT, GetWindow, GetWindowRect, SW_HIDE, SWP_NOSIZE, SetParent, ShowWindow,
    };
    let hwnd = hwnd as HWND;
    // SAFETY: a stale handle only makes the calls fail; the pointers are valid.
    let place = |child: HWND| unsafe {
        let mut r = RECT::default();
        GetWindowRect(child, &mut r);
        let mut at = POINT { x: r.left, y: r.top };
        ScreenToClient(hwnd, &mut at);
        (at.x, at.y)
    };
    // SAFETY: as above.
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
        let next = |h: &HWND| Some(GetWindow(*h, GW_HWNDNEXT)).filter(|h| !h.is_null());
        let first = Some(GetWindow(hwnd, GW_CHILD)).filter(|h| !h.is_null());
        let inside: Vec<_> = std::iter::successors(first, next).take(50).map(|h| (h, place(h))).collect();
        SetParent(hwnd, parent as _);
        // Windows moves the one the graphics process draws into twice as far as the rest,
        // and the page would lie askew.
        for (child, (x, y)) in inside {
            if place(child) != (x, y) {
                SetWindowPos(child, std::ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
    }
}

/// Pages of a Chrome style tab are see-through where they set no colour, and
/// `background_color` does not reach what is behind them. That is painted in
/// the theme's colour, again after every change of theme.
pub(crate) fn whiten(browser: &Browser) {
    if let Some(view) = browser_view_get_for_browser(Some(&mut browser.clone())) {
        view.set_background_color(0xFFFF_FFFF);
        if let Some(window) = view.window() {
            window.set_background_color(0xFFFF_FFFF);
        }
    }
}

wrap_dev_tools_message_observer! {
    // Opens a page once Chromium has answered a call.
    struct OpenAfter {
        url: String,
        // The call, and what keeps this observer registered.
        waits: Arc<Mutex<(i32, Option<Registration>)>>,
    }

    impl DevToolsMessageObserver {
        fn on_dev_tools_method_result(
            &self,
            browser: Option<&mut Browser>,
            message_id: i32,
            _success: i32,
            _result: Option<&[u8]>,
        ) {
            let mine = self.waits.lock().ok().filter(|w| w.0 == message_id).and_then(|mut w| w.1.take());
            if let (Some(registration), Some(frame)) = (mine, browser.and_then(|b| b.main_frame())) {
                frame.load_url(Some(&CefString::from(self.url.as_str())));
                // Not from within its own call.
                crate::ui_task::post_ui(move || drop(registration));
            }
        }
    }
}

/// Opens `url` and has `script` run in every page of this browser before the
/// page's own scripts.
pub(crate) fn open_with_script(browser: &Browser, url: String, script: &str) {
    let (Some(host), Some(params)) = (browser.host(), dictionary_value_create()) else { return };
    let waits = Arc::new(Mutex::new((0, None)));
    let registration = host.add_dev_tools_message_observer(Some(&mut OpenAfter::new(url, waits.clone())));
    host.execute_dev_tools_method(0, Some(&CefString::from("Page.enable")), None);
    params.set_string(Some(&CefString::from("source")), Some(&CefString::from(script)));
    let add = CefString::from("Page.addScriptToEvaluateOnNewDocument");
    let id = host.execute_dev_tools_method(0, Some(&add), Some(&mut params.clone()));
    if let Ok(mut w) = waits.lock() {
        *w = (id, registration);
    }
}

/// Hides a tab's window and takes it out of ours.
fn detach(hwnd: isize) {
    set_parent(hwnd, 0);
}

/// A page that was hidden has nothing to show at first, and its window would be
/// white. It gets this long to draw before the window appears.
const DRAW_MS: i64 = 60;
/// Beside a page that is being closed, drawing takes longer.
const DRAW_AFTER_CLOSE_MS: i64 = 130;

thread_local! {
    /// The browsers whose windows appear shortly, on the UI thread.
    static APPEARING: RefCell<HashSet<i32>> = RefCell::default();
    /// Those about to go; they stay until the next one is there.
    static LEAVING: RefCell<HashSet<i32>> = RefCell::default();
    static LAST_CLOSE: Cell<Option<Instant>> = const { Cell::new(None) };
}

fn leave(browser: &Browser) {
    if LEAVING.with_borrow_mut(|l| l.remove(&browser.identifier()))
        && let Some(host) = browser.host()
    {
        unsafe { ShowWindow(host.window_handle().0 as HWND, SW_HIDE) };
        host.was_hidden(1);
    }
}

pub(crate) fn apply_visible(browser: &Browser, visible: bool) {
    let Some(host) = browser.host() else { return };
    let (hwnd, id) = (host.window_handle().0 as HWND, browser.identifier());
    if !visible {
        APPEARING.with_borrow_mut(|a| a.remove(&id));
        if unsafe { IsWindowVisible(hwnd) } == 0 {
            host.was_hidden(1);
        } else if LEAVING.with_borrow_mut(|l| l.insert(id)) {
            // The order to show the next page may still be on its way here.
            let browser = browser.clone();
            crate::ui_task::post_ui(move || match APPEARING.with_borrow(|a| a.is_empty()) {
                true => leave(&browser),
                false => crate::ui_task::post_ui_after(DRAW_MS + 15, move || leave(&browser)),
            });
        }
        return;
    }
    LEAVING.with_borrow_mut(|l| l.remove(&id));
    if unsafe { IsWindowVisible(hwnd) } != 0 {
        host.was_hidden(0);
        return;
    }
    if !APPEARING.with_borrow_mut(|a| a.insert(id)) {
        return;
    }
    host.was_hidden(0);
    let browser = browser.clone();
    let closing = LAST_CLOSE.get().is_some_and(|t| t.elapsed() < Duration::from_millis(200));
    crate::ui_task::post_ui_after(if closing { DRAW_AFTER_CLOSE_MS } else { DRAW_MS }, move || {
        if APPEARING.with_borrow_mut(|a| a.remove(&id))
            && let Some(host) = browser.host()
        {
            unsafe { ShowWindow(host.window_handle().0 as HWND, SW_SHOW) };
        }
    });
}

pub(crate) fn apply_shape(browser: &Browser, s: ViewShape) {
    let Some(host) = browser.host() else { return };
    let hwnd = host.window_handle().0 as HWND;
    // Region edges are exclusive, hence the + 1.
    unsafe {
        let region = CreateRoundRectRgn(0, 0, s.w + 1, s.h + 1, 2 * s.radius, 2 * s.radius);
        if let Some((r, radius)) = s.hole {
            let cut = CreateRoundRectRgn(r.x, r.y, r.x + r.w + 1, r.y + r.h + 1, 2 * radius, 2 * radius);
            CombineRgn(region, region, cut, RGN_DIFF);
            DeleteObject(cut);
        }
        // Windows owns the region after a successful SetWindowRgn.
        if SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region);
        }
    }
}

/// Popups have no address bar, so the title also says whose page it is.
pub(crate) fn set_window_title(browser: &Browser, title: &str) {
    let url = browser.main_frame().map(|f| CefString::from(&f.url()).to_string()).unwrap_or_default();
    let host = url.split_once("://").and_then(|(_, rest)| rest.split(['/', '?', '#']).next()).unwrap_or_default();
    let title = if host.is_empty() { title.to_string() } else { format!("{title} - {host}") };
    if let Some(w) = browser_view_get_for_browser(Some(&mut browser.clone())).and_then(|v| v.window()) {
        w.set_title(Some(&CefString::from(title.as_str())));
    }
}

/// Our icon, and the size the page asked for, which CEF leaves out.
pub(crate) fn dress_popup(browser: &Browser, size: Option<(i32, i32)>) {
    whiten(browser);
    let Some(w) = browser_view_get_for_browser(Some(&mut browser.clone())).and_then(|v| v.window()) else { return };
    if let Some(mut icon) = image_create() {
        icon.add_png(1.0, Some(include_bytes!("../../aero-app/assets/logo/aero-64.png")));
        w.set_window_icon(Some(&mut icon));
        w.set_window_app_icon(Some(&mut icon));
    }
    if let Some((width, height)) = size {
        let (all, page) = (w.bounds(), w.client_area_bounds_in_screen());
        let frame = (all.width - page.width, all.height - page.height);
        w.center_window(Some(&Size { width: width + frame.0, height: height + frame.1 }));
    }
}

/// Where a new browser goes. Built into a `WindowInfo` on the CEF UI thread,
/// because `WindowInfo` itself cannot cross threads.
enum Placement {
    Child { parent: isize, rect: PhysRect },
    Hidden,
}

impl Placement {
    fn window_info(&self) -> WindowInfo {
        // Chrome style: extensions see tabs only in browsers of this kind.
        let base = WindowInfo { runtime_style: RuntimeStyle::CHROME, ..Default::default() };
        match *self {
            Placement::Child { parent, rect } => base.set_as_child(
                sys::HWND(parent as *mut _),
                &Rect { x: rect.x, y: rect.y, width: rect.w, height: rect.h },
            ),
            Placement::Hidden => WindowInfo {
                style: WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                bounds: Rect { x: 0, y: 0, width: 1280, height: 800 },
                ..base
            },
        }
    }
}

/// Opens `url` in a window nobody sees. On the CEF UI thread.
pub(crate) fn open_hidden(shared: &Shared, client: &mut Client, url: &str) {
    let (info, url) = (Placement::Hidden.window_info(), CefString::from(url));
    let settings = BrowserSettings::default();
    browser_host_create_browser(Some(&info), Some(client), Some(&url), Some(&settings), None, shared.context().as_mut());
}

impl CefEngine {
    fn with_browser(&self, tab: TabId, f: impl FnOnce(Browser) + Send + 'static) {
        let shared = self.shared.clone();
        on_ui(move || {
            if let Some(b) = shared.browser(tab) {
                f(b);
            }
        });
    }

    fn create(&self, tab: TabId, place: Placement, url: &str) {
        let shared = self.shared.clone();
        let url = url.to_string();
        if let Ok(mut t) = shared.tabs.lock() {
            t.pending.entry(tab).or_insert_with(Pending::default);
        }
        on_ui(move || {
            let window_info = place.window_info();
            let mut context = shared.context();
            let mut client = AeroClient::new(shared, tab);
            let target = CefString::from(url.as_str());
            browser_host_create_browser(
                Some(&window_info),
                Some(&mut client),
                Some(&target),
                Some(&BrowserSettings {
                    chrome_status_bubble: State::DISABLED,
                    chrome_zoom_bubble: State::DISABLED,
                    ..Default::default()
                }),
                None,
                context.as_mut(),
            );
        });
    }

    /// Creates a tab in its own hidden top-level window (`--smoke` mode).
    pub fn create_hidden_tab(&self, tab: TabId, url: &str) {
        self.create(tab, Placement::Hidden, url);
    }

    /// Asks every tab to close (forced, no `beforeunload`), without waiting.
    /// Each tab reports `EngineEvent::Closed` when CEF has released it.
    pub fn close_all(&self) {
        self.shared.quitting.store(true, Ordering::Relaxed);
        let shared = self.shared.clone();
        on_ui(move || {
            for b in shared.all_browsers() {
                if let Some(h) = b.host() {
                    // CEF destroys a tab's window only after reporting it
                    // closed. Ours is gone by then and its thread waits in
                    // `shutdown`, so a window still attached to it would hang.
                    if b.is_popup() == 0 {
                        detach(h.window_handle().0 as isize);
                    }
                    h.close_browser(1);
                }
            }
        });
    }

    /// The same for the tabs of one window of several. Whatever else lies in it, a
    /// closed tab with a download for example, stays without it.
    pub fn close_window(&self, parent: isize, tabs: Vec<TabId>) {
        use windows_sys::Win32::UI::WindowsAndMessaging::GetParent;
        let shared = self.shared.clone();
        on_ui(move || {
            for b in shared.all_browsers() {
                let Some(h) = b.host().map(|h| h.window_handle().0 as isize) else { continue };
                // SAFETY: a stale handle only makes the call fail.
                if unsafe { GetParent(h as HWND) } as isize == parent {
                    detach(h);
                }
            }
            for tab in tabs {
                let Some(b) = shared.browser(tab) else {
                    if let Ok(mut t) = shared.tabs.lock()
                        && let Some(p) = t.pending.get_mut(&tab)
                    {
                        p.close = true;
                    }
                    continue;
                };
                if shared.page_use(tab, |u| !u.downloads.is_empty()) {
                    shared.retire(tab, &b);
                } else if let Some(h) = b.host() {
                    h.close_browser(1);
                }
            }
        });
    }

    /// Number of tabs and popups CEF still holds.
    pub fn live_count(&self) -> usize {
        self.shared.live_count()
    }

    /// Asks every tab to close and waits until CEF has released them all.
    /// Only for windows CEF owns (`--smoke`): a child of a window whose thread
    /// is blocked here would deadlock while being destroyed.
    /// Returns `false` if some were still open after `timeout`.
    pub fn close_all_and_wait(&self, timeout: Duration) -> bool {
        self.close_all();
        let start = Instant::now();
        while self.shared.live_count() > 0 {
            if start.elapsed() > timeout {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        true
    }

    /// Shuts CEF down. Call once, on the thread that called [`init`], after
    /// [`Self::close_all_and_wait`].
    pub fn shutdown(self) {
        shutdown();
    }
}

impl Engine for CefEngine {
    fn create_tab(&self, tab: TabId, parent_hwnd: isize, rect: PhysRect, url: &str) {
        self.create(tab, Placement::Child { parent: parent_hwnd, rect }, url);
    }

    fn open_extension_popup(&self, tab: TabId, parent_hwnd: isize, rect: PhysRect, url: &str, page: &str) {
        // What Rust escapes in a string, it writes the way JavaScript does.
        let page = format!("{page:?}");
        let script = include_str!("extension_popup.js").replace("PAGE", &page);
        if let Ok(mut t) = self.shared.tabs.lock() {
            t.pending.insert(tab, Pending { scripted: Some((url.to_string(), script)), ..Default::default() });
        }
        self.create(tab, Placement::Child { parent: parent_hwnd, rect }, "about:blank");
    }

    fn move_tab(&self, tab: TabId, parent_hwnd: isize) {
        if self.shared.browser(tab).is_none()
            && let Ok(mut t) = self.shared.tabs.lock()
            && let Some(p) = t.pending.get_mut(&tab)
        {
            p.parent = Some(parent_hwnd);
            return;
        }
        // Not on CEF's thread: the page may get the keyboard next, and that would bring
        // the window it is in to the front.
        if let Some(h) = self.shared.hwnd(tab) {
            set_parent(h, parent_hwnd);
        }
    }

    fn navigate(&self, tab: TabId, url: &str) {
        let url = url.to_string();
        if self.shared.browser(tab).is_none()
            && let Ok(mut t) = self.shared.tabs.lock()
            && let Some(p) = t.pending.get_mut(&tab)
        {
            p.url = Some(url);
            return;
        }
        self.with_browser(tab, move |b| {
            if let Some(f) = b.main_frame() {
                f.load_url(Some(&CefString::from(url.as_str())));
            }
        });
    }

    fn go_back(&self, tab: TabId) {
        self.with_browser(tab, |b| b.go_back());
    }

    fn go_forward(&self, tab: TabId) {
        self.with_browser(tab, |b| b.go_forward());
    }

    fn reload(&self, tab: TabId, fresh: bool) {
        self.with_browser(tab, move |b| if fresh { b.reload_ignore_cache() } else { b.reload() });
    }

    fn stop(&self, tab: TabId) {
        self.with_browser(tab, |b| b.stop_load());
    }

    fn set_bounds(&self, tab: TabId, rect: PhysRect) {
        if self.shared.browser(tab).is_none()
            && let Ok(mut t) = self.shared.tabs.lock()
            && let Some(p) = t.pending.get_mut(&tab)
        {
            p.bounds = Some(rect);
            return;
        }
        self.with_browser(tab, move |b| apply_bounds(&b, rect));
    }

    fn set_visible(&self, tab: TabId, visible: bool) {
        if visible {
            self.shared.page_use(tab, |u| u.keep_awake());
        }
        if self.shared.browser(tab).is_none()
            && let Ok(mut t) = self.shared.tabs.lock()
            && let Some(p) = t.pending.get_mut(&tab)
        {
            p.visible = Some(visible);
            return;
        }
        self.with_browser(tab, move |b| apply_visible(&b, visible));
    }

    fn close_tab(&self, tab: TabId) {
        if self.shared.browser(tab).is_none()
            && let Ok(mut t) = self.shared.tabs.lock()
            && let Some(p) = t.pending.get_mut(&tab)
        {
            p.close = true;
            return;
        }
        let again = self.shared.page_use(tab, |u| std::mem::replace(&mut u.closing, true));
        let shared = self.shared.clone();
        self.with_browser(tab, move |b| {
            LAST_CLOSE.set(Some(Instant::now()));
            if shared.page_use(tab, |u| !u.downloads.is_empty()) {
                // The page goes, its browser stays: closing it ends its downloads.
                shared.retire(tab, &b);
            } else if let Some(h) = b.host() {
                h.close_browser(again as i32);
            }
        });
    }

    fn sleep_tab(&self, tab: TabId, asked: bool) {
        let shared = self.shared.clone();
        self.with_browser(tab, move |b| sleep_if_unused(shared, tab, b, asked));
    }

    fn measure_tabs(&self) {
        crate::page_use::measure(self.shared.clone());
    }

    fn find(&self, tab: TabId, text: &str, forward: bool, next: bool) {
        let text = text.to_string();
        self.with_browser(tab, move |b| {
            if let Some(h) = b.host() {
                h.find(Some(&CefString::from(text.as_str())), forward as i32, 0, next as i32);
            }
        });
    }

    fn stop_find(&self, tab: TabId) {
        self.with_browser(tab, |b| {
            if let Some(h) = b.host() {
                h.stop_finding(1);
            }
        });
    }

    fn set_zoom(&self, tab: TabId, level: f64) {
        self.with_browser(tab, move |b| {
            if let Some(h) = b.host() {
                h.set_zoom_level(level);
            }
        });
    }

    fn translate(&self, tab: TabId, by: Arc<dyn aero_core::translate::Translator>) {
        let shared = self.shared.clone();
        self.with_browser(tab, move |b| crate::translate::start(&shared, tab, &b, by));
    }

    fn undo_translation(&self, tab: TabId) {
        let shared = self.shared.clone();
        self.with_browser(tab, move |b| crate::translate::undo(&shared, tab, &b));
    }

    fn set_reader(&self, tab: TabId, look: Option<&str>) {
        let look = look.map(str::to_string);
        self.with_browser(tab, move |b| crate::reader::set(&b, look.as_deref()));
    }

    fn set_extensions(&self, want: Vec<WantedExtension>) {
        crate::extensions::set(&self.shared, want);
    }

    fn exit_fullscreen(&self, tab: TabId) {
        self.with_browser(tab, |b| {
            if let Some(h) = b.host().filter(|h| h.is_fullscreen() != 0) {
                h.exit_fullscreen(1);
            }
        });
    }

    fn set_muted(&self, tab: TabId, muted: bool) {
        self.with_browser(tab, move |b| {
            if let Some(h) = b.host() {
                h.set_audio_muted(muted as i32);
            }
        });
    }

    fn clear_site(&self, tab: TabId, site: &str) {
        let (shared, site) = (self.shared.clone(), site.to_string());
        self.with_browser(tab, move |b| crate::site_data::clear(&shared, &b, site));
    }

    fn print(&self, tab: TabId) {
        self.with_browser(tab, |b| {
            if let Some(h) = b.host() {
                h.print();
            }
        });
    }

    fn open_dev_tools(&self, tab: TabId) {
        self.with_browser(tab, |b| crate::menu::dev_tools(&b, None));
    }

    fn set_download_dir(&self, dir: PathBuf) {
        self.shared.downloads().dir = dir;
    }

    fn cancel_download(&self, id: u32) {
        let shared = self.shared.clone();
        on_ui(move || {
            // CEF reports the end from inside `cancel`, which takes the lock again.
            let control = shared.downloads().cancel(id);
            if let Some(c) = control {
                c.cancel();
            }
        });
    }

    fn answer_permission(&self, id: u64, answer: PermissionAnswer) {
        let shared = self.shared.clone();
        on_ui(move || shared.answer_permission(id, answer));
    }

    fn forget_permission(&self, origin: &str, kind: Permission) {
        let origin = origin.to_string();
        let shared = self.shared.clone();
        on_ui(move || crate::permission::forget(&shared, &origin, kind));
    }

    fn focus(&self, tab: TabId) {
        if crate::input::NEVER_FOCUS.load(Ordering::Relaxed) {
            return;
        }
        // Direct `SetFocus` (not posted to CEF's thread) keeps focus changes in
        // the order the user made them.
        if let Some(h) = self.shared.hwnd(tab) {
            unsafe { SetFocus(h as HWND) };
        } else if let Ok(mut t) = self.shared.tabs.lock()
            && let Some(p) = t.pending.get_mut(&tab)
        {
            p.focus = true;
        }
    }

    fn set_shape(&self, tab: TabId, shape: ViewShape) {
        if self.shared.browser(tab).is_none()
            && let Ok(mut t) = self.shared.tabs.lock()
            && let Some(p) = t.pending.get_mut(&tab)
        {
            p.shape = Some(shape);
            return;
        }
        self.with_browser(tab, move |b| apply_shape(&b, shape));
    }

    fn set_filter(&self, filter: Arc<dyn RequestFilter>) {
        if let Ok(mut f) = self.shared.filter.write() {
            *f = Some(filter);
        }
    }

    fn set_compat(&self, sites: CompatSites) {
        if let Ok(mut c) = self.shared.compat.write() {
            *c = Some(sites);
        }
    }
}
