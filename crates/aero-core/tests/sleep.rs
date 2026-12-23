use aero_core::ids::TabId;
use aero_core::sleep::{Release, SleepPolicy, TabActivity, tabs_to_sleep};
use std::time::{Duration, Instant};

const MIB: u64 = 1024 * 1024;

/// A loaded background tab that was left `secs` ago.
fn tab(id: u64, secs: u64, now: Instant) -> TabActivity {
    let last_active = now - Duration::from_secs(secs);
    TabActivity { id: TabId(id), last_active, is_active: false, pinned: false, sleeping: false }
}

fn policy() -> SleepPolicy {
    SleepPolicy { idle_after: Duration::from_secs(600), budget_bytes: 300 * MIB }
}

fn now() -> Instant {
    Instant::now() + Duration::from_secs(100_000)
}

#[test]
fn never_sleeps_active_or_pinned() {
    let n = now();
    let active = TabActivity { is_active: true, ..tab(1, 5000, n) };
    let pinned = TabActivity { pinned: true, ..tab(2, 5000, n) };
    assert!(tabs_to_sleep(&[active, pinned], n, 900 * MIB, &policy()).is_empty());
}

#[test]
fn sleeps_all_idle_beyond_threshold() {
    let n = now();
    let tabs = [tab(1, 700, n), tab(2, 599, n), tab(3, 600, n)];
    assert_eq!(tabs_to_sleep(&tabs, n, 100 * MIB, &policy()), [TabId(1), TabId(3)]);
}

#[test]
fn over_budget_adds_one_lru() {
    let n = now();
    let tabs = [tab(1, 700, n), tab(2, 120, n), tab(3, 300, n)];
    assert_eq!(tabs_to_sleep(&tabs, n, 301 * MIB, &policy()), [TabId(1), TabId(3)]);
}

#[test]
fn under_budget_and_fresh_returns_empty() {
    let n = now();
    assert!(tabs_to_sleep(&[tab(1, 120, n), tab(2, 300, n)], n, 300 * MIB, &policy()).is_empty());
}

#[test]
fn over_budget_spares_tabs_left_a_moment_ago() {
    let n = now();
    assert!(tabs_to_sleep(&[tab(1, 5, n), tab(2, 59, n)], n, 900 * MIB, &policy()).is_empty());
    assert_eq!(tabs_to_sleep(&[tab(1, 5, n), tab(2, 60, n)], n, 900 * MIB, &policy()), [TabId(2)]);
}

#[test]
fn already_sleeping_ignored() {
    let n = now();
    let asleep = TabActivity { sleeping: true, ..tab(1, 5000, n) };
    assert_eq!(tabs_to_sleep(&[asleep, tab(2, 90, n)], n, 900 * MIB, &policy()), [TabId(2)]);
}

#[test]
fn switched_off_limits_never_select() {
    let n = now();
    let off = SleepPolicy { idle_after: Duration::MAX, budget_bytes: u64::MAX };
    assert!(tabs_to_sleep(&[tab(1, 90_000, n)], n, 9000 * MIB, &off).is_empty());
}

#[test]
fn memory_is_released_once_a_page_has_settled() {
    let start = Instant::now();
    let at = |s| start + Duration::from_secs(s);
    let mut r = Release::default();
    assert!(!r.due(at(0), 430 * MIB), "no page yet");
    r.page_loaded(at(5));
    assert!(!r.due(at(15), 430 * MIB), "still starting");
    assert!(r.due(at(30), 430 * MIB));
    // Not again and again: only after three minutes, and only if it has grown.
    assert!(!r.due(at(40), 200 * MIB));
    assert!(!r.due(at(100), 400 * MIB));
    assert!(!r.due(at(300), 280 * MIB));
    assert!(r.due(at(310), 320 * MIB));
    let mut small = Release::default();
    small.page_loaded(at(0));
    assert!(!small.due(at(60), 120 * MIB));
}
