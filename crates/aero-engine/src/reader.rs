//! The reading view, see `reader.js`. Page and browser talk as for a translation: with
//! process messages and a function that only our script holds.

use crate::client::{Shared, uf};
use aero_core::engine::{EngineEvent, Reading};
use aero_core::ids::TabId;
use aero_core::lang::{self, tr};
use cef::*;
use std::cell::RefCell;
use std::collections::HashMap;

const READER: &str = "aero.reader";
/// To the page.
const PROBE: i32 = 0;
const OPEN: i32 = 1;
const CLOSE: i32 = 2;
/// From the page; `reader.js` knows them, too.
const ARTICLE: i32 = 1;
const OPENED: i32 = 2;
const CLOSED: i32 = 3;
const LOOK: i32 = 4;
const NOTHING: i32 = 5;

const SCRIPT: &str = include_str!("reader.js");

fn send(frame: &Frame, to: ProcessId, what: i32, text: &str) {
    if let Some(mut m) = process_message_create(Some(&CefString::from(READER))) {
        if let Some(list) = m.argument_list() {
            list.set_int(0, what);
            list.set_string(1, Some(&CefString::from(text)));
        }
        frame.send_process_message(to, Some(&mut m));
    }
}

// ---------- browser process ----------

/// Whether there is something to read; answered with an event.
pub fn ask(frame: &Frame) {
    send(frame, ProcessId::RENDERER, PROBE, "");
}

/// `look` is what the page last said of how the text shall look; `None` closes.
pub fn set(browser: &Browser, look: Option<&str>) {
    if let Some(f) = browser.main_frame() {
        match look {
            Some(look) => send(&f, ProcessId::RENDERER, OPEN, &format!("{look}\n{}", words())),
            None => send(&f, ProcessId::RENDERER, CLOSE, ""),
        }
    }
}

/// For the view, a line each, in the order `reader.js` reads them. The page's process
/// does not know the language.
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

pub fn on_message(shared: &Shared, tab: TabId, message: &mut ProcessMessage) -> bool {
    if uf(&message.name()) != READER {
        return false;
    }
    let Some(args) = message.argument_list() else { return true };
    let event = |state| EngineEvent::Reader { tab, state };
    shared.send(match args.int(0) {
        ARTICLE | CLOSED => event(Reading::Possible),
        OPENED => event(Reading::Open),
        LOOK => EngineEvent::ReaderLook { tab, look: uf(&args.string(1)) },
        NOTHING => event(Reading::Nothing),
        _ => event(Reading::No),
    });
    true
}

// ---------- renderer process ----------

thread_local! {
    /// What `reader.js` gave back in each frame: its context and `{probe, open, close}`.
    static READERS: RefCell<HashMap<String, (V8Context, V8Value)>> = RefCell::default();
}

/// The frame's page has gone.
pub fn forget(frame: &Frame) {
    READERS.with_borrow_mut(|r| r.remove(&uf(&frame.identifier())));
}

pub fn on_renderer_message(frame: &mut Frame, message: &mut ProcessMessage) -> bool {
    if uf(&message.name()) != READER {
        return false;
    }
    let (what, text) = message.argument_list().map_or((PROBE, String::new()), |a| (a.int(0), uf(&a.string(1))));
    let key = uf(&frame.identifier());
    let known = READERS.with_borrow(|r| r.get(&key).cloned());
    let Some((context, reader)) = known.or_else(|| start(frame)) else { return true };
    let name = match what {
        OPEN => "open",
        CLOSE => "close",
        _ => "probe",
    };
    context.enter();
    let answer = reader
        .value_bykey(Some(&CefString::from(name)))
        .and_then(|f| f.execute_function(None, Some(&[v8_value_create_string(Some(&CefString::from(text.as_str())))])));
    context.exit();
    if what == PROBE {
        send(frame, ProcessId::BROWSER, answer.map_or(0, |a| a.int_value()), "");
    }
    true
}

fn start(frame: &mut Frame) -> Option<(V8Context, V8Value)> {
    let context = frame.v8_context()?;
    let mut run = None;
    context.eval(Some(&CefString::from(SCRIPT)), None, 0, Some(&mut run), Some(&mut None));
    context.enter();
    let out = v8_value_create_function(Some(&CefString::from("send")), Some(&mut Say::new(frame.clone())));
    let made = run.filter(|f| f.is_function() != 0).and_then(|f| f.execute_function(None, Some(&[out])));
    context.exit();
    let made = (context, made?);
    READERS.with_borrow_mut(|r| r.insert(uf(&frame.identifier()), made.clone()));
    Some(made)
}

wrap_v8_handler! {
    struct Say {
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
            if let Some([Some(what), Some(text)]) = arguments {
                send(&self.frame, ProcessId::BROWSER, what.int_value(), &uf(&text.string_value()));
            }
            1
        }
    }
}
