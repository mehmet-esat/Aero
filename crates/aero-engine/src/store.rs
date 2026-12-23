//! The button of the Chrome Web Store's pages. It works only in Chrome itself,
//! so here it asks Aero for the extension instead.

use crate::client::{Shared, uf};
use aero_core::engine::EngineEvent;
use aero_core::ids::TabId;
use cef::*;

const STORE: &str = "https://chromewebstore.google.com/";
const ADD: &str = "aero.store.add";
const SCRIPT: &str = include_str!("store.js");

/// Runs in the renderer for every new page.
pub fn take_over_button(frame: &mut Frame, context: &mut V8Context) {
    if frame.is_main() == 0 || !uf(&frame.url()).starts_with(STORE) {
        return;
    }
    let mut run = None;
    context.eval(Some(&CefString::from(SCRIPT)), None, 0, Some(&mut run), Some(&mut None));
    let mut handler = StoreAdd::new(frame.clone());
    let add = v8_value_create_function(Some(&CefString::from("add")), Some(&mut handler));
    if let Some(run) = run.filter(|r| r.is_function() != 0) {
        run.execute_function(None, Some(&[add]));
    }
}

wrap_v8_handler! {
    struct StoreAdd {
        frame: Frame,
    }

    impl V8Handler {
        fn execute(
            &self,
            _name: Option<&CefString>,
            _object: Option<&mut V8Value>,
            _arguments: Option<&[Option<V8Value>]>,
            _retval: Option<&mut Option<V8Value>>,
            _exception: Option<&mut CefString>,
        ) -> i32 {
            if let Some(mut m) = process_message_create(Some(&CefString::from(ADD))) {
                self.frame.send_process_message(ProcessId::BROWSER, Some(&mut m));
            }
            1
        }
    }
}

/// Takes the renderer's report in the browser process. Which extension it is
/// the shell reads from the tab's address, not from the page.
pub fn on_message(shared: &Shared, tab: TabId, message: &mut ProcessMessage) -> bool {
    let ours = uf(&message.name()) == ADD;
    if ours {
        shared.send(EngineEvent::StoreButton { tab });
    }
    ours
}
