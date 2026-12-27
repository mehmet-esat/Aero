//! UI settings, kept in the profile database.

use crate::theme;
use crate::translate::Service;
use aero_core::compat::CompatSites;
use aero_core::lang::{self, Language, tr};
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

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SearchEngine {
    #[default]
    Google,
    DuckDuckGo,
    Bing,
    Yandex,
}

impl SearchEngine {
    pub const ALL: [SearchEngine; 4] =
        [SearchEngine::Google, SearchEngine::DuckDuckGo, SearchEngine::Bing, SearchEngine::Yandex];

    pub fn name(self) -> &'static str {
        match self {
            SearchEngine::Google => "Google",
            SearchEngine::DuckDuckGo => "DuckDuckGo",
            SearchEngine::Bing => "Bing",
            SearchEngine::Yandex => "Yandex",
        }
    }

    /// Address of a search; `{q}` stands for the query.
    pub fn template(self) -> &'static str {
        match self {
            SearchEngine::Google => "https://www.google.com/search?q={q}",
            SearchEngine::DuckDuckGo => "https://duckduckgo.com/?q={q}",
            SearchEngine::Bing => "https://www.bing.com/search?q={q}",
            SearchEngine::Yandex => match lang::current().code {
                "tr" => "https://yandex.com.tr/search/?text={q}",
                "ru" => "https://yandex.ru/search/?text={q}",
                _ => "https://yandex.com/search/?text={q}",
            },
        }
    }
}

/// How the big clock on the new-tab page looks. All of them come with Windows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ClockFont {
    #[default]
    Modern,
    Heavy,
    Narrow,
    Classic,
}

impl ClockFont {
    pub const ALL: [ClockFont; 4] = [ClockFont::Modern, ClockFont::Heavy, ClockFont::Narrow, ClockFont::Classic];

    pub fn name(self) -> &'static str {
        match self {
            ClockFont::Modern => "Modern",
            ClockFont::Heavy => "Kalın",
            ClockFont::Narrow => "Dar",
            ClockFont::Classic => "Klasik",
        }
    }

    /// The name in the language of the interface; `name` is what is stored.
    pub fn label(self) -> &'static str {
        match self {
            ClockFont::Modern => tr("Modern"),
            ClockFont::Heavy => tr("Bold"),
            ClockFont::Narrow => tr("Narrow"),
            ClockFont::Classic => tr("Classic"),
        }
    }

    pub fn font(self) -> iced::Font {
        use iced::font::Weight;
        let (family, weight) = match self {
            ClockFont::Modern => ("Segoe UI", Weight::Semibold),
            ClockFont::Heavy => ("Segoe UI", Weight::Black),
            // A variable font: found by its normal weight only.
            ClockFont::Narrow => ("Bahnschrift", Weight::Normal),
            ClockFont::Classic => ("Georgia", Weight::Normal),
        };
        iced::Font { weight, ..iced::Font::with_name(family) }
    }
}

/// The new-tab page's picture. `scripts/backdrops.py` draws the first, `scripts/photos.py`
/// fetches the others.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Backdrop {
    #[default]
    Orbit,
    Glacier,
    Lake,
    Valley,
    Tree,
    Forest,
    Bamboo,
    Waterfall,
    Bay,
    Desert,
    Sunset,
    Bridge,
    Village,
    Nebula,
    Earth,
    /// No picture, a wash of the theme's colour.
    Plain,
    /// The user's own picture, see `wallpaper`.
    Own,
}

impl Backdrop {
    pub const ALL: [Backdrop; 17] = [
        Backdrop::Orbit,
        Backdrop::Glacier,
        Backdrop::Lake,
        Backdrop::Valley,
        Backdrop::Tree,
        Backdrop::Forest,
        Backdrop::Bamboo,
        Backdrop::Waterfall,
        Backdrop::Bay,
        Backdrop::Desert,
        Backdrop::Sunset,
        Backdrop::Bridge,
        Backdrop::Village,
        Backdrop::Nebula,
        Backdrop::Earth,
        Backdrop::Plain,
        Backdrop::Own,
    ];

