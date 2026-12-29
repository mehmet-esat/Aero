//! Draws the window from `docs/design/Rota-v2.html` (and the v3 left rail).

use crate::anim::{Loading, appear, button, on_hover, part, scaled, smooth};
use crate::app::{ADDRESS_ID, Aero, FIND_ID, GROUP_NAME_ID, HISTORY_ID, Message, News, Panel, TabView, Trouble};
use crate::extensions::Extension;
use crate::frame::{self, Part};
use crate::permissions::{self, Choice};
use crate::report;
use crate::settings::TabLayout;
use crate::split;
use crate::strip::{self, Birth, Kind, glide};
use crate::update::{self, State as UpdateState};
use crate::{downloads, home, icons, settings_page, setup, theme};
use aero_core::engine::{Busy, Download, DownloadState};
use aero_core::filter::{Danger, site_of};
use aero_core::ids::{GroupId, TabId};
use aero_core::lang::{self, tr, tr_with};
use aero_core::shortcuts::Shortcut;
use aero_core::tabs::{Group, Tab, TabState};
use iced::widget::svg::Handle;
use iced::widget::{
    Space, column, container, image, mouse_area, opaque, progress_bar, row, scrollable, space, stack, svg, text, text_input,
};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Padding, Shadow, font};

pub type El<'a> = Element<'a, Message>;

pub const SEMIBOLD: Font = Font { weight: font::Weight::Semibold, ..Font::with_name("Segoe UI") };

pub fn view(s: &Aero) -> El<'_> {
    frame::set_covered(s.hwnd.unwrap_or_default(), s.panel.is_some());
    scaled(s.scale, s.setup.map_or_else(|| shell(s), |step| setup::view(s, step)))
}

fn shell(s: &Aero) -> El<'_> {
    let page = page_area(s);
    let body: El = match s.settings.tab_layout {
        // The page's own window covers everything.
        _ if s.fullscreen.is_some() => Space::new().width(Length::Fill).height(Length::Fill).into(),
        TabLayout::Top => column![tab_strip(s), nav_bar(s), bars(s), page].into(),
        TabLayout::Left => row![rail(s), column![nav_bar(s), bars(s), page]].into(),
    };
    let over = match &s.panel {
        Some(p) => Some(placed(s, p, false)),
        None => fullscreen_hint(s).or_else(|| suggestions(s)).or_else(|| Some(placed(s, s.leaving.as_ref()?, true))),
    };
    // Always a stack: a different root widget would reset the state of every
    // widget below it, and the address field would lose the keyboard mid-word.
    stack![body].push(over).into()
}

// ---------- small building blocks ----------

pub fn icon<'a>(h: Handle, size: f32, color: Color) -> El<'a> {
    // The software renderer ignores the colour's own alpha.
    svg(h)
        .width(size)
        .height(size)
        .opacity(color.a)
        .style(move |_, _| svg::Style { color: Some(Color { a: 1.0, ..color }) })
        .into()
}

pub fn btn_style(active_bg: Option<Color>) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => Some(theme::HOVER),
            button::Status::Pressed => Some(theme::PRESSED),
            _ => None,
        };
        // One with a colour of its own gets a little lighter.
        let own = active_bg.map(|c| bg.map_or(c, |over| Color { a: c.a.max(over.a), ..theme::mix(c, Color::WHITE, over.a * 2.0) }));
        button::Style {
            background: own.or(bg).map(Background::Color),
            text_color: theme::NAV_TEXT,
            border: Border { radius: theme::BTN_RADIUS.into(), ..Border::default() },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

/// A toolbar icon button; `None` draws it disabled (35 % opacity).
fn icon_btn<'a>(h: Handle, on: Option<Message>) -> El<'a> {
    let color = if on.is_some() { theme::NAV_TEXT } else { Color { a: 0.35, ..theme::NAV_TEXT } };
    button(icon(h, theme::ICON, color)).padding(8).on_press_maybe(on).style(btn_style(None)).into()
}

fn icon_btn_color<'a>(h: Handle, on: Message, color: Color) -> El<'a> {
    button(icon(h, theme::ICON, color)).padding(8).on_press(on).style(btn_style(None)).into()
}

/// The accented button of a question, and next to it the plain ones.
pub fn action<'a>(label: &'a str, main: bool, on: Message) -> El<'a> {
    let color = if main { theme::go_text() } else { Color::WHITE };
    let bg = if main { theme::go_bg() } else { theme::HOVER };
    button(text(label).size(13).color(color)).padding([7, 12]).on_press(on).style(btn_style(Some(bg))).into()
}

fn tab_title(t: &Tab) -> String {
    if t.state == TabState::NewTab {
        tr("New tab").into()
    } else if t.state == TabState::Settings {
        tr("Settings").into()
    } else if !t.title.is_empty() {
        t.title.clone()
    } else {
        t.url.clone()
    }
}

fn tab_color(t: &Tab, active: bool) -> Color {
    match t.state {
        _ if active => theme::TAB_TEXT_ACTIVE,
        TabState::Sleeping => Color { a: 0.62, ..theme::TAB_TEXT },
        _ => theme::TAB_TEXT,
    }
}

fn tab_icon<'a>(s: &Aero, t: &Tab, color: Color) -> El<'a> {
    let line = match t.state {
        TabState::NewTab => icons::home(),
        TabState::Settings => icons::gear(),
        TabState::Sleeping => icons::moon(),
        TabState::Live if s.views.get(&t.id).is_some_and(TabView::is_dangerous) => return icon(icons::danger(), 16.0, theme::DENIED_TEXT),
        TabState::Live => match s.views.get(&t.id).and_then(|v| v.icon.clone()) {
            Some(site) => return image(site).width(16).height(16).into(),
            None => icons::globe(),
        },
    };
    icon(line, 16.0, color)
}

/// The sign of a tab that sounds or is muted.
fn sound_sign(s: &Aero, t: &Tab) -> Option<(iced::widget::svg::Handle, bool)> {
    let v = s.views.get(&t.id)?;
    match v.muted {
        true => Some((icons::muted(), true)),
        false => v.sound.then(|| (icons::sound(), false)),
    }
}

/// For tabs without room for a title: the sign sits on the icon's corner.
fn marked_icon<'a>(s: &Aero, t: &Tab, color: Color) -> El<'a> {
    let Some((sign, _)) = sound_sign(s, t) else { return tab_icon(s, t, color) };
    let sign = container(icon(sign, 10.0, theme::go_text())).padding(2).style(|_| container::Style {
        background: Some(Background::Color(theme::accent())),
        border: Border { radius: 7.0.into(), ..Border::default() },
        ..Default::default()
    });
    stack![
        container(tab_icon(s, t, color)).center(28),
        container(sign).width(28).height(28).align_x(Alignment::End).align_y(Alignment::End)
    ]
    .into()
}

/// A text field with things drawn over its ends. The field itself is the whole
/// pill, so that its frame can show the keyboard focus. A field keeps its focus
/// inside iced when the page takes the keyboard; `s` knows better.
pub fn field<'a>(s: &Aero, input: text_input::TextInput<'a, Message>, over: impl Into<El<'a>>, look: Field) -> El<'a> {
    let page_focus = s.page_focus;
    let input = input.style(move |_, status| {
        let focused = !page_focus && matches!(status, text_input::Status::Focused { .. });
        let (width, color) = if focused { (2.0, theme::accent()) } else { (1.0, look.border) };
        text_input::Style {
            background: Background::Color(look.bg),
            border: Border { radius: look.radius.into(), width, color },
            icon: theme::NAV_TEXT,
            placeholder: look.placeholder,
            value: Color::WHITE,
            selection: Color { a: 0.35, ..theme::accent() },
        }
    });
    stack![input, container(over).width(Length::Fill).center_y(Length::Fill)].into()
}

#[derive(Clone, Copy)]
pub struct Field {
    pub bg: Color,
    pub border: Color,
    pub placeholder: Color,
    pub radius: f32,
}

/// A field inside a bar or panel.
pub fn small_field<'a>(s: &Aero, input: text_input::TextInput<'a, Message>) -> El<'a> {
    field(s, input, Space::new(), small_look())
}

fn small_look() -> Field {
    Field { bg: theme::addr_bg(), border: theme::PANEL_BORDER, placeholder: theme::PLACEHOLDER, radius: 16.0 }
}

// ---------- tab strip (top layout) ----------

fn shows_clock(s: &Aero) -> bool {
    s.settings.clock && !s.is_narrow()
}

/// Minimize, maximize and close; Windows' own are gone with its title bar.
pub fn window_buttons<'a>(s: &Aero, h: f32) -> El<'a> {
    let one = |sign, on, hover: Color, pressed: Color| {
        let face = container(icon(sign, 24.0, Color::WHITE)).center_x(theme::CAPTION_BTN_W).center_y(h);
        button(face).padding(0).on_press(on).style(move |_: &iced::Theme, status| button::Style {
            background: match status {
                button::Status::Hovered => Some(Background::Color(hover)),
                button::Status::Pressed => Some(Background::Color(pressed)),
                _ => None,
            },
            ..Default::default()
        })
    };
    let size = if s.maximized { icons::restore() } else { icons::maximize() };
    row![
        part(s.hwnd, Part::Minimize, one(icons::minimize(), Message::Minimize, theme::HOVER, theme::PRESSED)),
        part(s.hwnd, Part::Maximize, one(size, Message::Maximize, theme::HOVER, theme::PRESSED)),
        part(s.hwnd, Part::Close, one(icons::close(), Message::CloseRequested, theme::CLOSE_HOVER, Color { a: 0.8, ..theme::CLOSE_HOVER })),
    ]
    .into()
}

