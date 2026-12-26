//! Per-tab CEF client: turns CEF callbacks into `EngineEvent`s.

use crate::download::{AeroDownloads, Downloads};
use crate::input::{AeroFocus, AeroKeyboard, on_wheel};
use crate::menu::AeroMenu;
use crate::page_use::{AeroDialogs, PageUse, on_answer, on_sound};
use crate::permission::{AeroPermissions, Asks};
use crate::request::AeroRequest;
use aero_core::compat::CompatSites;
use aero_core::engine::{EngineEvent, PopupKind, ViewShape};
use aero_core::filter::RequestFilter;
use aero_core::geometry::PhysRect;
use aero_core::ids::TabId;
use aero_core::translate::Translator;
use aero_core::popup::{Disposition, PopupRequest, classify_popup};
use cef::*;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::{Duration, Instant};

/// What the shell asked for before CEF finished creating the browser.
#[derive(Default)]
pub struct Pending {
    pub url: Option<String>,
    /// An address, and a script to run there before the page's own.
    pub scripted: Option<(String, String)>,
    /// The window it belongs in now.
    pub parent: Option<isize>,
    pub bounds: Option<PhysRect>,
    pub visible: Option<bool>,
    pub focus: bool,
    pub shape: Option<ViewShape>,
    pub close: bool,
}

#[derive(Default)]
pub struct Tabs {
    pub live: HashMap<TabId, Browser>,
    pub pending: HashMap<TabId, Pending>,
    /// Each tab's native window, readable from any thread.
    pub hwnds: HashMap<TabId, isize>,
    /// Real popup windows (sign-in and the like), closed along with the app.
    pub popups: Vec<Browser>,
    /// The size asked for by the popup being created.
    popup_size: Option<(i32, i32)>,
}

/// Blocked requests on a tab's current page, and when that was last reported.
struct BlockedCount {
    count: u32,
    reported: Option<Instant>,
}

pub struct Shared {
    tx: Sender<EngineEvent>,
    pub tabs: Mutex<Tabs>,
    pub filter: RwLock<Option<Arc<dyn RequestFilter>>>,
    /// What the other engine shows; `None` if there is no other.
    pub compat: RwLock<Option<CompatSites>>,
    blocked: Mutex<HashMap<TabId, BlockedCount>>,
    uses: Mutex<HashMap<TabId, PageUse>>,
    downloads: Mutex<Downloads>,
    asks: Mutex<Asks>,
    /// Who translates a tab's current page.
    translators: Mutex<HashMap<TabId, Arc<dyn Translator>>>,
    /// Aero is closing: no page may hold it up.
    pub quitting: AtomicBool,
    /// Holds cookies and the rest of a private window, only in memory.
    private: Option<RequestContext>,
}

impl Shared {
    pub fn new(tx: Sender<EngineEvent>, private: Option<RequestContext>) -> Shared {
        Shared {
            tx,
            tabs: Mutex::default(),
            filter: RwLock::default(),
            compat: RwLock::default(),
            blocked: Mutex::default(),
            uses: Mutex::default(),
            downloads: Mutex::default(),
            asks: Mutex::default(),
            translators: Mutex::default(),
            quitting: AtomicBool::new(false),
            private,
        }
    }

    /// What the tabs live in.
    pub fn context(&self) -> Option<RequestContext> {
        self.private.clone().or_else(request_context_get_global_context)
    }

    pub fn set_translator(&self, tab: TabId, by: Option<Arc<dyn Translator>>) {
        let mut all = self.translators.lock().unwrap_or_else(|e| e.into_inner());
        match by {
            Some(t) => all.insert(tab, t),
            None => all.remove(&tab),
        };
    }

    pub fn translator(&self, tab: TabId) -> Option<Arc<dyn Translator>> {
        self.translators.lock().unwrap_or_else(|e| e.into_inner()).get(&tab).cloned()
    }

