//! Draws the window from `docs/design/Rota-v2.html` (and the v3 left rail).

use crate::app::{ADDRESS_ID, Aero, FIND_ID, HISTORY_ID, Message, NEWTAB_SEARCH_ID, Panel};
use crate::permissions::{self, Choice};
use crate::settings::{Backdrop, TabLayout};
use crate::{downloads, icons, settings_page, theme};
use aero_core::engine::{Download, DownloadState};
use aero_core::shortcuts::Shortcut;
use aero_core::tabs::{Tab, TabState};
use iced::widget::svg::Handle;
use iced::widget::{
    Space, button, column, container, hover, image, mouse_area, opaque, progress_bar, row, scrollable, space, stack, svg, text, text_input,
};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Font, Length, Padding, Shadow, font};

pub type El<'a> = Element<'a, Message>;

pub const SEMIBOLD: Font = Font { weight: font::Weight::Semibold, ..Font::with_name("Segoe UI") };

pub fn view(s: &Aero) -> El<'_> {
    let page = page_area(s);
    let body: El = match s.settings.tab_layout {
        // The page's own window covers everything.
        _ if s.fullscreen.is_some() => Space::new().width(Length::Fill).height(Length::Fill).into(),
        TabLayout::Top => column![tab_strip(s), nav_bar(s), bars(s), page].into(),
        TabLayout::Left => row![rail(s), column![nav_bar(s), bars(s), page]].into(),
    };
    let over = match s.panel {
        Some(p) => Some(modal(panel(s, p))),
        None => fullscreen_hint(s).or_else(|| suggestions(s)),
    };
    // Always a stack: a different root widget would reset the state of every
    // widget below it, and the address field would lose the keyboard mid-word.
    stack![body].push(over).into()
}

// ---------- small building blocks ----------

fn icon<'a>(h: Handle, size: f32, color: Color) -> El<'a> {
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
        button::Style {
            background: active_bg.or(bg).map(Background::Color),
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
fn action<'a>(label: &'a str, main: bool, on: Message) -> El<'a> {
    let color = if main { theme::GO_TEXT } else { Color::WHITE };
    let bg = if main { theme::GO_BG } else { theme::HOVER };
    button(text(label).size(13).color(color)).padding([7, 12]).on_press(on).style(btn_style(Some(bg))).into()
}

fn tab_title(t: &Tab) -> String {
    if t.state == TabState::NewTab {
        "Yeni sekme".into()
    } else if t.state == TabState::Settings {
        "Ayarlar".into()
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
        TabState::Live => match s.views.get(&t.id).and_then(|v| v.icon.clone()) {
            Some(site) => return image(site).width(16).height(16).into(),
            None => icons::globe(),
        },
    };
    icon(line, 16.0, color)
}

/// A text field with things drawn over its ends. The field itself is the whole
/// pill, so that its frame can show the keyboard focus. A field keeps its focus
/// inside iced when the page takes the keyboard; `s` knows better.
fn field<'a>(s: &Aero, input: text_input::TextInput<'a, Message>, over: impl Into<El<'a>>, look: Field) -> El<'a> {
    let page_focus = s.page_focus;
    let input = input.style(move |_, status| {
        let focused = !page_focus && matches!(status, text_input::Status::Focused { .. });
        let (width, color) = if focused { (2.0, theme::ACCENT) } else { (1.0, look.border) };
        text_input::Style {
            background: Background::Color(look.bg),
            border: Border { radius: look.radius.into(), width, color },
            icon: theme::NAV_TEXT,
            placeholder: look.placeholder,
            value: Color::WHITE,
            selection: Color { a: 0.35, ..theme::ACCENT },
        }
    });
    stack![input, container(over).width(Length::Fill).center_y(Length::Fill)].into()
}

#[derive(Clone, Copy)]
struct Field {
    bg: Color,
    border: Color,
    placeholder: Color,
    radius: f32,
}

const SMALL_FIELD: Field =
    Field { bg: theme::ADDR_BG, border: theme::PANEL_BORDER, placeholder: theme::PLACEHOLDER, radius: 16.0 };

// ---------- tab strip (top layout) ----------

fn shows_clock(s: &Aero) -> bool {
    s.settings.clock && !s.is_narrow()
}

