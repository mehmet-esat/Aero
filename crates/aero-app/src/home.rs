//! The new-tab page: the time, one field to type in, and the sites the user
//! goes to as a bar of icons. All of it comes from the profile's own history;
//! nothing is fetched.

use crate::anim::{appear, button};
use crate::app::{Aero, Message, NEWTAB_SEARCH_ID, Panel};
use crate::settings::{Backdrop, ClockFont, TabLayout};
use crate::view::{El, Field, SEMIBOLD, btn_style, field, icon, note, small_field};
use crate::{icons, theme};
use aero_core::filter::site_of;
use aero_core::lang::{self, tr, tr_with};
use aero_core::omnibox::{Resolved, resolve};
use aero_store::{HistoryEntry, fold};
use iced::widget::{Space, column, container, image, mouse_area, row, space, stack, svg, text, text_input, tooltip};
use iced::{Alignment, Background, Border, Color, ContentFit, Length, Padding, gradient};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

pub const MAX_SITES: usize = 10;
pub const MAX_PAGES: usize = 5;
pub const SITE_ID: &str = "home-site";

/// Offered until the user has a history of their own. Only sites that work in Aero.
fn first() -> [(&'static str, String); 5] {
    [
        ("YouTube", "https://www.youtube.com/".into()),
        ("Gmail", "https://mail.google.com/".into()),
        ("GitHub", "https://github.com/".into()),
        (tr("Wikipedia"), format!("https://{}.wikipedia.org/", lang::current().code)),
        (tr("Maps"), "https://www.google.com/maps".into()),
    ]
}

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
    /// Icons of those sites, by host.
    pub icons: HashMap<String, image::Handle>,
    /// Visited pages that fit what is being typed.
    pub found: Vec<HistoryEntry>,
    /// The chosen one of them; `None` is the typed text itself.
    pub pick: Option<usize>,
}

