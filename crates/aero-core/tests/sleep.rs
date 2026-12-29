use aero_core::ids::TabId;
use aero_core::sleep::{Look, Release, SleepPolicy, TabActivity, tabs_to_sleep};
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
    let tabs = [tab(1, 700, n), tab(2, 320, n), tab(3, 400, n)];
    assert_eq!(tabs_to_sleep(&tabs, n, 301 * MIB, &policy()), [TabId(1), TabId(3)]);
}

#[test]
fn under_budget_and_fresh_returns_empty() {
    let n = now();
    assert!(tabs_to_sleep(&[tab(1, 320, n), tab(2, 400, n)], n, 300 * MIB, &policy()).is_empty());
}

#[test]
fn over_budget_spares_tabs_left_a_moment_ago() {
    let n = now();
    assert!(tabs_to_sleep(&[tab(1, 5, n), tab(2, 299, n)], n, 900 * MIB, &policy()).is_empty());
    assert_eq!(tabs_to_sleep(&[tab(1, 5, n), tab(2, 300, n)], n, 900 * MIB, &policy()), [TabId(2)]);
}

#[test]
fn already_sleeping_ignored() {
    let n = now();
    let asleep = TabActivity { sleeping: true, ..tab(1, 5000, n) };
    assert_eq!(tabs_to_sleep(&[asleep, tab(2, 320, n)], n, 900 * MIB, &policy()), [TabId(2)]);
}

#[test]
fn switched_off_limits_never_select() {
    let n = now();
    let off = SleepPolicy { idle_after: Duration::MAX, budget_bytes: u64::MAX };
    assert!(tabs_to_sleep(&[tab(1, 90_000, n)], n, 9000 * MIB, &off).is_empty());
}

/// Looks at one process every five seconds: (memory in MiB, share of a processor in %).
fn releases(looks: &[(u64, u32)]) -> Vec<usize> {
    let (start, mut r, mut cpu) = (Instant::now(), Release::default(), Duration::ZERO);
    let mut out = Vec::new();
    for (i, &(mib, share)) in looks.iter().enumerate() {
        cpu += Duration::from_millis(50) * share;
        let look = Look { pid: 7, started: 1, cpu, bytes: mib * MIB };
        if !r.due(start + Duration::from_secs(5) * i as u32, &[look]).is_empty() {
            out.push(i);
        }
    }
    out
}

#[test]
fn resting_processes_give_memory_back_soon() {
    // At the first rest, then only once it has grown again, and not at once.
    assert_eq!(releases(&[(40, 50), (40, 50), (40, 0), (5, 0), (12, 0), (30, 0), (30, 0), (6, 0)]), [2, 6]);
    assert!(releases(&[(9, 0); 9]).is_empty(), "too little to win");
}

#[test]
fn busy_processes_give_memory_back_less_often() {
    let mut looks = vec![(300, 80); 3];
    looks.extend([(150, 40); 2]);
    looks.extend([(220, 40); 3]);
    assert_eq!(releases(&looks), [2, 6]);
    assert!(releases(&[(55, 80); 9]).is_empty());
}

#[test]
fn a_new_process_with_an_old_id_starts_anew() {
    let (start, mut r) = (Instant::now(), Release::default());
    let look = |started, s| Look { pid: 7, started, cpu: Duration::ZERO, bytes: 90 * MIB + s };
    assert!(r.due(start, &[look(1, 0)]).is_empty());
    assert!(r.due(start + Duration::from_secs(60), &[look(2, 0)]).is_empty());
    assert_eq!(r.due(start + Duration::from_secs(65), &[look(2, 0)]), [7]);
}