/// Tabs shrink together once they no longer fit side by side.
fn tab_width(s: &Aero) -> f32 {
    let pinned = s.tabs.iter().filter(|t| t.pinned).count() as f32;
    let others = (s.tabs.len() as f32 - pinned).max(1.0);
    let logo = if s.is_narrow() { 0.0 } else { theme::STRIP_LOGO_W };
    let clock = if shows_clock(s) { theme::STRIP_CLOCK_W } else { 0.0 };
    let room = s.size.width - theme::STRIP_BUTTONS_W - logo - clock - pinned * (theme::TAB_PINNED_W + theme::TAB_GAP);
    let ideal = (s.size.width * 0.15).clamp(theme::TAB_MIN_W, theme::TAB_MAX_W);
    ideal.min(room / others - theme::TAB_GAP).max(theme::TAB_PINNED_W)
}

/// Press activates and starts a drag, middle click closes, right click opens
/// the tab's actions; entering another tab while dragging swaps the two.
fn tab_mouse<'a>(t: &Tab, content: impl Into<El<'a>>) -> El<'a> {
    mouse_area(content)
        .on_press(Message::TabPressed(t.id))
        .on_middle_press(Message::CloseTab(t.id))
        .on_right_press(Message::TogglePanel(Panel::Tab(t.id)))
        .on_enter(Message::TabEntered(t.id))
        .into()
}

fn tab_bg(color: Color) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(color)),
        border: Border { radius: theme::TAB_RADIUS.into(), ..Border::default() },
        ..Default::default()
    }
}

