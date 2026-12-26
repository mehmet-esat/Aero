//! Permission questions waiting for the user, and the answers kept for later.

use aero_core::engine::{Engine, PermissionAnswer};
use aero_core::ids::TabId;
use aero_core::lang::{tr, tr_with};
use aero_core::permission::{Permission, is_own_request, origin_of, settled};
use aero_store::Store;
use std::time::{Duration, Instant};

/// Settings key prefixes; the rest is `<permission>.<origin>`.
/// Starts the names of all settings of this module.
pub const PREFIX: &str = "permission";
const SAVED: &str = "permission.";
/// Answers for one visit that Chromium itself would keep for good.
const ONCE: &str = "permission-once.";

/// A question younger than this cannot be answered: a page could otherwise make
/// it appear right under a click meant for something else.
const SETTLE: Duration = Duration::from_millis(500);

pub struct Ask {
    pub id: u64,
    pub tab: TabId,
    pub origin: String,
    pub kinds: Vec<Permission>,
    /// Asked by the page itself, not by a frame from another site.
    pub own: bool,
    page: String,
    shown: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Choice {
    Always,
    Once,
    Block,
    Dismiss,
}

struct Once {
    kind: Permission,
    origin: String,
    page: String,
}

#[derive(Default)]
pub struct Permissions {
    pub asks: Vec<Ask>,
    /// (permission, origin, allowed)
    pub saved: Vec<(Permission, String, bool)>,
    once: Vec<Once>,
}

fn parse(rest: &str) -> Option<(Permission, String)> {
    let (kind, origin) = rest.split_once('.')?;
    Some((Permission::from_key(kind)?, origin.to_string()))
}

fn log<T>(r: aero_store::Result<T>) {
    if let Err(e) = r {
        eprintln!("permissions: {e}");
    }
}

impl Permissions {
    pub fn load(store: &Store, engine: &dyn Engine) -> Permissions {
        // One-visit answers of a run that did not get to take them back.
        for (rest, _) in store.settings_with_prefix(ONCE).unwrap_or_default() {
            if let Some((kind, origin)) = parse(&rest) {
                engine.forget_permission(&origin, kind);
            }
            log(store.remove_setting(&format!("{ONCE}{rest}")));
        }
        let saved = store.settings_with_prefix(SAVED).unwrap_or_default();
        let saved = saved.iter().filter_map(|(rest, v)| parse(rest).map(|(k, o)| (k, o, v == "allow"))).collect();
        Permissions { saved, ..Default::default() }
    }

    /// With these answers, for another window.
    pub fn knowing(saved: Vec<(Permission, String, bool)>) -> Permissions {
        Permissions { saved, ..Default::default() }
    }

    fn answer_for(&self, kind: Permission, origin: &str) -> Option<bool> {
        self.saved.iter().find(|(k, o, _)| *k == kind && o == origin).map(|s| s.2)
    }

    /// Takes a page's question; answers at once if the user already has.
    pub fn asked(&mut self, engine: &dyn Engine, id: u64, tab: TabId, origin: &str, page_url: &str, kinds: Vec<Permission>) {
        let own = is_own_request(origin, page_url);
        let origin = origin_of(origin).unwrap_or_else(|| origin.to_string());
        if own && let Some(yes) = settled(&kinds, |k| self.answer_for(k, &origin)) {
            engine.answer_permission(id, if yes { PermissionAnswer::Allow } else { PermissionAnswer::Deny });
            return;
        }
        let page = origin_of(page_url).unwrap_or_default();
        self.asks.push(Ask { id, tab, origin, kinds, own, page, shown: Instant::now() });
    }

    /// The question to show on `tab`.
    pub fn current(&self, tab: Option<TabId>) -> Option<&Ask> {
        self.asks.iter().find(|a| Some(a.tab) == tab)
    }

    /// `tab` came to the front, and its question with it.
    pub fn shown(&mut self, tab: TabId) {
        for a in self.asks.iter_mut().filter(|a| a.tab == tab) {
            a.shown = Instant::now();
        }
    }

    pub fn choose(&mut self, store: &Store, engine: &dyn Engine, id: u64, choice: Choice) {
        let Some(i) = self.asks.iter().position(|a| a.id == id && a.shown.elapsed() > SETTLE) else { return };
        let ask = self.asks.remove(i);
        self.shown(ask.tab);
        engine.answer_permission(
            id,
            match choice {
                Choice::Always | Choice::Once => PermissionAnswer::Allow,
                Choice::Block => PermissionAnswer::Deny,
                Choice::Dismiss => PermissionAnswer::Dismiss,
            },
        );
        if choice == Choice::Dismiss {
            return;
        }
        for kind in ask.kinds {
            let rest = format!("{}.{}", kind.key(), ask.origin);
            if ask.own && choice != Choice::Once {
                let yes = choice == Choice::Always;
                self.saved.retain(|(k, o, _)| !(*k == kind && *o == ask.origin));
                self.saved.push((kind, ask.origin.clone(), yes));
                log(store.set_setting(&format!("{SAVED}{rest}"), if yes { "allow" } else { "deny" }));
            } else {
                self.once.push(Once { kind, origin: ask.origin.clone(), page: ask.page.clone() });
                log(store.set_setting(&format!("{ONCE}{rest}"), "1"));
            }
        }
    }

