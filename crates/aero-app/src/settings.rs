//! UI settings, kept in the profile database.

use aero_store::Store;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TabLayout {
    /// Horizontal tab strip above the toolbar (design v2).
    #[default]
    Top,
    /// 62 px icon rail on the left (design v3 layout).
    Left,
}

const TAB_LAYOUT: &str = "tabs.layout";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub tab_layout: TabLayout,
}

impl Settings {
    pub fn load(store: &Store, profile: &Path) -> Settings {
        let layout = store.get_setting(TAB_LAYOUT).ok().flatten().or_else(|| from_ini(profile));
        Settings { tab_layout: if layout.as_deref() == Some("left") { TabLayout::Left } else { TabLayout::Top } }
    }

    pub fn save(&self, store: &Store) {
        let layout = match self.tab_layout {
            TabLayout::Top => "top",
            TabLayout::Left => "left",
        };
        if let Err(e) = store.set_setting(TAB_LAYOUT, layout) {
            eprintln!("settings: {e}");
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
        assert_eq!(Settings::load(&store, nowhere).tab_layout, TabLayout::Top);
        let s = Settings { tab_layout: TabLayout::Left };
        s.save(&store);
        assert_eq!(Settings::load(&store, nowhere), s);
        store.set_setting(TAB_LAYOUT, "sideways").unwrap();
        assert_eq!(Settings::load(&store, nowhere).tab_layout, TabLayout::Top);
    }
}
