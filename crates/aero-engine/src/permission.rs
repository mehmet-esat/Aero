//! Camera, microphone and the other permission requests. The shell asks the
//! user; until then CEF's callback waits here.

use crate::client::{Shared, is_popup, s};
use aero_core::engine::{EngineEvent, PermissionAnswer};
use aero_core::ids::TabId;
use aero_core::permission::Permission;
use cef::*;
use std::collections::HashMap;
use std::sync::Arc;

// cef_media_access_permission_types_t
const AUDIO: u32 = 1;
const VIDEO: u32 = 2;
// cef_permission_request_types_t
const PAN_TILT_ZOOM: u32 = 1 << 1;
const CAMERA_STREAM: u32 = 1 << 2;
const GEOLOCATION: u32 = 1 << 8;
const MIC_STREAM: u32 = 1 << 12;
const MULTIPLE_DOWNLOADS: u32 = 1 << 14;
const NOTIFICATIONS: u32 = 1 << 15;

enum Reply {
    Media(MediaAccessCallback, u32),
    Prompt(PermissionPromptCallback, u64),
}

struct Ask {
    tab: TabId,
    reply: Reply,
}

#[derive(Default)]
pub struct Asks {
    waiting: HashMap<u64, Ask>,
    last_id: u64,
}

impl Reply {
    fn give(self, answer: PermissionAnswer) {
        match (self, answer) {
            (Reply::Media(cb, bits), PermissionAnswer::Allow) => cb.cont(bits),
            (Reply::Media(cb, _), _) => cb.cancel(),
            (Reply::Prompt(cb, _), PermissionAnswer::Allow) => cb.cont(PermissionRequestResult::ACCEPT),
            (Reply::Prompt(cb, _), PermissionAnswer::Deny) => cb.cont(PermissionRequestResult::DENY),
            (Reply::Prompt(cb, _), PermissionAnswer::Dismiss) => cb.cont(PermissionRequestResult::DISMISS),
        }
    }
}

impl Shared {
    fn ask(&self, tab: TabId, origin: String, kinds: Vec<Permission>, reply: Reply) {
        let id = {
            let mut a = self.asks();
            a.last_id += 1;
            let id = a.last_id;
            a.waiting.insert(id, Ask { tab, reply });
            id
        };
        self.send(EngineEvent::PermissionAsked { tab, id, origin, kinds });
    }

    pub fn answer_permission(&self, id: u64, answer: PermissionAnswer) {
        let ask = self.asks().waiting.remove(&id);
        if let Some(a) = ask {
            a.reply.give(answer);
        }
    }

    /// Ends every question of a page that is going away.
    pub fn drop_asks(&self, tab: TabId) {
        let gone: Vec<(u64, Ask)> = self.asks().waiting.extract_if(|_, a| a.tab == tab).collect();
        for (id, a) in gone {
            a.reply.give(PermissionAnswer::Dismiss);
            self.send(EngineEvent::PermissionGone { id });
        }
    }
}

/// The permissions in a prompt; `None` if it asks for anything Aero cannot
/// explain to the user.
fn prompt_kinds(bits: u32) -> Option<Vec<Permission>> {
    let known = [
        (CAMERA_STREAM | PAN_TILT_ZOOM, Permission::Camera),
        (MIC_STREAM, Permission::Microphone),
        (GEOLOCATION, Permission::Location),
        (NOTIFICATIONS, Permission::Notifications),
        (MULTIPLE_DOWNLOADS, Permission::Downloads),
    ];
    let all = known.iter().fold(0, |a, (b, _)| a | b);
    (bits != 0 && bits & !all == 0).then(|| known.iter().filter(|(b, _)| bits & b != 0).map(|(_, p)| *p).collect())
}

wrap_permission_handler! {
    pub struct AeroPermissions {
        shared: Arc<Shared>,
        tab: TabId,
    }

    impl PermissionHandler {
        fn on_request_media_access_permission(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut MediaAccessCallback>,
        ) -> i32 {
            // Screen sharing needs a picker Aero does not have; refusing here
            // makes sites say so. Popup windows have no place for the question.
            let bits = requested_permissions;
            if is_popup(browser) || bits == 0 || bits & !(AUDIO | VIDEO) != 0 {
                return 0;
            }
            let Some(cb) = callback else { return 0 };
            let kinds = [(VIDEO, Permission::Camera), (AUDIO, Permission::Microphone)];
            let kinds = kinds.iter().filter(|(b, _)| bits & b != 0).map(|(_, p)| *p).collect();
            self.shared.ask(self.tab, s(requesting_origin), kinds, Reply::Media(cb.clone(), bits));
            1
        }

        fn on_show_permission_prompt(
            &self,
            browser: Option<&mut Browser>,
            prompt_id: u64,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut PermissionPromptCallback>,
        ) -> i32 {
            let (Some(kinds), Some(cb)) = (prompt_kinds(requested_permissions), callback) else { return 0 };
            if is_popup(browser) {
                return 0;
            }
            self.shared.ask(self.tab, s(requesting_origin), kinds, Reply::Prompt(cb.clone(), prompt_id));
            1
        }

        fn on_dismiss_permission_prompt(
            &self,
            _browser: Option<&mut Browser>,
            prompt_id: u64,
            _result: PermissionRequestResult,
        ) {
            let gone: Vec<u64> = self
                .shared
                .asks()
                .waiting
                .extract_if(|_, a| matches!(a.reply, Reply::Prompt(_, p) if p == prompt_id))
                .map(|(id, _)| id)
                .collect();
            for id in gone {
                self.shared.send(EngineEvent::PermissionGone { id });
            }
        }
    }
}

/// Chromium keeps answers to prompts in its own profile; back to "ask".
pub fn forget(origin: &str, kind: Permission) {
    let kind = match kind {
        Permission::Location => ContentSettingTypes::GEOLOCATION,
        Permission::Notifications => ContentSettingTypes::NOTIFICATIONS,
        Permission::Downloads => ContentSettingTypes::AUTOMATIC_DOWNLOADS,
        // Asked anew every time.
        Permission::Camera | Permission::Microphone => return,
    };
    if let Some(cx) = request_context_get_global_context() {
        let url = CefString::from(origin);
        cx.set_content_setting(Some(&url), Some(&url), kind, ContentSettingValues::DEFAULT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_are_read_or_left_alone() {
        assert_eq!(prompt_kinds(GEOLOCATION), Some(vec![Permission::Location]));
        assert_eq!(prompt_kinds(CAMERA_STREAM | MIC_STREAM), Some(vec![Permission::Camera, Permission::Microphone]));
        assert_eq!(prompt_kinds(NOTIFICATIONS | 1 << 13), None);
        assert_eq!(prompt_kinds(0), None);
    }
}