    pub fn downloads(&self) -> MutexGuard<'_, Downloads> {
        self.downloads.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn asks(&self) -> MutexGuard<'_, Asks> {
        self.asks.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Takes a tab away from the user while its downloads finish: Chromium
    /// stops reporting on them once their browser is gone.
    pub fn retire(&self, tab: TabId, browser: &Browser) {
        if self.page_use(tab, |u| std::mem::replace(&mut u.retired, true)) {
            return;
        }
        crate::runtime::apply_visible(browser, false);
        if let Some(f) = browser.main_frame() {
            f.load_url(Some(&CefString::from("about:blank")));
        }
        // The last download may have ended a moment ago.
        if self.page_use(tab, |u| u.downloads.is_empty())
            && let Some(host) = browser.host()
        {
            host.close_browser(1);
        }
        self.send(EngineEvent::Closed { tab });
    }

    /// Reads or changes what is known about a tab's page.
    pub fn page_use<T>(&self, tab: TabId, f: impl FnOnce(&mut PageUse) -> T) -> T {
        f(self.uses.lock().unwrap_or_else(|e| e.into_inner()).entry(tab).or_default())
    }

    pub fn filter(&self) -> Option<Arc<dyn RequestFilter>> {
        self.filter.read().ok()?.clone()
    }

    /// Counts one blocked request. Pages block hundreds in a burst, so the shell
    /// hears at most four times a second, plus once when loading ends.
    pub fn count_blocked(&self, tab: TabId) {
        let Ok(mut all) = self.blocked.lock() else { return };
        let b = all.entry(tab).or_insert(BlockedCount { count: 0, reported: None });
        b.count += 1;
        if b.reported.is_none_or(|t| t.elapsed() > Duration::from_millis(250)) {
            b.reported = Some(Instant::now());
            self.send(EngineEvent::Blocked { tab, count: b.count });
        }
    }

    fn report_blocked(&self, tab: TabId) {
        let count = self.blocked.lock().ok().and_then(|b| b.get(&tab).map(|x| x.count)).unwrap_or(0);
        self.send(EngineEvent::Blocked { tab, count });
    }

    fn reset_blocked(&self, tab: TabId) {
        if let Ok(mut b) = self.blocked.lock() {
            b.remove(&tab);
        }
    }

    pub fn hwnd(&self, tab: TabId) -> Option<isize> {
        self.tabs.lock().ok()?.hwnds.get(&tab).copied()
    }

    /// Every browser CEF still holds: tabs and popups.
    pub fn all_browsers(&self) -> Vec<Browser> {
        self.tabs.lock().map(|t| t.live.values().chain(&t.popups).cloned().collect()).unwrap_or_default()
    }

    pub fn send(&self, ev: EngineEvent) {
        let _ = self.tx.send(ev);
    }

    pub fn browser(&self, tab: TabId) -> Option<Browser> {
        self.tabs.lock().ok()?.live.get(&tab).cloned()
    }

    pub fn live_count(&self) -> usize {
        self.tabs.lock().map(|t| t.live.len() + t.popups.len()).unwrap_or(0)
    }
}

pub fn s(v: Option<&CefString>) -> String {
    v.map(CefString::to_string).unwrap_or_default()
}

/// Text of a string CEF returned.
pub fn uf(v: &CefStringUserfree) -> String {
    CefString::from(v).to_string()
}

/// Popups we allow share their opener's client, so tab events must skip them.
pub fn is_popup(browser: Option<&mut Browser>) -> bool {
    browser.is_some_and(|b| b.is_popup() != 0)
}

pub fn disposition(d: WindowOpenDisposition) -> Disposition {
    match d {
        WindowOpenDisposition::NEW_FOREGROUND_TAB => Disposition::NewForegroundTab,
        WindowOpenDisposition::NEW_BACKGROUND_TAB => Disposition::NewBackgroundTab,
        WindowOpenDisposition::NEW_POPUP => Disposition::NewPopup,
        WindowOpenDisposition::NEW_WINDOW | WindowOpenDisposition::OFF_THE_RECORD => Disposition::NewWindow,
        _ => Disposition::CurrentTab,
    }
}

