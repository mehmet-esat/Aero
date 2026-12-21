//! Small UI settings kept in `<profile>\settings.ini` (`key=value` lines).
//! History, bookmarks and the rest move to SQLite in `aero-store` (Task 6).

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TabLayout {
    /// Horizontal tab strip above the toolbar (design v2).
    #[default]
    Top,
    /// 62 px icon rail on the left (design v3 layout).
    Left,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub tab_layout: TabLayout,
}

impl Settings {
    pub fn path(profile: &Path) -> PathBuf {
        profile.join("settings.ini")
    }

    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('=')
                && k.trim() == "tabs.layout"
            {
                s.tab_layout = if v.trim() == "left" { TabLayout::Left } else { TabLayout::Top };
            }
        }
        s
    }

    pub fn to_text(&self) -> String {
        let layout = match self.tab_layout {
            TabLayout::Top => "top",
            TabLayout::Left => "left",
        };
        format!("tabs.layout={layout}\n")
    }

    pub fn load(profile: &Path) -> Settings {
        std::fs::read_to_string(Self::path(profile)).map(|t| Self::parse(&t)).unwrap_or_default()
    }

    pub fn save(&self, profile: &Path) {
        let _ = std::fs::create_dir_all(profile);
        let _ = std::fs::write(Self::path(profile), self.to_text());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_left() {
        let s = Settings { tab_layout: TabLayout::Left };
        assert_eq!(Settings::parse(&s.to_text()), s);
    }

    #[test]
    fn unknown_or_missing_is_top() {
        assert_eq!(Settings::parse("tabs.layout=sideways\nfoo=bar").tab_layout, TabLayout::Top);
        assert_eq!(Settings::parse("").tab_layout, TabLayout::Top);
    }
}