/// The user's own sites first, then the most visited ones, then [`first`].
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
    for (name, url) in first() {
        add(site_of(&url).unwrap_or_default(), name.into(), url);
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

/// One handle for the whole run: `from_bytes` gives every handle a new id, and
/// a new id means the JPEG is decoded and the page repainted on each redraw.
fn built_in(b: Backdrop, small: bool) -> Option<image::Handle> {
    macro_rules! load {
        ($($kind:ident = $name:literal),*) => {
            match b {
                $(Backdrop::$kind => {
                    static ALL: LazyLock<[image::Handle; 2]> = LazyLock::new(|| [
                        image::Handle::from_bytes(&include_bytes!(concat!("../assets/newtab-", $name, ".jpg"))[..]),
                        image::Handle::from_bytes(&include_bytes!(concat!("../assets/thumb-", $name, ".jpg"))[..]),
                    ]);
                    Some(ALL[small as usize].clone())
                })*
                Backdrop::Plain | Backdrop::Own => None,
            }
        };
    }
    load!(
        Orbit = "orbit", Glacier = "glacier", Lake = "lake", Valley = "valley", Tree = "tree",
        Forest = "forest", Bamboo = "bamboo", Waterfall = "waterfall", Bay = "bay", Desert = "desert",
        Sunset = "sunset", Bridge = "bridge", Village = "village", Nebula = "nebula", Earth = "earth"
    )
}

/// The picture behind the page, or a plain wash of the theme's colour.
pub fn picture<'a>(s: &Aero, b: Backdrop, small: bool, radius: f32) -> El<'a> {
    let own = || s.own_picture.as_ref().map(|p| if small { p.small.clone() } else { p.full.clone() });
    let handle = if b == Backdrop::Own { own() } else { built_in(b, small) };
    // The picture keeps its proportions, so it is cut at the edges. The renderer
    // does not do that itself; every layer of a stack but the first is cut.
    let filled = |h, fit| image(h).content_fit(fit).width(Length::Fill).height(Length::Fill).border_radius(radius);
    match handle {
        Some(h) if !small => stack![Space::new().width(Length::Fill).height(Length::Fill), filled(h, ContentFit::Cover)].clip(true).into(),
        Some(h) => filled(h, ContentFit::Fill).into(),
        None => wash(2.4, [(0.0, theme::mix(theme::page_bg(), theme::accent(), 0.05)), (1.0, theme::mix(theme::page_bg(), theme::accent(), 0.34))], radius),
    }
}

/// A wallpaper as a file.
pub fn full_picture(s: &Aero, b: Backdrop) -> Option<image::Handle> {
    if b == Backdrop::Own { s.own_picture.as_ref().map(|p| p.full.clone()) } else { built_in(b, false) }
}

/// The chosen picture. A new one fades in over the one before.
pub fn backdrop<'a>(s: &Aero, radius: f32) -> El<'a> {
    let b = s.settings.backdrop;
    let new = appear(b, (0.0, 0.0), 700, picture(s, b, false, radius));
    // Read and drawn only as long as it can be seen.
    let old = match s.backdrop_before {
        Some(old) => picture(s, old, false, radius),
        None => Space::new().width(Length::Fill).height(Length::Fill).into(),
    };
    stack![old, new.ended(s.backdrop_before.map(|_| Message::BackdropShown))].into()
}

pub fn wash<'a>(angle: f32, stops: [(f32, Color); 2], radius: f32) -> El<'a> {
    let g = gradient::Linear::new(angle).add_stop(stops[0].0, stops[0].1).add_stop(stops[1].0, stops[1].1);
    // One colour is much less work.
    let look = if stops[0].1 == stops[1].1 { Background::Color(stops[0].1) } else { Background::Gradient(g.into()) };
    container(Space::new().width(Length::Fill).height(Length::Fill))
        .style(move |_| container::Style {
            background: Some(look),
            border: Border { radius: radius.into(), ..Border::default() },
            ..Default::default()
        })
        .into()
}

/// Where things stand, from the window's size. Nothing here depends on what is
/// typed, so the search field never moves.
struct Layout {
    top: f32,
    clock: Option<f32>,
    /// Rows of answers that fit under the field.
    rows: usize,
    /// Sites that fit side by side.
    sites: usize,
}

const FIELD_H: f32 = 56.0;
const FIELD_W: f32 = 620.0;
const DATE_H: f32 = 22.0;
const ROW_H: f32 = 46.0;
const TILE: f32 = 52.0;
const TILE_GAP: f32 = 8.0;
const DOCK_PAD: f32 = 10.0;
const DOCK_BOTTOM: f32 = 24.0;
const DOCK_H: f32 = TILE + 2.0 * DOCK_PAD + DOCK_BOTTOM;
/// The button in the corner, on both sides so that the dock stays in the middle.
const CORNER_W: f32 = 74.0;

fn layout(w: f32, h: f32, clock: bool) -> Layout {
    let room = h - theme::STRIP_H - theme::NAV_H - theme::PAGE_PAD - DOCK_H;
    let size = (w / 9.0).min(room / 3.4).min(200.0);
    let clock = (clock && size >= 54.0).then_some(size);
    let group = FIELD_H + clock.map_or(0.0, |c| c + 14.0 + DATE_H + 34.0);
    let top = ((room - group) * 0.45).max(12.0);
    // The dock is away while there are answers.
    let rows = ((room + DOCK_H - top - group - 46.0) / ROW_H).floor().max(0.0) as usize;
    let sites = ((w - 2.0 * (theme::PAGE_PAD + CORNER_W + DOCK_PAD) + TILE_GAP) / (TILE + TILE_GAP)).floor().max(1.0) as usize - 1;
    Layout { top, clock, rows: rows.clamp(1, MAX_PAGES + 1), sites }
}

/// White text that stays readable on a photo: a dark copy lies just below it.
/// (The renderer has no text shadow.)
fn on_photo<'a>(t: &'a str, size: f32, font: iced::Font, drop: f32) -> El<'a> {
    let copy = |c| text(t).size(size).font(font).line_height(1.0).color(c);
    let below = Padding { top: drop, bottom: 0.0, left: drop, right: 0.0 };
    let above = Padding { top: 0.0, bottom: drop, left: 0.0, right: drop };
    stack![container(copy(Color { a: 0.45, ..Color::BLACK })).padding(below), container(copy(Color::WHITE)).padding(above)].into()
}

