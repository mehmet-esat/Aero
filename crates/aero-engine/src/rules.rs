//! Gives every page and frame its content-blocking rules before its own code runs.
//!
//! The renderer asks the browser process with a blocking request to a scheme of
//! our own: a message could arrive after the page's first script. Pages can call
//! the scheme too; all they learn is which selectors are hidden.

use crate::client::{Shared, uf};
use cef::*;
use std::borrow::Cow;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use url::form_urlencoded;

const SCHEME: &str = "aerofilter";
/// Separates the parts of an answer; appears in no CSS or script.
const SEP: char = '\u{1}';

/// Asks for the rules. Frames without an address of their own get their parent's.
const ASK: &str = "(()=>{let u=location.href;if(!/^https?:/.test(u)){try{u=parent.location.href}catch{return}\
if(!/^https?:/.test(u))return}const q=`t=${self===top?1:0}&u=${encodeURIComponent(u)}`,x=new XMLHttpRequest;\
x.open('GET','aerofilter://rules/?'+q,false);x.send();performance.clearResourceTimings();\
return q+'\\u0001'+x.responseText})()";
const HIDE: &str = include_str!("rules.js");

/// Must run in every process, before CEF starts.
pub fn register_scheme(registrar: &SchemeRegistrar) {
    use sys::cef_scheme_options_t as o;
    let options = o::CEF_SCHEME_OPTION_STANDARD as i32
        | o::CEF_SCHEME_OPTION_SECURE as i32
        | o::CEF_SCHEME_OPTION_CORS_ENABLED as i32
        | o::CEF_SCHEME_OPTION_CSP_BYPASSING as i32
        | o::CEF_SCHEME_OPTION_FETCH_ENABLED as i32;
    registrar.add_custom_scheme(Some(&CefString::from(SCHEME)), options);
}

pub fn serve(shared: Arc<Shared>) {
    let context = shared.context();
    let mut factory = AeroRules::new(shared);
    if let Some(cx) = context {
        cx.register_scheme_handler_factory(Some(&CefString::from(SCHEME)), None, Some(&mut factory));
    }
}

/// Runs in the renderer for every new page and frame.
pub fn apply(context: &V8Context) {
    let eval = |code: &str| {
        let mut value = None;
        context.eval(Some(&CefString::from(code)), None, 0, Some(&mut value), Some(&mut None));
        value
    };
    let Some(answer) = eval(ASK).filter(|v| v.is_string() != 0) else { return };
    let answer = uf(&answer.string_value());
    let mut parts = answer.splitn(4, SEP);
    let (Some(query), Some(generic), Some(css), Some(script)) = (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return;
    };
    if !script.is_empty() {
        eval(script);
    }
    let text = |s: &str| v8_value_create_string(Some(&CefString::from(s)));
    if (!css.is_empty() || generic == "1")
        && let Some(hide) = eval(HIDE).filter(|f| f.is_function() != 0)
    {
        hide.execute_function(None, Some(&[text(css), v8_value_create_bool((generic == "1") as i32), text(query)]));
    }
}

/// Answers `rules` and `hide` requests; `page` is the address in the tab.
fn answer(shared: &Shared, url: &str, page: &str) -> String {
    let Some(filter) = shared.filter() else { return String::new() };
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let arg = |name: &str| {
        form_urlencoded::parse(query.as_bytes()).find(|(k, _)| k == name).map_or(Cow::Borrowed(""), |(_, v)| v)
    };
    let of = arg("u");
    // While a page is being opened, the tab may still report the old one.
    let page = if arg("t") == "1" || page.is_empty() { &*of } else { page };
    if path.contains("://hide") {
        let (classes, ids) = (arg("c"), arg("i"));
        let (classes, ids): (Vec<_>, Vec<_>) = (classes.split_whitespace().collect(), ids.split_whitespace().collect());
        return filter.hide(&of, page, &classes, &ids).join("\n");
    }
    let r = filter.page_rules(&of, page);
    format!("{}{SEP}{}{SEP}{}", r.generic as i32, r.css, r.script)
}

wrap_scheme_handler_factory! {
    struct AeroRules {
        shared: Arc<Shared>,
    }

    impl SchemeHandlerFactory {
        fn create(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _scheme_name: Option<&CefString>,
            request: Option<&mut Request>,
        ) -> Option<ResourceHandler> {
            let page = browser.and_then(|b| b.main_frame()).map(|f| uf(&f.url())).unwrap_or_default();
            let body = answer(&self.shared, &uf(&request?.url()), &page);
            Some(TextAnswer::new(Arc::new(body), Arc::default()))
        }
    }
}

wrap_resource_handler! {
    struct TextAnswer {
        body: Arc<String>,
        sent: Arc<AtomicUsize>,
    }

    impl ResourceHandler {
        fn open(
            &self,
            _request: Option<&mut Request>,
            handle_request: Option<&mut i32>,
            _callback: Option<&mut Callback>,
        ) -> i32 {
            if let Some(h) = handle_request {
                *h = 1;
            }
            1
        }

        fn response_headers(
            &self,
            response: Option<&mut Response>,
            response_length: Option<&mut i64>,
            _redirect_url: Option<&mut CefString>,
        ) {
            if let Some(r) = response {
                r.set_status(200);
                r.set_mime_type(Some(&CefString::from("text/plain")));
                r.set_charset(Some(&CefString::from("utf-8")));
                let set = |name: &str, value: &str| {
                    r.set_header_by_name(Some(&CefString::from(name)), Some(&CefString::from(value)), 1);
                };
                set("Access-Control-Allow-Origin", "*");
                set("Cache-Control", "no-store");
            }
            if let Some(l) = response_length {
                *l = self.body.len() as i64;
            }
        }

        fn read(
            &self,
            data_out: *mut u8,
            bytes_to_read: i32,
            bytes_read: Option<&mut i32>,
            _callback: Option<&mut ResourceReadCallback>,
        ) -> i32 {
            let from = self.sent.load(Ordering::Relaxed);
            let rest = &self.body.as_bytes()[from..];
            let n = rest.len().min(bytes_to_read.max(0) as usize);
            // `data_out` has room for `bytes_to_read` bytes.
            unsafe { std::ptr::copy_nonoverlapping(rest.as_ptr(), data_out, n) };
            self.sent.store(from + n, Ordering::Relaxed);
            if let Some(b) = bytes_read {
                *b = n as i32;
            }
            (n > 0) as i32
        }
    }
}
