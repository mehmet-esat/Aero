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