/// `width`: of the window, or of this page's part of it.
pub fn view(s: &Aero, width: f32) -> El<'_> {
    let radius = theme::PAGE_RADIUS - 1.0;
    let b = s.settings.backdrop;
    let veil = |a: f32| {
        let c = Color { a, ..theme::page_bg() };
        wash(0.0, [(0.0, c), (1.0, c)], radius)
    };
    // The user's own picture can be bright all over; ours are dark behind the text.
    let shade = if b == Backdrop::Own { 0.3 } else { 0.0 };
    let dark = 1.0 - (1.0 - shade) * (1.0 - s.settings.dim as f32 / 100.0);
    let veil = (dark > 0.0 && b != Backdrop::Plain).then(|| veil(dark));

    // The bars above take from the page's height.
    let height = s.page_rect().3 + 2.0 + theme::STRIP_H + theme::NAV_H + theme::PAGE_PAD;
    let at = layout(width, height, s.settings.home_clock);
    let clock = at.clock.map(|size| {
        column![
            on_photo(&s.clock, size, s.settings.clock_font.font(), 2.0),
            Space::new().height(14),
            container(on_photo(&s.date, 16.0, SEMIBOLD, 1.0)).center_y(DATE_H),
            Space::new().height(34),
        ]
        .align_x(Alignment::Center)
    });
    let clock = clock.map(|c| appear("clock", (0.0, 26.0), 900, c));
    let typed = !s.newtab_query.trim().is_empty();
    let answers = typed.then(|| answers(s, at.rows));
    let private = (s.private && !typed).then(|| {
        let what = tr("Private window: the pages you visit, cookies and searches are deleted when you close it. Downloaded files and bookmarks stay.");
        container(on_photo(what, 14.0, SEMIBOLD, 1.0)).padding([12, 20])
    });
    let middle = column![Space::new().height(at.top)]
        .push(clock)
        .push(appear("search", (0.0, 26.0), 900, search(s)).after(70))
        .push(Space::new().height(10))
        .push(answers)
        .push(private)
        .max_width(FIELD_W)
        .align_x(Alignment::Center);
    let middle = container(middle).center_x(Length::Fill).padding([0, 26]);

    let dock = (s.settings.home_sites && !typed).then(|| {
        container(dock(s, at.sites)).center_x(Length::Fill).height(Length::Fill).align_y(Alignment::End).padding(Padding {
            bottom: DOCK_BOTTOM,
            ..Padding::ZERO
        })
    });
    let edit = button(icon(icons::edit(), 18.0, Color::WHITE)).padding(12).on_press(Message::TogglePanel(Panel::Personalize)).style(btn_style(None));
    let corner = container(named(edit, tr("Customise"), tooltip::Position::Left))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::End)
        .align_y(Alignment::End)
        .padding(18);
    let dock = dock.map(|d| appear("dock", (0.0, 30.0), 900, d).after(140));
    stack![backdrop(s, radius)].push(veil).push(middle).push(dock).push(corner).into()
}

/// The field in the middle; Enter and the arrow do the same.
fn search(s: &Aero) -> El<'_> {
    let input = text_input(tr("Search or enter address"), &s.newtab_query)
        .id(s.field(NEWTAB_SEARCH_ID))
        .on_input(Message::NewTabInput)
        .on_submit(Message::NewTabSubmit)
        .size(17)
        .line_height(text::LineHeight::Absolute(24.0.into()))
        .padding(Padding { top: 16.0, right: 62.0, bottom: 16.0, left: 54.0 });
    let go = button(icon(icons::next(), 18.0, theme::go_text())).padding(10).on_press(Message::NewTabSubmit).style(|_, status| {
        let on = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if on { Color::WHITE } else { theme::go_bg() })),
            border: Border { radius: 19.0.into(), ..Border::default() },
            ..Default::default()
        }
    });
    let over = row![icon(icons::search(), 19.0, theme::NAV_TEXT), space::horizontal(), go]
        .align_y(Alignment::Center)
        .padding(Padding { right: 9.0, left: 21.0, ..Padding::ZERO });
    let look = Field {
        bg: Color { a: 0.86, ..theme::suggest_bg() },
        border: theme::PANEL_BORDER,
        placeholder: theme::PLACEHOLDER,
        radius: FIELD_H / 2.0,
    };
    container(field(s, input, over, look)).height(FIELD_H).into()
}

