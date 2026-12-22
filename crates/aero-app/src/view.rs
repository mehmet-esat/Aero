//! Draws the window from `docs/design/Rota-v2.html` (and the v3 left rail).

use crate::app::{ADDRESS_ID, Aero, Message, NEWTAB_SEARCH_ID, Panel};
use crate::settings::{MEMORY_CHOICES, SLEEP_CHOICES, TabLayout, next_choice};
use crate::{icons, theme};
use aero_core::tabs::{Tab, TabState};
use iced::widget::svg::Handle;
use iced::widget::{
    Space, button, column, container, hover, image, mouse_area, opaque, row, scrollable, space, stack, svg, text, text_input,
};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Font, Length, Padding, Shadow, font};

type El<'a> = Element<'a, Message>;

const SEMIBOLD: Font = Font { weight: font::Weight::Semibold, ..Font::with_name("Segoe UI") };

pub fn view(s: &Aero) -> El<'_> {
    let page = page_area(s);
    let body: El = match s.settings.tab_layout {
        TabLayout::Top => column![tab_strip(s), nav_bar(s), page].into(),
        TabLayout::Left => row![rail(s), column![nav_bar(s), page]].into(),
    };
    let over = match s.panel {
        Some(p) => Some(modal(panel(s, p))),
        None => suggestions(s),
    };
    // Always a stack: a different root widget would reset the state of every
    // widget below it, and the address field would lose the keyboard mid-word.
    stack![body].push(over).into()
}

// ---------- small building blocks ----------

fn icon<'a>(h: Handle, size: f32, color: Color) -> El<'a> {
    svg(h)
        .width(size)
        .height(size)
        .style(move |_, _| svg::Style { color: Some(color) })
        .into()
}

fn btn_style(active_bg: Option<Color>) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => Some(theme::HOVER),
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

fn tab_title(t: &Tab) -> String {
    if t.state == TabState::NewTab {
        "Yeni sekme".into()
    } else if !t.title.is_empty() {
        t.title.clone()
    } else {
        t.url.clone()
    }
}

fn tab_color(t: &Tab, active: bool) -> Color {
    match t.state {
        _ if active => theme::TAB_TEXT_ACTIVE,
        TabState::Sleeping => Color { a: 0.55, ..theme::TAB_TEXT },
        _ => theme::TAB_TEXT,
    }
}

fn tab_icon(t: &Tab) -> Handle {
    match t.state {
        TabState::NewTab => icons::home(),
        TabState::Sleeping => icons::moon(),
        TabState::Live => icons::globe(),
    }
}

// ---------- tab strip (top layout) ----------

