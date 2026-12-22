//! The new-tab page: one large line to type in, the sites the user goes to
//! written out as words, and the pages they left. All of it comes from the
//! profile's own history; nothing is fetched.

use crate::app::{Aero, Message, NEWTAB_SEARCH_ID, Panel};
use crate::settings::{Backdrop, TabLayout};
use crate::view::{El, SEMIBOLD, btn_style, fill, icon, note};
use crate::{icons, theme};
use aero_core::filter::site_of;
use aero_core::omnibox::{Resolved, resolve};
use aero_store::{HistoryEntry, fold};
use iced::widget::{Space, button, column, container, image, mouse_area, row, stack, text, text_input};
use iced::{Alignment, Background, Border, Color, ContentFit, Font, Length, Padding, font, gradient};
use std::collections::HashSet;
use std::sync::LazyLock;

const LIGHT: Font = Font { weight: font::Weight::Light, ..Font::with_name("Segoe UI") };
pub const MAX_SITES: usize = 10;
pub const MAX_PAGES: usize = 5;

/// Offered until the user has a history of their own.
const FIRST: [(&str, &str); 6] = [
    ("YouTube", "https://www.youtube.com/"),
    ("Gmail", "https://mail.google.com/"),
    ("GitHub", "https://github.com/"),
    ("Spotify", "https://open.spotify.com/"),
    ("Vikipedi", "https://tr.wikipedia.org/"),
    ("Haritalar", "https://www.google.com/maps"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    pub name: String,
    pub url: String,
    pub pinned: bool,
}

/// What the page shows, read once each time it opens.
#[derive(Default)]
pub struct Home {
    pub sites: Vec<Site>,
    pub recent: Vec<HistoryEntry>,
    /// Visited pages that fit what is being typed.
    pub found: Vec<HistoryEntry>,
    /// The chosen one of them; `None` is the typed text itself.
    pub pick: Option<usize>,
}

/// The user's own sites first, then the most visited ones, then [`FIRST`].
/// `top` has the most visited page first; `hidden` holds sites.
pub fn sites(pins: &[(String, String)], hidden: &HashSet<String>, top: &[HistoryEntry]) -> Vec<Site> {
    let mut all: Vec<Site> =
        pins.iter().map(|(url, name)| Site { name: name.clone(), url: url.clone(), pinned: true }).collect();
    let mut seen: HashSet<String> = pins.iter().filter_map(|(url, _)| site_of(url)).collect();
    let mut add = |site: String, name: String, url: String| {
        if all.len() < MAX_SITES && !hidden.contains(&site) && seen.insert(site.clone()) {
            let name = if all.iter().any(|s| s.name == name) { site } else { name };
            all.push(Site { name, url, pinned: false });
        }
    };
    for e in top.iter().filter(|e| e.url.starts_with("http")) {
        let Some(site) = site_of(&e.url) else { continue };
        let titles = top.iter().filter(|o| site_of(&o.url).as_deref() == Some(&site)).map(|o| o.title.as_str());
        let end = e.url.find("://").map_or(0, |i| i + 3);
        let root = e.url[end..].find('/').map_or(e.url.as_str(), |i| &e.url[..end + i + 1]);
        add(site.clone(), site_name(&site, titles), root.to_string());
    }
    for (name, url) in FIRST {
        add(site_of(url).unwrap_or_default(), name.into(), url.into());
    }
    all
}

/// How a site writes its own name: the part of its page titles that matches its
/// address ("Haberler - Hürriyet" on hurriyet.com.tr), else the address's main word.
pub fn site_name<'a>(site: &str, titles: impl Iterator<Item = &'a str>) -> String {
    let parts: Vec<&str> = site.split('.').collect();
    let words = &parts[..parts.len().saturating_sub(1).max(1)];
    let plain = |s: &str| fold(s).chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let mut close = None;
    for title in titles {
        for part in title.split(['|', '·', '–', '—', ':', '-']).map(str::trim).filter(|p| p.chars().count() <= 20) {
            let p = plain(part);
            if words.iter().any(|w| w.len() > 2 && plain(w) == p) {
                return part.to_string();
            }
            if part.split(' ').count() <= 2 && words.iter().any(|w| w.len() > 3 && p.contains(&plain(w))) {
                close.get_or_insert(part);
            }
        }
    }
    if let Some(part) = close {
        return part.to_string();
    }
    let main = words.iter().max_by_key(|w| w.len()).copied().unwrap_or(site);
    let mut c = main.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// A page inside a site, not its front page: those are listed as sites.
pub fn is_inner(url: &str) -> bool {
    url.starts_with("http") && url.splitn(4, '/').nth(3).is_some_and(|path| !path.is_empty())
}

/// One handle for the whole run: `from_bytes` gives every handle a new id, and
/// a new id means the JPEG is decoded and the page repainted on each redraw.
fn built_in(b: Backdrop, small: bool) -> Option<image::Handle> {
    macro_rules! load {
        ($($file:literal),*) => { LazyLock::new(|| [$(image::Handle::from_bytes(&include_bytes!($file)[..])),*]) };
    }
    static ALL: LazyLock<[image::Handle; 3]> =
        load!("../assets/newtab-orbit.jpg", "../assets/newtab-copper.jpg", "../assets/newtab-blue.jpg");
    static SMALL: LazyLock<[image::Handle; 3]> =
        load!("../assets/thumb-orbit.jpg", "../assets/thumb-copper.jpg", "../assets/thumb-blue.jpg");
    let i = match b {
        Backdrop::Orbit => 0,
        Backdrop::Copper => 1,
        Backdrop::BlueHour => 2,
        Backdrop::Plain | Backdrop::Own => return None,
    };
    Some(if small { SMALL[i].clone() } else { ALL[i].clone() })
}

/// The picture behind the page, or a plain wash of the theme's colour.
fn picture<'a>(s: &Aero, b: Backdrop, small: bool, radius: f32) -> El<'a> {
    let own = || s.own_picture.as_ref().map(|p| if small { p.small.clone() } else { p.full.clone() });
    let handle = if b == Backdrop::Own { own() } else { built_in(b, small) };
    // A photo keeps its proportions, so it is cut at the edges. The renderer does
    // not do that itself; every layer of a stack but the first is cut.
    let cut = b == Backdrop::Own && !small;
    let filled = |h, fit| image(h).content_fit(fit).width(Length::Fill).height(Length::Fill).border_radius(radius);
    match handle {
        Some(h) if cut => stack![Space::new().width(Length::Fill).height(Length::Fill), filled(h, ContentFit::Cover)].clip(true).into(),
        Some(h) => filled(h, ContentFit::Fill).into(),
        None => wash(2.4, [(0.0, theme::mix(theme::page_bg(), theme::accent(), 0.05)), (1.0, theme::mix(theme::page_bg(), theme::accent(), 0.34))], radius),
    }
}

fn wash<'a>(angle: f32, stops: [(f32, Color); 2], radius: f32) -> El<'a> {
    let g = gradient::Linear::new(angle).add_stop(stops[0].0, stops[0].1).add_stop(stops[1].0, stops[1].1);
    container(Space::new().width(Length::Fill).height(Length::Fill))
        .style(move |_| container::Style {
            background: Some(Background::Gradient(g.into())),
            border: Border { radius: radius.into(), ..Border::default() },
            ..Default::default()
        })
        .into()
}

pub fn view(s: &Aero) -> El<'_> {
    let radius = theme::PAGE_RADIUS - 1.0;
    let (w, h) = (s.size.width, s.size.height);
    let b = s.settings.backdrop;
    // Text stands on the left, so that side is darkened; the picture stays free on the right.
    let shade = Color { a: 0.62, ..theme::page_bg() };
    let scrim = (b != Backdrop::Plain).then(|| {
        wash(std::f32::consts::FRAC_PI_2, [(0.0, shade), (0.85, Color { a: 0.0, ..shade })], radius)
    });
    let dim = (s.settings.dim > 0 && b != Backdrop::Plain).then(|| {
        let c = Color { a: s.settings.dim as f32 / 100.0, ..theme::page_bg() };
        wash(0.0, [(0.0, c), (1.0, c)], radius)
    });

    let size = (w / 21.0).clamp(30.0, 60.0).min(h / 10.0);
    let typed = !s.newtab_query.trim().is_empty();
    let ask = text_input("Nereye?", &s.newtab_query)
        .id(NEWTAB_SEARCH_ID)
        .on_input(Message::NewTabInput)
        .on_submit(Message::NewTabSubmit)
        .size(size)
        .font(LIGHT)
        .padding(Padding { bottom: 10.0, ..Padding::ZERO })
        .style(|_, _| text_input::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            icon: theme::NAV_TEXT,
            placeholder: Color { a: 0.62, ..Color::WHITE },
            value: Color::WHITE,
            selection: Color { a: 0.35, ..theme::accent() },
        });
    let line = fill(Length::Fill, 2.0, if typed { theme::accent() } else { Color { a: 0.3, ..Color::WHITE } });

    // What is left below the line, in rows of a list.
    let rows = (((h - 330.0 - size) / 46.0).floor().max(0.0) as usize).min(MAX_PAGES);
    let body: El = if typed { answers(s, rows.max(2)) } else { resting(s, rows) };
    let side = (w * 0.075).clamp(26.0, 120.0);
    let content = container(column![
        // The line stays put while the list below it changes.
        Space::new().height(((h - 330.0) * 0.17).max(14.0)),
        column![ask, line].max_width(860),
        Space::new().height(26),
        body,
    ])
    .clip(true)
    .padding(Padding { left: side, right: side, bottom: 58.0, ..Padding::ZERO });

    let date = container(text(&s.date).size(14).color(theme::CAPTION_TEXT))
        .height(Length::Fill)
        .align_y(Alignment::End)
        .padding(Padding { bottom: 28.0, left: side, ..Padding::ZERO });
    let corner = container(
        button(row![icon(icons::edit(), 16.0, Color::WHITE), text("Kişiselleştir").size(13).color(Color::WHITE)].spacing(10).align_y(Alignment::Center))
            .padding([10, 14])
            .on_press(Message::TogglePanel(Panel::Personalize))
            .style(btn_style(None)),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Alignment::End)
    .align_y(Alignment::End)
    .padding(18);
    stack![picture(s, b, false, radius)].push(scrim).push(dim).push(content).push(date).push(corner).into()
}