fn fill<'a>(w: impl Into<Length>, h: f32, color: Color) -> El<'a> {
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

fn tab_strip(s: &Aero) -> El<'_> {
    let active = s.active_id();
    let tab_w = tab_width(s);
    let tab = |t: &Tab| -> El<'_> {
        let on = Some(t.id) == active;
        let color = tab_color(t, on);
        let bg = tab_bg(if on { theme::TAB_ACTIVE_BG } else { Color::TRANSPARENT });
        let hover_bg = tab_bg(if on { Color::TRANSPARENT } else { Color { a: 0.035, ..Color::WHITE } });
        if t.pinned || tab_w < theme::TAB_ICON_ONLY_W {
            let w = if t.pinned { theme::TAB_PINNED_W } else { tab_w };
            let base = container(tab_icon(s, t, color)).center_x(w).center_y(theme::TAB_H).style(bg);
            let over = container(Space::new()).width(w).height(theme::TAB_H).style(hover_bg);
            return hover(tab_mouse(t, base), over);
        }
        let label = row![
            tab_icon(s, t, color),
            text(tab_title(t)).size(13).color(color).wrapping(text::Wrapping::None),
        ]
        .spacing(11)
        .align_y(Alignment::Center);
        // The inner container clips the title short of the close button.
        let base = container(container(label).clip(true).width(Length::Fill))
            .padding(Padding { top: 0.0, right: 34.0, bottom: 0.0, left: 11.0 })
            .width(tab_w)
            .center_y(theme::TAB_H)
            .style(bg);
        let close = container(
            button(icon(icons::x(), 14.0, color)).padding(6).on_press(Message::CloseTab(t.id)).style(btn_style(None)),
        )
        .width(tab_w)
        .height(theme::TAB_H)
        .align_x(Alignment::End)
        .align_y(Alignment::Center)
        .padding(Padding { right: 4.0, ..Padding::ZERO })
        .style(hover_bg);
        // The close button shows on the active tab and on hover, as in the design.
        if on { stack![tab_mouse(t, base), close, top_light(tab_w)].into() } else { hover(tab_mouse(t, base), close) }
    };
    // A hairline in the gap between two tabs that are not active.
    let mut tabs = row![].align_y(Alignment::Center);
    let mut before: Option<&Tab> = None;
    for t in s.tabs.iter() {
        if let Some(b) = before {
            let line = Some(b.id) != active && Some(t.id) != active;
            let color = if line { theme::HAIRLINE } else { Color::TRANSPARENT };
            tabs = tabs.push(container(fill(1.0, 18.0, color)).center_x(theme::TAB_GAP));
        }
        tabs = tabs.push(tab(t));
        before = Some(t);
    }

    let brand = (!s.is_narrow()).then(|| {
        container(svg(icons::logo()).width(24).height(24)).padding(Padding { left: 6.0, right: 14.0, ..Padding::ZERO })
    });
    let clock = shows_clock(s).then(|| {
        container(text(&s.clock).size(13).color(theme::CLOCK_TEXT)).padding(Padding { right: 10.0, ..Padding::ZERO })
    });
    container(
        row![
            brand,
            tabs,
            icon_btn(icons::plus(), Some(Message::NewTab)),
            space::horizontal(),
            clock,
            icon_btn(icons::side(), Some(Message::SetLayout(TabLayout::Left))),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding(Padding { top: theme::STRIP_PAD, right: theme::STRIP_PAD, bottom: 0.0, left: theme::STRIP_PAD })
    .height(theme::STRIP_H)
    .into()
}

// ---------- left rail (v3 layout) ----------

fn rail(s: &Aero) -> El<'_> {
    let active = s.active_id();
    let tabs = s.tabs.iter().map(|t| {
        let on = Some(t.id) == active;
        let color = tab_color(t, on);
        let tile = |bg| container(tab_icon(s, t, color)).center(theme::RAIL_TAB).style(tab_bg(bg));
        let base = tab_mouse(t, tile(if on { theme::TAB_ACTIVE_BG } else { Color::TRANSPARENT }));
        if on { base } else { hover(base, tile(theme::HOVER)) }
    });
    // More tabs than fit scroll with the wheel, without a scroll bar.
    let list = scrollable(column(tabs).spacing(8).width(theme::RAIL_W).align_x(Alignment::Center))
        .direction(scrollable::Direction::Vertical(scrollable::Scrollbar::hidden()));
    container(
        column![
            container(svg(icons::logo()).width(24).height(24)).padding(Padding { bottom: 15.0, ..Padding::ZERO }),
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
        icon_btn_color(icons::star_full(), Message::ToggleBookmark, theme::ACCENT)
    } else {
        icon_btn(icons::star(), live.then_some(Message::ToggleBookmark))
    };
    let zoom = (s.active_zoom() != 100).then(|| {
        button(text(format!("%{}", s.active_zoom())).size(12)).padding([5, 8]).on_press(Message::ZoomReset).style(btn_style(None))
    });
    let right = if zoom.is_some() { 105.0 } else { 51.0 };
    let address = field(
        s,
        text_input("Ara veya adres gir", &s.address)
            .id(ADDRESS_ID)
            .on_input(Message::AddressInput)
            .on_submit(Message::AddressSubmit)
            .size(13)
            .padding(Padding { top: 9.0, right, bottom: 9.0, left: 41.0 }),
        row![icon(icons::search(), theme::ICON, theme::NAV_TEXT), space::horizontal(), zoom, star]
            .spacing(9)
            .align_y(Alignment::Center)
            .padding(Padding { right: 9.0, left: 15.0, ..Padding::ZERO }),
        Field { bg: theme::ADDR_BG, border: theme::ADDR_BORDER, placeholder: theme::PLACEHOLDER, radius: theme::ADDR_RADIUS },
    );

    let reload = if v.loading { icons::x() } else { icons::refresh() };
    let avatar = (!s.is_narrow()).then(|| {
        let face = container(text(&s.initials).size(11).font(SEMIBOLD).color(theme::AVATAR_TEXT)).center(28).style(|_| {
            container::Style {
                background: Some(Background::Color(theme::AVATAR_BG)),
                border: Border { radius: 14.0.into(), ..Border::default() },
                ..Default::default()
            }
        });
        container(face).padding([0, 7])
    });

    let bar = container(
        row![
            icon_btn(icons::back(), (live && v.can_back).then_some(Message::Back)),
            icon_btn(icons::next(), (live && v.can_forward).then_some(Message::Forward)),
            icon_btn(reload, live.then_some(Message::ReloadOrStop)),
            container(address).padding([0, 9]).width(Length::Fill),
            shield(s),
            icon_btn(icons::dots(), Some(Message::TogglePanel(Panel::Menu))),
            download_button(s),
            avatar,
        ]
        .spacing(2)
        .align_y(Alignment::Center),
    )
    .padding([0, 5])
    .center_y(theme::NAV_H);
    stack![bar].push(loading_bar(v.loading, v.progress)).into()
}

/// How far the page has loaded, along the bottom of the toolbar.
fn loading_bar<'a>(loading: bool, progress: f32) -> Option<El<'a>> {
    let done = (progress.clamp(0.03, 1.0) * 1000.0) as u16;
    loading.then(|| {
        let line = row![
            fill(Length::FillPortion(done), theme::LOADING_H, theme::ACCENT),
            fill(Length::FillPortion(1001 - done), theme::LOADING_H, Color::TRANSPARENT),
        ];
        let inset = theme::PAGE_PAD + theme::PAGE_RADIUS;
        container(line).padding([0.0, inset]).height(Length::Fill).align_y(Alignment::End).into()
    })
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

/// Downloads: a count while some run, coloured when one has ended unseen.
fn download_button(s: &Aero) -> El<'_> {
    let open = Message::TogglePanel(Panel::Downloads);
    let running = s.downloads.running();
    if running > 0 {
        badged(icon_btn(icons::down(), Some(open)), running)
    } else if s.downloads.unseen {
        icon_btn_color(icons::down(), open, theme::ACCENT)
    } else {
        icon_btn(icons::down(), Some(open))
    }
}

/// A toolbar button with a small number on its corner.
fn badged<'a>(btn: El<'a>, count: usize) -> El<'a> {
    let label = if count > 99 { "99+".to_string() } else { count.to_string() };
    let badge = container(text(label).size(9).font(SEMIBOLD).color(theme::GO_TEXT)).padding([0, 4]).style(|_| {
        container::Style {
            background: Some(Background::Color(theme::ACCENT)),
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
        background: Some(Background::Color(theme::SUGGEST_BG)),
        border: Border { radius: theme::SUGGEST_RADIUS.into(), width: 1.0, color: theme::PANEL_BORDER },
        ..Default::default()
    });
    Some(container(opaque(list)).padding(Padding { top: y, left: x, ..Padding::ZERO }).into())
}

