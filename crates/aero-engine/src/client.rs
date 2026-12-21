//! Per-tab CEF client: turns CEF callbacks into `EngineEvent`s.

use aero_core::engine::{EngineEvent, PopupKind};
use aero_core::geometry::PhysRect;
use aero_core::ids::TabId;
use cef::*;
use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

/// What the shell asked for before CEF finished creating the browser.
#[derive(Default)]
pub struct Pending {
    pub url: Option<String>,
    pub bounds: Option<PhysRect>,
    pub visible: Option<bool>,
}

#[derive(Default)]
pub struct Tabs {
    pub live: HashMap<TabId, Browser>,
    pub pending: HashMap<TabId, Pending>,
}

pub struct Shared {
    pub tx: Sender<EngineEvent>,
    pub tabs: Mutex<Tabs>,
}

impl Shared {
    pub fn send(&self, ev: EngineEvent) {
        let _ = self.tx.send(ev);
    }

    pub fn browser(&self, tab: TabId) -> Option<Browser> {
        self.tabs.lock().ok()?.live.get(&tab).cloned()
    }

    pub fn live_count(&self) -> usize {
        self.tabs.lock().map(|t| t.live.len()).unwrap_or(0)
    }
}

fn s(v: Option<&CefString>) -> String {
    v.map(CefString::to_string).unwrap_or_default()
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
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            url: Option<&CefString>,
        ) {
            if frame.is_some_and(|f| f.is_main() != 0) {
                self.shared.send(EngineEvent::AddressChanged { tab: self.tab, url: s(url) });
            }
        }

        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            self.shared.send(EngineEvent::TitleChanged { tab: self.tab, title: s(title) });
        }

        fn on_fullscreen_mode_change(&self, _browser: Option<&mut Browser>, fullscreen: i32) {
            self.shared.send(EngineEvent::Fullscreen { tab: self.tab, on: fullscreen != 0 });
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
            _browser: Option<&mut Browser>,
            is_loading: i32,
            can_go_back: i32,
            can_go_forward: i32,
        ) {
            self.shared.send(EngineEvent::LoadingState {
                tab: self.tab,
                loading: is_loading != 0,
                can_back: can_go_back != 0,
                can_forward: can_go_forward != 0,
            });
        }

        fn on_load_end(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            http_status_code: i32,
        ) {
            if frame.is_some_and(|f| f.is_main() != 0) {
                self.shared.send(EngineEvent::LoadEnd { tab: self.tab, http_status: http_status_code });
            }
        }

        fn on_load_error(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            error_code: Errorcode,
            error_text: Option<&CefString>,
            failed_url: Option<&CefString>,
        ) {
            let code = sys::cef_errorcode_t::from(error_code);
            // Aborted loads (a new navigation, a download) are not errors.
            if code == sys::cef_errorcode_t::ERR_ABORTED || !frame.is_some_and(|f| f.is_main() != 0) {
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
            _user_gesture: i32,
            popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut i32>,
        ) -> i32 {
            // A sized window.open (OAuth sign-in and the like) stays a real popup
            // so `window.opener` keeps working; everything else becomes a tab.
            if let Some(f) = popup_features
                && f.is_popup != 0
                && f.width_set != 0
            {
                return 0;
            }
            let foreground = target_disposition != WindowOpenDisposition::NEW_BACKGROUND_TAB;
            self.shared.send(EngineEvent::OpenRequested {
                opener: self.tab,
                url: s(target_url),
                kind: PopupKind::Tab { foreground },
            });
            1
        }

        fn on_after_created(&self, browser: Option<&mut Browser>) {
            let Some(browser) = browser.cloned() else { return };
            // Popups we allowed get their own top-level window; only track our tabs.
            if browser.is_popup() != 0 {
                return;
            }
            let pending = {
                let Ok(mut tabs) = self.shared.tabs.lock() else { return };
                tabs.live.insert(self.tab, browser.clone());
                tabs.pending.remove(&self.tab).unwrap_or_default()
            };
            if let Some(r) = pending.bounds {
                crate::runtime::apply_bounds(&browser, r);
            }
            if let Some(v) = pending.visible {
                crate::runtime::apply_visible(&browser, v);
            }
            if let Some(url) = pending.url
                && let Some(frame) = browser.main_frame()
            {
                frame.load_url(Some(&CefString::from(url.as_str())));
            }
        }

        fn do_close(&self, browser: Option<&mut Browser>) -> i32 {
            // Returning 1 stops CEF from sending WM_CLOSE to our top-level
            // window (closing a tab must not close the whole browser). We then
            // destroy the tab's own window, which lets CEF finish the close.
            if let Some(hwnd) = browser.and_then(|b| b.host()).map(|h| h.window_handle().0 as isize) {
                crate::ui_task::post_ui(move || unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd as _);
                });
            }
            1
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            if browser.is_some_and(|b| b.is_popup() != 0) {
                return;
            }
            if let Ok(mut tabs) = self.shared.tabs.lock() {
                tabs.live.remove(&self.tab);
            }
            self.shared.send(EngineEvent::Closed { tab: self.tab });
        }
    }
}