fn short(t: &str, max: usize) -> String {
    match t.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", t[..i].trim_end()),
        None => t.to_string(),
    }
}

fn one_line<'a>(t: impl text::IntoFragment<'a>, size: f32, color: Color) -> El<'a> {
    container(text(t).size(size).color(color).wrapping(text::Wrapping::None)).clip(true).into()
}

/// Nothing typed yet: sites as words, then the pages left behind and the bookmarks.
fn resting(s: &Aero, rows: usize) -> El<'_> {
    let size = (s.size.width / 50.0).clamp(17.0, 25.0);
    let words = s.home.sites.iter().map(|site| {
        let word = button(text(&site.name).size(size)).padding([5, 0]).on_press(Message::Open(site.url.clone())).style(word_style);
        mouse_area(word)
            .on_right_press(Message::TogglePanel(Panel::HomeSite(site.url.clone())))
            .on_middle_press(Message::OpenInTab(site.url.clone()))
            .into()
    });
    let words = s.settings.home_sites.then(|| container(row(words).spacing(size * 1.25).wrap().vertical_spacing(2)).max_width(860));

    let page = |title: &str, url: &str, more: Option<Message>| -> El<'_> {
        let site = site_of(url).unwrap_or_default();
        let title = if title.is_empty() { site.clone() } else { title.to_string() };
        let title = short(&title, 46);
        let label = column![one_line(title, 15.0, Color::WHITE), one_line(site, 12.0, theme::CAPTION_TEXT)].spacing(1);
        let open = button(label).width(Length::Fill).height(46).padding([4, 0]).on_press(Message::Open(url.to_string())).style(word_style);
        let area = mouse_area(open).on_middle_press(Message::OpenInTab(url.to_string()));
        match more {
            Some(m) => area.on_right_press(m).into(),
            None => area.into(),
        }
    };
    let recent: Vec<El> = match s.settings.home_recent {
        true => s.home.recent.iter().take(rows).map(|e| page(&e.title, &e.url, None)).collect(),
        false => Vec::new(),
    };
    let marks: Vec<El> = s.bookmarks.iter().rev().take(rows).map(|b| page(&b.title, &b.url, Some(Message::TogglePanel(Panel::Bookmark(b.id))))).collect();
    let mut lists: Vec<El> = [page_list("Kaldığın yer", recent), page_list("Yer imleri", marks)].into_iter().flatten().collect();
    if s.is_narrow() {
        lists.truncate(1);
    }
    column![words, Space::new().height(30), container(row(lists).spacing(44)).max_width(860)].into()
}