// ---------- bars between toolbar and page ----------

/// Each is `theme::BAR_H` high, see `Aero::page_rect`.
fn bars(s: &Aero) -> El<'_> {
    column![].push(find_bar(s)).push(permission_bar(s)).into()
}

fn bar<'a>(content: impl Into<El<'a>>) -> El<'a> {
    container(content)
        .width(Length::Fill)
        .center_y(theme::BAR_H)
        .padding(Padding { right: theme::PAGE_PAD + 4.0, left: theme::PAGE_PAD + 10.0, ..Padding::ZERO })
        .into()
}

fn find_bar(s: &Aero) -> Option<El<'_>> {
    let f = s.find.as_ref()?;
    let result = match (f.text.is_empty(), f.count) {
        (true, _) => String::new(),
        (_, 0) => "Bulunamadı".into(),
        (_, n) => format!("{} / {n}", f.active),
    };
    let input = text_input("Sayfada bul", &f.text)
        .id(FIND_ID)
        .on_input(Message::FindInput)
        .on_submit(Message::FindSubmit)
        .size(13)
        .padding([7, 14]);
    let field = container(field(s, input, Space::new(), SMALL_FIELD)).width(theme::FIND_W);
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
    let ask = s.permissions.current(s.active_id())?;
    let choose = |c| Message::Answer(ask.id, c);
    // A frame of another site is asked about every time.
    let always = ask.own.then(|| action("İzin ver", true, choose(Choice::Always)));
    Some(bar(
        row![
            icon(icons::shield(), theme::ICON, theme::ACCENT),
            container(text(permissions::question(ask)).size(13).wrapping(text::Wrapping::None)).clip(true).width(Length::Fill),
            always,
            action("Bu sefer", !ask.own, choose(Choice::Once)),
            action("Engelle", false, choose(Choice::Block)),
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
    let hint = container(text("Tam ekrandan çıkmak için Esc").size(14)).center_x(w).center_y(h).style(|_| container::Style {
        background: Some(Background::Color(theme::SUGGEST_BG)),
        border: Border { radius: theme::HINT_RADIUS.into(), width: 1.0, color: theme::PANEL_BORDER },
        ..Default::default()
    });
    Some(container(hint).padding(Padding { top: y, left: x, ..Padding::ZERO }).into())
}

// ---------- page area ----------

fn page_area(s: &Aero) -> El<'_> {
    let tab = s.tabs.active();
    let error = s.active_id().and_then(|id| s.views.get(&id)).and_then(|v| v.error.clone());
    let inner: El = match (tab.map(|t| t.state), error) {
        (Some(TabState::NewTab), _) | (None, _) => new_tab_page(s),
        (Some(TabState::Settings), _) => settings_page::view(s),
        (_, Some((url, why))) => error_page(url, why),
        _ => Space::new().width(Length::Fill).height(Length::Fill).into(),
    };
    let pad = match s.settings.tab_layout {
        TabLayout::Top => Padding { top: 0.0, right: theme::PAGE_PAD, bottom: theme::PAGE_PAD, left: theme::PAGE_PAD },
        TabLayout::Left => Padding { top: 0.0, right: theme::PAGE_PAD, bottom: theme::PAGE_PAD, left: 0.0 },
    };
    container(
        container(inner)
            .padding(1)
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true)
            .style(|_| container::Style {
                background: Some(Background::Color(theme::PAGE_BG)),
                border: Border { radius: theme::PAGE_RADIUS.into(), width: 1.0, color: theme::PAGE_BORDER },
                ..Default::default()
            }),
    )
    .padding(pad)
    .into()
}

