//! Finds out whether a page is in use, so that putting its tab to sleep never
//! cuts off sound, a call or half-written text.
//!
//! Every frame is asked through the renderer process: pages neither see the
//! question nor can answer it for the browser.

use crate::client::{Shared, is_popup, uf};
use crate::ui_task::post_ui_after;
use aero_core::engine::{Busy, EngineEvent};
use aero_core::ids::TabId;
use cef::*;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// Name of the question and of the answer.
const MESSAGE: &str = "aero.page-use";
/// Frames that take longer than this are left out; the main frame must answer.
const ANSWER_MS: i64 = 1000;
/// While the user waits.
const TOLD_ANSWER_MS: i64 = 350;

/// How often a page that sounds is asked whether it still does.
const LISTEN_MS: i64 = 1500;
const LISTEN_ANSWER_MS: i64 = 400;

const PLAYING: i32 = 1;
/// Has a player, but it is paused or muted.
const SILENT: i32 = 2;
const TYPED: i32 = 4;
/// Runs a Web Audio context, which may or may not sound. From `sound.js`.
const MIXER: i32 = 8;

/// Tells that a page starts to sound.
const SOUND: &str = "aero.sound";

const PROBE: &str = "(()=>{let r=0;\
for(const m of document.querySelectorAll('video,audio'))r|=!m.paused&&!m.ended&&!m.muted&&m.volume>0?1:2;\
for(const e of document.querySelectorAll('input:not([type=search]),textarea'))\
if(e.value&&e.value!==e.defaultValue&&e.matches(':user-valid,:user-invalid'))r|=4;\
return r})()";

/// What is known about one tab's page.
#[derive(Default)]
pub struct PageUse {
    /// Camera or microphone is on.
    pub capturing: bool,
    /// The shell shows that it sounds.
    sounds: bool,
    /// Which run of `listen` is the current one.
    listener: u32,
    /// Answers to `listen`.
    heard: Option<Answers>,
    /// Answers to the question being asked now.
    asked: Option<Answers>,
    /// Being closed to sleep, not because the user closed the tab.
    pub sleeping: bool,
    /// The user asked for that.
    told: bool,
    /// Ctrl+wheel in the page.
    pub wheel: aero_core::zoom::Wheel,
    /// The processes its frames run in, see `measure`.
    processes: HashSet<u32>,
    /// The user closed the tab and the page has not reacted yet.
    pub closing: bool,
    /// Running downloads that this tab started.
    pub downloads: HashSet<u32>,
    /// A page has been shown since the view was created.
    pub committed: bool,
    /// Gone for the user; the view only lives on for its downloads.
    pub retired: bool,
    /// Whether its video plays.
    pub look: crate::stuck::Look,
}

#[derive(Default)]
struct Answers {
    main: bool,
    bits: i32,
}

impl PageUse {
    fn answer(&mut self, main: bool, bits: i32) {
        for a in [&mut self.asked, &mut self.heard].into_iter().flatten() {
            a.main |= main;
            a.bits |= bits;
        }
    }

    /// Another page loads.
    pub fn new_page(&mut self) {
        self.sounds = false;
        self.look.new_page();
    }

    fn still_sounds(&mut self) -> bool {
        self.heard.take().is_some_and(|a| a.bits & PLAYING != 0)
    }

    /// The user came back to the tab.
    pub fn keep_awake(&mut self) {
        self.asked = None;
    }

    /// Ends the question: what is against the page going?
    fn in_use(&mut self) -> Option<Busy> {
        let Some(a) = self.asked.take().filter(|a| a.main) else { return Some(Busy::NoAnswer) };
        // Web Audio alone is a game or an instrument. Next to a paused player it
        // only runs along: YouTube evens out the loudness with it.
        let unknown_sound = a.bits & MIXER != 0 && a.bits & SILENT == 0;
        match () {
            _ if self.capturing => Some(Busy::Call),
            _ if !self.downloads.is_empty() => Some(Busy::Download),
            _ if a.bits & TYPED != 0 => Some(Busy::Text),
            _ if !self.told && (unknown_sound || a.bits & PLAYING != 0) => Some(Busy::Sound),
            _ => None,
        }
    }
}

