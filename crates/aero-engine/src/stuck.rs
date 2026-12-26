//! Finds pages whose video this engine cannot play. Hints are cheap: a stream or a
//! video arrives, or the page is refused a format. Only after one is the page looked
//! at. Mostly the stream's own list says that its formats are missing here; then the
//! first look at an empty video is enough. Otherwise it has to stay empty for a while,
//! as it also is on a slow line.

use crate::client::{Shared, uf};
use crate::page_use::{Tell, ask, post_to};
use crate::ui_task::post_ui_after;
use aero_core::compat::only_missing_formats;
use aero_core::engine::EngineEvent;
use aero_core::ids::TabId;
use cef::*;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const LOOK_MS: i64 = 250;
const ANSWER_MS: i64 = 100;
/// Looks after one hint, and how many in a row an empty video needs without certainty.
const LOOKS: u32 = 16;
const EMPTY_LOOKS: u32 = 10;
/// More of a list is not read.
const MOST_LIST: usize = 256 * 1024;
/// Until the next hint counts. A stream gives one every few seconds.
const PAUSE: Duration = Duration::from_secs(12);

/// Found by `stuck.js`.
const MAIN: i32 = 1;
const SURE: i32 = 4;

/// How much a hint says; the numbers are those in `stuck.js`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub enum Hint {
    #[default]
    Video = 0,
    Stream = 1,
    /// Only formats that are missing here.
    Missing = 2,
}

const REFUSED: &str = "aero.refused";
const LOOK: &str = "aero.stuck";

/// Part of what is known about a tab's page.
#[derive(Default)]
pub struct Look {
    /// Which page it is about.
    page: u32,
    running: bool,
    hint: Hint,
    found: i32,
    rests_until: Option<Instant>,
}

impl Look {
    pub fn new_page(&mut self) {
        *self = Look { page: self.page + 1, ..Look::default() };
    }

    /// The page to look at, if it is time to.
    fn hint(&mut self, hint: Hint, now: Instant) -> Option<u32> {
        // A look that is under way uses it, too.
        let news = hint > self.hint;
        self.hint = self.hint.max(hint);
        if self.running || !news && self.rests_until.is_some_and(|t| now < t) {
            return None;
        }
        self.running = true;
        Some(self.page)
    }
}

/// What an answer from the network says about video, if anything.
fn hint_in(url: &str, status: i32, mime: &str) -> Option<Hint> {
    if !(200..300).contains(&status) {
        return None;
    }
    let path = url.split(['?', '#']).next().unwrap_or_default().to_ascii_lowercase();
    let mime = mime.to_ascii_lowercase();
    let list = path.ends_with(".m3u8") || path.ends_with(".mpd") || mime.contains("mpegurl") || mime == "application/dash+xml";
    match mime.as_str() {
        _ if list => Some(Hint::Stream),
        "video/mp4" | "video/quicktime" | "video/mp2t" => Some(Hint::Video),
        _ => None,
    }
}

fn hint_of(request: &Request, response: &Response) -> Option<Hint> {
    hint_in(&uf(&request.url()), response.status(), &uf(&response.mime_type()))
}

pub fn on_response(shared: &Arc<Shared>, tab: TabId, request: &Request, response: &Response) {
    if let Some(hint) = hint_of(request, response) {
        start(shared, tab, hint);
    }
}

/// Reads along when a stream's list arrives.
pub fn reader(shared: &Arc<Shared>, tab: TabId, request: &Request, response: &Response) -> Option<ResponseFilter> {
    (hint_of(request, response)? == Hint::Stream).then(|| ReadList::new(shared.clone(), tab, Arc::default()))
}

wrap_response_filter! {
    struct ReadList {
        shared: Arc<Shared>,
        tab: TabId,
        read: Arc<Mutex<Vec<u8>>>,
    }

    impl ResponseFilter {
        fn init_filter(&self) -> i32 {
            1
        }

        /// Hands everything on as it is.
        fn filter(
            &self,
            data_in: Option<&mut Vec<u8>>,
            data_in_read: Option<&mut usize>,
            data_out: Option<&mut Vec<u8>>,
            data_out_written: Option<&mut usize>,
        ) -> ResponseFilterStatus {
            let (Some(taken), Some(written)) = (data_in_read, data_out_written) else { return ResponseFilterStatus::ERROR };
            (*taken, *written) = (0, 0);
            let Some(from) = data_in else {
                // The end.
                let list = self.read.lock().map(|mut l| std::mem::take(&mut *l)).unwrap_or_default();
                if only_missing_formats(&String::from_utf8_lossy(&list)) {
                    start(&self.shared, self.tab, Hint::Missing);
                }
                return ResponseFilterStatus::DONE;
            };
            let Some(to) = data_out else { return ResponseFilterStatus::ERROR };
            let n = from.len().min(to.len());
            to[..n].copy_from_slice(&from[..n]);
            (*taken, *written) = (n, n);
            if let Ok(mut l) = self.read.lock() {
                let rest = MOST_LIST.saturating_sub(l.len());
                l.extend_from_slice(&from[..n.min(rest)]);
            }
            ResponseFilterStatus::NEED_MORE_DATA
        }
    }
}