/// One handle for the whole run: `from_bytes` gives every handle a new id, and
/// a new id means the JPEG is decoded and the page repainted on each redraw.
fn backdrop(b: Backdrop) -> image::Handle {
    static ALL: std::sync::LazyLock<[image::Handle; 3]> = std::sync::LazyLock::new(|| {
        [
            image::Handle::from_bytes(&include_bytes!("../assets/newtab-orbit.jpg")[..]),
            image::Handle::from_bytes(&include_bytes!("../assets/newtab-copper.jpg")[..]),
            image::Handle::from_bytes(&include_bytes!("../assets/newtab-blue.jpg")[..]),
        ]
    });
    match b {
        Backdrop::Orbit => ALL[0].clone(),
        Backdrop::Copper => ALL[1].clone(),
        Backdrop::BlueHour => ALL[2].clone(),
    }
}

fn new_tab_page(s: &Aero) -> El<'_> {
    let bg = image(backdrop(s.settings.backdrop))
        .content_fit(ContentFit::Fill)
        .width(Length::Fill)
        .height(Length::Fill)
        .border_radius(theme::PAGE_RADIUS - 1.0);

    let word = (s.size.height >= theme::LOW_H).then(|| {
        let word = row![
            svg(icons::logo()).width(61).height(61),
            // Drawn lettering (assets/logo/aero-word.svg), viewBox 194.0 x 44.
            svg(icons::wordmark()).width(203).height(46),
        ]
        .spacing(18)
        .align_y(Alignment::Center);
        container(word).padding(Padding { bottom: 32.0, ..Padding::ZERO })
    });

    let go = button(icon(icons::next(), 18.0, theme::GO_TEXT))
        .padding(8)
        .on_press(Message::NewTabSubmit)
        .style(|_, status| button::Style {
            background: Some(Background::Color(if matches!(status, button::Status::Hovered) {
                Color::WHITE
            } else {
                theme::GO_BG
            })),
            text_color: theme::GO_TEXT,
            border: Border { radius: 12.0.into(), ..Border::default() },
            shadow: Shadow::default(),
            snap: true,
        });
    // No shadow: the software renderer paints it outside the damaged area, so it piles up on every keystroke.
    let search = container(field(
        s,
        text_input("Web’de ara veya adres gir", &s.newtab_query)
            .id(NEWTAB_SEARCH_ID)
            .on_input(Message::NewTabInput)
            .on_submit(Message::NewTabSubmit)
            .size(16)
            .padding(Padding { top: 19.0, right: 62.0, bottom: 19.0, left: 54.0 }),
        row![icon(icons::search(), 18.0, theme::NAV_TEXT), space::horizontal(), go]
            .align_y(Alignment::Center)
            .padding(Padding { right: 14.0, left: 22.0, ..Padding::ZERO }),
        Field { bg: theme::SEARCH_BG, border: theme::SEARCH_BORDER, placeholder: theme::SEARCH_PLACEHOLDER, radius: 22.0 },
    ))
    .max_width(630);

    let links = row(icons::shortcuts().into_iter().map(|(label, url, h)| {
        let tile = container(svg(h).width(22).height(22)).center(48).style(|_| container::Style {
            background: Some(Background::Color(theme::TILE_BG)),
            border: Border { radius: 16.0.into(), width: 1.0, color: theme::TILE_BORDER },
            ..Default::default()
        });
        button(column![tile, text(label).size(12).color(theme::TILE_LABEL)].spacing(11).align_x(Alignment::Center))
            .width(68)
            .padding(8)
            .on_press(Message::Open(url.to_string()))
            .style(btn_style(None))
            .into()
    }))
    .spacing(18);

    let article = column![word, search, Space::new().height(24), links, bookmark_grid(s)]
        .align_x(Alignment::Center)
        .width(Length::Fill)
        .padding([0, 30]);
    let centered = column![
        Space::new().height(Length::FillPortion(4)),
        article,
        Space::new().height(Length::FillPortion(6)),
    ];

    let caption = (!s.is_narrow()).then(|| container(
        row![icon(icons::moon(), 18.0, theme::CAPTION_TEXT), text(s.settings.backdrop.name()).size(13).color(theme::CAPTION_TEXT)]
            .spacing(9)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Alignment::Start)
    .align_y(Alignment::End)
    .padding(Padding { bottom: 26.0, left: 24.0, ..Padding::ZERO }));

    let corner = container(
        button(
            row![icon(icons::edit(), 16.0, Color::WHITE), text("Kişiselleştir").size(13)]
                .spacing(11)
                .align_y(Alignment::Center),
        )
        .padding([10, 14])
        .on_press(Message::TogglePanel(Panel::Personalize))
        .style(|_, status| button::Style {
            background: Some(Background::Color(if matches!(status, button::Status::Hovered) {
                Color { a: 1.0, ..theme::PANEL_BG }
            } else {
                theme::PANEL_BG
            })),
            text_color: Color::WHITE,
            border: Border { radius: theme::BTN_RADIUS.into(), width: 1.0, color: theme::PANEL_BORDER },
            shadow: Shadow::default(),
            snap: true,
        }),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Alignment::End)
    .align_y(Alignment::End)
    .padding(18);

    stack![bg, centered].push(caption).push(corner).into()
}

