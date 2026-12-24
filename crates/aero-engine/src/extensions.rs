//! Takes extensions in, and switches them on and off, while Aero runs. CEF has no
//! call for it, and what Chromium gets at its start it keeps. But Chromium's own
//! page for extensions can do it: that is opened in a browser nobody sees, told what
//! should work, and closed again. It asks for each folder with a window for choosing
//! one; the answer comes from here, and no window appears.

use crate::client::{Shared, s};
use crate::runtime::open_hidden;
use crate::ui_task::{on_ui, post_ui, post_ui_after};
use aero_core::engine::{EngineEvent, WantedExtension};
use aero_core::lang::tr;
use cef::*;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

/// Ids and versions.
type Working = Vec<(String, String)>;

const PAGE: &str = "chrome://extensions/";
/// Large ones take a second or two each.
const PATIENCE_MS: i64 = 60_000;

/// Makes exactly these extensions work, and reports what does then.
pub fn set(shared: &Arc<Shared>, want: Vec<WantedExtension>) {
    let round = Round(Arc::new(RoundState { want, folder: Mutex::default(), said: Mutex::new(false) }));
    let shared = shared.clone();
    on_ui(move || {
        let mut client = PageClient::new(shared.clone(), round);
        open_hidden(&shared, &mut client, PAGE);
    });
}

struct RoundState {
    want: Vec<WantedExtension>,
    /// The one Chromium asks for next.
    folder: Mutex<Option<usize>>,
    /// The shell knows how it ended.
    said: Mutex<bool>,
}

#[derive(Clone)]
struct Round(Arc<RoundState>);

impl Round {
    fn script(&self) -> String {
        let list: Vec<String> =
            self.0.want.iter().map(|w| format!("[{:?},{:?},{}]", w.id, w.version, w.fresh)).collect();
        include_str!("extensions.js").replace("WANT;", &format!("[{}];", list.join(",")))
    }

    /// Reports the end of this round, once.
    fn end(&self, shared: &Shared, working: Option<Working>, error: Option<String>) {
        let mut said = self.0.said.lock().unwrap_or_else(|e| e.into_inner());
        if !std::mem::replace(&mut *said, true) {
            shared.send(EngineEvent::ExtensionsSet { working, error });
        }
    }
}

/// Reads `aero-done id@version,id@version what went wrong`.
fn read_end(line: &str) -> Option<(Working, Option<String>)> {
    let (works, failed) = line.strip_prefix("aero-done ")?.split_once(' ')?;
    let works = works.split(',').filter_map(|w| w.split_once('@')).map(|(i, v)| (i.into(), v.into())).collect();
    Some((works, (!failed.is_empty()).then(|| failed.to_string())))
}

wrap_client! {
    struct PageClient {
        shared: Arc<Shared>,
        round: Round,
    }

    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(PageLife::new(self.shared.clone(), self.round.clone()))
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(PageLoad::new(self.round.clone()))
        }

        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(PageSays::new(self.shared.clone(), self.round.clone()))
        }

        fn dialog_handler(&self) -> Option<DialogHandler> {
            Some(PageAsks::new(self.round.clone()))
        }
    }
}

wrap_life_span_handler! {
    struct PageLife {
        shared: Arc<Shared>,
        round: Round,
    }

    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            let Some(browser) = browser else { return };
            if let Ok(mut t) = self.shared.tabs.lock() {
                // Closed along with the app, should it end now.
                t.popups.push(browser.clone());
            }
            if self.shared.quitting.load(Ordering::Relaxed) {
                close(&self.shared, browser.identifier());
                return;
            }
            let (shared, round, id) = (self.shared.clone(), self.round.clone(), browser.identifier());
            post_ui_after(PATIENCE_MS, move || {
                round.end(&shared, None, Some(tr("Chromium did not answer").into()));
                close(&shared, id);
            });
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            if let (Some(browser), Ok(mut t)) = (browser, self.shared.tabs.lock()) {
                t.popups.retain(|b| b.identifier() != browser.identifier());
            }
            self.round.end(&self.shared, None, None);
        }
    }
}

/// Not with a handle kept for it: one left over would hold up Chromium's end.
fn close(shared: &Shared, id: i32) {
    let found = shared.tabs.lock().ok().and_then(|t| t.popups.iter().find(|b| b.identifier() == id).cloned());
    if let Some(host) = found.and_then(|b| b.host()) {
        host.close_browser(1);
    }
}

wrap_load_handler! {
    struct PageLoad {
        round: Round,
    }

    impl LoadHandler {
        fn on_load_end(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, _http_status_code: i32) {
            if let Some(frame) = frame.filter(|f| f.is_main() != 0) {
                frame.execute_java_script(Some(&CefString::from(self.round.script().as_str())), None, 0);
            }
        }
    }
}

wrap_display_handler! {
    struct PageSays {
        shared: Arc<Shared>,
        round: Round,
    }

    impl DisplayHandler {
        fn on_console_message(
            &self,
            browser: Option<&mut Browser>,
            _level: LogSeverity,
            message: Option<&CefString>,
            _source: Option<&CefString>,
            _line: i32,
        ) -> i32 {
            let message = s(message);
            if let Some(i) = message.strip_prefix("aero-next ").and_then(|i| i.parse().ok()) {
                *self.round.0.folder.lock().unwrap_or_else(|e| e.into_inner()) = Some(i);
            } else if let Some((working, error)) = read_end(&message) {
                self.round.end(&self.shared, Some(working), error);
                if let Some(id) = browser.map(|b| b.identifier()) {
                    let shared = self.shared.clone();
                    post_ui(move || close(&shared, id));
                }
            }
            1
        }
    }
}

wrap_dialog_handler! {
    struct PageAsks {
        round: Round,
    }

    impl DialogHandler {
        fn on_file_dialog(
            &self,
            _browser: Option<&mut Browser>,
            _mode: FileDialogMode,
            _title: Option<&CefString>,
            _default_file_path: Option<&CefString>,
            _accept_filters: Option<&mut CefStringList>,
            _accept_extensions: Option<&mut CefStringList>,
            _accept_descriptions: Option<&mut CefStringList>,
            callback: Option<&mut FileDialogCallback>,
        ) -> i32 {
            let Some(callback) = callback.cloned() else { return 1 };
            let at = self.round.0.folder.lock().unwrap_or_else(|e| e.into_inner()).take();
            let folder = at.and_then(|i| self.round.0.want.get(i)).map(|w| w.folder.to_string_lossy().into_owned());
            // Not from within the question.
            post_ui(move || match folder {
                Some(folder) => {
                    let mut chosen = CefStringList::new();
                    chosen.append(&folder);
                    callback.cont(Some(&mut chosen));
                }
                None => callback.cancel(),
            });
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_page_says_at_the_end() {
        let one = ("abc".to_string(), "1.2".to_string());
        let two = ("def".to_string(), "3".to_string());
        assert_eq!(read_end("aero-done abc@1.2,def@3 "), Some((vec![one.clone(), two], None)));
        assert_eq!(read_end("aero-done abc@1.2 no; never"), Some((vec![one], Some("no; never".into()))));
        assert_eq!(read_end("aero-done  "), Some((vec![], None)));
        assert_eq!(read_end("something else"), None);
    }

    #[test]
    fn the_script_gets_the_list() {
        let want = vec![WantedExtension { id: "abc".into(), version: "1.2".into(), folder: "C:\\x".into(), fresh: true }];
        let round = Round(Arc::new(RoundState { want, folder: Mutex::default(), said: Mutex::new(false) }));
        assert!(round.script().contains(r#"const want = [["abc","1.2",true]];"#));
    }
}