/// Tabs shrink together once they no longer fit side by side.
fn tab_width(s: &Aero) -> f32 {
    let pinned = s.tabs.iter().filter(|t| t.pinned).count() as f32;
    let others = (s.tabs.len() as f32 - pinned).max(1.0);
    let room = s.size.width - theme::STRIP_OTHER_W - pinned * (theme::TAB_PINNED_W + theme::TAB_GAP);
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

fn tab_strip(s: &Aero) -> El<'_> {
    let active = s.active_id();
    let tab_w = tab_width(s);
    let tabs = s.tabs.iter().map(|t| {
        let on = Some(t.id) == active;
        let color = tab_color(t, on);
        let bg = tab_bg(if on { theme::TAB_ACTIVE_BG } else { Color::TRANSPARENT });
        let hover_bg = tab_bg(if on { Color::TRANSPARENT } else { Color { a: 0.035, ..Color::WHITE } });
        if t.pinned || tab_w < theme::TAB_ICON_ONLY_W {
            let w = if t.pinned { theme::TAB_PINNED_W } else { tab_w };
            let base = container(icon(tab_icon(t), 16.0, color)).center_x(w).center_y(theme::TAB_H).style(bg);
            let over = container(Space::new()).width(w).height(theme::TAB_H).style(hover_bg);
            return hover(tab_mouse(t, base), over);
        }
        let label = row![
            icon(tab_icon(t), 16.0, color),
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
        if on { stack![tab_mouse(t, base), close].into() } else { hover(tab_mouse(t, base), close) }
    });

    let brand = container(svg(icons::logo()).width(24).height(24)).padding(Padding { left: 6.0, right: 14.0, ..Padding::ZERO });
    container(
        row![
            brand,
            row(tabs).spacing(theme::TAB_GAP),
            icon_btn(icons::plus(), Some(Message::NewTab)),
            space::horizontal(),
            text(&s.clock).size(13).color(theme::CLOCK_TEXT),
            Space::new().width(10),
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
        let tile = |bg| container(icon(tab_icon(t), 16.0, color)).center(theme::RAIL_TAB).style(tab_bg(bg));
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
    let live = s.tabs.active().is_some_and(|t| t.state != TabState::NewTab);
    let address = container(
        row![
            icon(icons::search(), theme::ICON, theme::NAV_TEXT),
            text_input("Ara veya adres gir", &s.address)
                .id(ADDRESS_ID)
                .on_input(Message::AddressInput)
                .on_submit(Message::AddressSubmit)
                .size(13)
                .padding([8, 0])
                .style(|_, _| text_input::Style {
                    background: Background::Color(Color::TRANSPARENT),
                    border: Border::default(),
                    icon: theme::NAV_TEXT,
                    placeholder: theme::PLACEHOLDER,
                    value: Color::WHITE,
                    selection: Color { a: 0.35, ..theme::ACCENT },
                }),
            icon_btn(icons::star(), None),
        ]
        .spacing(9)
        .align_y(Alignment::Center),
    )
    .padding(Padding { top: 0.0, right: 9.0, bottom: 0.0, left: 15.0 })
    .style(|_| container::Style {
        background: Some(Background::Color(theme::ADDR_BG)),
        border: Border { radius: theme::ADDR_RADIUS.into(), width: 1.0, color: theme::ADDR_BORDER },
        ..Default::default()
    });

    let reload = if v.loading { icons::x() } else { icons::refresh() };
    let avatar = container(text("ME").size(11).font(SEMIBOLD).color(theme::AVATAR_TEXT))
        .center(28)
        .style(|_| container::Style {
            background: Some(Background::Color(theme::AVATAR_BG)),
            border: Border { radius: 14.0.into(), ..Border::default() },
            ..Default::default()
        });

    container(
        row![
            icon_btn(icons::back(), (live && v.can_back).then_some(Message::Back)),
            icon_btn(icons::next(), (live && v.can_forward).then_some(Message::Forward)),
            icon_btn(reload, live.then_some(Message::ReloadOrStop)),
            container(address).padding([0, 9]).width(Length::Fill),
            shield(s),
            icon_btn(icons::dots(), Some(Message::TogglePanel(Panel::Menu))),
            icon_btn(icons::down(), None),
            container(avatar).padding([0, 7]),
        ]
        .spacing(2)
        .align_y(Alignment::Center),
    )
    .padding([0, 5])
    .height(theme::NAV_H)
    .center_y(theme::NAV_H)
    .into()
}

/// Content blocking on this site, with the number of blocked requests.
fn shield(s: &Aero) -> El<'_> {
    let Some(site) = s.active_site() else { return icon_btn(icons::shield(), None) };
    let count = s.active_view().blocked;
    let btn = icon_btn(icons::shield(), Some(Message::TogglePanel(Panel::Site)));
    if !s.filter.is_on(&site) || count == 0 {
        return btn;
    }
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

// ---------- page area ----------

fn page_area(s: &Aero) -> El<'_> {
    let tab = s.tabs.active();
    let error = s.active_id().and_then(|id| s.views.get(&id)).and_then(|v| v.error.clone());
    let inner: El = match (tab.map(|t| t.state), error) {
        (Some(TabState::NewTab), _) | (None, _) => new_tab_page(s),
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
static BACKDROP: std::sync::LazyLock<image::Handle> =
    std::sync::LazyLock::new(|| image::Handle::from_bytes(&include_bytes!("../assets/newtab-orbit.jpg")[..]));

fn new_tab_page(s: &Aero) -> El<'_> {
    let bg = image(BACKDROP.clone())
        .content_fit(ContentFit::Fill)
        .width(Length::Fill)
        .height(Length::Fill)
        .border_radius(theme::PAGE_RADIUS - 1.0);

    let word = row![
        svg(icons::logo()).width(61).height(61),
        // Drawn lettering (assets/logo/aero-word.svg), viewBox 194.0 x 44.
        svg(icons::wordmark()).width(203).height(46),
    ]
    .spacing(18)
    .align_y(Alignment::Center);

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
    let search = container(
        row![
            icon(icons::search(), 18.0, theme::NAV_TEXT),
            text_input("Web’de ara veya adres gir", &s.newtab_query)
                .id(NEWTAB_SEARCH_ID)
                .on_input(Message::NewTabInput)
                .on_submit(Message::NewTabSubmit)
                .size(16)
                .padding([6, 0])
                .style(|_, _| text_input::Style {
                    background: Background::Color(Color::TRANSPARENT),
                    border: Border::default(),
                    icon: theme::NAV_TEXT,
                    placeholder: theme::SEARCH_PLACEHOLDER,
                    value: Color::WHITE,
                    selection: Color { a: 0.35, ..theme::ACCENT },
                }),
            go,
        ]
        .spacing(14)
        .align_y(Alignment::Center),
    )
    .padding(Padding { top: 12.0, right: 14.0, bottom: 12.0, left: 22.0 })
    .max_width(630)
    .style(|_| container::Style {
        background: Some(Background::Color(theme::SEARCH_BG)),
        border: Border { radius: 22.0.into(), width: 1.0, color: theme::SEARCH_BORDER },
        // No shadow: the software renderer paints it outside the damaged area, so it piles up on every keystroke.
        ..Default::default()
    });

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

    let article = column![word, Space::new().height(32), search, Space::new().height(24), links]
        .align_x(Alignment::Center)
        .width(Length::Fill)
        .padding([0, 30]);
    let centered = column![
        Space::new().height(Length::FillPortion(4)),
        article,
        Space::new().height(Length::FillPortion(6)),
    ];

    let caption = container(
        row![icon(icons::moon(), 18.0, theme::CAPTION_TEXT), text("Yörünge").size(13).color(theme::CAPTION_TEXT)]
            .spacing(9)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Alignment::Start)
    .align_y(Alignment::End)
    .padding(Padding { bottom: 26.0, left: 24.0, ..Padding::ZERO });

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

    stack![bg, centered, caption, corner].into()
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

fn note<'a>(label: impl text::IntoFragment<'a>) -> El<'a> {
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

fn panel(s: &Aero, p: Panel) -> El<'_> {
    let mut items: Vec<El> = Vec::new();
    let title = match p {
        Panel::Menu => {
            items.extend(layout_options(s));
            items.push(option("Yeni sekme   (Ctrl+T)".into(), Message::NewTab));
            items.push(option("Kapatılan sekmeyi aç   (Ctrl+Shift+T)".into(), Message::ReopenTab));
            let asleep = s.tabs.iter().filter(|t| t.state == TabState::Sleeping).count();
            items.push(note(format!("Bellek: {} MB, uyuyan sekme: {asleep}", s.memory / (1024 * 1024))));
            let (min, mb) = (s.settings.sleep_minutes, s.settings.memory_mb);
            let sleep = if min == 0 { "kapalı".into() } else { format!("{min} dk sonra") };
            let limit = if mb == 0 { "yok".into() } else { format!("{mb} MB") };
            items.push(option(format!("Kullanılmayan sekmeyi uyut: {sleep}"), Message::SetSleepMinutes(next_choice(&SLEEP_CHOICES, min))));
            items.push(option(format!("Bellek sınırı: {limit}"), Message::SetMemoryLimit(next_choice(&MEMORY_CHOICES, mb))));
            "Menü"
        }
        Panel::Personalize => {
            items.push(option("✓  Yörünge".into(), Message::ClosePanel));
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
            items.push(note(if on {
                format!("{site}: bu sayfada {} istek engellendi.", s.active_view().blocked)
            } else {
                format!("{site}: engelleme bu sitede kapalı.")
            }));
            let label = if on { "Bu sitede kapat" } else { "Bu sitede aç" };
            items.push(option(label.into(), Message::SetBlocking(site, !on)));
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