/// Bookmarks under the shortcuts, as many rows as the window has room for;
/// the rest scrolls.
fn bookmark_grid(s: &Aero) -> Option<El<'_>> {
    const PER_ROW: usize = 6;
    const ROW_H: f32 = 92.0;
    let room = ((s.size.height - 540.0) / ROW_H).floor().clamp(0.0, 3.0);
    if s.bookmarks.is_empty() || room == 0.0 {
        return None;
    }
    let tile = |b: &aero_store::Bookmark| -> El<'_> {
        let site = aero_core::filter::site_of(&b.url).unwrap_or_else(|| b.url.clone());
        let letter: String = site.chars().take(1).flat_map(char::to_uppercase).collect();
        let face = container(text(letter).size(18).font(SEMIBOLD).color(theme::ACCENT)).center(44).style(|_| container::Style {
            background: Some(Background::Color(theme::TILE_BG)),
            border: Border { radius: 15.0.into(), width: 1.0, color: theme::TILE_BORDER },
            ..Default::default()
        });
        let label = container(text(b.title.clone()).size(12).color(theme::TILE_LABEL).wrapping(text::Wrapping::None)).clip(true);
        let open = button(column![face, label].spacing(8).align_x(Alignment::Center).width(Length::Fill))
            .width(86)
            .height(ROW_H - 6.0)
            .padding(8)
            .on_press(Message::Open(b.url.clone()))
            .style(btn_style(None));
        mouse_area(open)
            .on_right_press(Message::TogglePanel(Panel::Bookmark(b.id)))
            .on_middle_press(Message::OpenInTab(b.url.clone()))
            .into()
    };
    let rows = s.bookmarks.chunks(PER_ROW).map(|c| row(c.iter().map(tile)).spacing(8).into());
    let list = scrollable(container(column(rows).spacing(6)).center_x(Length::Fill))
        .direction(scrollable::Direction::Vertical(scrollable::Scrollbar::hidden()));
    Some(column![Space::new().height(16), container(list).max_height(room * ROW_H)].into())
}

