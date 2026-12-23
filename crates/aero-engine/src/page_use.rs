//! Finds out whether a page is in use, so that putting its tab to sleep never
//! cuts off sound, a call or half-written text.
//!
//! Every frame is asked through the renderer process: pages neither see the
//! question nor can answer it for the browser.

use crate::client::{Shared, is_popup, uf};
use crate::ui_task::post_ui_after;
use aero_core::ids::TabId;
use cef::*;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// Name of the question and of the answer.
const MESSAGE: &str = "aero.page-use";
/// Frames that take longer than this are left out; the main frame must answer.
const ANSWER_MS: i64 = 1000;

const PLAYING: i32 = 1;
/// Has a player, but it is paused or muted.
const SILENT: i32 = 2;
const TYPED: i32 = 4;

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
    /// Made a sound since it loaded. CEF reports the start of sound, not its end.
    pub sounded: bool,
    /// Answers to the question being asked now.
    asked: Option<Answers>,
    /// Being closed to sleep, not because the user closed the tab.
    pub sleeping: bool,
    /// The user closed the tab and the page has not reacted yet.
    pub closing: bool,
    /// Running downloads that this tab started.
    pub downloads: HashSet<u32>,
    /// A page has been shown since the view was created.
    pub committed: bool,
    /// Gone for the user; the view only lives on for its downloads.
    pub retired: bool,
}

#[derive(Default)]
struct Answers {
    main: bool,
    bits: i32,
}

impl PageUse {
    fn answer(&mut self, main: bool, bits: i32) {
        if let Some(a) = &mut self.asked {
            a.main |= main;
            a.bits |= bits;
        }
    }

    /// The user came back to the tab.
    pub fn keep_awake(&mut self) {
        self.asked = None;
    }

    /// Ends the question: may the page go?
    fn may_sleep(&mut self) -> bool {
        let Some(a) = self.asked.take().filter(|a| a.main) else { return false };
        // Sound without a visible player may still be playing (Web Audio), or be
        // a chat's notification; those tabs stay.
        let unknown_sound = self.sounded && a.bits & SILENT == 0;
        !self.capturing && self.downloads.is_empty() && !unknown_sound && a.bits & (PLAYING | TYPED) == 0
    }
}

/// Closes the tab's view if its page turns out not to be in use.
pub fn sleep_if_unused(shared: Arc<Shared>, tab: TabId, browser: Browser) {
    shared.page_use(tab, |u| u.asked = Some(Answers::default()));
    let mut ids = CefStringList::new();
    browser.frame_identifiers(Some(&mut ids));
    for id in ids {
        if let Some(frame) = browser.frame_by_identifier(Some(&CefString::from(id.as_str())))
            && let Some(mut msg) = process_message_create(Some(&CefString::from(MESSAGE)))
        {
            frame.send_process_message(ProcessId::RENDERER, Some(&mut msg));
        }
    }
    post_ui_after(ANSWER_MS, move || {
        let go = shared.page_use(tab, |u| {
            u.sleeping = u.may_sleep();
            u.sleeping
        });
        if go && let Some(host) = browser.host() {
            // Not forced: a page with unsaved work may object, see `AeroDialogs`.
            host.close_browser(0);
        }
    });
}

/// Takes a frame's answer in the browser process.
pub fn on_answer(shared: &Shared, tab: TabId, frame: Option<&mut Frame>, message: &mut ProcessMessage) -> bool {
    let Some(frame) = frame else { return false };
    if uf(&message.name()) != MESSAGE {
        return false;
    }
    let bits = message.argument_list().map_or(0, |l| l.int(0));
    shared.page_use(tab, |u| u.answer(frame.is_main() != 0, bits));
    true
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
                crate::rules::apply(context);
                if frame.is_main() != 0 {
                    let code = CefString::from(include_str!("canvas.js"));
                    context.eval(Some(&code), None, 0, Some(&mut None), Some(&mut None));
                }
                crate::input::watch_wheel(frame, context);
                crate::store::take_over_button(frame, context);
            }
        }

        fn on_context_released(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _context: Option<&mut V8Context>,
        ) {
            if let Some(f) = frame {
                crate::translate::forget(f);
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
            if crate::translate::on_renderer_message(frame, message) {
                return 1;
            }
            if uf(&message.name()) != MESSAGE {
                return 0;
            }
            let mut value = None;
            if let Some(context) = frame.v8_context() {
                context.eval(Some(&CefString::from(PROBE)), None, 0, Some(&mut value), Some(&mut None));
            }
            let bits = value.map_or(0, |v| v.int_value());
            if let Some(mut reply) = process_message_create(Some(&CefString::from(MESSAGE))) {
                if let Some(list) = reply.argument_list() {
                    list.set_int(0, bits);
                }
                frame.send_process_message(ProcessId::BROWSER, Some(&mut reply));
            }
            1
        }
    }
}

wrap_audio_handler! {
    pub struct AeroAudio {
        shared: Arc<Shared>,
        tab: TabId,
    }

    impl AudioHandler {
        /// Called when a silent page starts to sound. Returning 0 declines the
        /// capture CEF offers, which leaves playback alone.
        fn audio_parameters(&self, browser: Option<&mut Browser>, _params: Option<&mut AudioParameters>) -> i32 {
            if !is_popup(browser) {
                self.shared.page_use(self.tab, |u| u.sounded = true);
            }
            0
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
        u.may_sleep()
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
    fn past_sound_needs_a_paused_player() {
        assert!(!sleeps(|u| u.sounded = true, 0, 0));
        assert!(sleeps(|u| u.sounded = true, 0, SILENT));
    }

    #[test]
    fn silence_from_the_main_frame_or_a_return_keeps_the_page() {
        let mut u = PageUse { asked: Some(Answers::default()), ..Default::default() };
        u.answer(false, 0);
        assert!(!u.may_sleep());
        assert!(!sleeps(PageUse::keep_awake, 0, 0));
    }
}
