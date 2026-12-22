//! Translates the texts of a page in place, see `translate.js`.
//!
//! Page and browser talk through process messages and a function only our
//! script holds: a page can neither ask for translations nor read the user's key.

use crate::client::{Shared, uf};
use crate::ui_task::on_ui;
use aero_core::engine::EngineEvent;
use aero_core::ids::TabId;
use aero_core::translate::Translator;
use cef::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

const START: &str = "aero.translate";
const UNDO: &str = "aero.translate.undo";
/// Page to browser: number, JSON list of texts. Back: number, JSON or nothing.
const TEXTS: &str = "aero.translate.texts";
const LANG: &str = "aero.lang";

const SCRIPT: &str = include_str!("translate.js");

/// Two letters, or nothing if it cannot be told. Many pages do not say it, or
/// say "en" out of habit, so the words have a say too.
const DETECT: &str = r"(()=>{const l=(document.documentElement.lang||'').slice(0,2).toLowerCase();
const t=(document.body?.innerText||'').slice(0,6000).toLowerCase(),n=r=>(t.match(r)||[]).length;
const tr=n(/(?<=\s)(ve|bir|bu|için|ile|da|de|çok|daha|olarak)(?=\s)/g),en=n(/(?<=\s)(the|and|of|to|in|is|for|with|that)(?=\s)/g);
if(tr>5&&tr>en*2)return'tr';if(en>5&&en>tr*2)return'en';return l})()";

fn send(frame: &Frame, to: ProcessId, name: &str, id: i32, text: &str) {
    if let Some(mut m) = process_message_create(Some(&CefString::from(name))) {
        if let Some(list) = m.argument_list() {
            list.set_int(0, id);
            list.set_string(1, Some(&CefString::from(text)));
        }
        frame.send_process_message(to, Some(&mut m));
    }
}

// ---------- browser process ----------

pub fn start(shared: &Shared, tab: TabId, browser: &Browser, translator: Arc<dyn Translator>) {
    shared.set_translator(tab, Some(translator));
    if let Some(f) = browser.main_frame() {
        send(&f, ProcessId::RENDERER, START, 0, "");
    }
}

pub fn undo(shared: &Shared, tab: TabId, browser: &Browser) {
    shared.set_translator(tab, None);
    if let Some(f) = browser.main_frame() {
        send(&f, ProcessId::RENDERER, UNDO, 0, "");
    }
}

pub fn ask_language(frame: &Frame) {
    send(frame, ProcessId::RENDERER, LANG, 0, "");
}

pub fn on_message(shared: &Arc<Shared>, tab: TabId, frame: Option<&mut Frame>, message: &mut ProcessMessage) -> bool {
    let (name, Some(args), Some(frame)) = (uf(&message.name()), message.argument_list(), frame) else { return false };
    let (id, text) = (args.int(0), uf(&args.string(1)));
    match name.as_str() {
        LANG => shared.send(EngineEvent::Language { tab, code: text }),
        TEXTS if id < 0 => shared.send(EngineEvent::Translated { tab, error: None }),
        TEXTS => {
            let Some(translator) = shared.translator(tab) else { return true };
            let (shared, frame) = (shared.clone(), frame.clone());
            std::thread::spawn(move || {
                let result = translator.translate(&text);
                on_ui(move || {
                    // The page may have gone meanwhile.
                    if frame.is_valid() == 0 {
                        return;
                    }
                    send(&frame, ProcessId::RENDERER, TEXTS, id, result.as_deref().unwrap_or(""));
                    if let Err(e) = result {
                        shared.send(EngineEvent::Translated { tab, error: Some(e) });
                    }
                });
            });
        }
        _ => return false,
    }
    true
}

// ---------- renderer process ----------

thread_local! {
    /// The running translation of each frame: its context and `{reply, undo}`.
    static RUNNING: RefCell<HashMap<String, (V8Context, V8Value)>> = RefCell::default();
}

/// The frame's page has gone.
pub fn forget(frame: &Frame) {
    RUNNING.with_borrow_mut(|r| r.remove(&uf(&frame.identifier())));
}

pub fn on_renderer_message(frame: &mut Frame, message: &mut ProcessMessage) -> bool {
    let name = uf(&message.name());
    let args = message.argument_list();
    let (id, text) = args.map_or((0, String::new()), |a| (a.int(0), uf(&a.string(1))));
    let key = uf(&frame.identifier());
    match name.as_str() {
        LANG => {
            let mut lang = None;
            if let Some(c) = frame.v8_context() {
                c.eval(Some(&CefString::from(DETECT)), None, 0, Some(&mut lang), Some(&mut None));
            }
            let lang = lang.filter(|l| l.is_string() != 0).map(|l| uf(&l.string_value())).unwrap_or_default();
            send(frame, ProcessId::BROWSER, LANG, 0, &lang);
        }
        START => {
            if RUNNING.with_borrow(|r| r.contains_key(&key)) {
                return true;
            }
            let Some(context) = frame.v8_context() else { return true };
            context.enter();
            let mut run = None;
            context.eval(Some(&CefString::from(SCRIPT)), None, 0, Some(&mut run), Some(&mut None));
            let mut handler = TextsOut::new(frame.clone());
            let out = v8_value_create_function(Some(&CefString::from("send")), Some(&mut handler));
            let made = run.filter(|f| f.is_function() != 0).and_then(|f| f.execute_function(None, Some(&[out])));
            context.exit();
            if let Some(made) = made {
                RUNNING.with_borrow_mut(|r| r.insert(key, (context, made)));
            }
        }
        TEXTS => call(&key, "reply", id, &text),
        UNDO => {
            call(&key, "undo", 0, "");
            RUNNING.with_borrow_mut(|r| r.remove(&key));
        }
        _ => return false,
    }
    true
}

fn call(frame: &str, name: &str, id: i32, text: &str) {
    // Cloned first: the script may call back into `RUNNING`'s owner.
    let Some((context, made)) = RUNNING.with_borrow(|r| r.get(frame).cloned()) else { return };
    context.enter();
    if let Some(f) = made.value_bykey(Some(&CefString::from(name))) {
        f.execute_function(None, Some(&[v8_value_create_int(id), v8_value_create_string(Some(&CefString::from(text)))]));
    }
    context.exit();
}

wrap_v8_handler! {
    struct TextsOut {
        frame: Frame,
    }

    impl V8Handler {
        fn execute(
            &self,
            _name: Option<&CefString>,
            _object: Option<&mut V8Value>,
            arguments: Option<&[Option<V8Value>]>,
            _retval: Option<&mut Option<V8Value>>,
            _exception: Option<&mut CefString>,
        ) -> i32 {
            if let Some([Some(id), Some(texts)]) = arguments {
                send(&self.frame, ProcessId::BROWSER, TEXTS, id.int_value(), &uf(&texts.string_value()));
            }
            1
        }
    }
}