/// What something is called, shown while the mouse is on it.
fn named<'a>(content: impl Into<El<'a>>, name: &'a str, side: tooltip::Position) -> El<'a> {
    let label = container(text(name).size(13).color(Color::WHITE)).padding([6, 11]).style(|_| container::Style {
        background: Some(Background::Color(theme::suggest_bg())),
        border: Border { radius: 9.0.into(), width: 1.0, color: theme::PANEL_BORDER },
        ..Default::default()
    });
    tooltip(content, label, side).gap(12).into()
}

/// The sites as a bar of icons along the bottom, and a button to add one.
fn dock(s: &Aero, room: usize) -> El<'_> {
    let tile = |face: El<'static>, msg| {
        button(container(face).center(TILE)).padding(0).lift(4.0).on_press(msg).style(|_, status| {
            let a = match status {
                button::Status::Hovered => 0.17,
                button::Status::Pressed => 0.24,
                _ => 0.07,
            };
            button::Style {
                background: Some(Background::Color(Color { a, ..Color::WHITE })),
                border: Border { radius: 15.0.into(), ..Border::default() },
                ..Default::default()
            }
        })
    };
    let sites = s.home.sites.iter().take(room).map(|site| {
        let area = mouse_area(tile(face(s, site), Message::Open(site.url.clone())))
            .on_right_press(Message::TogglePanel(Panel::HomeSite(site.url.clone())))
            .on_middle_press(Message::OpenInTab(site.url.clone()));
        named(area, &site.name, tooltip::Position::Top)
    });
    let add = tile(icon(icons::plus(), 20.0, theme::NAV_TEXT), Message::TogglePanel(Panel::AddSite));
    container(row(sites).push(named(add, tr("Add a site"), tooltip::Position::Top)).spacing(TILE_GAP))
        .padding(DOCK_PAD)
        .style(|_| container::Style {
            background: Some(Background::Color(Color { a: 0.72, ..theme::window_bg() })),
            border: Border { radius: 24.0.into(), width: 1.0, color: theme::PANEL_BORDER },
            ..Default::default()
        })
        .into()
}

/// A site's mark: ours if we have one, else the icon its pages gave, else its first letter.
fn face(s: &Aero, site: &Site) -> El<'static> {
    const SIZE: f32 = 28.0;
    if let Some(mark) = icons::site_mark(&site.url) {
        return svg(mark).width(SIZE).height(SIZE).into();
    }
    if let Some(own) = site_of(&site.url).and_then(|k| s.home.icons.get(&k)) {
        return image(own.clone()).width(SIZE).height(SIZE).border_radius(6).into();
    }
    let letter = site.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    text(letter).size(23).font(SEMIBOLD).color(letter_color(&site.name)).into()
}