    /// Back to "ask".
    pub fn forget(&mut self, store: &Store, engine: &dyn Engine, kind: Permission, origin: &str) {
        self.saved.retain(|(k, o, _)| !(*k == kind && o == origin));
        log(store.remove_setting(&format!("{SAVED}{}.{origin}", kind.key())));
        engine.forget_permission(origin, kind);
    }

    /// What concerns these tabs and their pages goes with them into another window.
    pub fn give(&mut self, tabs: &[TabId], pages: &[&str]) -> Permissions {
        let pages: Vec<String> = pages.iter().filter_map(|p| origin_of(p)).collect();
        Permissions {
            asks: self.asks.extract_if(.., |a| tabs.contains(&a.tab)).collect(),
            once: self.once.extract_if(.., |o| pages.contains(&o.page)).collect(),
            saved: Vec::new(),
        }
    }

    pub fn take_in(&mut self, given: Permissions) {
        self.asks.extend(given.asks);
        self.once.extend(given.once);
    }

    /// Takes one-visit answers back once no open page belongs to them.
    pub fn end_visits<'a>(&mut self, store: &Store, engine: &dyn Engine, open: impl Iterator<Item = &'a str>) {
        if self.once.is_empty() {
            return;
        }
        let open: Vec<String> = open.filter_map(origin_of).collect();
        for o in self.once.extract_if(.., |o| !open.contains(&o.page)) {
            log(store.remove_setting(&format!("{ONCE}{}.{}", o.kind.key(), o.origin)));
            engine.forget_permission(&o.origin, o.kind);
        }
    }
}

pub fn label(kind: Permission) -> &'static str {
    match kind {
        Permission::Camera => tr("Camera"),
        Permission::Microphone => tr("Microphone"),
        Permission::Location => tr("Location"),
        Permission::Notifications => tr("Notifications"),
        Permission::Downloads => tr("Several downloads in a row"),
    }
}