fn error_page<'a>(url: String, why: String) -> El<'a> {
    container(
        column![
            icon(icons::globe(), 40.0, theme::NAV_TEXT),
            text("Sayfa açılamadı").size(24).font(SEMIBOLD),
            text(url).size(13).color(theme::MUTED_TEXT),
            text(why).size(13).color(theme::PLACEHOLDER),
            Space::new().height(8),
            button(text("Yeniden dene").size(13).color(theme::GO_TEXT))
                .padding([10, 18])
                .on_press(Message::Retry)
                .style(|_, _| button::Style {
                    background: Some(Background::Color(theme::GO_BG)),
                    text_color: theme::GO_TEXT,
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

// ---------- panels (the design's <dialog>) ----------

fn modal<'a>(content: El<'a>) -> El<'a> {
    let backdrop = mouse_area(container(Space::new().width(Length::Fill).height(Length::Fill)).style(|_| {
        container::Style { background: Some(Background::Color(theme::BACKDROP)), ..Default::default() }
    }))
    .on_press(Message::ClosePanel);
    stack![opaque(backdrop), container(opaque(content)).center(Length::Fill)].into()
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

fn layout_options<'a>(s: &Aero) -> [El<'a>; 3] {
    let tick = |l: TabLayout| if s.settings.tab_layout == l { "✓  " } else { "" };
    [
        note("Sekme çubuğu"),
        option(format!("{}Üstte", tick(TabLayout::Top)), Message::SetLayout(TabLayout::Top)),
        option(format!("{}Solda", tick(TabLayout::Left)), Message::SetLayout(TabLayout::Left)),
    ]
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

fn page_list<'a>(s: &Aero, rows: impl IntoIterator<Item = El<'a>>) -> El<'a> {
    let list = column(rows).width(Length::Fill).padding(Padding { right: 10.0, ..Padding::ZERO });
    container(scrollable(list)).max_height((s.size.height - 220.0).clamp(120.0, 420.0)).into()
}

fn download_row(d: &Download) -> El<'_> {
    let running = d.state == DownloadState::Running;
    let act = match d.state {
        DownloadState::Running => Some(action("İptal", false, Message::CancelDownload(d.id))),
        DownloadState::Done => Some(action("Klasörde göster", false, Message::ShowDownload(d.path.clone()))),
        _ => None,
    };
    let bar = d.total.filter(|_| running).map(|total| {
        progress_bar(0.0..=1.0, (d.received as f64 / total as f64) as f32).girth(4).style(|_| progress_bar::Style {
            background: Background::Color(theme::HOVER),
            bar: Background::Color(theme::ACCENT),
            border: Border { radius: 2.0.into(), ..Border::default() },
        })
    });
    let name = text(downloads::file_name(d)).size(14).wrapping(text::Wrapping::None);
    let left = column![container(name).clip(true), note(downloads::status_text(d))].spacing(4).push(bar);
    container(row![container(left).width(Length::Fill), act].spacing(12).align_y(Alignment::Center)).padding([8, 0]).into()
}

fn panel(s: &Aero, p: Panel) -> El<'_> {
    let mut items: Vec<El> = Vec::new();
    let title = match p {
        Panel::Menu => {
            items.push(option("Yeni sekme   (Ctrl+T)".into(), Message::NewTab));
            items.push(option("Kapatılan sekmeyi aç   (Ctrl+Shift+T)".into(), Message::ReopenTab));
            items.push(option("Sayfada bul   (Ctrl+F)".into(), Message::Shortcut(Shortcut::Find)));
            items.push(option("Yer imleri".into(), Message::TogglePanel(Panel::Bookmarks)));
            items.push(option("Geçmiş   (Ctrl+H)".into(), Message::TogglePanel(Panel::History)));
            items.push(option("İndirilenler   (Ctrl+J)".into(), Message::TogglePanel(Panel::Downloads)));
            items.push(option("Tam ekran   (F11)".into(), Message::Shortcut(Shortcut::FullScreen)));
            items.push(option("Yazdır   (Ctrl+P)".into(), Message::Shortcut(Shortcut::Print)));
            items.push(option("Ayarlar".into(), Message::OpenSettings));
            let asleep = s.tabs.iter().filter(|t| t.state == TabState::Sleeping).count();
            items.push(note(format!("Bellek: {} MB, uyuyan sekme: {asleep}", s.memory / (1024 * 1024))));
            "Menü"
        }
        Panel::Downloads => {
            if s.downloads.list.is_empty() {
                items.push(note("Bu oturumda indirme yok."));
            }
            let rows = column(s.downloads.list.iter().map(download_row)).width(Length::Fill);
            items.push(container(scrollable(rows).spacing(8)).max_height(340).into());
            if s.downloads.list.len() > s.downloads.running() {
                items.push(option("Bitenleri listeden kaldır".into(), Message::ClearDownloads));
            }
            "İndirilenler"
        }
        Panel::Bookmarks => {
            if s.bookmarks.is_empty() {
                items.push(note("Henüz kayıt yok. Adres çubuğundaki yıldız ya da Ctrl+D ekler."));
            }
            let rows = s.bookmarks.iter().rev();
            items.push(page_list(s, rows.map(|b| page_row(&b.title, &b.url, Message::DropBookmark(b.id)))));
            "Yer imleri"
        }
        Panel::History => {
            let input = text_input("Geçmişte ara", &s.history_query)
                .id(HISTORY_ID)
                .on_input(Message::HistoryInput)
                .size(13)
                .padding([7, 14]);
            items.push(field(s, input, Space::new(), SMALL_FIELD));
            items.push(Space::new().height(6).into());
            if s.history.is_empty() {
                items.push(note(if s.history_query.is_empty() { "Henüz kayıt yok." } else { "Bulunamadı." }));
            }
            let rows = s.history.iter();
            items.push(page_list(s, rows.map(|h| page_row(&h.title, &h.url, Message::ForgetVisit(h.url.clone())))));
            "Geçmiş"
        }
        Panel::Bookmark(id) => {
            if let Some(b) = s.bookmarks.iter().find(|b| b.id == id) {
                items.push(note(b.title.as_str()));
                items.push(option("Yeni sekmede aç".into(), Message::OpenInTab(b.url.clone())));
                items.push(option("Yer imini sil".into(), Message::RemoveBookmark(id)));
            }
            "Yer imi"
        }
        Panel::Quit => {
            items.push(note(format!("{} indirme sürüyor. Aero kapanırsa yarım kalır.", s.downloads.running())));
            items.push(option("Yine de kapat".into(), Message::QuitAnyway));
            items.push(option("Vazgeç".into(), Message::ClosePanel));
            "İndirme bitmedi"
        }
        Panel::Personalize => {
            for b in Backdrop::ALL {
                let tick = if s.settings.backdrop == b { "✓  " } else { "" };
                items.push(option(format!("{tick}{}", b.name()), Message::SetBackdrop(b)));
            }
            items.push(option("Saati göster / gizle".into(), Message::SetClock(!s.settings.clock)));
            items.extend(layout_options(s));
            "Kişiselleştir"
        }
        Panel::Tab(id) => {
            let tab = s.tabs.get(id);
            let pinned = tab.is_some_and(|t| t.pinned);
            items.push(note(tab.map(tab_title).unwrap_or_default()));
            let pin = if pinned { "Sabitlemeyi kaldır" } else { "Sekmeyi sabitle" };
            items.push(option(pin.into(), Message::Pin(id, !pinned)));
            items.push(option("Sekmeyi kapat   (Ctrl+W)".into(), Message::CloseTab(id)));
            "Sekme"
        }
        Panel::Site => {
            let site = s.active_site().unwrap_or_default();
            let on = s.filter.is_on(&site);
            items.push(note(if !s.settings.adblock {
                "Engelleme ayarlardan kapatılmış.".to_string()
            } else if on {
                format!("{site}: bu sayfada {} istek engellendi.", s.active_view().blocked)
            } else {
                format!("{site}: engelleme bu sitede kapalı.")
            }));
            if s.settings.adblock {
                let label = if on { "Bu sitede kapat" } else { "Bu sitede aç" };
                items.push(option(label.into(), Message::SetBlocking(site, !on)));
            } else {
                items.push(option("Ayarları aç".into(), Message::OpenSettings));
            }
            "Reklam ve izleyici engelleme"
        }
    };

    let close = button(icon(icons::x(), 18.0, Color::WHITE)).padding(6).on_press(Message::ClosePanel).style(btn_style(None));
    container(
        column![
            row![text(title).size(19).font(SEMIBOLD), space::horizontal(), close].align_y(Alignment::Center),
            Space::new().height(14),
            column(items).spacing(2),
        ]
        .width(352),
    )
    .padding(24)
    .style(|_| container::Style {
        background: Some(Background::Color(theme::PANEL_BG)),
        border: Border { radius: 20.0.into(), width: 1.0, color: theme::PANEL_BORDER },
        text_color: Some(Color::WHITE),
        ..Default::default()
    })
    .into()
}
