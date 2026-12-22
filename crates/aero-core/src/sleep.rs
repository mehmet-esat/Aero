//! Which background tabs give their memory back.

use crate::ids::TabId;
use std::time::{Duration, Instant};

/// Over budget, a tab left more recently than this still stays loaded, so
/// switching back and forth does not reload pages.
const MIN_IDLE: Duration = Duration::from_secs(60);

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