pub fn ask(browser: &Browser, what: &str, value: i32) {
    let mut ids = CefStringList::new();
    browser.frame_identifiers(Some(&mut ids));
    for id in ids {
        if let Some(frame) = browser.frame_by_identifier(Some(&CefString::from(id.as_str()))) {
            post_to(&frame, ProcessId::RENDERER, what, &[value]);
        }
    }
}

pub fn post_to(frame: &Frame, process: ProcessId, what: &str, values: &[i32]) {
    let Some(mut m) = process_message_create(Some(&CefString::from(what))) else { return };
    if let Some(list) = m.argument_list() {
        for (i, v) in values.iter().enumerate() {
            list.set_int(i, *v);
        }
    }
    frame.send_process_message(process, Some(&mut m));
}

/// `sound.js` says when a page starts to sound; from then on it is asked.
pub fn on_sound(shared: &Arc<Shared>, tab: TabId, browser: &Browser, message: &mut ProcessMessage) -> bool {
    if uf(&message.name()) != SOUND {
        return false;
    }
    let run = shared.page_use(tab, |u| {
        let new = !std::mem::replace(&mut u.sounds, true);
        u.listener += new as u32;
        new.then_some(u.listener)
    });
    if let Some(run) = run {
        shared.send(EngineEvent::Sound { tab, on: true });
        listen(shared.clone(), tab, browser.clone(), run);
    }
    true
}

fn listen(shared: Arc<Shared>, tab: TabId, browser: Browser, run: u32) {
    post_ui_after(LISTEN_MS, move || {
        let current = shared.page_use(tab, |u| {
            let current = u.sounds && u.listener == run;
            u.heard = current.then(Answers::default);
            current
        });
        if !current || browser.is_valid() == 0 {
            return;
        }
        ask(&browser, MESSAGE, 0);
        post_ui_after(LISTEN_ANSWER_MS, move || {
            let on = shared.page_use(tab, |u| {
                if !u.sounds || u.listener != run {
                    return None;
                }
                u.sounds = u.still_sounds();
                Some(u.sounds)
            });
            match on {
                Some(true) => listen(shared, tab, browser, run),
                Some(false) => shared.send(EngineEvent::Sound { tab, on: false }),
                None => {}
            }
        });
    });
}

/// Closes the tab's view if its page turns out not to be in use. `told`: the user
/// asked for it, and hears of it where it stays.
pub fn sleep_if_unused(shared: Arc<Shared>, tab: TabId, browser: Browser, told: bool) {
    shared.page_use(tab, |u| {
        u.asked = Some(Answers::default());
        u.told = told;
    });
    ask(&browser, MESSAGE, 0);
    post_ui_after(if told { TOLD_ANSWER_MS } else { ANSWER_MS }, move || {
        let busy = shared.page_use(tab, |u| {
            let busy = u.in_use();
            u.sleeping = busy.is_none();
            busy
        });
        match (busy, browser.host()) {
            // Not forced: a page with unsaved work may object, see `AeroDialogs`.
            (None, Some(host)) => host.close_browser(0),
            (Some(why), _) if told => shared.send(EngineEvent::StaysAwake { tab, why }),
            _ => {}
        }
    });
}

/// Asks every page which processes it runs in, and reports the memory of each tab.
pub fn measure(shared: Arc<Shared>) {
    crate::ui_task::on_ui(move || {
        let all: Vec<(TabId, Browser)> =
            shared.tabs.lock().map(|t| t.live.iter().map(|(id, b)| (*id, b.clone())).collect()).unwrap_or_default();
        for (tab, browser) in &all {
            shared.page_use(*tab, |u| u.processes.clear());
            ask(browser, MESSAGE, 0);
        }
        let tabs: Vec<TabId> = all.iter().map(|(tab, _)| *tab).collect();
        post_ui_after(TOLD_ANSWER_MS, move || {
            let of = tabs.iter().map(|t| (*t, shared.page_use(*t, |u| u.processes.iter().copied().collect()))).collect();
            // Looking at every process takes longer than a frame.
            std::thread::spawn(move || shared.send(EngineEvent::Memory(crate::memory::by_tab(of))));
        });
    });
}

