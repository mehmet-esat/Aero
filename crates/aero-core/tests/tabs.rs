use aero_core::tabs::{TabState, Tabs};

fn urls(t: &Tabs) -> Vec<String> {
    t.iter().map(|x| x.url.clone()).collect()
}

#[test]
fn first_tab_becomes_active() {
    let mut t = Tabs::default();
    let a = t.open(None, true);
    assert_eq!(t.active().map(|x| x.id), Some(a));
    assert_eq!(t.active().unwrap().state, TabState::NewTab);
}

#[test]
fn open_inserts_right_of_active() {
    let mut t = Tabs::default();
    let a = t.open(Some("a".into()), true);
    t.open(Some("b".into()), true);
    t.activate(a);
    t.open(Some("c".into()), true);
    assert_eq!(urls(&t), ["a", "c", "b"]);
}

#[test]
fn open_background_keeps_active() {
    let mut t = Tabs::default();
    let a = t.open(Some("a".into()), true);
    t.open(Some("b".into()), false);
    assert_eq!(t.active().unwrap().id, a);
}

#[test]
fn close_active_picks_right_then_left() {
    let mut t = Tabs::default();
    let a = t.open(Some("a".into()), true);
    let b = t.open(Some("b".into()), true);
    let c = t.open(Some("c".into()), true);
    t.activate(b);
    assert_eq!(t.close(b), Some(c));
    assert_eq!(t.close(c), Some(a));
}

#[test]
fn close_inactive_keeps_active() {
    let mut t = Tabs::default();
    let a = t.open(Some("a".into()), true);
    let b = t.open(Some("b".into()), true);
    assert_eq!(t.close(a), Some(b));
}

#[test]
fn close_last_tab_returns_none() {
    let mut t = Tabs::default();
    let a = t.open(None, true);
    assert_eq!(t.close(a), None);
    assert!(t.active().is_none());
}

#[test]
fn reopen_closed_restores_url_and_index() {
    let mut t = Tabs::default();
    t.open(Some("a".into()), true);
    let b = t.open(Some("b".into()), true);
    t.open(Some("c".into()), true);
    t.close(b);
    let r = t.reopen_closed().unwrap();
    assert_eq!(urls(&t), ["a", "b", "c"]);
    assert_eq!(t.active().unwrap().id, r);
    assert_eq!(t.active().unwrap().state, TabState::Live);
}

#[test]
fn reopen_keeps_at_most_25() {
    let mut t = Tabs::default();
    for i in 0..30 {
        let id = t.open(Some(format!("u{i}")), true);
        t.close(id);
    }
    let mut n = 0;
    while t.reopen_closed().is_some() {
        n += 1;
    }
    assert_eq!(n, 25);
}

#[test]
fn ids_are_unique() {
    let mut t = Tabs::default();
    let a = t.open(None, true);
    t.close(a);
    let b = t.open(None, true);
    assert_ne!(a, b);
}

#[test]
fn move_to_reorders() {
    let mut t = Tabs::default();
    let a = t.open(Some("a".into()), true);
    t.open(Some("b".into()), true);
    t.open(Some("c".into()), true);
    t.move_to(a, 2);
    assert_eq!(urls(&t), ["b", "c", "a"]);
    t.move_to(a, 99);
    assert_eq!(urls(&t), ["b", "c", "a"]);
}

#[test]
fn pinned_tabs_stay_left_on_move() {
    let mut t = Tabs::default();
    let a = t.open(Some("a".into()), true);
    t.open(Some("b".into()), true);
    let c = t.open(Some("c".into()), true);
    t.set_pinned(c, true);
    assert_eq!(urls(&t), ["c", "a", "b"]);
    // An unpinned tab cannot go left of a pinned one, nor a pinned one right.
    t.move_to(a, 0);
    assert_eq!(urls(&t), ["c", "a", "b"]);
    t.move_to(c, 2);
    assert_eq!(urls(&t), ["c", "a", "b"]);
    t.set_pinned(c, false);
    assert!(t.iter().all(|x| !x.pinned));
}

#[test]
fn new_tab_opens_after_the_pinned_ones() {
    let mut t = Tabs::default();
    let a = t.open(Some("a".into()), true);
    let b = t.open(Some("b".into()), true);
    t.set_pinned(a, true);
    t.set_pinned(b, true);
    t.activate(a);
    t.open(Some("c".into()), true);
    assert_eq!(urls(&t), ["a", "b", "c"]);
}

#[test]
fn step_wraps_around() {
    let mut t = Tabs::default();
    let a = t.open(Some("a".into()), true);
    let b = t.open(Some("b".into()), true);
    t.step(true);
    assert_eq!(t.active().unwrap().id, a);
    t.step(false);
    assert_eq!(t.active().unwrap().id, b);
}

#[test]
fn restored_tabs_sleep_and_do_not_steal_focus() {
    let mut t = Tabs::default();
    t.restore("a".into(), "A".into(), true);
    let b = t.restore("b".into(), "B".into(), false);
    assert_eq!(urls(&t), ["a", "b"]);
    assert!(t.iter().all(|x| x.state == TabState::Sleeping));
    assert!(t.active().is_none());
    t.activate(b);
    assert_eq!(t.active().unwrap().title, "B");
}

#[test]
fn settings_page_never_becomes_a_web_tab() {
    let mut t = Tabs::default();
    let id = t.open(Some("aero://settings".into()), true);
    assert_eq!(t.get(id).unwrap().state, TabState::Settings);
    assert!(!t.get(id).unwrap().state.is_web());
    t.close(id);
    let again = t.reopen_closed().unwrap();
    assert_eq!(t.get(again).unwrap().state, TabState::Settings);
    let restored = t.restore("aero://settings".into(), String::new(), false);
    assert_eq!(t.get(restored).unwrap().state, TabState::Settings);
}