/// Always the same one for a name, so a site can be told by it.
fn letter_color(name: &str) -> Color {
    let n = name.bytes().fold(7u32, |n, b| n.wrapping_mul(31).wrapping_add(b as u32));
    theme::rgb(theme::from_hsv((n % 24) as f32 * 15.0, 0.42, 1.0))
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

/// While typing: what Enter does, then visited pages that fit.
fn answers(s: &Aero, rows: usize) -> El<'_> {
    let engine = s.settings.search;
    let q = s.newtab_query.trim();
    let first = match resolve(q, engine.template()) {
        Some(Resolved::Url(u)) => (icons::globe(), u.split_once("://").map_or(u.clone(), |(_, r)| r.trim_end_matches('/').into()), tr("open the address").to_string()),
        _ => (icons::search(), q.to_string(), tr_with("search with {0}", &[&engine.name()])),
    };
    let line = |mark, main: String, about: String, picked: bool, msg| -> El<'_> {
        let content = row![
            icon(mark, 17.0, if picked { theme::accent() } else { theme::NAV_TEXT }),
            one_line(short(&main, 48), 15.0, Color::WHITE),
            one_line(about, 13.0, theme::PLACEHOLDER)
        ];
        let style = move |_: &iced::Theme, status| button::Style {
            background: (picked || matches!(status, button::Status::Hovered | button::Status::Pressed)).then_some(Background::Color(theme::HOVER)),
            border: Border { radius: 13.0.into(), ..Border::default() },
            ..Default::default()
        };
        let content = container(content.spacing(14).align_y(Alignment::Center)).center_y(Length::Fill);
        button(content).width(Length::Fill).height(ROW_H).padding([0, 14]).on_press(msg).style(style).into()
    };
    let mut all = vec![line(first.0, first.1, first.2, s.home.pick.is_none(), Message::NewTabTyped)];
    for (i, e) in s.home.found.iter().take(rows - 1).enumerate() {
        let site = site_of(&e.url).unwrap_or_default();
        let title = if e.title.is_empty() { site.clone() } else { e.title.clone() };
        all.push(line(icons::back_in_time(), title, site, s.home.pick == Some(i), Message::Open(e.url.clone())));
    }
    container(column(all))
        .padding(6)
        .style(|_| container::Style {
            background: Some(Background::Color(theme::suggest_bg())),
            border: Border { radius: 19.0.into(), width: 1.0, color: theme::PANEL_BORDER },
            ..Default::default()
        })
        .into()
}

/// Words that do something: no box, they take the accent under the mouse.
fn word_style(_: &iced::Theme, status: button::Status) -> button::Style {
    let on = matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style { background: None, text_color: if on { theme::accent() } else { Color::WHITE }, ..Default::default() }
}

// ---------- the "Customise" panel ----------

pub fn site_field(s: &Aero) -> El<'_> {
    let input = text_input(tr("Add a site: type its address, then press Enter"), &s.site_input).id(s.field(SITE_ID));
    small_field(s, input.on_input(Message::SiteInput).on_submit(Message::SiteAdd).size(13).padding([8, 14]))
}

/// All pictures to choose from, and a file of the user's own.
pub fn pictures(s: &Aero) -> El<'_> {
    let st = &s.settings;
    let mut tiles: Vec<El> = Backdrop::ALL
        .into_iter()
        .filter(|b| *b != Backdrop::Own || s.own_picture.is_some())
        .map(|b| {
            let on = st.backdrop == b;
            let face = container(picture(s, b, true, 9.0)).width(107).height(64).padding(3).style(move |_| container::Style {
                border: Border { radius: 12.0.into(), width: 2.0, color: if on { theme::accent() } else { Color::TRANSPARENT } },
                ..Default::default()
            });
            let label = text(b.label()).size(12).color(if on { theme::accent() } else { theme::TAB_TEXT });
            button(column![face, label].spacing(5).align_x(Alignment::Center)).padding(0).on_press(Message::SetBackdrop(b)).style(word_style).into()
        })
        .collect();
    let choose = container(icon(icons::plus(), 20.0, Color::WHITE)).center_x(107).center_y(64).style(|_| container::Style {
        background: Some(Background::Color(theme::HOVER)),
        border: Border { radius: 12.0.into(), ..Border::default() },
        ..Default::default()
    });
    // It would be copied into the profile, which a private window leaves alone.
    tiles.extend((!s.private).then(|| {
        button(column![choose, text(tr("Choose a picture")).size(12).color(theme::TAB_TEXT)].spacing(5).align_x(Alignment::Center))
            .padding(0)
            .on_press(Message::PickPicture)
            .style(word_style)
            .into()
    }));
    row(tiles).spacing(8).wrap().vertical_spacing(10).into()
}