fn start(shared: &Arc<Shared>, tab: TabId, hint: Hint) {
    if let Some(page) = shared.page_use(tab, |u| u.look.hint(hint, Instant::now())) {
        look(shared.clone(), tab, page, LOOKS, 0);
    }
}

/// Looks up to `left` times. `empty`: how often in a row there was an empty video.
fn look(shared: Arc<Shared>, tab: TabId, page: u32, left: u32, empty: u32) {
    let hint = shared.page_use(tab, |u| {
        u.look.found = 0;
        (u.look.page == page).then_some(u.look.hint)
    });
    let browser = shared.tabs.lock().ok().and_then(|t| t.live.get(&tab).cloned());
    let (Some(hint), Some(browser)) = (hint, browser) else { return };
    ask(&browser, LOOK, hint as i32);
    post_ui_after(ANSWER_MS, move || {
        let Some(found) = shared.page_use(tab, |u| (u.look.page == page).then_some(u.look.found)) else { return };
        let (main, sure) = (found & MAIN != 0, found & SURE != 0);
        let empty = if found == 0 { 0 } else { empty + 1 };
        // A smaller one may only be the first of the page's videos to appear.
        if main && sure || empty >= EMPTY_LOOKS || left <= 1 && found != 0 && sure {
            rest(&shared, tab);
            shared.send(EngineEvent::CannotPlay { tab, main });
        } else if left <= 1 {
            rest(&shared, tab);
        } else {
            post_ui_after(LOOK_MS, move || look(shared, tab, page, left - 1, empty));
        }
    });
}

fn rest(shared: &Shared, tab: TabId) {
    shared.page_use(tab, |u| {
        u.look.running = false;
        u.look.rests_until = Some(Instant::now() + PAUSE);
    });
}

/// In the browser process.
pub fn on_message(shared: &Arc<Shared>, tab: TabId, message: &mut ProcessMessage) -> bool {
    match uf(&message.name()).as_str() {
        REFUSED => {
            // Rare, and after a click the user is waiting.
            shared.page_use(tab, |u| u.look.rests_until = None);
            start(shared, tab, Hint::Missing);
        }
        LOOK => {
            let found = message.argument_list().map_or(0, |l| l.int(0));
            shared.page_use(tab, |u| u.look.found |= found);
        }
        _ => return false,
    }
    true
}

/// In the page's process.
pub fn on_renderer_message(frame: &mut Frame, message: &mut ProcessMessage) -> bool {
    if uf(&message.name()) != LOOK {
        return false;
    }
    let hint = message.argument_list().map_or(0, |l| l.int(0));
    let script = include_str!("stuck.js").replace("= HINT;", &format!("= {hint};"));
    let mut found = None;
    if let Some(context) = frame.v8_context() {
        context.eval(Some(&CefString::from(script.as_str())), None, 0, Some(&mut found), Some(&mut None));
    }
    post_to(frame, ProcessId::BROWSER, LOOK, &[found.map_or(0, |v| v.int_value())]);
    true
}

pub fn watch(frame: &mut Frame, context: &mut V8Context) {
    let mut watch = None;
    let code = CefString::from(include_str!("refused.js"));
    context.eval(Some(&code), None, 0, Some(&mut watch), Some(&mut None));
    let send = v8_value_create_function(Some(&CefString::from("send")), Some(&mut Tell::new(frame.clone(), REFUSED)));
    if let Some(w) = watch.filter(|w| w.is_function() != 0) {
        w.execute_function(None, Some(&[send]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams_and_videos_are_hints_and_failures_are_not() {
        assert_eq!(hint_in("https://a.example/live/index.m3u8?token=1", 200, "text/plain"), Some(Hint::Stream));
        assert_eq!(hint_in("https://a.example/x", 200, "application/vnd.apple.mpegURL"), Some(Hint::Stream));
        assert_eq!(hint_in("https://a.example/x.mpd", 200, ""), Some(Hint::Stream));
        assert_eq!(hint_in("https://a.example/x.mp4", 206, "video/mp4"), Some(Hint::Video));
        assert_eq!(hint_in("https://a.example/index.m3u8", 404, "text/plain"), None);
        assert_eq!(hint_in("https://a.example/?u=.m3u8", 200, "text/html"), None);
        assert_eq!(hint_in("https://a.example/x.webm", 200, "video/webm"), None);
    }

    #[test]
    fn a_page_is_looked_at_once_at_a_time() {
        let (mut l, now) = (Look::default(), Instant::now());
        assert_eq!(l.hint(Hint::Video, now), Some(0));
        assert_eq!(l.hint(Hint::Stream, now), None);
        assert_eq!(l.hint, Hint::Stream);
        l.running = false;
        l.rests_until = Some(now + PAUSE);
        assert_eq!(l.hint(Hint::Stream, now), None);
        assert_eq!(l.hint(Hint::Stream, now + PAUSE), Some(0));
        l.running = false;
        // News is not kept waiting.
        assert_eq!(l.hint(Hint::Missing, now), Some(0));
        l.new_page();
        assert!(l.hint == Hint::Video && !l.running);
        assert_eq!(l.hint(Hint::Video, now), Some(1));
    }
}