/// Tabs shrink together once they no longer fit side by side.
fn tab_width(s: &Aero) -> f32 {
    let shown = || s.tabs.iter().filter(|t| !s.tabs.is_hidden(t));
    let pinned = shown().filter(|t| t.pinned).count() as f32;
    let others = (shown().count() as f32 - pinned).max(1.0);
    let signs: f32 = s.tabs.groups().iter().map(|g| sign_width(s, g) + theme::TAB_GAP).sum();
    let logo = if s.is_narrow() { 0.0 } else { theme::STRIP_LOGO_W };
    let clock = if shows_clock(s) { theme::STRIP_CLOCK_W } else { 0.0 };
    let room = s.size.width - signs - theme::STRIP_BUTTONS_W - theme::CAPTION_W - theme::GRAB_W - logo - clock - pinned * (theme::TAB_PINNED_W + theme::TAB_GAP);
    let ideal = (s.size.width * 0.15).clamp(theme::TAB_MIN_W, theme::TAB_MAX_W);
    ideal.min(room / others - theme::TAB_GAP).max(theme::TAB_PINNED_W)
}

fn group_color(g: &Group) -> Color {
    theme::GROUPS[g.color as usize % theme::GROUPS.len()]
}

/// What stands on a group's sign: its name, and how many tabs it hides.
fn sign_text(s: &Aero, g: &Group) -> String {
    let hidden = if g.collapsed { s.tabs.in_group(g.id).count().to_string() } else { String::new() };
    [g.name.trim(), &hidden].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("  ")
}

/// About as wide as its text; without one it is a dot.
fn sign_width(s: &Aero, g: &Group) -> f32 {
    match sign_text(s, g).chars().count() {
        0 => 14.0,
        n => (n as f32 * 7.2 + 18.0).min(theme::SIGN_MAX_W),
    }
}

/// Moves its group; a click hides the tabs or shows them.
fn sign<'a>(s: &Aero, g: &Group, w: f32, h: f32, label: String) -> El<'a> {
    let color = group_color(g);
    let face = container(text(label).size(12).font(SEMIBOLD).color(theme::mix(Color::BLACK, color, 0.12)).wrapping(text::Wrapping::None))
        .center_x(w)
        .center_y(h)
        .clip(true);
    let id = g.id;
    let face = mouse_area(face)
        .on_press(Message::GroupPressed(id))
        .on_release(Message::GroupReleased(id))
        .on_right_press(Message::TogglePanel(Panel::Group(id)))
        .interaction(iced::mouse::Interaction::Pointer);
    glide(id.0, &s.tracks, Birth::Grows, [color, theme::mix(color, Color::WHITE, 0.35)], (h / 2.0).min(8.0), face)
}

/// The strip's tabs and the signs of their groups, with something in every gap.
/// `gap` gets the two beside it; one is missing at a sign.
fn pieces<'a>(
    s: &'a Aero,
    tab: impl Fn(&'a Tab) -> El<'a>,
    sign: impl Fn(&'a Group) -> El<'a>,
    gap: impl Fn(Option<&'a Tab>, Option<&'a Tab>) -> Option<El<'a>>,
) -> Vec<strip::Piece<'a>> {
    let mut all: Vec<strip::Piece> = Vec::new();
    let mut before: Option<&Tab> = None;
    let mut group = None;
    let push = |all: &mut Vec<strip::Piece<'a>>, piece: strip::Piece<'a>, from, to| {
        if !all.is_empty()
            && let Some(gap) = gap(from, to)
        {
            all.push((Kind::Gap, gap));
        }
        all.push(piece);
    };
    for t in s.tabs.iter() {
        if t.group != group {
            group = t.group;
            if let Some(g) = group.and_then(|g| s.tabs.group(g)) {
                let kind = Kind::Sign { group: g.id, first: t.id, collapsed: g.collapsed };
                push(&mut all, (kind, sign(g)), before.take(), None);
            }
        }
        if s.tabs.is_hidden(t) {
            continue;
        }
        let joined = s.tabs.split(t.id).is_some_and(|s| s.left == t.id);
        let kind = Kind::Tab { id: t.id, pinned: t.pinned, group: t.group, joined };
        push(&mut all, (kind, tab(t)), before, Some(t));
        before = Some(t);
    }
    all
}

/// Press activates and takes the tab in hand, middle click closes, right click
/// opens the tab's actions.
fn tab_mouse<'a>(t: &Tab, content: impl Into<El<'a>>) -> El<'a> {
    mouse_area(content)
        .on_press(Message::TabPressed(t.id))
        .on_middle_press(Message::CloseTab(t.id))
        .on_right_press(Message::TogglePanel(Panel::Tab(t.id)))
        .into()
}

pub fn fill<'a>(w: impl Into<Length>, h: f32, color: Color) -> El<'a> {
    container(Space::new())
        .width(w)
        .height(h)
        .style(move |_| container::Style { background: Some(Background::Color(color)), ..Default::default() })
        .into()
}

/// The light edge along the top of the active tab.
fn top_light<'a>(tab_w: f32) -> El<'a> {
    let line = fill(tab_w - 2.0 * theme::TAB_RADIUS, 1.0, theme::HAIRLINE);
    container(line).padding(Padding { left: theme::TAB_RADIUS, ..Padding::ZERO }).into()
}

/// The button beside the tabs moves with them; no tab has this number.
const NEW_TAB: u64 = u64::MAX;

fn tab_strip<'a>(s: &'a Aero) -> El<'a> {
    let active = s.active_id();
    let tab_w = tab_width(s);
    let tab = |t: &'a Tab| -> El<'a> {
        let on = Some(t.id) == active;
        let color = tab_color(t, on);
        let colors = match on {
            true => [theme::tab_active_bg(); 2],
            // Its page is on the screen, too.
            false if s.tabs.is_shown(t.id) => [Color { a: 0.5, ..theme::tab_active_bg() }, Color { a: 0.8, ..theme::tab_active_bg() }],
            false => [Color::TRANSPARENT, Color { a: 0.05, ..Color::WHITE }],
        };
        let line = t.group.and_then(|g| s.tabs.group(g)).map(group_color);
        let glide = |content: El<'a>, w: f32| {
            let line = line.map(|c| container(fill(w - 16.0, 2.0, c)).width(w).height(theme::TAB_H).align_x(Alignment::Center).align_y(Alignment::End));
            glide(t.id.0, &s.tracks, Birth::Grows, colors, theme::TAB_RADIUS, stack![content].push(line))
        };
        if t.pinned || tab_w < theme::TAB_ICON_ONLY_W {
            let w = if t.pinned { theme::TAB_PINNED_W } else { tab_w };
            return glide(tab_mouse(t, container(marked_icon(s, t, color)).center_x(w).center_y(theme::TAB_H)), w);
        }
        let label = row![
            tab_icon(s, t, color),
            text(tab_title(t)).size(13).color(color).wrapping(text::Wrapping::None),
        ]
        .spacing(11)
        .align_y(Alignment::Center);
        // The inner container clips the title short of the close button.
        let sound = sound_sign(s, t).map(|(sign, muted)| {
            button(icon(sign, 14.0, if muted { color } else { theme::accent() }))
                .padding(4)
                .on_press(Message::Mute(t.id, !muted))
                .style(btn_style(None))
        });
        let base = container(row![container(label).clip(true).width(Length::Fill), sound].align_y(Alignment::Center))
            .padding(Padding { top: 0.0, right: 34.0, bottom: 0.0, left: 11.0 })
            .width(tab_w)
            .center_y(theme::TAB_H);
        let close = container(
            button(icon(icons::x(), 14.0, color)).padding(6).on_press(Message::CloseTab(t.id)).style(btn_style(None)),
        )
        .width(tab_w)
        .height(theme::TAB_H)
        .align_x(Alignment::End)
        .align_y(Alignment::Center)
        .padding(Padding { right: 4.0, ..Padding::ZERO });
        // The close button shows on the active tab and on hover, as in the design.
        glide(if on { stack![tab_mouse(t, base), close, top_light(tab_w)].into() } else { stack![tab_mouse(t, base), on_hover(close)].into() }, tab_w)
    };
    // A hairline in the gap between two tabs that are not on the screen, and a mark
    // between two that are shown side by side.
    let gap = |from: Option<&Tab>, to: Option<&Tab>| -> Option<El<'a>> {
        let pair = from.zip(to).is_some_and(|(a, b)| s.tabs.partner(a.id) == Some(b.id));
        let line = from.zip(to).is_some_and(|(a, b)| !s.tabs.is_shown(a.id) && !s.tabs.is_shown(b.id));
        let (w, h, color) = match (pair, line) {
            (true, _) => (theme::TAB_GAP, 16.0, theme::accent()),
            (_, true) => (1.0, 18.0, theme::HAIRLINE),
            _ => (1.0, 18.0, Color::TRANSPARENT),
        };
        Some(container(fill(w, h, color)).center_x(theme::TAB_GAP).into())
    };
    let tabs = pieces(s, tab, |g| sign(s, g, sign_width(s, g), theme::SIGN_H, sign_text(s, g)), gap);

    // Also when it is left out, so that Windows does not take a tab for it.
    let brand = part(s.hwnd, Part::Logo, if s.is_narrow() {
        Space::new().into()
    } else {
        El::from(
            container(svg(icons::logo()).width(24).height(24))
                .padding(Padding { left: 6.0, right: 14.0, ..Padding::ZERO })
                .center_y(Length::Fill),
        )
    });
    // The new-tab page has a large clock of its own. The place is kept, so tabs do not move.
    let big = s.settings.home_clock && s.tabs.active().is_some_and(|t| t.state == TabState::NewTab);
    let time = if big { "" } else { s.clock.as_str() };
    let clock = shows_clock(s).then(|| {
        container(text(time).size(13).color(theme::CLOCK_TEXT)).padding(Padding { right: 10.0, ..Padding::ZERO })
    });
    let below = |content, left, right| {
        container(content).padding(Padding { top: theme::STRIP_PAD, right, left, bottom: 0.0 }).center_y(Length::Fill)
    };
    let plus = glide(NEW_TAB, &s.tracks, Birth::Never, [Color::TRANSPARENT; 2], 0.0, icon_btn(icons::plus(), Some(Message::NewTab)));
    let left = row![brand, strip::row(&s.tracks, tabs), plus].spacing(5).align_y(Alignment::Center);
    let right = row![clock, icon_btn(icons::side(), Some(Message::SetLayout(TabLayout::Left)))].align_y(Alignment::Center);
    row![
        below(left, theme::STRIP_PAD, 0.0),
        part(s.hwnd, Part::Beside, Space::new().width(Length::Fill).height(Length::Fill)),
        below(right, 0.0, theme::STRIP_PAD),
        window_buttons(s, theme::STRIP_H),
    ]
    .height(theme::STRIP_H)
    .into()
}

