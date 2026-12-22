use aero_core::ids::TabId;
use aero_core::sleep::{SleepPolicy, TabActivity, tabs_to_sleep};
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
