//! Asks Chromium directly, as its developer tools do. Nothing of it can be seen by pages:
//! `Runtime.enable`, which some of them look for, is never used.

use crate::view::text;
use serde_json::{Value, json};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::core::{HSTRING, Interface, Result};

/// `then` gets what came back, `Null` if it failed.
pub fn call(page: &ICoreWebView2, method: &str, params: &Value, then: impl FnOnce(Value) + 'static) {
    let done = handler(then);
    // SAFETY: the texts outlive the call; the handler runs on this thread.
    let asked = unsafe { page.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(params.to_string()), &done) };
    if let Err(e) = asked {
        eprintln!("webview: {method}: {e}");
    }
}

/// Runs a script in the service worker of an extension, then goes on in any case.
pub fn in_background(page: &ICoreWebView2, extension: &str, script: String, then: impl FnOnce() + 'static) {
    let (p, start) = (page.clone(), format!("chrome-extension://{extension}/"));
    call(page, "Target.getTargets", &json!({}), move |said| {
        let is_it = |t: &&Value| t["type"] == "service_worker" && t["url"].as_str().is_some_and(|u| u.starts_with(&start));
        // It may be asleep.
        let Some(worker) = said["targetInfos"].as_array().and_then(|all| all.iter().find(is_it)) else { return then() };
        let attach = json!({ "targetId": worker["targetId"], "flatten": true });
        call(&p.clone(), "Target.attachToTarget", &attach, move |said| {
            let Some(session) = said["sessionId"].as_str().map(str::to_string) else { return then() };
            let q = p.clone();
            let detach = json!({ "sessionId": session });
            call_in(&p, &session, "Runtime.evaluate", &json!({ "expression": script }), move |_| {
                call(&q, "Target.detachFromTarget", &detach, |_| {});
                then();
            });
        });
    });
}

fn call_in(page: &ICoreWebView2, session: &str, method: &str, params: &Value, then: impl FnOnce(Value) + 'static) {
    let done = handler(then);
    // SAFETY: the texts outlive the call; the handler runs on this thread.
    let asked = page.cast::<ICoreWebView2_11>().and_then(|p| unsafe {
        p.CallDevToolsProtocolMethodForSession(&HSTRING::from(session), &HSTRING::from(method), &HSTRING::from(params.to_string()), &done)
    });
    if let Err(e) = asked {
        eprintln!("webview: {method}: {e}");
    }
}

fn handler(then: impl FnOnce(Value) + 'static) -> ICoreWebView2CallDevToolsProtocolMethodCompletedHandler {
    CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, said| {
        then(result.ok().and_then(|()| serde_json::from_str(&said).ok()).unwrap_or_default());
        Ok(())
    }))
}

/// `f` hears every event of this name.
pub fn on(page: &ICoreWebView2, event: &str, f: impl Fn(Value) + 'static) -> Result<()> {
    let heard = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
        // SAFETY: a valid pointer.
        let said = args.map(|a| text(|p| unsafe { a.ParameterObjectAsJson(p) })).unwrap_or_default();
        f(serde_json::from_str(&said).unwrap_or_default());
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: valid pointers; the handler runs on this thread.
    unsafe { page.GetDevToolsProtocolEventReceiver(&HSTRING::from(event))?.add_DevToolsProtocolEventReceived(&heard, &mut token) }
}