    /// The theme colour that goes with a picture of ours.
    pub fn accent(self) -> u32 {
        match self {
            Backdrop::Glacier => 0x8fd8df,
            Backdrop::Lake => 0xb9d99a,
            Backdrop::Valley => 0xb4cdf0,
            Backdrop::Tree => 0x9cc8f5,
            Backdrop::Forest => 0xa9d6b8,
            Backdrop::Bamboo => 0xbfe38a,
            Backdrop::Waterfall => 0xa8d8ee,
            Backdrop::Bay => 0x8fe6d2,
            Backdrop::Desert => 0xffb27a,
            Backdrop::Sunset => 0xffb570,
            Backdrop::Bridge => 0xe0a8f0,
            Backdrop::Village => 0xf2c879,
            Backdrop::Nebula => 0xffb088,
            Backdrop::Earth => 0xffcf7d,
            _ => theme::PEACH,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Backdrop::Orbit => "Yörünge",
            Backdrop::Glacier => "Buzul",
            Backdrop::Lake => "İskele",
            Backdrop::Valley => "Vadi",
            Backdrop::Tree => "Yalnız ağaç",
            Backdrop::Forest => "Sisli orman",
            Backdrop::Bamboo => "Bambu",
            Backdrop::Waterfall => "Şelale",
            Backdrop::Bay => "Koy",
            Backdrop::Desert => "Çöl gecesi",
            Backdrop::Sunset => "Gün batımı",
            Backdrop::Bridge => "Köprü",
            Backdrop::Village => "Sahil kasabası",
            Backdrop::Nebula => "Bulutsu",
            Backdrop::Earth => "Gece dünyası",
            Backdrop::Plain => "Düz renk",
            Backdrop::Own => "Resmin",
        }
    }

    /// The name in the language of the interface; `name` is what is stored.
    pub fn label(self) -> &'static str {
        match self {
            Backdrop::Orbit => tr("Orbit"),
            Backdrop::Glacier => tr("Glacier"),
            Backdrop::Lake => tr("Pier"),
            Backdrop::Valley => tr("Valley"),
            Backdrop::Tree => tr("Lone tree"),
            Backdrop::Forest => tr("Misty forest"),
            Backdrop::Bamboo => tr("Bamboo"),
            Backdrop::Waterfall => tr("Waterfall"),
            Backdrop::Bay => tr("Cove"),
            Backdrop::Desert => tr("Desert night"),
            Backdrop::Sunset => tr("Sunset"),
            Backdrop::Bridge => tr("Bridge"),
            Backdrop::Village => tr("Seaside town"),
            Backdrop::Nebula => tr("Nebula"),
            Backdrop::Earth => tr("Earth at night"),
            Backdrop::Plain => tr("Plain colour"),
            Backdrop::Own => tr("Your picture"),
        }
    }

    /// Who took the photo.
    pub fn credit(self) -> Option<&'static str> {
        Some(match self {
            Backdrop::Glacier => "Ryan Schroeder / Unsplash",
            Backdrop::Lake => "Ales Krivec / Unsplash",
            Backdrop::Valley => "Tanvi Malik / Unsplash",
            Backdrop::Tree => "Jasper van der Meij / Unsplash",
            Backdrop::Forest => "Forrest Cavale / Unsplash",
            Backdrop::Bamboo => "Jason Ortego / Unsplash",
            Backdrop::Waterfall => "Jeff Sheldon / Unsplash",
            Backdrop::Bay => "Monika Majkowska / Unsplash",
            Backdrop::Desert => "Tim de Groot / Unsplash",
            Backdrop::Sunset => "Gabriel Santiago / Unsplash",
            Backdrop::Bridge => "Anders Jildén / Unsplash",
            Backdrop::Village => "Jonas Lavoie-Levesque / Unsplash",
            Backdrop::Nebula => "NASA, ESA, CSA, STScI (James Webb)",
            Backdrop::Earth => tr("NASA (International Space Station)"),
            Backdrop::Orbit | Backdrop::Plain | Backdrop::Own => return None,
        })
    }
}

const BACKDROP: &str = "look.backdrop";
const ACCENT: &str = "look.accent";
const DIM: &str = "look.dim";
const HOME_SITES: &str = "home.sites";
const HOME_CLOCK: &str = "home.clock";
const CLOCK_FONT: &str = "home.clock_font";
const TRANSLATOR: &str = "translate.service";
const TRANSLATE_TO: &str = "translate.to";
const CLOCK: &str = "look.clock";
const SEARCH: &str = "search.engine";
const RESTORE: &str = "session.restore";
const ADBLOCK: &str = "adblock.enabled";
const GUARD: &str = "guard.enabled";
const COMPAT: &str = "compat.sites";
const COMPAT_NOT: &str = "compat.not";
const COMPAT_AUTO: &str = "compat.auto";
const WINDOWS_ENGINE: &str = "engine.windows";
const OWN_SITES: &str = "engine.own_sites";
const TAB_LAYOUT: &str = "tabs.layout";
const SLEEP_MINUTES: &str = "sleep.minutes";
const MEMORY_MB: &str = "sleep.memory_mb";
const AUTO_UPDATE: &str = "update.auto";
const LANGUAGE: &str = "app.language";

