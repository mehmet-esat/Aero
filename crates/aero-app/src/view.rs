//! Draws the window from `docs/design/Rota-v2.html` (and the v3 left rail).

use crate::app::{ADDRESS_ID, Aero, Message, NEWTAB_SEARCH_ID, Panel};
use crate::settings::TabLayout;
use crate::{icons, theme};
use aero_core::tabs::{Tab, TabState};
use iced::widget::svg::Handle;
use iced::widget::{
    Space, button, column, container, hover, image, mouse_area, opaque, row, space, stack, svg, text, text_input,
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
    match s.panel {
        None => body,
        Some(p) => stack![body, modal(panel(s, p))].into(),
    }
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

fn tab_icon(t: &Tab) -> Handle {
    match t.state {
        TabState::NewTab => icons::home(),
        TabState::Sleeping => icons::moon(),
        TabState::Live => icons::globe(),
    }
}

// ---------- tab strip (top layout) ----------

fn tab_strip(s: &Aero) -> El<'_> {
    let active = s.active_id();
    let tab_w = (s.size.width * 0.15).clamp(theme::TAB_MIN_W, theme::TAB_MAX_W);
    let tabs = s.tabs.iter().map(|t| {
        let on = Some(t.id) == active;
        let color = if on { theme::TAB_TEXT_ACTIVE } else { theme::TAB_TEXT };
        let label = row![
            icon(tab_icon(t), 16.0, color),
            text(tab_title(t)).size(13).color(color).wrapping(text::Wrapping::None),
        ]
        .spacing(11)
        .align_y(Alignment::Center);
        let base = button(
            container(label)
                .clip(true)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(Alignment::Center)
                .padding(Padding { right: 26.0, ..Padding::ZERO }),
        )
            .on_press(Message::Activate(t.id))
            .padding([0, 11])
            .height(theme::TAB_H)
            .width(tab_w)
            .style(move |_, status| button::Style {
                background: Some(Background::Color(if on {
                    theme::TAB_ACTIVE_BG
                } else if matches!(status, button::Status::Hovered) {
                    Color { a: 0.035, ..Color::WHITE }
                } else {
                    Color::TRANSPARENT
                })),
                text_color: color,
                border: Border { radius: theme::TAB_RADIUS.into(), ..Border::default() },
                shadow: Shadow::default(),
                snap: true,
            });
        let close = container(
            button(icon(icons::x(), 14.0, color)).padding(6).on_press(Message::CloseTab(t.id)).style(btn_style(None)),
        )
        .width(tab_w)
        .height(theme::TAB_H)
        .align_x(Alignment::End)
        .align_y(Alignment::Center)
        .padding(Padding { right: 4.0, ..Padding::ZERO });
        // The close button shows on the active tab and on hover, as in the design.
        if on { stack![base, close].into() } else { hover(base, close) }
    });

    let brand = container(svg(icons::logo()).width(24).height(24)).padding(Padding { left: 6.0, right: 14.0, ..Padding::ZERO });
    container(
        row![
            brand,
            row(tabs).spacing(3),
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
        let color = if on { theme::TAB_TEXT_ACTIVE } else { theme::TAB_TEXT };
        button(container(icon(tab_icon(t), 16.0, color)).center(Length::Fill))
            .on_press(Message::Activate(t.id))
            .width(theme::RAIL_TAB)
            .height(theme::RAIL_TAB)
            .padding(0)
            .style(btn_style(on.then_some(theme::TAB_ACTIVE_BG)))
            .into()
    });
    container(
        column![
            container(svg(icons::logo()).width(24).height(24)).padding(Padding { bottom: 15.0, ..Padding::ZERO }),
            column(tabs).spacing(8).align_x(Alignment::Center),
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
            icon_btn(icons::shield(), None),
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

fn new_tab_page(s: &Aero) -> El<'_> {
    let bg = image(image::Handle::from_bytes(&include_bytes!("../assets/newtab-orbit.jpg")[..]))
        .content_fit(ContentFit::Fill)
        .width(Length::Fill)
        .height(Length::Fill)
        .border_radius(theme::PAGE_RADIUS - 1.0);

    let word = row![
        svg(icons::logo()).width(61).height(61),
        // Drawn lettering (assets/logo/aero-word.svg), viewBox 177.8 x 44.
        svg(icons::wordmark()).width(202).height(50),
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
        shadow: Shadow { color: Color { a: 0.4, ..Color::BLACK }, offset: iced::Vector::new(0.0, 8.0), blur_radius: 50.0 },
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

fn panel(s: &Aero, p: Panel) -> El<'_> {
    let title = match p {
        Panel::Menu => "Menü",
        Panel::Personalize => "Kişiselleştir",
    };
    let tick = |l: TabLayout| if s.settings.tab_layout == l { "✓  " } else { "" };
    let mut items: Vec<El> = Vec::new();
    if p == Panel::Personalize {
        items.push(option("✓  Yörünge".into(), Message::ClosePanel));
    }
    items.push(
        text("Sekme çubuğu").size(12).color(theme::PLACEHOLDER).into(),
    );
    items.push(option(format!("{}Üstte", tick(TabLayout::Top)), Message::SetLayout(TabLayout::Top)));
    items.push(option(format!("{}Solda", tick(TabLayout::Left)), Message::SetLayout(TabLayout::Left)));
    if p == Panel::Menu {
        items.push(option("Yeni sekme   (Ctrl+T)".into(), Message::NewTab));
    }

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
