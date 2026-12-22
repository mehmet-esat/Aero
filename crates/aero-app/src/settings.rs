//! UI settings, kept in the profile database.

use aero_core::sleep::SleepPolicy;
use aero_store::Store;
use std::path::Path;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TabLayout {
    /// Horizontal tab strip above the toolbar (design v2).
    #[default]
    Top,
    /// 62 px icon rail on the left (design v3 layout).
    Left,
}

const TAB_LAYOUT: &str = "tabs.layout";
const SLEEP_MINUTES: &str = "sleep.minutes";
const MEMORY_MB: &str = "sleep.memory_mb";

/// What the menu offers; 0 switches the limit off.
pub const SLEEP_CHOICES: [u32; 4] = [5, 10, 30, 0];
pub const MEMORY_CHOICES: [u32; 4] = [300, 500, 1000, 0];

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub tab_layout: TabLayout,
    /// Unused tabs sleep after this long.
    pub sleep_minutes: u32,
    /// Above this the longest unused tab sleeps early.
    pub memory_mb: u32,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { tab_layout: TabLayout::default(), sleep_minutes: 10, memory_mb: 300 }
    }
}

/// The choice after `current`, going round.
pub fn next_choice(choices: &[u32], current: u32) -> u32 {
    let at = choices.iter().position(|c| *c == current).map_or(0, |i| i + 1);
    choices[at % choices.len()]
}

impl Settings {
    pub fn load(store: &Store, profile: &Path) -> Settings {
        let layout = store.get_setting(TAB_LAYOUT).ok().flatten().or_else(|| from_ini(profile));
        let number = |key, default| {
            store.get_setting(key).ok().flatten().and_then(|v| v.parse().ok()).unwrap_or(default)
        };
        let d = Settings::default();
        Settings {
            tab_layout: if layout.as_deref() == Some("left") { TabLayout::Left } else { TabLayout::Top },
            sleep_minutes: number(SLEEP_MINUTES, d.sleep_minutes),
            memory_mb: number(MEMORY_MB, d.memory_mb),
        }
    }

    pub fn save(&self, store: &Store) {
        let layout = match self.tab_layout {
            TabLayout::Top => "top",
            TabLayout::Left => "left",
        };
        let (sleep, memory) = (self.sleep_minutes.to_string(), self.memory_mb.to_string());
        for (key, value) in [(TAB_LAYOUT, layout), (SLEEP_MINUTES, &sleep), (MEMORY_MB, &memory)] {
            if let Err(e) = store.set_setting(key, value) {
                eprintln!("settings: {e}");
            }
        }
    }

    pub fn sleep_policy(&self) -> SleepPolicy {
        SleepPolicy {
            idle_after: match self.sleep_minutes {
                0 => Duration::MAX,
                m => Duration::from_secs(m as u64 * 60),
            },
            budget_bytes: match self.memory_mb {
                0 => u64::MAX,
                mb => mb as u64 * 1024 * 1024,
            },
        }
    }
}

/// The first Aero builds kept this one setting in `settings.ini`.
fn from_ini(profile: &Path) -> Option<String> {
    let text = std::fs::read_to_string(profile.join("settings.ini")).ok()?;
    let line = text.lines().find_map(|l| l.strip_prefix("tabs.layout="))?;
    Some(line.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_default() {
        let store = Store::open_in_memory().unwrap();
        let nowhere = Path::new("no-such-profile");
        assert_eq!(Settings::load(&store, nowhere), Settings::default());
        let s = Settings { tab_layout: TabLayout::Left, sleep_minutes: 0, memory_mb: 500 };
        s.save(&store);
        assert_eq!(Settings::load(&store, nowhere), s);
        store.set_setting(TAB_LAYOUT, "sideways").unwrap();
        assert_eq!(Settings::load(&store, nowhere).tab_layout, TabLayout::Top);
    }

    #[test]
    fn zero_switches_sleeping_off() {
        let p = Settings { sleep_minutes: 0, memory_mb: 0, ..Default::default() }.sleep_policy();
        assert_eq!((p.idle_after, p.budget_bytes), (Duration::MAX, u64::MAX));
    }

    #[test]
    fn choices_go_round() {
        assert_eq!(next_choice(&SLEEP_CHOICES, 10), 30);
        assert_eq!(next_choice(&SLEEP_CHOICES, 0), 5);
        assert_eq!(next_choice(&SLEEP_CHOICES, 7), 5);
    }
}