wrap_client! {
    pub struct AeroClient {
        shared: Arc<Shared>,
        tab: TabId,
    }

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(AeroDisplay::new(self.shared.clone(), self.tab))
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(AeroLifeSpan::new(self.shared.clone(), self.tab))
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(AeroLoad::new(self.shared.clone(), self.tab))
        }

        fn keyboard_handler(&self) -> Option<KeyboardHandler> {
            Some(AeroKeyboard::new(self.shared.clone(), self.tab))
        }

        fn context_menu_handler(&self) -> Option<ContextMenuHandler> {
            Some(AeroMenu::new(self.shared.clone(), self.tab))
        }

        fn focus_handler(&self) -> Option<FocusHandler> {
            Some(AeroFocus::new(self.shared.clone(), self.tab))
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(AeroRequest::new(self.shared.clone(), self.tab))
        }

        fn jsdialog_handler(&self) -> Option<JsdialogHandler> {
            Some(AeroDialogs::new(self.shared.clone(), self.tab))
        }

        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(AeroDownloads::new(self.shared.clone(), self.tab))
        }

        fn find_handler(&self) -> Option<FindHandler> {
            Some(AeroFind::new(self.shared.clone(), self.tab))
        }

        fn permission_handler(&self) -> Option<PermissionHandler> {
            Some(AeroPermissions::new(self.shared.clone(), self.tab))
        }

        fn on_process_message_received(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> i32 {
            let (Some(browser), Some(message)) = (browser.filter(|b| b.is_popup() == 0), message) else { return 0 };
            let (shared, tab) = (&self.shared, self.tab);
            let mut frame = frame;
            (on_wheel(shared, tab, browser, message)
                || on_sound(shared, tab, browser, message)
                || crate::stuck::on_message(shared, tab, message)
                || crate::store::on_message(shared, tab, message)
                || crate::reader::on_message(shared, tab, message)
                || crate::translate::on_message(shared, tab, frame.as_deref_mut(), message)
                || on_answer(shared, tab, frame, message)) as i32
        }
    }
}

wrap_display_handler! {
    struct AeroDisplay {
        shared: Arc<Shared>,
        tab: TabId,
    }

    impl DisplayHandler {
        fn on_address_change(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            url: Option<&CefString>,
        ) {
            if is_popup(browser) || !frame.is_some_and(|f| f.is_main() != 0) {
                return;
            }
            let retired = self.shared.page_use(self.tab, |u| {
                u.committed = true;
                u.retired
            });
            if !retired {
                self.shared.send(EngineEvent::AddressChanged { tab: self.tab, url: s(url) });
            }
        }

        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            if let Some(b) = browser
                && b.is_popup() != 0
            {
                crate::runtime::set_window_title(b, &s(title));
                return;
            }
            self.shared.send(EngineEvent::TitleChanged { tab: self.tab, title: s(title) });
        }

        fn on_favicon_urlchange(&self, browser: Option<&mut Browser>, icon_urls: Option<&mut CefStringList>) {
            let Some(browser) = browser.filter(|b| b.is_popup() == 0) else { return };
            // Taken, not cloned: a clone of a list CEF lends out is empty.
            let url = icon_urls.and_then(|l| std::mem::take(l).into_iter().next());
            // The tab may be elsewhere by the time the icon is here.
            let page = browser.main_frame().map(|f| CefString::from(&f.url()).to_string()).unwrap_or_default();
            if let (Some(host), Some(url)) = (browser.host(), url) {
                let mut done = AeroIcon::new(self.shared.clone(), self.tab, page);
                host.download_image(Some(&CefString::from(url.as_str())), 1, ICON_PX, 0, Some(&mut done));
            }
        }

        /// `extension_popup.js` tells the popup's size this way. Any other page
        /// could say the same, but the shell listens only to popups.
        fn on_console_message(
            &self,
            _browser: Option<&mut Browser>,
            _level: LogSeverity,
            message: Option<&CefString>,
            _source: Option<&CefString>,
            _line: i32,
        ) -> i32 {
            let message = s(message);
            let size = message.strip_prefix("aero-popup ").and_then(|m| m.split_once('x'));
            let Some((Ok(w), Ok(h))) = size.map(|(w, h)| (w.parse(), h.parse())) else { return 0 };
            self.shared.send(EngineEvent::ExtensionPopupSize { tab: self.tab, w, h });
            1
        }

        fn on_loading_progress_change(&self, browser: Option<&mut Browser>, progress: f64) {
            if !is_popup(browser) {
                self.shared.send(EngineEvent::Progress { tab: self.tab, done: progress as f32 });
            }
        }

        fn on_fullscreen_mode_change(&self, browser: Option<&mut Browser>, fullscreen: i32) {
            if is_popup(browser) {
                return;
            }
            self.shared.send(EngineEvent::Fullscreen { tab: self.tab, on: fullscreen != 0 });
        }

        fn on_media_access_change(&self, browser: Option<&mut Browser>, has_video_access: i32, has_audio_access: i32) {
            if !is_popup(browser) {
                self.shared.page_use(self.tab, |u| u.capturing = has_video_access != 0 || has_audio_access != 0);
            }
        }
    }
}