/// What the settings page offers; 0 switches the limit off.
pub const SLEEP_CHOICES: [u32; 4] = [5, 10, 30, 0];
pub const MEMORY_CHOICES: [u32; 4] = [300, 500, 1000, 0];

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Of the interface; also what sites are asked for.
    pub language: &'static Language,
    pub tab_layout: TabLayout,
    /// Unused tabs sleep after this long.
    pub sleep_minutes: u32,
    /// Above this the longest unused tab sleeps early.
    pub memory_mb: u32,
    pub search: SearchEngine,
    /// Reopen the last tabs on start.
    pub restore_session: bool,
    pub adblock: bool,
    /// Warns of fake and harmful pages.
    pub guard: bool,
    /// Sites the second engine shows.
    pub compat: CompatSites,
    /// Sites that stay in Aero's own engine even if a video there does not play.
    pub compat_not: CompatSites,
    /// Finds sites for the second engine by itself.
    pub compat_auto: bool,
    /// The WebView2 of Windows shows everything, and the three above rest. Another
    /// choice counts from the next start on, see [`choose_windows_engine`].
    pub windows_engine: bool,
    /// Sites that Aero's own engine shows all the same.
    pub own_sites: CompatSites,
    pub backdrop: Backdrop,
    /// Percent the new-tab picture is darkened by.
    pub dim: u8,
    /// One of `theme::ACCENTS`; `None` takes the colour from the picture.
    pub accent: Option<String>,
    /// The small clock beside the tabs.
    pub clock: bool,
    pub translator: Service,
    /// Code of the language pages are translated into.
    pub translate_to: &'static str,
    /// What the new-tab page shows.
    pub home_sites: bool,
    pub home_clock: bool,
    pub clock_font: ClockFont,
    /// Downloads new versions without asking.
    pub auto_update: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            language: lang::current(),
            tab_layout: TabLayout::default(),
            sleep_minutes: 10,
            memory_mb: 300,
            search: SearchEngine::default(),
            restore_session: true,
            adblock: true,
            guard: true,
            compat: CompatSites::default(),
            // It has other formats for nearly every video.
            compat_not: CompatSites::from_text("youtube.com"),
            compat_auto: true,
            windows_engine: true,
            own_sites: CompatSites::from_text(""),
            backdrop: Backdrop::default(),
            dim: 0,
            accent: None,
            clock: true,
            translator: Service::default(),
            translate_to: lang::current().code,
            home_sites: true,
            home_clock: true,
            clock_font: ClockFont::default(),
            auto_update: true,
        }
    }
}