fn page_list<'a>(title: &'a str, pages: Vec<El<'a>>) -> Option<El<'a>> {
    let head = column![text(title).size(14).font(SEMIBOLD).color(theme::accent()), Space::new().height(8)];
    (!pages.is_empty()).then(|| head.extend(pages).width(Length::FillPortion(1)).into())
}

/// While typing: what Enter does, then visited pages that fit.
fn answers(s: &Aero, rows: usize) -> El<'_> {
    let engine = s.settings.search;
    let q = s.newtab_query.trim();
    let first = match resolve(q, engine.template()) {
        Some(Resolved::Url(u)) => (icons::globe(), u.split_once("://").map_or(u.clone(), |(_, r)| r.trim_end_matches('/').into()), "adresine git".to_string()),
        _ => (icons::search(), q.to_string(), format!("{} ile ara", engine.name())),
    };
    let line = |mark, main: String, about: String, on: bool, msg| -> El<'_> {
        let color = if on { theme::accent() } else { Color::WHITE };
        let content = row![
            icon(mark, 18.0, color),
            one_line(short(&main, 54), 19.0, color),
            one_line(about, 13.0, theme::CAPTION_TEXT)
        ];
        button(content.spacing(14).align_y(Alignment::Center)).width(Length::Fill).height(46).padding([9, 0]).on_press(msg).style(word_style).into()
    };
    let mut all = vec![line(first.0, first.1, first.2, s.home.pick.is_none(), Message::NewTabTyped)];
    for (i, e) in s.home.found.iter().take(rows).enumerate() {
        let site = site_of(&e.url).unwrap_or_default();
        let title = if e.title.is_empty() { site.clone() } else { e.title.clone() };
        all.push(line(icons::back_in_time(), title, site, s.home.pick == Some(i), Message::Open(e.url.clone())));
    }
    column(all).max_width(860).into()
}