/// The new-tab page shows icons at 28 logical pixels; this is enough for a 200 % screen.
const ICON_PX: u32 = 64;

wrap_download_image_callback! {
    struct AeroIcon {
        shared: Arc<Shared>,
        tab: TabId,
        page: String,
    }

    impl DownloadImageCallback {
        fn on_download_image_finished(&self, _url: Option<&CefString>, _status: i32, image: Option<&mut Image>) {
            let (mut w, mut h) = (0, 0);
            let Some(bits) = image.filter(|i| i.is_empty() == 0).and_then(|i| {
                // An icon file can hold several sizes. CEF calls the smallest one 1.0
                // and gives the nearest to what is asked: this is the largest.
                i.as_bitmap(4.0, ColorType::RGBA_8888, AlphaType::POSTMULTIPLIED, Some(&mut w), Some(&mut h))
            }) else {
                return;
            };
            let mut rgba = vec![0; bits.size()];
            bits.data(Some(&mut rgba), 0);
            let (w, h) = (w.max(0) as u32, h.max(0) as u32);
            if w > 0 && rgba.len() == (w * h * 4) as usize {
                self.shared.send(EngineEvent::Favicon { tab: self.tab, page: self.page.clone(), w, h, rgba });
            }
        }
    }
}

wrap_find_handler! {
    struct AeroFind {
        shared: Arc<Shared>,
        tab: TabId,
    }

    impl FindHandler {
        fn on_find_result(
            &self,
            browser: Option<&mut Browser>,
            _identifier: i32,
            count: i32,
            _selection_rect: Option<&Rect>,
            active_match_ordinal: i32,
            final_update: i32,
        ) {
            if !is_popup(browser) {
                let (count, active) = (count.max(0) as u32, active_match_ordinal.max(0) as u32);
                self.shared.send(EngineEvent::FindResult { tab: self.tab, count, active, done: final_update != 0 });
            }
        }
    }
}

wrap_load_handler! {
    struct AeroLoad {
        shared: Arc<Shared>,
        tab: TabId,
    }

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            browser: Option<&mut Browser>,
            is_loading: i32,
            can_go_back: i32,
            can_go_forward: i32,
        ) {
            if is_popup(browser) {
                return;
            }
            if is_loading == 0 {
                self.shared.report_blocked(self.tab);
            }
            self.shared.send(EngineEvent::LoadingState {
                tab: self.tab,
                loading: is_loading != 0,
                can_back: can_go_back != 0,
                can_forward: can_go_forward != 0,
            });
        }

        fn on_load_start(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _transition_type: TransitionType,
        ) {
            let Some(frame) = frame else { return };
            if frame.is_main() != 0
                && let Some(browser) = browser.filter(|b| b.is_popup() == 0)
            {
                crate::runtime::whiten(browser);
                self.shared.reset_blocked(self.tab);
                self.shared.drop_asks(self.tab);
                self.shared.set_translator(self.tab, None);
                self.shared.page_use(self.tab, PageUse::new_page);
                self.shared.send(EngineEvent::LoadStart { tab: self.tab });
            }
            // Even an empty script creates the page's context: hiding ads and Ctrl+wheel
            // start there, also in pages without scripts.
            frame.execute_java_script(Some(&CefString::from(";")), None, 0);
        }

        fn on_load_end(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            http_status_code: i32,
        ) {
            let Some(frame) = frame.filter(|f| f.is_main() != 0) else { return };
            if !is_popup(browser) {
                self.shared.send(EngineEvent::LoadEnd { tab: self.tab, http_status: http_status_code });
                crate::translate::ask_language(frame);
                crate::reader::ask(frame);
            }
        }

        fn on_load_error(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            error_code: Errorcode,
            error_text: Option<&CefString>,
            failed_url: Option<&CefString>,
        ) {
            let code = sys::cef_errorcode_t::from(error_code);
            // Aborted loads (a new navigation, a download) are not errors.
            if code == sys::cef_errorcode_t::ERR_ABORTED || is_popup(browser) || !frame.is_some_and(|f| f.is_main() != 0) {
                return;
            }
            self.shared.send(EngineEvent::LoadError {
                tab: self.tab,
                url: s(failed_url),
                code: code as i32,
                text: s(error_text),
            });
        }
    }
}