impl Settings {
    pub fn load(store: &Store, profile: &Path) -> Settings {
        let layout = store.get_setting(TAB_LAYOUT).ok().flatten().or_else(|| from_ini(profile));
        let number = |key, default| {
            store.get_setting(key).ok().flatten().and_then(|v| v.parse().ok()).unwrap_or(default)
        };
        let flag = |key, default: bool| store.get_setting(key).ok().flatten().map_or(default, |v| v == "1");
        let search = store.get_setting(SEARCH).ok().flatten();
        let backdrop = store.get_setting(BACKDROP).ok().flatten();
        let clock_font = store.get_setting(CLOCK_FONT).ok().flatten();
        let translator = store.get_setting(TRANSLATOR).ok().flatten();
        let to = store.get_setting(TRANSLATE_TO).ok().flatten();
        let d = Settings::default();
        Settings {
            language: saved_language(store).unwrap_or(d.language),
            tab_layout: if layout.as_deref() == Some("left") { TabLayout::Left } else { TabLayout::Top },
            sleep_minutes: number(SLEEP_MINUTES, d.sleep_minutes),
            memory_mb: number(MEMORY_MB, d.memory_mb),
            search: SearchEngine::ALL.into_iter().find(|e| search.as_deref() == Some(e.name())).unwrap_or(d.search),
            restore_session: flag(RESTORE, d.restore_session),
            adblock: flag(ADBLOCK, d.adblock),
            guard: flag(GUARD, d.guard),
            compat: store.get_setting(COMPAT).ok().flatten().map_or(d.compat, |t| CompatSites::from_text(&t)),
            compat_not: store.get_setting(COMPAT_NOT).ok().flatten().map_or(d.compat_not, |t| CompatSites::from_text(&t)),
            compat_auto: flag(COMPAT_AUTO, d.compat_auto),
            windows_engine: flag(WINDOWS_ENGINE, d.windows_engine),
            own_sites: store.get_setting(OWN_SITES).ok().flatten().map_or(d.own_sites, |t| CompatSites::from_text(&t)),
            backdrop: Backdrop::ALL.into_iter().find(|b| backdrop.as_deref() == Some(b.name())).unwrap_or(d.backdrop),
            dim: number(DIM, 0).min(90) as u8,
            accent: store.get_setting(ACCENT).ok().flatten().filter(|a| theme::ACCENTS.iter().any(|(n, _)| n == a)),
            home_sites: flag(HOME_SITES, d.home_sites),
            home_clock: flag(HOME_CLOCK, d.home_clock),
            clock_font: ClockFont::ALL.into_iter().find(|f| clock_font.as_deref() == Some(f.name())).unwrap_or_default(),
            clock: flag(CLOCK, d.clock),
            auto_update: flag(AUTO_UPDATE, d.auto_update),
            translator: Service::ALL.into_iter().find(|t| translator.as_deref() == Some(t.name())).unwrap_or(d.translator),
            translate_to: to.and_then(|t| lang::find(&t)).map_or(d.translate_to, |l| l.code),
        }
    }

    pub fn save(&self, store: &Store) {
        let layout = match self.tab_layout {
            TabLayout::Top => "top",
            TabLayout::Left => "left",
        };
        let (sleep, memory, dim) = (self.sleep_minutes.to_string(), self.memory_mb.to_string(), self.dim.to_string());
        let (compat, compat_not, own_sites) = (self.compat.to_text(), self.compat_not.to_text(), self.own_sites.to_text());
        let flag = |on| if on { "1" } else { "0" };
        let all = [
            (LANGUAGE, self.language.code),
            (TAB_LAYOUT, layout),
            (SLEEP_MINUTES, &sleep),
            (MEMORY_MB, &memory),
            (SEARCH, self.search.name()),
            (RESTORE, flag(self.restore_session)),
            (ADBLOCK, flag(self.adblock)),
            (GUARD, flag(self.guard)),
            (COMPAT, &compat),
            (COMPAT_NOT, &compat_not),
            (COMPAT_AUTO, flag(self.compat_auto)),
            (OWN_SITES, &own_sites),
            (BACKDROP, self.backdrop.name()),
            (DIM, &dim),
            (ACCENT, self.accent.as_deref().unwrap_or("")),
            (HOME_SITES, flag(self.home_sites)),
            (HOME_CLOCK, flag(self.home_clock)),
            (CLOCK_FONT, self.clock_font.name()),
            (TRANSLATOR, self.translator.name()),
            (TRANSLATE_TO, self.translate_to),
            (CLOCK, flag(self.clock)),
            (AUTO_UPDATE, flag(self.auto_update)),
        ];
        for (key, value) in all {
            if let Err(e) = store.set_setting(key, value) {
                eprintln!("settings: {e}");
            }
        }
    }

    /// All sites the second engine shows: the user's list and the well-known ones, or
    /// everything but a few.
    pub fn second_sites(&self) -> CompatSites {
        if self.windows_engine {
            return CompatSites::all_but(&self.own_sites);
        }
        self.compat.with_known(&self.compat_not)
    }

    /// Gives the site of `url` to the second engine, or takes it back.
    pub fn choose_engine(&mut self, url: &str, second: bool) {
        let (here, there) = match (self.windows_engine, second) {
            (true, true) => return self.own_sites.remove(url),
            (true, false) => {
                self.own_sites.add(url);
                return;
            }
            (false, true) => (&mut self.compat, &mut self.compat_not),
            (false, false) => (&mut self.compat_not, &mut self.compat),
        };
        here.add(url);
        there.remove(url);
    }