// ---------- left rail (v3 layout) ----------

fn rail(s: &Aero) -> El<'_> {
    let active = s.active_id();
    let tab = |t: &Tab| {
        let on = Some(t.id) == active;
        let color = tab_color(t, on);
        let colors = match on {
            true => [theme::tab_active_bg(); 2],
            false if s.tabs.is_shown(t.id) => [Color { a: 0.5, ..theme::tab_active_bg() }, Color { a: 0.8, ..theme::tab_active_bg() }],
            false => [Color::TRANSPARENT, theme::HOVER],
        };
        let line = t.group.and_then(|g| s.tabs.group(g)).map(|g| container(fill(2.0, 24.0, group_color(g))).center_y(theme::RAIL_TAB));
        let tile = container(marked_icon(s, t, color)).center(theme::RAIL_TAB);
        glide(t.id.0, &s.tracks, Birth::Fades, colors, theme::TAB_RADIUS, stack![tab_mouse(t, tile)].push(line))
    };
    let short = |g: &Group| {
        let name: String = g.name.trim().chars().take(4).collect();
        if name.is_empty() && g.collapsed { s.tabs.in_group(g.id).count().to_string() } else { name }
    };
    let tabs = pieces(s, tab, |g| sign(s, g, theme::RAIL_TAB, if short(g).is_empty() { 8.0 } else { 20.0 }, short(g)), |_, _| None);
    // More tabs than fit scroll with the wheel, without a scroll bar.
    let list = scrollable(container(strip::column(&s.tracks, 8.0, tabs)).center_x(theme::RAIL_W))
        .direction(scrollable::Direction::Vertical(scrollable::Scrollbar::hidden()));
    container(
        column![
            part(s.hwnd, Part::Logo, container(svg(icons::logo()).width(24).height(24)).padding(Padding { bottom: 15.0, ..Padding::ZERO })),
            container(list).max_height(s.size.height - 180.0),
            icon_btn(icons::plus(), Some(Message::NewTab)),
            space::vertical(),
            icon_btn(icons::side(), Some(Message::SetLayout(TabLayout::Top))),
        ]
        .spacing(14)
        .align_x(Alignment::Center),
    )
    .width(theme::RAIL_W)
    .height(Length::Fill)
    .padding([15, 0])
    .into()
}

// ---------- toolbar ----------

fn nav_bar(s: &Aero) -> El<'_> {
    let v = s.active_view();
    let live = s.tabs.active().is_some_and(|t| t.state.is_web());
    let star = if s.active_bookmark().is_some() {
        icon_btn_color(icons::star_full(), Message::ToggleBookmark, theme::accent())
    } else {
        icon_btn(icons::star(), live.then_some(Message::ToggleBookmark))
    };
    let zoom = (s.active_zoom() != 100).then(|| {
        button(text(tr_with("{0}%", &[&s.active_zoom()])).size(12)).padding([5, 8]).on_press(Message::ZoomReset).style(btn_style(None))
    });
    let translated = live && s.is_translated();
    let translate = (translated || live && s.is_foreign()).then(|| {
        let color = if translated { theme::accent() } else { theme::NAV_TEXT };
        icon_btn_color(icons::translate(), Message::Translate, color)
    });
    let reader = s.reading().map(|open| {
        let color = if open { theme::accent() } else { theme::NAV_TEXT };
        icon_btn_color(icons::reader(), Message::Shortcut(Shortcut::Reader), color)
    });
    // Only where it is not the usual one.
    let second = s.active_id().is_some_and(|id| s.engine.has_second() && site_of(&s.tabs.get(id).map(|t| t.url.clone()).unwrap_or_default()).is_some() && s.engine.is_second(id) != s.settings.windows_engine);
    let compat = second.then(|| icon_btn(icons::compat(), Some(Message::TogglePanel(Panel::Site))));
    let buttons = translate.is_some() as u32 + reader.is_some() as u32 + compat.is_some() as u32;
    let right = 51.0 + if zoom.is_some() { 54.0 } else { 0.0 } + buttons as f32 * 42.0;
    let address = field(
        s,
        text_input(tr("Search or enter address"), &s.address)
            .id(s.field(ADDRESS_ID))
            .on_input(Message::AddressInput)
            .on_submit(Message::AddressSubmit)
            .size(13)
            .padding(Padding { top: 9.0, right, bottom: 9.0, left: 41.0 }),
        row![icon(icons::search(), theme::ICON, theme::NAV_TEXT), space::horizontal(), zoom, compat, reader, translate, star]
            .spacing(9)
            .align_y(Alignment::Center)
            .padding(Padding { right: 9.0, left: 15.0, ..Padding::ZERO }),
        Field { bg: theme::addr_bg(), border: theme::ADDR_BORDER, placeholder: theme::PLACEHOLDER, radius: theme::ADDR_RADIUS },
    );

    let reload = if v.loading { icons::x() } else { icons::refresh() };
    let avatar = (!s.is_narrow()).then(|| {
        let who: El = if s.private {
            icon(icons::private(), 18.0, theme::go_text())
        } else {
            text(&s.initials).size(11).font(SEMIBOLD).color(theme::go_text()).into()
        };
        let face = button(container(who).center(28)).padding(0).on_press(Message::TogglePanel(Panel::Profile));
        container(face.style(|_, status| {
            let lighter = match status {
                button::Status::Hovered => 0.25,
                button::Status::Pressed => 0.45,
                _ => 0.0,
            };
            button::Style {
                background: Some(Background::Color(theme::mix(theme::go_bg(), Color::WHITE, lighter))),
                border: Border { radius: 14.0.into(), ..Border::default() },
                ..Default::default()
            }
        }))
        .padding([0, 7])
    });
    let on_left = s.settings.tab_layout == TabLayout::Left;
    let grab = on_left.then(|| part(s.hwnd, Part::Beside, Space::new().width(theme::GRAB_W).height(theme::NAV_H)));
    let caption = on_left.then(|| window_buttons(s, theme::NAV_H));

    let bar = container(
        row![
            icon_btn(icons::back(), (live && (v.can_back || s.in_danger().is_some_and(|d| d.1.is_some()))).then_some(Message::Back)),
            icon_btn(icons::next(), (live && v.can_forward).then_some(Message::Forward)),
            icon_btn(reload, live.then_some(Message::ReloadOrStop)),
            container(address).padding([0, 9]).width(Length::Fill),
            shield(s),
            puzzle(s),
            icon_btn(icons::dots(), Some(Message::TogglePanel(Panel::Menu))),
            download_button(s),
            update_button(s),
            avatar,
            grab,
            caption,
        ]
        .spacing(2)
        .align_y(Alignment::Center),
    )
    .padding(Padding { left: 5.0, right: if on_left { 0.0 } else { 5.0 }, ..Padding::ZERO })
    .center_y(theme::NAV_H);
    let line = Loading {
        key: s.active_id().map_or(0, |id| id.0),
        on: v.loading,
        done: v.progress,
        height: theme::LOADING_H,
        inset: theme::PAGE_PAD + theme::PAGE_RADIUS,
        color: theme::accent(),
    };
    stack![bar, line].into()
}