/// Takes a frame's answer in the browser process.
pub fn on_answer(shared: &Shared, tab: TabId, frame: Option<&mut Frame>, message: &mut ProcessMessage) -> bool {
    let Some(frame) = frame else { return false };
    if uf(&message.name()) != MESSAGE {
        return false;
    }
    let (bits, process) = message.argument_list().map_or((0, 0), |l| (l.int(0), l.int(1)));
    shared.page_use(tab, |u| {
        u.processes.insert(process as u32);
        u.answer(frame.is_main() != 0, bits);
    });
    true
}

thread_local! {
    /// What `sound.js` gave back in each frame of this renderer.
    static WATCHES: RefCell<HashMap<String, (V8Context, V8Value)>> = RefCell::default();
}

fn watch_sound(frame: &mut Frame, context: &mut V8Context) {
    let mut watch = None;
    let code = CefString::from(include_str!("sound.js"));
    context.eval(Some(&code), None, 0, Some(&mut watch), Some(&mut None));
    let send = v8_value_create_function(Some(&CefString::from("send")), Some(&mut Tell::new(frame.clone(), SOUND)));
    let ask = watch.filter(|w| w.is_function() != 0).and_then(|w| w.execute_function(None, Some(&[send])));
    if let Some(ask) = ask.filter(|a| a.is_function() != 0) {
        WATCHES.with_borrow_mut(|w| w.insert(uf(&frame.identifier()), (context.clone(), ask)));
    }
}

// A function for a script of ours: calling it sends `what` to the browser.
wrap_v8_handler! {
    pub struct Tell {
        frame: Frame,
        what: &'static str,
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
            post_to(&self.frame, ProcessId::BROWSER, self.what, &[]);
            1
        }
    }
}