    /// Whether a video that does not play may move this page's site to the second engine.
    pub fn finds(&self, url: &str) -> bool {
        !self.windows_engine && self.compat_auto && !self.second_sites().has(url) && !self.compat_not.has(url)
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

fn saved_language(store: &Store) -> Option<&'static Language> {
    lang::find(&store.get_setting(LANGUAGE).ok()??)
}

pub fn choose_windows_engine(store: &Store, on: bool) {
    if let Err(e) = store.set_setting(WINDOWS_ENGINE, if on { "1" } else { "0" }) {
        eprintln!("settings: {e}");
    }
}

/// Whether the WebView2 of Windows shows everything. Asked before either engine starts,
/// because only one of them loads the extensions.
pub fn windows_engine(profile: &Path) -> bool {
    let db = profile.join("aero.db");
    let saved = db.exists().then(|| Store::open(&db).ok()).flatten().and_then(|s| s.get_setting(WINDOWS_ENGINE).ok()?);
    saved.map_or(Settings::default().windows_engine, |v| v == "1")
}

/// The one the user chose, or else that of Windows. Chromium wants to know it before
/// anything else is loaded.
pub fn language(profile: &Path) -> &'static Language {
    use windows_sys::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
    let db = profile.join("aero.db");
    let saved = db.exists().then(|| Store::open(&db).ok()).flatten().and_then(|s| saved_language(&s));
    saved.unwrap_or_else(|| {
        let mut name = [0u16; 85];
        // SAFETY: Windows is told how much fits into `name`.
        let n = unsafe { LCIDToLocaleName(GetUserDefaultUILanguage().into(), name.as_mut_ptr(), name.len() as i32, 0) };
        lang::closest(&String::from_utf16_lossy(&name[..(n.max(1) - 1) as usize]))
    })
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
    fn a_site_is_found_once_and_never_against_the_users_wish() {
        let mut s = Settings { windows_engine: false, ..Settings::default() };
        assert!(s.finds("https://video.example.com/1") && !s.finds("https://kick.com/someone"));
        assert!(!s.finds("https://www.netflix.com/") && !s.finds("https://www.youtube.com/watch?v=1"));
        s.compat_not.add("kick.com");
        s.compat_not.add("example.com");
        assert!(!s.finds("https://kick.com/someone") && !s.second_sites().has("https://kick.com/someone"));
        assert!(!s.finds("https://video.example.com/1"));
        s.compat_auto = false;
        assert!(!s.finds("https://other.example/"));
    }

    #[test]
    fn a_site_can_go_to_either_engine() {
        let url = "https://www.example.com/a";
        for windows_engine in [true, false] {
            let mut s = Settings { windows_engine, ..Settings::default() };
            for second in [false, true, false] {
                s.choose_engine(url, second);
                assert_eq!(s.second_sites().has(url), second);
                assert!(!s.finds(url));
            }
        }
    }

    #[test]
    fn roundtrip_and_default() {
        let store = Store::open_in_memory().unwrap();
        let nowhere = Path::new("no-such-profile");
        assert_eq!(Settings::load(&store, nowhere), Settings::default());
        let s = Settings {
            language: lang::find("ru").unwrap(),
            tab_layout: TabLayout::Left,
            sleep_minutes: 0,
            memory_mb: 500,
            search: SearchEngine::Yandex,
            restore_session: false,
            adblock: false,
            guard: false,
            compat: CompatSites::from_text(""),
            compat_not: CompatSites::from_text("example.com"),
            compat_auto: false,
            windows_engine: false,
            own_sites: CompatSites::from_text("example.org"),
            backdrop: Backdrop::Own,
            dim: 40,
            accent: Some("Nane".into()),
            clock: false,
            translator: Service::DeepL,
            translate_to: "de",
            home_sites: false,
            home_clock: false,
            clock_font: ClockFont::Classic,
            auto_update: false,
        };
        s.save(&store);
        assert!(Settings::load(&store, nowhere).windows_engine);
        choose_windows_engine(&store, false);
        assert_eq!(Settings::load(&store, nowhere), s);
        store.set_setting(TAB_LAYOUT, "sideways").unwrap();
        assert_eq!(Settings::load(&store, nowhere).tab_layout, TabLayout::Top);
    }

    #[test]
    fn zero_switches_sleeping_off() {
        let p = Settings { sleep_minutes: 0, memory_mb: 0, ..Default::default() }.sleep_policy();
        assert_eq!((p.idle_after, p.budget_bytes), (Duration::MAX, u64::MAX));
    }
}