/// Gives the site of a page to the other engine.
fn engine_option<'a>(s: &Aero, id: TabId, url: &str) -> Option<El<'a>> {
    site_of(url).filter(|_| s.engine.has_second())?;
    let on = s.settings.second_sites().has(url);
    let label = if on { tr("Open with Aero’s own engine") } else { tr("Open with WebView2") };
    Some(option(label.into(), Message::SetCompat(url.to_string(), !on, Some(id))))
}

/// Content blocking on this site, with the number of blocked requests.
fn shield(s: &Aero) -> El<'_> {
    let Some(site) = s.active_site() else { return icon_btn(icons::shield(), None) };
    let count = s.active_view().blocked;
    let btn = icon_btn(icons::shield(), Some(Message::TogglePanel(Panel::Site)));
    if !s.filter.is_on(&site) || count == 0 {
        return btn;
    }
    badged(btn, count as usize)
}

/// The extensions, coloured while a change waits for a restart.
fn puzzle(s: &Aero) -> Option<El<'_>> {
    let color = if s.extensions.restart_due() { theme::accent() } else { theme::NAV_TEXT };
    s.shows_puzzle().then(|| icon_btn_color(icons::puzzle(), Message::TogglePanel(Panel::Extensions), color))
}

/// There is a new Aero: stays until it is installed, whatever became of the bar.
fn update_button(s: &Aero) -> Option<El<'_>> {
    s.update.new_version()?;
    let label = container(text(tr("Update")).size(12).font(SEMIBOLD).color(theme::go_text())).center_x(theme::UPDATE_W - 2.0).center_y(28);
    let style = |t: &iced::Theme, status| button::Style {
        border: Border { radius: 14.0.into(), ..Border::default() },
        ..btn_style(Some(theme::go_bg()))(t, status)
    };
    let button = button(label).padding(0).on_press(Message::TogglePanel(Panel::Update)).style(style);
    Some(appear("update", (10.0, 0.0), 420, button).into())
}

/// Downloads: a count while some run, coloured when one has ended unseen.
fn download_button(s: &Aero) -> El<'_> {
    let open = Message::TogglePanel(Panel::Downloads);
    let running = s.downloads.running();
    if running > 0 {
        badged(icon_btn(icons::down(), Some(open)), running)
    } else if s.downloads.unseen {
        icon_btn_color(icons::down(), open, theme::accent())
    } else {
        icon_btn(icons::down(), Some(open))
    }
}

/// A toolbar button with a small number on its corner.
fn badged<'a>(btn: El<'a>, count: usize) -> El<'a> {
    let label = if count > 99 { "99+".to_string() } else { count.to_string() };
    let badge = container(text(label).size(9).font(SEMIBOLD).color(theme::go_text())).padding([0, 4]).style(|_| {
        container::Style {
            background: Some(Background::Color(theme::accent())),
            border: Border { radius: 6.0.into(), ..Border::default() },
            ..Default::default()
        }
    });
    let size = theme::ICON + 16.0;
    stack![btn, container(badge).width(size).height(size).align_x(Alignment::End).align_y(Alignment::Start)].into()
}

/// Visited pages matching what is typed, over the page (which leaves a gap for
/// it, see `Aero::shape`).
fn suggestions(s: &Aero) -> Option<El<'_>> {
    let (x, y, w, h) = s.suggestions_rect()?;
    let rows = s.suggestions.iter().enumerate().map(|(i, e)| {
        let address = e.url.split_once("://").map_or(e.url.as_str(), |(_, rest)| rest);
        let title = if e.title.is_empty() { address } else { &e.title };
        let line = row![
            icon(icons::globe(), 16.0, theme::NAV_TEXT),
            container(text(title).size(13).color(Color::WHITE).wrapping(text::Wrapping::None))
                .clip(true)
                .max_width(w * 0.55),
            container(text(address).size(12).color(theme::PLACEHOLDER).wrapping(text::Wrapping::None))
                .clip(true)
                .width(Length::Fill),
        ]
        .spacing(11)
        .align_y(Alignment::Center);
        button(container(line).center_y(Length::Fill))
            .width(Length::Fill)
            .height(theme::SUGGEST_ROW_H)
            .padding([0, 10])
            .on_press(Message::OpenSuggestion(i))
            .style(btn_style((s.suggestion == Some(i)).then_some(theme::HOVER)))
            .into()
    });
    let list = container(column(rows)).width(w).height(h).padding(theme::SUGGEST_PAD).style(|_| container::Style {
        background: Some(Background::Color(theme::suggest_bg())),
        border: Border { radius: theme::SUGGEST_RADIUS.into(), width: 1.0, color: theme::PANEL_BORDER },
        ..Default::default()
    });
    let list = appear("suggestions", (0.0, -6.0), 240, opaque(list));
    Some(container(list).padding(Padding { top: y, left: x, ..Padding::ZERO }).into())
}

// ---------- bars between toolbar and page ----------

/// Each is `theme::BAR_H` high, see `Aero::page_rect`.
fn bars(s: &Aero) -> El<'_> {
    column![].push(news_bar(s)).push(notice_bar(s)).push(cannot_play_bar(s)).push(resend_bar(s)).push(store_bar(s)).push(find_bar(s)).push(permission_bar(s)).into()
}

fn bar<'a>(content: impl Into<El<'a>>) -> El<'a> {
    container(appear("bar", (0.0, -12.0), 360, content))
        .width(Length::Fill)
        .center_y(theme::BAR_H)
        .padding(Padding { right: theme::PAGE_PAD + 4.0, left: theme::PAGE_PAD + 10.0, ..Padding::ZERO })
        .into()
}

/// A new version is there, or was just installed; or the last run ended with an error.
fn news_bar(s: &Aero) -> Option<El<'_>> {
    let notes = |v| (tr("What’s new"), Message::OpenOwn(update::notes(v)));
    let (what, (more, open), install) = match s.news? {
        News::Update => {
            let v = s.update.new_version()?;
            let ready = matches!(s.update, UpdateState::Ready(..));
            if ready {
                (tr_with("Aero {0} is downloaded and ready to install.", &[&v]), notes(v), Some(tr("Install and restart")))
            } else {
                (tr_with("Aero {0} is out.", &[&v]), notes(v), Some(tr("Download and install")))
            }
        }
        News::Updated => {
            let v = env!("CARGO_PKG_VERSION");
            (tr_with("Aero was updated. You are now using version {0}.", &[&v]), notes(v), None)
        }
        News::Crashed => (tr("Aero closed because of an error last time.").into(), (tr("Report the problem"), Message::OpenOwn(report::form())), None),
    };
    let what = text(what).size(13).color(Color::WHITE).wrapping(text::Wrapping::None);
    let line = row![
        icon(if s.news == Some(News::Crashed) { icons::danger() } else { icons::down() }, theme::ICON, theme::accent()),
        container(what).clip(true).width(Length::Fill),
        action(more, false, open),
        install.map(|label| action(label, true, Message::InstallUpdate)),
        icon_btn(icons::x(), Some(Message::CloseNews)),
    ];
    Some(bar(line.spacing(8).align_y(Alignment::Center)))
}

fn notice_bar(s: &Aero) -> Option<El<'_>> {
    let what = text(s.notice.as_ref()?).size(13).color(theme::DENIED_TEXT).wrapping(text::Wrapping::None);
    let line = row![container(what).clip(true).width(Length::Fill), icon_btn(icons::x(), Some(Message::CloseNotice))];
    Some(bar(line.spacing(8).align_y(Alignment::Center)))
}

/// The site has gone to the second engine by itself, or could.
fn cannot_play_bar(s: &Aero) -> Option<El<'_>> {
    let c = s.cannot_play_here()?;
    let url = format!("https://{}/", c.site);
    let url = s.tabs.get(c.tab).map_or(url, |t| t.url.clone());
    let (what, label) = if c.moved {
        (tr_with("{0} now opens with WebView2, because its video did not play. You may have to sign in again.", &[&c.site]), tr("Undo"))
    } else {
        (tr("Aero’s own engine cannot play a video on this page. You may have to sign in again.").into(), tr("Open with WebView2"))
    };
    let line = row![
        icon(icons::compat(), theme::ICON, theme::accent()),
        container(text(what).size(13).wrapping(text::Wrapping::None)).clip(true).width(Length::Fill),
        action(label, !c.moved, Message::SetCompat(url, !c.moved, Some(c.tab))),
        icon_btn(icons::x(), Some(Message::CannotPlayClose)),
    ];
    Some(bar(line.spacing(8).align_y(Alignment::Center)))
}

/// Loading the page anew would send its form again.
fn resend_bar(s: &Aero) -> Option<El<'_>> {
    let what = tr("Reloading sends the form again. An order or a payment could be made twice.");
    let line = row![
        icon(icons::danger(), theme::ICON, theme::accent()),
        container(text(what).size(13).color(Color::WHITE).wrapping(text::Wrapping::None)).clip(true).width(Length::Fill),
        action(tr("Send again"), true, Message::Resend(true)),
        icon_btn(icons::x(), Some(Message::Resend(false))),
    ];
    s.asks_resend().then(|| bar(line.spacing(8).align_y(Alignment::Center)))
}

