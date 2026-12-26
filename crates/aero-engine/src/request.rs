//! Requests: content blocking, "open in new tab" clicks, crashed renderers.

use crate::client::{Shared, disposition, is_popup, s, uf};
use aero_core::compat::changes_engine;
use aero_core::engine::{EngineEvent, PopupKind};
use aero_core::filter::{RequestFilter, ResourceKind};
use aero_core::ids::TabId;
use aero_core::popup::Disposition;
use cef::*;
use std::sync::Arc;

wrap_request_handler! {
    pub struct AeroRequest {
        shared: Arc<Shared>,
        tab: TabId,
    }

    impl RequestHandler {
        /// Also for every address a page redirects to.
        fn on_before_browse(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: i32,
            _is_redirect: i32,
        ) -> i32 {
            let (Some(browser), Some(frame), Some(request)) = (browser, frame, request) else { return 0 };
            let url = uf(&request.url());
            let popup = browser.is_popup() != 0;
            let Some(danger) = self.shared.filter().and_then(|f| f.danger(&url)) else {
                if popup || frame.is_main() == 0 {
                    return 0;
                }
                let sends_form = uf(&request.method()) != "GET";
                let sites = self.shared.compat.read().ok().and_then(|c| c.clone());
                let leaves = sites.is_some_and(|s| changes_engine(&s, false, &uf(&frame.url()), &url, sends_form));
                if leaves {
                    self.shared.send(EngineEvent::ChangesEngine { tab: self.tab, url });
                }
                return leaves as i32;
            };
            if frame.is_main() == 0 {
                if !popup {
                    self.shared.count_blocked(self.tab);
                }
            } else if popup {
                // It has no place for the warning; a tab does.
                let kind = PopupKind::Tab { foreground: true };
                self.shared.send(EngineEvent::OpenRequested { opener: self.tab, url, kind });
                let popup = browser.clone();
                crate::ui_task::post_ui(move || {
                    if let Some(h) = popup.host() {
                        h.close_browser(1);
                    }
                });
            } else {
                let shown = self.shared.page_use(self.tab, |u| u.committed);
                let from = shown.then(|| uf(&frame.url())).filter(|u| !u.is_empty());
                self.shared.send(EngineEvent::Dangerous { tab: self.tab, url, danger, from });
            }
            1
        }

        // Ctrl+click and middle click arrive here, not in `on_before_popup`.
        fn on_open_urlfrom_tab(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            target_url: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            _user_gesture: i32,
        ) -> i32 {
            let foreground = match disposition(target_disposition) {
                Disposition::CurrentTab => return 0,
                Disposition::NewBackgroundTab => false,
                _ => true,
            };
            self.shared.send(EngineEvent::OpenRequested {
                opener: self.tab,
                url: s(target_url),
                kind: PopupKind::Tab { foreground },
            });
            1
        }

        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
            _is_navigation: i32,
            _is_download: i32,
            request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut i32>,
        ) -> Option<ResourceRequestHandler> {
            let filter = self.shared.filter()?;
            Some(AeroResource::new(self.shared.clone(), self.tab, filter, s(request_initiator)))
        }

        fn on_render_process_terminated(
            &self,
            browser: Option<&mut Browser>,
            _status: TerminationStatus,
            _error_code: i32,
            _error_string: Option<&CefString>,
        ) {
            if !is_popup(browser) {
                self.shared.send(EngineEvent::Crashed { tab: self.tab });
            }
        }
    }
}

wrap_resource_request_handler! {
    struct AeroResource {
        shared: Arc<Shared>,
        tab: TabId,
        filter: Arc<dyn RequestFilter>,
        initiator: String,
    }

    impl ResourceRequestHandler {
        fn on_before_resource_load(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            let Some(request) = request else { return ReturnValue::CONTINUE };
            let Some(kind) = kind(request.resource_type()) else { return ReturnValue::CONTINUE };
            // Third-party rules compare against the page in the tab, also for
            // requests made by its iframes. Workers have no frame.
            let page = browser
                .as_ref()
                .and_then(|b| b.main_frame())
                .map(|f| uf(&f.url()))
                .filter(|u| !u.is_empty())
                .unwrap_or_else(|| self.initiator.clone());
            if !self.filter.should_block(&uf(&request.url()), &page, kind) {
                return ReturnValue::CONTINUE;
            }
            if !is_popup(browser) {
                self.shared.count_blocked(self.tab);
            }
            ReturnValue::CANCEL
        }

        fn on_resource_response(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            response: Option<&mut Response>,
        ) -> i32 {
            if let (false, Some(request), Some(response)) = (is_popup(browser), request, response) {
                crate::stuck::on_response(&self.shared, self.tab, request, response);
            }
            0
        }

        fn resource_response_filter(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            response: Option<&mut Response>,
        ) -> Option<ResponseFilter> {
            if is_popup(browser) {
                return None;
            }
            crate::stuck::reader(&self.shared, self.tab, request?, response?)
        }
    }
}

/// `None` for the page itself, which is never blocked.
fn kind(t: ResourceType) -> Option<ResourceKind> {
    Some(match t {
        ResourceType::MAIN_FRAME | ResourceType::NAVIGATION_PRELOAD_MAIN_FRAME => return None,
        ResourceType::SUB_FRAME | ResourceType::NAVIGATION_PRELOAD_SUB_FRAME => ResourceKind::Document,
        ResourceType::SCRIPT | ResourceType::WORKER | ResourceType::SHARED_WORKER | ResourceType::SERVICE_WORKER => {
            ResourceKind::Script
        }
        ResourceType::IMAGE | ResourceType::FAVICON => ResourceKind::Image,
        ResourceType::STYLESHEET => ResourceKind::Stylesheet,
        ResourceType::XHR => ResourceKind::Xhr,
        ResourceType::MEDIA => ResourceKind::Media,
        ResourceType::FONT_RESOURCE => ResourceKind::Font,
        _ => ResourceKind::Other,
    })
}
