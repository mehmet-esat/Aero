//! Translation, the reading view and what they ask of a page. The scripts are those of
//! the other engine. They run in a world of their own: it sees the same document, but the
//! page sees neither the scripts nor the function they report with.

use crate::view::{self, View};
use crate::{Shared, cdp};
use aero_core::engine::{EngineEvent, Reading};
use aero_core::ids::TabId;
use aero_core::lang::{self, tr};
use aero_core::translate::Translator;
use serde_json::{Value, json};
use std::sync::Arc;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use windows::core::Result;

const NAME: &str = "aero";
/// The function the scripts report with: kind, number, text.
const SAY: &str = "aeroSay";
const TRANSLATE: &str = include_str!("../../aero-engine/src/translate.js");
const READER: &str = include_str!("../../aero-engine/src/reader.js");
const LANGUAGE: &str = include_str!("../../aero-engine/src/language.js");

/// For a new page view.
pub fn listen(shared: &Arc<Shared>, tab: TabId, page: &ICoreWebView2) -> Result<()> {
    let s = shared.clone();
    cdp::on(page, "Runtime.bindingCalled", move |said| {
        let Some(v) = view::get(tab).filter(|v| said["name"] == SAY && v.world.get() == said["executionContextId"].as_i64()) else { return };
        let what: Value = said["payload"].as_str().and_then(|p| serde_json::from_str(p).ok()).unwrap_or_default();
        let (id, text) = (what[1].as_i64().unwrap_or(0), what[2].as_str().unwrap_or_default());
        match what[0].as_str() {
            Some("translate") => texts(&s, &v, id, text),
            Some("reader") => s.send(read(tab, id, text)),
            _ => {}
        }
    })
}

/// Runs a script in our world of the page there now, and hands on what it gives.
fn run(v: &View, script: String, then: impl FnOnce(Value) + 'static) {
    let Some(page) = v.page() else { return };
    let tab = v.tab;
    let at = page.clone();
    let go = move |world: i64| {
        let params = json!({ "expression": script, "contextId": world, "returnByValue": true });
        cdp::call(&at, "Runtime.evaluate", &params, move |said| then(said["result"]["value"].clone()));
    };
    if let Some(world) = v.world.get() {
        return go(world);
    }
    let of = v.document.get();
    cdp::call(&page.clone(), "Page.getFrameTree", &json!({}), move |tree| {
        let params = json!({ "frameId": tree["frameTree"]["frame"]["id"], "worldName": NAME });
        cdp::call(&page.clone(), "Page.createIsolatedWorld", &params, move |made| {
            // Another page may have come meanwhile.
            let Some(v) = view::get(tab).filter(|v| v.document.get() == of) else { return };
            if let Some(world) = made["executionContextId"].as_i64() {
                v.world.set(Some(world));
                // By its number: worlds are only found by name after `Runtime.enable`.
                cdp::call(&page, "Runtime.addBinding", &json!({ "name": SAY, "executionContextId": world }), move |_| go(world));
            }
        });
    });
}

fn reader(call: &str) -> String {
    format!("(globalThis.aeroReader??=({READER})((w,t)=>{SAY}(JSON.stringify(['reader',w,t])))).{call}")
}

/// A page is there: which language is it in, and is there something to read?
pub fn look(shared: &Arc<Shared>, v: &View) {
    let (s, tab) = (shared.clone(), v.tab);
    run(v, LANGUAGE.into(), move |code| {
        s.send(EngineEvent::Language { tab, code: code.as_str().unwrap_or_default().into() });
        let Some(v) = view::get(tab) else { return };
        run(&v, format!("+{}", reader("probe('')")), move |n| s.send(read(tab, n.as_i64().unwrap_or(0), "")));
    });
}

/// The numbers are those of `reader.js`.
fn read(tab: TabId, what: i64, text: &str) -> EngineEvent {
    let state = match what {
        1 | 3 => Reading::Possible,
        2 => Reading::Open,
        4 => return EngineEvent::ReaderLook { tab, look: text.into() },
        5 => Reading::Nothing,
        _ => Reading::No,
    };
    EngineEvent::Reader { tab, state }
}

/// `look` is what the page last said of how the text shall look; `None` closes.
pub fn set_reader(v: &View, look: Option<String>) {
    let call = match look {
        Some(look) => format!("open({})", json!(format!("{look}\n{}", words()))),
        None => "close('')".into(),
    };
    run(v, format!("void {}", reader(&call)), |_| {});
}

/// For the view, a line each, in the order `reader.js` reads them.
fn words() -> String {
    [
        lang::current().locale,
        tr("{0} min read"),
        tr("Open the YouTube video"),
        tr("Smaller text"),
        tr("Larger text"),
        tr("Change the typeface"),
        tr("Line width"),
        tr("Dark"),
        tr("Sepia"),
        tr("Light"),
        tr("Leave the reading view"),
    ]
    .join("\n")
}

pub fn translate(v: &View, by: Arc<dyn Translator>) {
    *v.translator.borrow_mut() = Some(by);
    let send = format!("(i,t)=>{SAY}(JSON.stringify(['translate',i,t]))");
    run(v, format!("void(globalThis.aeroTranslation??=({TRANSLATE})({send}))"), |_| {});
}

pub fn undo_translation(v: &View) {
    v.translator.take();
    run(v, "globalThis.aeroTranslation?.undo();globalThis.aeroTranslation=null".into(), |_| {});
}

/// The page's texts, on their way to the translator and back.
fn texts(shared: &Arc<Shared>, v: &View, id: i64, texts: &str) {
    let tab = v.tab;
    if id < 0 {
        return shared.send(EngineEvent::Translated { tab, error: None });
    }
    let Some(by) = v.translator.borrow().clone() else { return };
    let (s, texts, of) = (shared.clone(), texts.to_string(), v.document.get());
    std::thread::spawn(move || {
        let result = by.translate(&texts);
        s.jobs.post(move |s| {
            let Some(v) = view::get(tab).filter(|v| v.document.get() == of) else { return };
            let answer = json!(result.as_deref().unwrap_or(""));
            run(&v, format!("globalThis.aeroTranslation?.reply({id},{answer})"), |_| {});
            if let Err(e) = result {
                s.send(EngineEvent::Translated { tab, error: Some(e) });
            }
        });
    });
}