/// Words that open something: no box, they take the accent under the mouse.
fn word_style(_: &iced::Theme, status: button::Status) -> button::Style {
    let on = matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style { background: None, text_color: if on { theme::accent() } else { Color::WHITE }, ..Default::default() }
}

// ---------- the "Kişiselleştir" panel ----------

pub fn personalize(s: &Aero) -> Vec<El<'_>> {
    let st = &s.settings;
    let head = |t| container(text(t).size(14).font(SEMIBOLD)).padding(Padding { top: 14.0, bottom: 8.0, ..Padding::ZERO });

    let mut tiles: Vec<El> = Backdrop::ALL
        .into_iter()
        .filter(|b| *b != Backdrop::Own || s.own_picture.is_some())
        .map(|b| {
            let on = st.backdrop == b;
            let face = container(picture(s, b, true, 9.0)).width(110).height(66).padding(3).style(move |_| container::Style {
                border: Border { radius: 12.0.into(), width: 2.0, color: if on { theme::accent() } else { Color::TRANSPARENT } },
                ..Default::default()
            });
            let label = text(b.name()).size(12).color(if on { theme::accent() } else { theme::TAB_TEXT });
            button(column![face, label].spacing(5).align_x(Alignment::Center)).padding(0).on_press(Message::SetBackdrop(b)).style(word_style).into()
        })
        .collect();
    let choose = container(icon(icons::plus(), 20.0, Color::WHITE)).center_x(110).center_y(66).style(|_| container::Style {
        background: Some(Background::Color(theme::HOVER)),
        border: Border { radius: 12.0.into(), ..Border::default() },
        ..Default::default()
    });
    tiles.push(
        button(column![choose, text("Resim seç").size(12).color(theme::TAB_TEXT)].spacing(5).align_x(Alignment::Center))
            .padding(0)
            .on_press(Message::PickPicture)
            .style(word_style)
            .into(),
    );
    let mut items: Vec<El> = vec![head("Duvar kâğıdı").into(), row(tiles).spacing(8).wrap().vertical_spacing(10).into()];
    if let Some(e) = &s.picture_error {
        items.push(text(e.as_str()).size(12).color(theme::DENIED_TEXT).into());
    }
    if st.backdrop != Backdrop::Plain {
        items.push(head("Resmi karart").into());
        items.push(crate::settings_page::chips([0u8, 20, 40, 60].map(|d| {
            (if d == 0 { "Kapalı".to_string() } else { format!("%{d}") }, st.dim == d, Message::SetDim(d))
        })));
    }

    items.push(head("Renk teması").into());
    let dots = theme::ACCENTS.iter().map(|(name, hex)| {
        let on = st.accent.as_deref() == Some(*name);
        let c = theme::rgb(*hex);
        button(container(Space::new()).center(26).style(move |_| container::Style {
            background: Some(Background::Color(c)),
            border: Border { radius: 13.0.into(), ..Border::default() },
            ..Default::default()
        }))
        .padding(4)
        .on_press(Message::SetAccent(Some((*name).to_string())))
        .style(move |_, _| button::Style {
            border: Border { radius: 17.0.into(), width: 2.0, color: if on { c } else { Color::TRANSPARENT } },
            ..Default::default()
        })
        .into()
    });
    items.push(row(dots).spacing(3).into());
    items.push(Space::new().height(8).into());
    items.push(crate::settings_page::chips([("Rengi duvar kâğıdından al", st.accent.is_none(), Message::SetAccent(None))]));

    items.push(head("Ana sayfada göster").into());
    items.push(crate::settings_page::chips([
        ("Siteler", st.home_sites, Message::SetHomeSites(!st.home_sites)),
        ("Kaldığın yer", st.home_recent, Message::SetHomeRecent(!st.home_recent)),
        ("Saat", st.clock, Message::SetClock(!st.clock)),
    ]));
    items.push(head("Sekme çubuğu").into());
    items.push(crate::settings_page::chips(
        [("Üstte", TabLayout::Top), ("Solda", TabLayout::Left)].map(|(n, l)| (n, st.tab_layout == l, Message::SetLayout(l))),
    ));
    items.push(head("Kendi sitelerin").into());
    items.push(crate::view::small_field(
        s,
        text_input("Site ekle: adresini yaz, Enter’a bas", &s.site_input).on_input(Message::SiteInput).on_submit(Message::SiteAdd).size(13).padding([8, 14]),
    ));
    items.push(Space::new().height(4).into());
    items.push(note("Bir siteyi kaldırmak için ana sayfada ona sağ tıkla."));
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(url: &str, title: &str) -> HistoryEntry {
        HistoryEntry { url: url.into(), title: title.into(), visits: 1 }
    }

    #[test]
    fn names_come_from_titles_or_the_address() {
        let name = |site, titles: &[&str]| site_name(site, titles.iter().copied());
        assert_eq!(name("hurriyet.com.tr", &["Son dakika - Hürriyet"]), "Hürriyet");
        assert_eq!(name("github.com", &["a/b: something · GitHub"]), "GitHub");
        assert_eq!(name("mail.google.com", &["Gelen Kutusu (3) - x@y.z - Gmail"]), "Gmail");
        assert_eq!(name("open.spotify.com", &[]), "Spotify");
        assert_eq!(name("localhost", &[]), "Localhost");
    }

    #[test]
    fn own_sites_come_first_and_each_site_once() {
        let top = [e("https://www.youtube.com/watch?v=1", "Şarkı - YouTube"), e("https://www.youtube.com/", "YouTube"), e("https://a.test/x", "")];
        let pins = [("https://b.test/".to_string(), "Benim".to_string())];
        let all = sites(&pins, &HashSet::from(["a.test".to_string()]), &top);
        assert_eq!((all[0].name.as_str(), all[0].pinned), ("Benim", true));
        assert_eq!((all[1].name.as_str(), all[1].url.as_str()), ("YouTube", "https://www.youtube.com/"));
        assert!(all.iter().all(|s| !s.url.contains("a.test")));
        assert_eq!(all.iter().filter(|s| s.url.contains("youtube")).count(), 1);
        assert!(all.len() <= MAX_SITES);
    }
}