/// On an extension's page in the store, whose own button works only in Chrome.
fn store_bar(s: &Aero) -> Option<El<'_>> {
    let (what, add) = match s.store_offer() {
        Some(_) if s.fetching => (tr("Downloading the extension..."), None),
        Some(id) => (
            tr("This extension can be added to Aero."),
            Some(action(tr("Add to Aero"), true, Message::FetchExtension(id.to_string()))),
        ),
        None if s.shows_restart() => (
            tr("The extension could not be started now. It runs once Aero restarts; your tabs open again."),
            Some(action(tr("Restart"), true, Message::Restart)),
        ),
        None => return None,
    };
    let line = row![
        icon(icons::puzzle(), theme::ICON, theme::accent()),
        container(text(what).size(13).wrapping(text::Wrapping::None)).clip(true).width(Length::Fill),
        add,
    ];
    Some(bar(line.spacing(8).align_y(Alignment::Center)))
}

fn find_bar(s: &Aero) -> Option<El<'_>> {
    let f = s.find.as_ref()?;
    let result = match (f.text.is_empty(), f.count) {
        (true, _) => String::new(),
        (_, 0) => tr("Not found").into(),
        (_, n) => format!("{} / {n}", f.active),
    };
    let input = text_input(tr("Find in page"), &f.text)
        .id(s.field(FIND_ID))
        .on_input(Message::FindInput)
        .on_submit(Message::FindSubmit)
        .size(13)
        .padding([7, 14]);
    let field = container(small_field(s, input)).width(theme::FIND_W);
    let step = |forward| (f.count > 0).then_some(Message::FindStep(forward));
    Some(bar(
        row![
            field,
            container(text(result).size(12).color(theme::PLACEHOLDER)).width(80),
            icon_btn(icons::up(), step(false)),
            icon_btn(icons::below(), step(true)),
            icon_btn(icons::x(), Some(Message::FindClose)),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    ))
}

fn permission_bar(s: &Aero) -> Option<El<'_>> {
    let ask = s.asked()?;
    let choose = |c| Message::Answer(ask.id, c);
    // A frame of another site is asked about every time.
    let always = ask.own.then(|| action(tr("Allow"), true, choose(Choice::Always)));
    Some(bar(
        row![
            icon(icons::shield(), theme::ICON, theme::accent()),
            container(text(permissions::question(ask)).size(13).wrapping(text::Wrapping::None)).clip(true).width(Length::Fill),
            always,
            action(tr("This time"), !ask.own, choose(Choice::Once)),
            action(tr("Block"), false, choose(Choice::Block)),
            icon_btn(icons::x(), Some(choose(Choice::Dismiss))),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ))
}

/// Shows through a gap in the full-screen page, so a site imitating a desktop
/// gives itself away.
fn fullscreen_hint(s: &Aero) -> Option<El<'_>> {
    let (x, y, w, h) = s.hint_rect()?;
    let hint = container(text(tr("Press Esc to leave full screen")).size(14)).center_x(w).center_y(h).style(|_| container::Style {
        background: Some(Background::Color(theme::suggest_bg())),
        border: Border { radius: theme::HINT_RADIUS.into(), width: 1.0, color: theme::PANEL_BORDER },
        ..Default::default()
    });
    Some(container(hint).padding(Padding { top: y, left: x, ..Padding::ZERO }).into())
}

// ---------- page area ----------

/// What Aero itself draws for a tab. A page has a window of its own over it.
fn page_of(s: &Aero, id: Option<TabId>, width: f32) -> El<'_> {
    let state = id.and_then(|id| s.tabs.get(id)).map(|t| t.state);
    let error = id.and_then(|id| s.views.get(&id)).and_then(|v| v.error.clone());
    match (state, error) {
        (Some(TabState::NewTab), _) | (None, _) => appear(("home", id), (0.0, 0.0), 260, home::view(s, width)).into(),
        (Some(TabState::Settings), _) => appear(("settings", id), (0.0, 18.0), 420, settings_page::view(s)).into(),
        (_, Some((url, Trouble::Failed(why)))) => appear(("error", id), (0.0, 14.0), 420, error_page(url, why)).into(),
        (_, Some((url, Trouble::Danger(what, _)))) => appear(("danger", id), (0.0, 14.0), 420, danger_page(url, what)).into(),
        _ => Space::new().width(Length::Fill).height(Length::Fill).into(),
    }
}

fn page_area(s: &Aero) -> El<'_> {
    let pad = match s.settings.tab_layout {
        TabLayout::Top => Padding { top: 0.0, right: theme::PAGE_PAD, bottom: theme::PAGE_PAD, left: theme::PAGE_PAD },
        TabLayout::Left => Padding { top: 0.0, right: theme::PAGE_PAD, bottom: theme::PAGE_PAD, left: 0.0 },
    };
    let split = s.active_id().and_then(|id| s.tabs.split(id));
    let Some(split) = split else {
        return container(frame_around(page_of(s, s.active_id(), s.size.width), 1.0, theme::PAGE_BORDER)).padding(pad).into();
    };
    // As in `Aero::panes`.
    let (x, _, w, _) = s.page_rect();
    let (left, _) = split::widths(w + 2.0, split.share);
    let one = |id: TabId, w: f32| {
        let on = s.active_id() == Some(id);
        let color = if on { Color { a: 0.75, ..theme::accent() } } else { theme::PAGE_BORDER };
        split::pane((!on).then_some(Message::PanePressed(id)), frame_around(page_of(s, Some(id), w), 2.0, color))
    };
    let right = w + 2.0 - left - split::GAP;
    let both = row![container(one(split.left, left)).width(left), split::divider(x - 1.0, w + 2.0), one(split.right, right)];
    container(both).padding(pad).into()
}

/// The page's rounded place.
fn frame_around<'a>(inner: El<'a>, width: f32, color: Color) -> El<'a> {
    container(inner)
        .padding(width)
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(Background::Color(theme::page_bg())),
            border: Border { radius: theme::PAGE_RADIUS.into(), width, color },
            ..Default::default()
        })
        .into()
}

/// Chromium's word for what went wrong, for people.
fn explain(why: &str) -> Option<&'static str> {
    Some(match why {
        "ERR_INTERNET_DISCONNECTED" => tr("This computer is not connected to the internet."),
        "ERR_NAME_NOT_RESOLVED" => tr("There is no site with this address. Check it for typing errors."),
        "ERR_TIMED_OUT" | "ERR_CONNECTION_TIMED_OUT" => tr("The site took too long to answer."),
        "ERR_CONNECTION_REFUSED" | "ERR_CONNECTION_RESET" | "ERR_EMPTY_RESPONSE" => tr("The site does not answer at the moment."),
        "ERR_TOO_MANY_REDIRECTS" => tr("The site keeps sending the browser in circles. Clearing its data may help."),
        w if w.starts_with("ERR_CERT") => tr("The site could not prove who it is. Someone may be listening in."),
        w if w.starts_with("HTTP 5") => tr("The site has a problem of its own. Try again later."),
        _ => return None,
    })
}

fn error_page<'a>(url: String, why: String) -> El<'a> {
    container(
        column![
            icon(icons::globe(), 40.0, theme::NAV_TEXT),
            text(tr("The page could not be opened")).size(24).font(SEMIBOLD),
            explain(&why).map(|t| text(t).size(14).align_x(Alignment::Center)),
            text(url).size(13).color(theme::MUTED_TEXT),
            text(why).size(13).color(theme::PLACEHOLDER),
            Space::new().height(8),
            button(text(tr("Try again")).size(13).color(theme::go_text()))
                .padding([10, 18])
                .on_press(Message::Retry)
                .style(|_, _| button::Style {
                    background: Some(Background::Color(theme::go_bg())),
                    text_color: theme::go_text(),
                    border: Border { radius: 12.0.into(), ..Border::default() },
                    shadow: Shadow::default(),
                    snap: true,
                }),
        ]
        .spacing(10)
        .align_x(Alignment::Center),
    )
    .center(Length::Fill)
    .into()
}

fn danger_page<'a>(url: String, what: Danger) -> El<'a> {
    let site = site_of(&url).unwrap_or(url);
    let (title, about) = match what {
        Danger::Phishing => (
            tr("This site may be fake"),
            tr("It is on a list of sites made to look like another one and steal your password or card details. Do not enter anything here."),
        ),
        Danger::Malware => (
            tr("This site may be harmful"),
            tr("It is on a list of sites that infect computers with malware. Do not download anything from here."),
        ),
    };
    let page = column![
        icon(icons::danger(), 48.0, theme::DENIED_TEXT),
        text(title).size(26).font(SEMIBOLD),
        text(site).size(14).font(SEMIBOLD).color(theme::DENIED_TEXT),
        text(about).size(14).color(theme::MUTED_TEXT).align_x(Alignment::Center),
        Space::new().height(10),
        row![
            action(tr("Back to safety"), true, Message::LeaveDanger),
            action(tr("I accept the risk, open anyway"), false, Message::OpenAnyway),
        ]
        .spacing(10),
        Space::new().height(4),
        note(tr("The warning comes from lists on this computer. The address was not sent to anyone.")),
    ];
    container(page.max_width(520).spacing(10).align_x(Alignment::Center)).center(Length::Fill).padding(20).into()
}

