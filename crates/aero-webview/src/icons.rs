//! The large icon of a site. WebView2 hands out every icon at 16 pixels, so the files the
//! page names are read, too: over the browser's own connection, as some sites answer
//! nothing else, and without cookies.

use crate::view::get;
use crate::{Shared, cdp};
use aero_core::engine::EngineEvent;
use aero_core::ids::TabId;
use base64::Engine as _;
use serde_json::{Value, json};
use std::sync::Arc;
use webview2_com::ExecuteScriptCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use windows::core::w;

const MOST: usize = 1 << 20;

/// Tells the shell which icons the page names.
pub fn look(shared: &Arc<Shared>, tab: TabId, page: &ICoreWebView2, of: String) {
    let s = shared.clone();
    let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, said| {
        if let Ok(links) = serde_json::from_str::<String>(&said)
            && !links.is_empty()
        {
            s.send(EngineEvent::IconLinks { tab, page: of, links });
        }
        Ok(())
    }));
    let script = w!("[...document.querySelectorAll('link[rel*=icon i]')].slice(0, 30).map(l => l.outerHTML).filter(l => l.length < 2000).join('')");
    // SAFETY: valid pointers.
    let _ = unsafe { page.ExecuteScript(script, &done) };
}

/// Reads these files one by one; each that came is told.
pub fn read(shared: &Arc<Shared>, tab: TabId, of: String, urls: Vec<String>) {
    let Some(page) = get(tab).and_then(|v| v.page()) else { return };
    let (s, p) = (shared.clone(), page.clone());
    cdp::call(&page, "Page.getFrameTree", &json!({}), move |said| {
        if let Some(frame) = said["frameTree"]["frame"]["id"].as_str() {
            next(s, tab, p, frame.into(), of, urls.into_iter());
        }
    });
}

fn next(s: Arc<Shared>, tab: TabId, page: ICoreWebView2, frame: String, of: String, mut urls: std::vec::IntoIter<String>) {
    let Some(url) = urls.next() else { return };
    let ask = json!({ "frameId": frame, "url": url, "options": { "disableCache": false, "includeCredentials": false } });
    let p = page.clone();
    cdp::call(&page, "Network.loadNetworkResource", &ask, move |said| {
        let got = &said["resource"];
        let Some(stream) = got["stream"].as_str().map(str::to_string) else { return next(s, tab, p, frame, of, urls) };
        let fine = got["success"] == true;
        let q = p.clone();
        let then = move |file: Option<Vec<u8>>| {
            if let Some(file) = file.filter(|_| fine) {
                s.send(EngineEvent::IconFile { tab, page: of.clone(), file });
            }
            next(s, tab, q, frame, of, urls);
        };
        drain(p, stream, Vec::new(), then);
    });
}

fn drain(page: ICoreWebView2, stream: String, mut file: Vec<u8>, then: impl FnOnce(Option<Vec<u8>>) + 'static) {
    let p = page.clone();
    cdp::call(&page, "IO.read", &json!({ "handle": stream, "size": 256 << 10 }), move |said| {
        let part = bytes(&said);
        let whole = said["eof"] == true;
        let more = part.as_ref().is_some_and(|b| !b.is_empty()) && !whole;
        file.extend(part.iter().flatten());
        if more && file.len() <= MOST {
            return drain(p, stream, file, then);
        }
        cdp::call(&p, "IO.close", &json!({ "handle": stream }), |_| {});
        then((whole && part.is_some() && file.len() <= MOST).then_some(file));
    });
}

fn bytes(said: &Value) -> Option<Vec<u8>> {
    let data = said["data"].as_str()?;
    match said["base64Encoded"] == true {
        true => base64::engine::general_purpose::STANDARD.decode(data).ok(),
        false => Some(data.as_bytes().to_vec()),
    }
}
