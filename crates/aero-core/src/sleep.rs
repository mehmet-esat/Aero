//! Which background tabs give their memory back.

use crate::ids::TabId;
use std::time::{Duration, Instant};

/// Over budget, a tab left more recently than this still stays loaded, so
/// switching back and forth does not reload pages.
const MIN_IDLE: Duration = Duration::from_secs(60);

/// A page has used what it needs for starting by then.
const SETTLE: Duration = Duration::from_secs(20);
/// Below this there is little to win.
const WORTH: u64 = 150 << 20;
/// Later releases need this much new memory, and this much time in between.
const GROWN: u64 = 100 << 20;
const AGAIN: Duration = Duration::from_secs(180);

/// When to hand untouched memory back to Windows. Starting a page takes far more
/// than running it: a video page holds 430 MB and keeps touching under 200.
#[derive(Default, Debug)]
pub struct Release {
    loaded: Option<Instant>,
    released: Option<Instant>,
    /// Memory at the first look after a release.
    floor: Option<u64>,
}

impl Release {
    pub fn page_loaded(&mut self, now: Instant) {
        self.loaded = Some(now);
    }

    /// To be asked every few seconds. `true` means: release now.
    pub fn due(&mut self, now: Instant, total: u64) -> bool {
        let settled = self.loaded.is_some_and(|l| now.saturating_duration_since(l) >= SETTLE);
        let floor = *self.floor.get_or_insert(total);
        let grown = total > floor + GROWN && self.released.is_some_and(|r| now.saturating_duration_since(r) >= AGAIN);
        if total < WORTH || !(settled || grown) {
            return false;
        }
        *self = Release { loaded: None, released: Some(now), floor: None };
        true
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