// ---------- panels (the design's <dialog>) ----------

/// A panel hangs from the button that opened it. The page stays in view, with a
/// gap for the panel (see `Aero::shape`).
fn placed<'a>(s: &'a Aero, p: &Panel, leaves: bool) -> El<'a> {
    let (left, top) = s.page_origin();
    let border = Border { radius: theme::PANEL_RADIUS.into(), width: 1.0, color: theme::PANEL_BORDER };
    let content = appear(p, (0.0, -14.0), 380, opaque(panel(s, p.clone())))
        .unfold(Message::PanelAt, theme::panel_bg(), border)
        .leaves(leaves)
        .ended(leaves.then_some(Message::PanelGone));
    let all = |x, y| container(content).width(Length::Fill).height(Length::Fill).align_x(x).align_y(y);
    let top = top + theme::PANEL_GAP;
    let place = match p {
        Panel::Tab(TabId(id)) | Panel::Group(GroupId(id)) => {
            // A group that was just made has no sign yet; its first tab is there.
            let first = || s.tabs.in_group(GroupId(*id)).next().and_then(|t| s.tracks.place(t.id.0));
            let at = s.tracks.place(*id).or_else(first).unwrap_or_default();
            let (x, y) = if s.settings.tab_layout == TabLayout::Left { (left, at.y) } else { (at.x, at.y + at.height + 4.0) };
            let x = x.min(s.size.width - theme::PANEL_W - theme::PANEL_GAP).max(theme::PANEL_GAP);
            all(Alignment::Start, Alignment::Start).padding(Padding { top: y, left: x, ..Padding::ZERO })
        }
        Panel::HomeSite(_) | Panel::AddSite => all(Alignment::Center, Alignment::End).padding(Padding { bottom: 128.0, ..Padding::ZERO }),
        Panel::AddExtension | Panel::Quit => all(Alignment::Center, Alignment::Start).padding(Padding { top, ..Padding::ZERO }),
        _ => all(Alignment::End, Alignment::Start).padding(Padding { top, right: theme::PAGE_PAD + theme::PANEL_GAP, ..Padding::ZERO }),
    };
    let away: El = match leaves {
        true => Space::new().width(Length::Fill).height(Length::Fill).into(),
        false => opaque(mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(Message::ClosePanel)),
    };
    stack![away, place].into()
}

fn option<'a>(label: String, on: Message) -> El<'a> {
    button(text(label).size(14).color(Color::WHITE))
        .width(Length::Fill)
        .padding(12)
        .on_press(on)
        .style(btn_style(None))
        .into()
}

pub fn note<'a>(label: impl text::IntoFragment<'a>) -> El<'a> {
    text(label).size(12).color(theme::PLACEHOLDER).into()
}

/// One page of the bookmarks or history panel. Middle click opens it behind.
fn page_row<'a>(title: &'a str, url: &'a str, remove: Message) -> El<'a> {
    let address = url.split_once("://").map_or(url, |(_, rest)| rest);
    let line = |t| text(t).wrapping(text::Wrapping::None);
    let label = column![
        line(if title.is_empty() { address } else { title }).size(14).color(Color::WHITE),
        line(address).size(12).color(theme::PLACEHOLDER),
    ]
    .spacing(2);
    let open = button(container(label).width(Length::Fill).clip(true))
        .padding([8, 12])
        .on_press(Message::Open(url.to_string()))
        .style(btn_style(None));
    let remove = button(icon(icons::x(), 14.0, theme::NAV_TEXT)).padding(8).on_press(remove).style(btn_style(None));
    row![mouse_area(open).on_middle_press(Message::OpenInTab(url.to_string())), remove]
        .spacing(4)
        .align_y(Alignment::Center)
        .into()
}

pub fn extension_icon<'a>(e: &Extension, size: f32) -> El<'a> {
    match &e.icon {
        Some(h) => image(h.clone()).width(size).height(size).into(),
        None => icon(icons::puzzle(), size, theme::NAV_TEXT),
    }
}

/// What the user agrees to before an extension is added.
fn offer(e: &Extension) -> Vec<El<'_>> {
    let name = column![
        text(&e.name).size(15).font(SEMIBOLD),
        note(tr_with("Version {0}", &[&e.version])),
    ]
    .spacing(2);
    let mut items: Vec<El> = vec![
        row![extension_icon(e, 36.0), name].spacing(12).align_y(Alignment::Center).into(),
        Space::new().height(8).into(),
    ];
    if !e.about.is_empty() {
        items.push(text(&e.about).size(13).into());
        items.push(Space::new().height(8).into());
    }
    if e.powers.is_empty() {
        items.push(note(tr("Asks for no special permission.")));
    } else {
        items.push(note(tr("If you add it, it can:")));
        items.extend(e.powers.iter().map(|p| text(format!("•  {p}")).size(13).into()));
    }
    if e.needs_click {
        items.push(Space::new().height(6).into());
        items.push(note(tr("It only wants the page on which it is clicked. Aero cannot give that kind of access yet, so some of its features may not work.")));
    }
    if !e.from_store {
        items.push(Space::new().height(6).into());
        items.push(note(tr("It does not come from the store and nobody has checked it. Add it only if you trust it.")));
    }
    items.push(Space::new().height(12).into());
    let buttons = row![
        action(tr("Add the extension"), true, Message::InstallExtension),
        action(tr("Cancel"), false, Message::ClosePanel),
    ];
    items.push(buttons.spacing(8).into());
    items
}

fn extension_row<'a>(e: &'a Extension, works: bool) -> El<'a> {
    let color = if works { Color::WHITE } else { theme::PLACEHOLDER };
    let name = container(text(&e.name).size(14).color(color).wrapping(text::Wrapping::None)).clip(true).width(Length::Fill);
    let has_page = e.popup.is_some() || e.options.is_some();
    button(row![extension_icon(e, 20.0), name].spacing(12).align_y(Alignment::Center))
        .width(Length::Fill)
        .padding(12)
        .on_press_maybe((works && has_page).then(|| Message::UseExtension(e.id.clone())))
        .style(btn_style(None))
        .into()
}

/// An entry of a menu, with the keys that do the same.
fn with_keys(label: &str, keys: &str) -> String {
    format!("{label}   ({})", lang::keys(keys))
}

fn mb(bytes: u64) -> String {
    format!("{} {}", bytes.div_ceil(1024 * 1024), lang::current().units[1])
}

/// Who takes how much memory, the largest first, and a way to get it back.
fn memory(s: &Aero) -> Vec<El<'_>> {
    let Some(all) = &s.usage else { return vec![note(tr("Measuring..."))] };
    let mut items = vec![text(mb(all.total())).size(26).font(SEMIBOLD).into(), Space::new().height(10).into()];
    let mut tabs: Vec<(&Tab, u64)> = all.tabs.iter().filter_map(|(id, bytes)| Some((s.tabs.get(*id)?, *bytes))).collect();
    tabs.sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
    // Room for that button, whose word is longer in other languages.
    let sleep_w = 34.0 + 7.5 * tr("Sleep").chars().count() as f32;
    let line = |lead: Option<El<'static>>, name: String, about: Option<&'static str>, bytes: u64, act: Option<El<'static>>| -> El<'static> {
        // The list keeps this free for its scroll bar.
        let rest = if lead.is_some() { 0.0 } else { 10.0 };
        let name = text(name).size(14).color(Color::WHITE).wrapping(text::Wrapping::None);
        let name = container(column![name].push(about.map(note)).spacing(2)).clip(true).width(Length::Fill);
        let amount = container(text(mb(bytes)).size(13).color(theme::TAB_TEXT)).width(62).align_x(Alignment::End);
        let act = container(act.unwrap_or_else(|| Space::new().into())).width(sleep_w).align_x(Alignment::End);
        row![].push(lead).push(name).push(amount).push(act).spacing(10).align_y(Alignment::Center).height(if about.is_some() { 46 } else { 38 }).padding(Padding { right: rest, ..Padding::ZERO }).into()
    };
    let sleep = |id| -> El<'static> { action(tr("Sleep"), false, Message::SleepNow(id)) };
    let rows: Vec<El<'_>> = tabs
        .into_iter()
        .map(|(t, bytes)| {
            let shown = s.tabs.is_shown(t.id);
            let why = s.stays_awake.get(&t.id).map(|why| match why {
                Busy::Call => tr("Awake: camera or microphone in use"),
                Busy::Download => tr("Awake: a download is running"),
                Busy::Text => tr("Awake: you have typed something"),
                Busy::Sound => tr("Awake: playing sound"),
                Busy::NoAnswer => tr("Awake: the page does not answer"),
            });
            line(Some(tab_icon(s, t, theme::NAV_TEXT)), tab_title(t), why.or(shown.then_some(tr("On screen"))), bytes, (!shown).then(|| sleep(t.id)))
        })
        .collect();
    if !rows.is_empty() {
        items.push(page_list(s, rows));
        items.push(Space::new().height(6).into());
    }
    let elsewhere: u64 = all.tabs.iter().filter(|(id, _)| s.tabs.get(*id).is_none()).map(|(_, bytes)| bytes).sum();
    if s.several && elsewhere > 0 {
        items.push(line(None, tr("Other windows").into(), None, elsewhere, None));
    }
    if all.extensions > 0 {
        items.push(line(None, tr("Extensions").into(), None, all.extensions, None));
    }
    items.push(line(None, tr("Aero itself").into(), None, all.own, None));
    items.push(Space::new().height(8).into());
    if !s.can_sleep().is_empty() {
        items.push(row![action(tr("Put background tabs to sleep"), true, Message::SleepOthers)].into());
        items.push(Space::new().height(8).into());
    }
    items.push(note(tr("A sleeping tab uses no memory and loads again when you click it.")));
    items
}