/// The colours to choose from.
pub fn colors(s: &Aero) -> El<'_> {
    let dots = theme::ACCENTS.iter().map(|(name, hex)| {
        let on = s.settings.accent.as_deref() == Some(*name);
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
    row(dots).spacing(3).into()
}

pub fn own_color(s: &Aero) -> El<'_> {
    crate::settings_page::chips([(tr("Take the colour from the wallpaper"), s.settings.accent.is_none(), Message::SetAccent(None))])
}

pub fn personalize(s: &Aero) -> Vec<El<'_>> {
    let st = &s.settings;
    let head = |t| container(text(t).size(14).font(SEMIBOLD)).padding(Padding { top: 14.0, bottom: 8.0, ..Padding::ZERO });
    let mut items: Vec<El> = vec![head(tr("Wallpaper")).into(), pictures(s)];
    if let Some(by) = st.backdrop.credit() {
        items.push(container(note(tr_with("Photo: {0}", &[&by]))).padding(Padding { top: 8.0, ..Padding::ZERO }).into());
    }
    if let Some(e) = &s.picture_error {
        items.push(text(e.as_str()).size(12).color(theme::DENIED_TEXT).into());
    }
    if st.backdrop != Backdrop::Plain {
        items.push(head(tr("Darken the picture")).into());
        items.push(crate::settings_page::chips([0u8, 20, 40, 60].map(|d| {
            (if d == 0 { tr("Off").to_string() } else { tr_with("{0}%", &[&d]) }, st.dim == d, Message::SetDim(d))
        })));
    }

    items.push(head(tr("Colour theme")).into());
    items.push(colors(s));
    items.push(Space::new().height(8).into());
    items.push(own_color(s));

    items.push(head(tr("Show on the home page")).into());
    items.push(crate::settings_page::chips([
        (tr("Clock"), st.home_clock, Message::SetHomeClock(!st.home_clock)),
        (tr("Sites"), st.home_sites, Message::SetHomeSites(!st.home_sites)),
    ]));
    if st.home_clock {
        items.push(head(tr("Typeface of the clock")).into());
        items.push(crate::settings_page::chip_lines(ClockFont::ALL.map(|f| (f.label(), st.clock_font == f, Message::SetClockFont(f)))));
    }
    items.push(head(tr("Tab bar")).into());
    items.push(crate::settings_page::chips(
        [(tr("Top"), TabLayout::Top), (tr("Left"), TabLayout::Left)].map(|(n, l)| (n, st.tab_layout == l, Message::SetLayout(l))),
    ));
    items.push(head(tr("Your own sites")).into());
    items.push(site_field(s));
    items.push(Space::new().height(4).into());
    items.push(note(tr("To remove a site, right-click it in the bar below.")));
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
    fn everything_fits_at_any_window_size() {
        for (w, h) in [(500.0, 400.0), (700.0, 500.0), (1280.0, 820.0), (1920.0, 1032.0), (3840.0, 2080.0)] {
            for clock in [true, false] {
                let at = layout(w, h, clock);
                let dock = (at.sites + 1) as f32 * (TILE + TILE_GAP) - TILE_GAP + 2.0 * DOCK_PAD;
                assert!(dock + 2.0 * CORNER_W <= w, "{w}: {} sites", at.sites);
                let field_end = at.top + FIELD_H + at.clock.map_or(0.0, |c| c + 14.0 + DATE_H + 34.0);
                let page = h - theme::STRIP_H - theme::NAV_H - theme::PAGE_PAD;
                assert!(field_end <= page - DOCK_H, "{w}x{h}: the field ends at {field_end}");
            }
        }
        assert!(layout(1280.0, 820.0, true).clock.is_some());
        assert_eq!(layout(1280.0, 820.0, true).rows, 5);
        assert!(layout(1280.0, 820.0, true).sites >= MAX_SITES);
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