wrap_render_process_handler! {
    pub struct AeroRenderer {}

    impl RenderProcessHandler {
        fn on_context_created(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            context: Option<&mut V8Context>,
        ) {
            if let (Some(frame), Some(context)) = (frame, context) {
                // Every extension with a script in the page gets a context of its own there.
                // What follows belongs to the page: twice, the wheel would zoom twice.
                if frame.v8_context().is_none_or(|mut own| context.is_same(Some(&mut own)) == 0) {
                    return;
                }
                crate::rules::apply(context);
                if frame.is_main() != 0 {
                    let code = CefString::from(include_str!("canvas.js"));
                    context.eval(Some(&code), None, 0, Some(&mut None), Some(&mut None));
                }
                crate::input::watch_wheel(frame, context);
                watch_sound(frame, context);
                crate::stuck::watch(frame, context);
                crate::store::take_over_button(frame, context);
            }
        }

        fn on_context_released(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            context: Option<&mut V8Context>,
        ) {
            if let Some(f) = frame {
                crate::translate::forget(f);
                crate::reader::forget(f);
                // The frame's next page may have started already.
                WATCHES.with_borrow_mut(|w| {
                    let key = uf(&f.identifier());
                    if w.get_mut(&key).is_some_and(|(c, _)| context.is_some_and(|gone| c.is_same(Some(gone)) != 0)) {
                        w.remove(&key);
                    }
                });
            }
        }

        fn on_process_message_received(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> i32 {
            let (Some(frame), Some(message)) = (frame, message) else { return 0 };
            if crate::translate::on_renderer_message(frame, message)
                || crate::reader::on_renderer_message(frame, message)
                || crate::stuck::on_renderer_message(frame, message)
            {
                return 1;
            }
            if uf(&message.name()) != MESSAGE {
                return 0;
            }
            let mut value = None;
            if let Some(context) = frame.v8_context() {
                context.eval(Some(&CefString::from(PROBE)), None, 0, Some(&mut value), Some(&mut None));
            }
            let watch = WATCHES.with_borrow(|w| w.get(&uf(&frame.identifier())).cloned());
            let heard = watch.and_then(|(mut c, f)| f.execute_function_with_context(Some(&mut c), None, Some(&[])));
            let bits = value.map_or(0, |v| v.int_value()) | heard.map_or(0, |v| v.int_value());
            post_to(frame, ProcessId::BROWSER, MESSAGE, &[bits, std::process::id() as i32]);
            1
        }
    }
}

wrap_jsdialog_handler! {
    pub struct AeroDialogs {
        shared: Arc<Shared>,
        tab: TabId,
    }

    impl JsdialogHandler {
        /// The page asks "leave without saving?", even when the close is forced.
        /// A tab going to sleep stays loaded instead; when Aero itself closes
        /// there is no window left to ask in; otherwise CEF asks the user.
        fn on_before_unload_dialog(
            &self,
            browser: Option<&mut Browser>,
            _message_text: Option<&CefString>,
            _is_reload: i32,
            callback: Option<&mut JsdialogCallback>,
        ) -> i32 {
            let quitting = self.shared.quitting.load(Ordering::Relaxed);
            let sleeping = !is_popup(browser)
                && self.shared.page_use(self.tab, |u| {
                    u.closing = false;
                    std::mem::take(&mut u.sleeping)
                });
            if !quitting && !sleeping {
                return 0;
            }
            if let Some(cb) = callback {
                cb.cont(quitting as i32, None);
            }
            if !quitting && self.shared.page_use(self.tab, |u| u.told) {
                self.shared.send(EngineEvent::StaysAwake { tab: self.tab, why: Busy::Text });
            }
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether a page sleeps after its main frame and one other frame answered.
    fn sleeps(setup: impl FnOnce(&mut PageUse), main: i32, other: i32) -> bool {
        let mut u = PageUse { asked: Some(Answers::default()), ..Default::default() };
        setup(&mut u);
        u.answer(true, main);
        u.answer(false, other);
        u.in_use().is_none()
    }

    #[test]
    fn unused_page_sleeps() {
        assert!(sleeps(|_| {}, 0, 0));
        assert!(sleeps(|_| {}, SILENT, 0));
    }

    #[test]
    fn use_in_any_frame_keeps_the_page() {
        assert!(!sleeps(|_| {}, 0, PLAYING));
        assert!(!sleeps(|_| {}, SILENT, PLAYING));
        assert!(!sleeps(|_| {}, TYPED, 0));
        assert!(!sleeps(|u| u.capturing = true, 0, 0));
    }

    #[test]
    fn when_the_user_asks_sound_does_not_count() {
        assert!(sleeps(|u| u.told = true, PLAYING, MIXER));
        assert!(!sleeps(|u| u.told = true, TYPED, 0));
        assert!(!sleeps(|u| (u.told, u.capturing) = (true, true), 0, 0));
    }

    #[test]
    fn web_audio_needs_a_paused_player_beside_it() {
        assert!(!sleeps(|_| {}, MIXER, 0));
        assert!(sleeps(|_| {}, MIXER, SILENT));
    }

    #[test]
    fn sound_ends_with_its_player() {
        let after = |bits| {
            let mut u = PageUse { heard: Some(Answers::default()), ..Default::default() };
            u.answer(false, bits);
            u.still_sounds()
        };
        assert!(after(PLAYING) && after(PLAYING | SILENT));
        assert!(!after(SILENT) && !after(MIXER) && !after(0));
    }

    #[test]
    fn silence_from_the_main_frame_or_a_return_keeps_the_page() {
        let mut u = PageUse { asked: Some(Answers::default()), ..Default::default() };
        u.answer(false, 0);
        assert_eq!(u.in_use(), Some(Busy::NoAnswer));
        assert!(!sleeps(PageUse::keep_awake, 0, 0));
    }
}