fn page_list<'a>(s: &Aero, rows: impl IntoIterator<Item = El<'a>>) -> El<'a> {
    let list = column(rows).width(Length::Fill).padding(Padding { right: 10.0, ..Padding::ZERO });
    container(smooth(scrollable(list))).max_height((s.size.height - 220.0).clamp(120.0, 420.0)).into()
}

fn download_row(d: &Download) -> El<'_> {
    let running = d.state == DownloadState::Running;
    let act = match d.state {
        DownloadState::Running => Some(action(tr("Stop"), false, Message::CancelDownload(d.id))),
        DownloadState::Held => Some(action(tr("Decide"), true, Message::ReviewDownloads)),
        DownloadState::Done => Some(action(tr("Show in folder"), false, Message::ShowDownload(d.path.clone()))),
        _ => None,
    };
    let bar = d.total.filter(|_| running).map(|total| {
        progress_bar(0.0..=1.0, (d.received as f64 / total as f64) as f32).girth(4).style(|_| progress_bar::Style {
            background: Background::Color(theme::HOVER),
            bar: Background::Color(theme::accent()),
            border: Border { radius: 2.0.into(), ..Border::default() },
        })
    });
    let name = text(downloads::file_name(d)).size(14).wrapping(text::Wrapping::None);
    let left = column![container(name).clip(true), note(downloads::status_text(d))].spacing(4).push(bar);
    container(row![container(left).width(Length::Fill), act].spacing(12).align_y(Alignment::Center)).padding([8, 0]).into()
}