/// "site.example wants to use your camera and microphone"
pub fn question(ask: &Ask) -> String {
    let who = &ask.origin.strip_prefix("https://").unwrap_or(&ask.origin);
    match ask.kinds[..] {
        [Permission::Camera] => tr_with("{0} wants to use your camera", &[who]),
        [Permission::Microphone] => tr_with("{0} wants to use your microphone", &[who]),
        [Permission::Camera, Permission::Microphone] => tr_with("{0} wants to use your camera and microphone", &[who]),
        [Permission::Location] => tr_with("{0} wants to know your location", &[who]),
        [Permission::Notifications] => tr_with("{0} wants to send notifications", &[who]),
        [Permission::Downloads] => tr_with("{0} wants to download several files in a row", &[who]),
        _ => {
            let all: Vec<&str> = ask.kinds.iter().map(|k| label(*k)).collect();
            tr_with("{0} asks for permission: {1}", &[who, &all.join(", ")])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aero_core::engine::ViewShape;
    use aero_core::filter::RequestFilter;
    use aero_core::geometry::PhysRect;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    /// Records what the engine was told.
    #[derive(Default)]
    struct Fake(Mutex<Vec<String>>);

    impl Fake {
        fn take(&self) -> Vec<String> {
            std::mem::take(&mut self.0.lock().unwrap())
        }
    }

    impl Engine for Fake {
        fn create_tab(&self, _: TabId, _: isize, _: PhysRect, _: &str) {}
        fn open_extension_popup(&self, _: TabId, _: isize, _: PhysRect, _: &str, _: &str) {}
        fn move_tab(&self, _: TabId, _: isize) {}
        fn navigate(&self, _: TabId, _: &str) {}
        fn go_back(&self, _: TabId) {}
        fn go_forward(&self, _: TabId) {}
        fn reload(&self, _: TabId, _: bool) {}
        fn stop(&self, _: TabId) {}
        fn set_bounds(&self, _: TabId, _: PhysRect) {}
        fn set_visible(&self, _: TabId, _: bool) {}
        fn close_tab(&self, _: TabId) {}
        fn sleep_tab(&self, _: TabId, _: bool) {}
        fn measure_tabs(&self) {}
        fn find(&self, _: TabId, _: &str, _: bool, _: bool) {}
        fn stop_find(&self, _: TabId) {}
        fn set_zoom(&self, _: TabId, _: f64) {}
        fn translate(&self, _: TabId, _: std::sync::Arc<dyn aero_core::translate::Translator>) {}
        fn undo_translation(&self, _: TabId) {}
        fn set_reader(&self, _: TabId, _: Option<&str>) {}
        fn set_extensions(&self, _: Vec<aero_core::engine::WantedExtension>) {}
        fn exit_fullscreen(&self, _: TabId) {}
        fn set_muted(&self, _: TabId, _: bool) {}
        fn clear_site(&self, _: TabId, _: &str) {}
        fn print(&self, _: TabId) {}
        fn open_dev_tools(&self, _: TabId) {}
        fn set_download_dir(&self, _: PathBuf) {}
        fn cancel_download(&self, _: u32) {}
        fn answer_permission(&self, id: u64, answer: PermissionAnswer) {
            self.0.lock().unwrap().push(format!("{id} {answer:?}"));
        }
        fn forget_permission(&self, origin: &str, kind: Permission) {
            self.0.lock().unwrap().push(format!("forget {} {origin}", kind.key()));
        }
        fn focus(&self, _: TabId) {}
        fn set_shape(&self, _: TabId, _: ViewShape) {}
        fn set_filter(&self, _: Arc<dyn RequestFilter>) {}
        fn set_compat(&self, _: aero_core::compat::CompatSites) {}
    }

    const PAGE: &str = "https://a.test/oda";

    fn ask(p: &mut Permissions, e: &Fake, id: u64, origin: &str) {
        p.asked(e, id, TabId(1), origin, PAGE, vec![Permission::Location]);
        for a in &mut p.asks {
            a.shown -= SETTLE * 2;
        }
    }

    #[test]
    fn saved_answer_is_reused_and_can_be_forgotten() {
        let (store, e) = (Store::open_in_memory().unwrap(), Fake::default());
        let mut p = Permissions::load(&store, &e);
        ask(&mut p, &e, 1, "https://a.test/");
        p.choose(&store, &e, 1, Choice::Block);
        ask(&mut p, &e, 2, "https://a.test/");
        assert_eq!(e.take(), ["1 Deny", "2 Deny"]);
        let mut p = Permissions::load(&store, &e);
        assert_eq!(p.saved, [(Permission::Location, "https://a.test".to_string(), false)]);
        p.forget(&store, &e, Permission::Location, "https://a.test");
        assert_eq!(e.take(), ["forget location https://a.test"]);
        ask(&mut p, &e, 3, "https://a.test/");
        assert!(e.take().is_empty() && p.current(Some(TabId(1))).is_some());
    }

    #[test]
    fn one_visit_ends_with_the_page_or_the_run() {
        let (store, e) = (Store::open_in_memory().unwrap(), Fake::default());
        let mut p = Permissions::load(&store, &e);
        ask(&mut p, &e, 1, "https://a.test/");
        p.choose(&store, &e, 1, Choice::Once);
        p.end_visits(&store, &e, ["https://a.test/baska"].into_iter());
        assert_eq!(e.take(), ["1 Allow"]);
        Permissions::load(&store, &e);
        assert_eq!(e.take(), ["forget location https://a.test"]);
        p.end_visits(&store, &e, ["https://b.test/"].into_iter());
        assert_eq!(e.take(), ["forget location https://a.test"]);
        assert!(p.saved.is_empty());
    }

    #[test]
    fn frames_from_other_sites_are_never_remembered() {
        let (store, e) = (Store::open_in_memory().unwrap(), Fake::default());
        let mut p = Permissions::load(&store, &e);
        ask(&mut p, &e, 1, "https://frame.test/");
        p.choose(&store, &e, 1, Choice::Block);
        assert!(p.saved.is_empty());
        ask(&mut p, &e, 2, "https://frame.test/");
        assert_eq!(e.take(), ["1 Deny"]);
        assert!(!p.asks[0].own);
    }

    #[test]
    fn fresh_question_ignores_clicks() {
        let (store, e) = (Store::open_in_memory().unwrap(), Fake::default());
        let mut p = Permissions::load(&store, &e);
        p.asked(&e, 1, TabId(1), "https://a.test/", PAGE, vec![Permission::Camera, Permission::Microphone]);
        p.choose(&store, &e, 1, Choice::Always);
        assert!(e.take().is_empty() && p.saved.is_empty());
        assert_eq!(question(&p.asks[0]), "a.test wants to use your camera and microphone");
    }
}
