//! Which background tabs give their memory back.

use crate::ids::TabId;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Over budget, a tab left more recently than this still stays loaded. One video page
/// alone can be over it: videos opened to be watched next must not sleep before that.
const MIN_IDLE: Duration = Duration::from_secs(5 * 60);

/// A process that hardly works gives back what it holds beyond this.
const RESTING_GROWN: u64 = 10 << 20;
/// One at work touches much of its memory all the time: only for more.
const BUSY_GROWN: u64 = 60 << 20;
/// Starting takes far more than running, so the first time comes early.
const RESTING_FIRST: Duration = Duration::from_secs(5);
const BUSY_FIRST: Duration = Duration::from_secs(10);
const AGAIN: Duration = Duration::from_secs(20);

/// One look at one process.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub pid: u32,
    /// When it started; tells apart two processes that had the same id.
    pub started: u64,
    /// Processor time since then.
    pub cpu: Duration,
    /// Memory in use, as Task Manager counts it.
    pub bytes: u64,
}

/// When to hand the untouched memory of a process back to Windows. A video page
/// holds 600 MB while it starts and keeps touching about 200.
#[derive(Default, Debug)]
pub struct Release(HashMap<u32, Known>);

#[derive(Debug)]
struct Known {
    last: Look,
    looked: Instant,
    released: Instant,
    /// Memory at the first look after the last release; 0 before the first one.
    floor: Option<u64>,
}

impl Release {
    /// To be asked every few seconds with all processes; answers whose memory to release.
    pub fn due(&mut self, now: Instant, looks: &[Look]) -> Vec<u32> {
        self.0.retain(|pid, k| looks.iter().any(|l| l.pid == *pid && l.started == k.last.started));
        looks.iter().filter(|l| self.look(now, l)).map(|l| l.pid).collect()
    }

    fn look(&mut self, now: Instant, l: &Look) -> bool {
        let first = Known { last: *l, looked: now, released: now, floor: Some(0) };
        let k = self.0.entry(l.pid).or_insert(first);
        let (time, cpu) = (now.saturating_duration_since(k.looked), l.cpu.saturating_sub(k.last.cpu));
        (k.last, k.looked) = (*l, now);
        let resting = cpu * 33 < time;
        let grown = if resting { RESTING_GROWN } else { BUSY_GROWN };
        let wait = match k.floor {
            Some(0) if resting => RESTING_FIRST,
            Some(0) => BUSY_FIRST,
            _ => AGAIN,
        };
        let floor = *k.floor.get_or_insert(l.bytes.max(1));
        let due = l.bytes > floor + grown && now.saturating_duration_since(k.released) >= wait;
        if due {
            (k.released, k.floor) = (now, None);
        }
        due
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TabActivity {
    pub id: TabId,
    /// When the user last left the tab.
    pub last_active: Instant,
    pub is_active: bool,
    pub pinned: bool,
    /// Holds no engine view (asleep, or the new-tab page).
    pub sleeping: bool,
}

/// `MAX` values switch a limit off.
#[derive(Clone, Copy, Debug)]
pub struct SleepPolicy {
    pub idle_after: Duration,
    pub budget_bytes: u64,
}

/// Every tab idle for `idle_after`, plus the longest unused one of the rest
/// while memory is over budget. The engine still refuses tabs that are in use
/// (sound, camera, unsaved input), which this list knows nothing about.
pub fn tabs_to_sleep(tabs: &[TabActivity], now: Instant, total_bytes: u64, p: &SleepPolicy) -> Vec<TabId> {
    let idle = |t: &TabActivity| now.saturating_duration_since(t.last_active);
    let (mut out, rest): (Vec<_>, Vec<_>) =
        tabs.iter().filter(|t| !t.is_active && !t.pinned && !t.sleeping).partition(|t| idle(t) >= p.idle_after);
    if total_bytes > p.budget_bytes {
        out.extend(rest.into_iter().filter(|t| idle(t) >= MIN_IDLE).max_by_key(|t| idle(t)));
    }
    out.into_iter().map(|t| t.id).collect()
}