fn panel(s: &Aero, p: Panel) -> El<'_> {
    // The others have a list of their own inside where they get long.
    let long = p == Panel::Personalize;
    let mut items: Vec<El> = Vec::new();
    let title = match p {
        Panel::Menu => {
            if let Some(v) = s.update.new_version() {
                items.push(option(tr_with("Aero {0} is ready: install and restart", &[&v]), Message::InstallUpdate));
            }
            items.push(option(with_keys(tr("New tab"), "Ctrl+T"), Message::NewTab));
            items.push(option(with_keys(tr("New window"), "Ctrl+N"), Message::NewWindow));
            if !s.private {
                items.push(option(with_keys(tr("Private window"), "Ctrl+Shift+N"), Message::Shortcut(Shortcut::NewPrivate)));
            }
            items.push(option(with_keys(tr("Reopen a closed tab"), "Ctrl+Shift+T"), Message::ReopenTab));
            let page = s.active_page().is_some();
            if page {
                items.push(option(with_keys(tr("Find in page"), "Ctrl+F"), Message::Shortcut(Shortcut::Find)));
            }
            if s.tabs.active().is_some_and(|t| t.state.is_web()) {
                let label = if s.is_translated() { tr("Undo the translation") } else { tr("Translate the page") };
                items.push(option(label.into(), Message::Translate));
                let label = if s.reading() == Some(true) { tr("Leave the reading view") } else { tr("Reading view") };
                items.push(option(with_keys(label, "F9"), Message::Shortcut(Shortcut::Reader)));
            }
            items.push(option(tr("Bookmarks").into(), Message::TogglePanel(Panel::Bookmarks)));
            items.push(option(with_keys(tr("History"), "Ctrl+H"), Message::TogglePanel(Panel::History)));
            items.push(option(with_keys(tr("Downloads"), "Ctrl+J"), Message::TogglePanel(Panel::Downloads)));
            if let Some(t) = s.tabs.active() {
                if s.tabs.partner(t.id).is_some() {
                    items.push(option(tr("End the split view").into(), Message::EndSplit(t.id)));
                } else if t.state != TabState::NewTab {
                    items.push(option(tr("Split the screen").into(), Message::ShowBeside(t.id)));
                }
            }
            if page {
                items.push(option(with_keys(tr("Full screen"), "F11"), Message::Shortcut(Shortcut::FullScreen)));
                items.push(option(with_keys(tr("Print"), "Ctrl+P"), Message::Shortcut(Shortcut::Print)));
            }
            items.push(option(tr("Settings").into(), Message::OpenSettings));
            let asleep = s.tabs.iter().filter(|t| t.state == TabState::Sleeping).count();
            let memory = if s.memory > 0 { mb(s.memory) } else { "...".into() };
            items.push(option(tr_with("Memory: {0}, sleeping tabs: {1}", &[&memory, &asleep]), Message::TogglePanel(Panel::Memory)));
            tr("Menu")
        }
        Panel::Profile => {
            let who: El = if s.private {
                icon(icons::private(), 22.0, theme::go_text())
            } else {
                text(&s.initials).size(15).font(SEMIBOLD).color(theme::go_text()).into()
            };
            let face = container(who).center(40).style(|_| container::Style {
                background: Some(Background::Color(theme::go_bg())),
                border: Border { radius: 20.0.into(), ..Border::default() },
                ..Default::default()
            });
            let (name, about) = match s.private {
                true => (tr("Private window"), tr("History and cookies are deleted when it closes.")),
                false => (s.user.as_str(), tr("Your data stays on this computer.")),
            };
            let name = column![text(name).size(15).font(SEMIBOLD), note(about)].spacing(3);
            items.push(row![face, name].spacing(12).align_y(Alignment::Center).into());
            items.push(Space::new().height(10).into());
            if !s.private {
                // For WebView2 the settings do it.
                let open = match settings_page::web_main(s) {
                    true => Message::OpenSettingsAt(settings_page::PRIVACY),
                    false => Message::OpenOwn(settings_page::PASSWORDS_URL.into()),
                };
                items.push(option(tr("Passwords").into(), open));
            }
            items.push(option(tr("Bookmarks").into(), Message::TogglePanel(Panel::Bookmarks)));
            items.push(option(with_keys(tr("History"), "Ctrl+H"), Message::TogglePanel(Panel::History)));
            let clear = if settings_page::web_main(s) && !s.private {
                Message::OpenSettingsAt(settings_page::PRIVACY)
            } else {
                Message::OpenOwn(settings_page::CLEAR_URL.into())
            };
            items.push(option(tr("Clear browsing data").into(), clear));
            if !s.private {
                items.push(option(with_keys(tr("Private window"), "Ctrl+Shift+N"), Message::Shortcut(Shortcut::NewPrivate)));
            }
            items.push(option(tr("Colour and wallpaper").into(), Message::TogglePanel(Panel::Personalize)));
            items.push(option(tr("Settings").into(), Message::OpenSettings));
            tr("Profile")
        }
        Panel::Downloads => {
            if s.downloads.list.is_empty() {
                items.push(note(tr("No downloads in this session.")));
            }
            let rows = column(s.downloads.list.iter().map(download_row)).width(Length::Fill);
            items.push(container(smooth(scrollable(rows).spacing(8))).max_height(340).into());
            if s.downloads.list.len() > s.downloads.running() {
                items.push(option(tr("Clear finished downloads").into(), Message::ClearDownloads));
            }
            tr("Downloads")
        }
        Panel::Bookmarks => {
            if s.bookmarks.is_empty() {
                items.push(note(tr("Nothing here yet. The star in the address bar or Ctrl+D adds a page.")));
            }
            let rows = s.bookmarks.iter().rev();
            items.push(page_list(s, rows.map(|b| page_row(&b.title, &b.url, Message::DropBookmark(b.id)))));
            tr("Bookmarks")
        }
        Panel::History => {
            let input = text_input(tr("Search the history"), &s.history_query)
                .id(s.field(HISTORY_ID))
                .on_input(Message::HistoryInput)
                .size(13)
                .padding([7, 14]);
            items.push(small_field(s, input));
            items.push(Space::new().height(6).into());
            if s.history.is_empty() {
                items.push(note(if s.history_query.is_empty() { tr("Nothing here yet.") } else { tr("Nothing found.") }));
            }
            let rows = s.history.iter();
            items.push(page_list(s, rows.map(|h| page_row(&h.title, &h.url, Message::ForgetVisit(h.url.clone())))));
            tr("History")
        }
        Panel::HomeSite(url) => {
            if let Some(site) = s.home.sites.iter().find(|x| x.url == url) {
                items.push(note(site.url.as_str()));
                items.push(option(tr("Open in a new tab").into(), Message::OpenInTab(url.clone())));
                if !site.pinned {
                    items.push(option(tr("Always show on the home page").into(), Message::PinSite(url.clone(), site.name.clone())));
                }
                items.push(option(tr("Remove from the home page").into(), Message::HideSite(url)));
            }
            tr("Site")
        }
        Panel::AddSite => {
            items.push(home::site_field(s));
            items.push(Space::new().height(6).into());
            items.push(note(tr("For example: wikipedia.org. Press Enter to add it to the bar.")));
            tr("Add a site")
        }
        Panel::Extensions => {
            for e in &s.extensions.list {
                items.push(extension_row(e, s.extensions.working().any(|w| w.id == e.id)));
            }
            if s.extensions.restart_due() {
                items.push(Space::new().height(6).into());
                items.push(note(tr("The changes take effect when Aero restarts. Your tabs open again.")));
                items.push(option(tr("Restart Aero").into(), Message::Restart));
            }
            items.push(option(tr("Manage extensions").into(), Message::OpenSettingsAt(settings_page::EXTENSIONS)));
            tr("Extensions")
        }
        Panel::Memory => {
            items = memory(s);
            tr("Memory")
        }
        Panel::AddExtension => {
            items = s.offered.as_ref().map(offer).unwrap_or_default();
            tr("Add this extension?")
        }
        Panel::Update => {
            let v = s.update.new_version().unwrap_or_default();
            items.push(text(format!("Aero {v}")).size(15).font(SEMIBOLD).into());
            items.push(Space::new().height(6).into());
            items.push(note(match s.update {
                UpdateState::Ready(..) => tr("Downloaded and checked. To install it, Aero closes and opens again with your tabs after about half a minute."),
                _ => tr("It is downloaded first (about 150 MB). Then Aero closes and opens again with your tabs."),
            }));
            items.push(Space::new().height(12).into());
            let buttons = row![
                action(tr("Install and restart"), true, Message::InstallUpdate),
                action(tr("What’s new"), false, Message::OpenOwn(update::notes(v))),
                action(tr("Later"), false, Message::ClosePanel),
            ];
            items.push(buttons.spacing(8).into());
            tr("Updates")
        }
        Panel::Quit => {
            items.push(note(tr_with("Downloads still running: {0}. They stop if Aero closes.", &[&s.downloads.running()])));
            items.push(option(tr("Close anyway").into(), Message::QuitAnyway));
            items.push(option(tr("Cancel").into(), Message::ClosePanel));
            tr("A download is not finished")
        }
        Panel::Personalize => {
            items = home::personalize(s);
            tr("Customise")
        }
        Panel::Tab(id) => {
            let tab = s.tabs.get(id);
            let pinned = tab.is_some_and(|t| t.pinned);
            items.push(note(tab.map(tab_title).unwrap_or_default()));
            let pin = if pinned { tr("Unpin the tab") } else { tr("Pin the tab") };
            items.push(option(pin.into(), Message::Pin(id, !pinned)));
            if tab.is_some_and(|t| t.state == TabState::Live) {
                let muted = s.views.get(&id).is_some_and(|v| v.muted);
                items.push(option(if muted { tr("Unmute the tab") } else { tr("Mute the tab") }.into(), Message::Mute(id, !muted)));
                if !s.tabs.is_shown(id) {
                    items.push(option(tr("Put the tab to sleep").into(), Message::SleepNow(id)));
                }
            }
            if let Some(o) = tab.filter(|t| t.state == TabState::Live).and_then(|t| engine_option(s, id, &t.url)) {
                items.push(o);
            }
            if s.tabs.partner(id).is_some() {
                items.push(option(tr("End the split view").into(), Message::EndSplit(id)));
                items.push(option(tr("Swap the sides").into(), Message::SwapSides(id)));
            } else if let Some(front) = s.tabs.active() {
                let new = |t: &Tab| t.state == TabState::NewTab;
                if front.id == id && !new(front) {
                    items.push(option(tr("Open a new tab beside it").into(), Message::ShowBeside(id)));
                } else if front.id != id && !(new(front) && tab.is_some_and(new)) {
                    items.push(option(tr("Open beside the page in front").into(), Message::ShowBeside(id)));
                }
            }
            if s.tabs.len() > s.tabs.together(id).len() {
                items.push(option(tr("Move to a new window").into(), Message::ToNewWindow(id)));
            }
            if s.several {
                items.push(option(tr("Move to the other window").into(), Message::ToOtherWindow(id)));
            }
            let own = tab.and_then(|t| t.group);
            match own {
                Some(_) => items.push(option(tr("Remove from the group").into(), Message::LeaveGroup(id))),
                None => items.push(option(tr("New group").into(), Message::NewGroup(id))),
            }
            for g in s.tabs.groups().iter().filter(|g| Some(g.id) != own).take(6) {
                let name = if g.name.trim().is_empty() { tr("Unnamed group") } else { g.name.trim() };
                let dot = container(fill(10.0, 10.0, group_color(g))).padding(Padding { right: 2.0, ..Padding::ZERO });
                let label = row![dot, text(tr_with("Add to group: {0}", &[&name])).size(14).color(Color::WHITE)].spacing(10).align_y(Alignment::Center);
                items.push(button(label).width(Length::Fill).padding(12).on_press(Message::JoinGroup(id, g.id)).style(btn_style(None)).into());
            }
            if tab.is_some_and(|t| t.state.is_web()) {
                items.push(option(tr("Duplicate the tab").into(), Message::Duplicate(id)));
            }
            if s.tabs.iter().any(|t| t.id != id && !t.pinned) {
                items.push(option(tr("Close the other tabs").into(), Message::CloseOthers(id)));
            }
            items.push(option(with_keys(tr("Close the tab"), "Ctrl+W"), Message::CloseTab(id)));
            tr("Tab")
        }
        Panel::Group(id) => {
            let Some(g) = s.tabs.group(id) else { return Space::new().into() };
            let name = text_input(tr("Name of the group"), &g.name)
                .id(s.field(GROUP_NAME_ID))
                .on_input(move |t| Message::GroupName(id, t))
                .on_submit(Message::ClosePanel)
                .size(14)
                .padding([9, 14]);
            items.push(small_field(s, name));
            let colors = theme::GROUPS.iter().enumerate().map(|(i, c)| {
                let on = g.color as usize == i;
                let dot = container(Space::new()).width(24).height(24).style(move |_| container::Style {
                    background: Some(Background::Color(*c)),
                    border: Border { radius: 12.0.into(), width: if on { 3.0 } else { 0.0 }, color: Color::WHITE },
                    ..Default::default()
                });
                button(dot).padding(5).on_press(Message::GroupColor(id, i as u8)).style(btn_style(None)).into()
            });
            items.push(container(row(colors).spacing(4)).padding([8, 0]).into());
            items.push(option(tr("New tab in the group").into(), Message::NewTabInGroup(id)));
            let fold = if g.collapsed { tr("Show its tabs") } else { tr("Hide its tabs") };
            items.push(option(fold.into(), Message::CollapseGroup(id, !g.collapsed)));
            items.push(option(tr("Ungroup, keep the tabs").into(), Message::DissolveGroup(id)));
            let count = s.tabs.in_group(id).count();
            items.push(option(tr_with("Close the tabs of the group ({0})", &[&count]), Message::CloseGroup(id)));
            tr("Tab group")
        }
        Panel::Site => {
            let site = s.active_site().unwrap_or_default();
            let on = s.filter.is_on(&site);
            items.push(note(if !s.settings.adblock {
                tr("Blocking is turned off in the settings.").to_string()
            } else if on {
                tr_with("{0}: requests blocked on this page: {1}.", &[&site, &s.active_view().blocked])
            } else {
                tr_with("{0}: blocking is off for this site.", &[&site])
            }));
            if s.settings.adblock {
                let label = if on { tr("Turn off for this site") } else { tr("Turn on for this site") };
                items.push(option(label.into(), Message::SetBlocking(site.clone(), !on)));
            } else {
                items.push(option(tr("Open the settings").into(), Message::OpenSettings));
            }
            let page = s.tabs.active().and_then(|t| engine_option(s, t.id, &t.url));
            if let Some(o) = page {
                items.push(Space::new().height(10).into());
                let second = s.active_id().is_some_and(|id| s.engine.is_second(id));
                items.push(note(match (second, s.settings.windows_engine) {
                    (true, false) => tr("WebView2 shows this page, without extensions."),
                    (false, true) => tr("Aero’s own engine shows this page, without extensions."),
                    (true, true) => tr("If this page does not work as it should, try Aero’s own engine. You may have to sign in again."),
                    (false, false) => tr("If a video here does not play, try WebView2. You may have to sign in again."),
                }));
                items.push(o);
            }
            items.push(Space::new().height(10).into());
            items.push(note(tr("Deletes cookies and what this page has stored. You are signed out of the site.")));
            items.push(option(tr("Delete the data of this site").into(), Message::ClearSite(site)));
            tr("This site")
        }
    };

    let close = button(icon(icons::x(), 18.0, Color::WHITE)).padding(6).on_press(Message::ClosePanel).style(btn_style(None));
    let all = scrollable(column(items).spacing(2)).direction(scrollable::Direction::Vertical(scrollable::Scrollbar::hidden()));
    container(
        column![
            row![text(title).size(19).font(SEMIBOLD), space::horizontal(), close].align_y(Alignment::Center),
            Space::new().height(14),
            container(if long { smooth(all) } else { all.into() }).max_height((s.size.height - 200.0).max(160.0)),
        ]
        .width(theme::PANEL_W - 40.0),
    )
    .padding(20)
    .style(|_| container::Style { text_color: Some(Color::WHITE), ..Default::default() })
    .into()
}