wrap_life_span_handler! {
    struct AeroLifeSpan {
        shared: Arc<Shared>,
        tab: TabId,
    }

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: i32,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            user_gesture: i32,
            popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut i32>,
        ) -> i32 {
            let url = s(target_url);
            let size = popup_features
                .filter(|f| f.width_set != 0 && f.height_set != 0)
                .map(|f| (f.width, f.height));
            let kind = classify_popup(PopupRequest {
                user_gesture: user_gesture != 0,
                disposition: disposition(target_disposition),
                size,
                blank: url.is_empty() || url == "about:blank",
            });
            if let PopupKind::Window { w, h } = kind {
                if let Ok(mut tabs) = self.shared.tabs.lock() {
                    tabs.popup_size = Some((w, h));
                }
                return 0;
            }
            self.shared.send(EngineEvent::OpenRequested { opener: self.tab, url, kind });
            1
        }

        fn on_after_created(&self, browser: Option<&mut Browser>) {
            let Some(browser) = browser.cloned() else { return };
            crate::runtime::whiten(&browser);
            crate::chrome::set_preferences(&browser);
            let hwnd = browser.host().map(|h| h.window_handle().0 as isize);
            let pending = {
                let Ok(mut tabs) = self.shared.tabs.lock() else { return };
                // Popups we allowed have their own top-level window.
                if browser.is_popup() != 0 {
                    let size = tabs.popup_size.take();
                    tabs.popups.push(browser.clone());
                    // Its window comes after this callback.
                    crate::ui_task::post_ui(move || crate::runtime::dress_popup(&browser, size));
                    return;
                }
                if let Some(h) = hwnd {
                    tabs.hwnds.insert(self.tab, h);
                }
                tabs.live.insert(self.tab, browser.clone());
                tabs.pending.remove(&self.tab).unwrap_or_default()
            };
            if pending.close
                && let Some(host) = browser.host()
            {
                host.close_browser(1);
                return;
            }
            if let (Some(h), Some(parent)) = (hwnd, pending.parent) {
                crate::runtime::set_parent(h, parent);
            }
            if let Some(r) = pending.bounds {
                crate::runtime::apply_bounds(&browser, r);
            }
            if let Some(s) = pending.shape {
                crate::runtime::apply_shape(&browser, s);
            }
            if let Some(v) = pending.visible {
                crate::runtime::apply_visible(&browser, v);
            }
            if let Some((url, script)) = pending.scripted {
                crate::runtime::open_with_script(&browser, url, &script);
            }
            if let Some(url) = pending.url
                && let Some(frame) = browser.main_frame()
            {
                frame.load_url(Some(&CefString::from(url.as_str())));
            }
            if pending.focus
                && let Some(host) = browser.host()
            {
                host.set_focus(1);
            }
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            if let Some(b) = browser.filter(|b| b.is_popup() != 0) {
                let id = b.identifier();
                if let Ok(mut tabs) = self.shared.tabs.lock() {
                    tabs.popups.retain(|p| p.identifier() != id);
                }
                self.shared.send(EngineEvent::PopupClosed);
                return;
            }
            if let Ok(mut tabs) = self.shared.tabs.lock() {
                tabs.live.remove(&self.tab);
                tabs.hwnds.remove(&self.tab);
            }
            self.shared.reset_blocked(self.tab);
            self.shared.drop_asks(self.tab);
            let slept = self.shared.uses.lock().ok().and_then(|mut u| u.remove(&self.tab)).is_some_and(|u| u.sleeping);
            let tab = self.tab;
            self.shared.send(if slept { EngineEvent::Slept { tab } } else { EngineEvent::Closed { tab } });
        }
    }
}
