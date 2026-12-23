//! The first start: a few questions over the whole window, each of which can be
//! left alone. What is chosen here takes effect at once, so the picture behind
//! the card is the one the new-tab page will have. Everything on it can be
//! changed in the settings later.

use crate::anim::{Steps, appear, button, part, smooth};
use crate::app::{Aero, Message};
use crate::frame::Part;
use crate::settings::{SearchEngine, TabLayout};
use crate::settings_page::{chips, item};
use crate::view::{El, SEMIBOLD, action, btn_style, icon, note, window_buttons};
use crate::{home, icons, theme};
use iced::widget::{Space, column, container, row, scrollable, space, stack, svg, text};
use iced::{Alignment, Background, Border, Color, Length, Padding};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Welcome,
    Import,
    Look,
    Tabs,
    Search,
    Ready,
}

/// Without another browser there is nothing to import.
pub fn steps(s: &Aero) -> Vec<Step> {
    let all = [Step::Welcome, Step::Import, Step::Look, Step::Tabs, Step::Search, Step::Ready];
    all.into_iter().filter(|step| *step != Step::Import || !s.others.is_empty()).collect()
}

const CARD: (f32, f32) = (760.0, 560.0);
const PAD: f32 = 36.0;

pub fn view(s: &Aero, at: usize) -> El<'_> {
    let steps = steps(s);
    let at = at.min(steps.len() - 1);
    let step = steps[at];
    // While choosing a picture, it is to be seen.
    let dark = if step == Step::Look { 0.18 } else { 0.42 };
    let shade = Color { a: dark, ..theme::page_bg() };
    let shade = home::wash(0.0, [(0.0, shade), (1.0, shade)], 0.0);

    let top = row![
        part(s.hwnd, Part::Logo, Space::new()),
        part(s.hwnd, Part::Beside, Space::new().width(Length::Fill).height(theme::STRIP_H)),
        window_buttons(s, theme::STRIP_H),
    ];
    let size = (CARD.0.min(s.size.width - 40.0), CARD.1.min(s.size.height - theme::STRIP_H - 40.0));
    let card = container(card(s, step, at, steps.len())).width(size.0).height(size.1).style(|_| container::Style {
        background: Some(Background::Color(Color { a: 0.93, ..theme::window_bg() })),
        border: Border { radius: 26.0.into(), width: 1.0, color: theme::PANEL_BORDER },
        text_color: Some(Color::WHITE),
        ..Default::default()
    });
    let card = appear("setup", (0.0, 34.0), 900, card);
    let middle = container(card).center(Length::Fill).padding(Padding { bottom: theme::STRIP_H * 0.6, ..Padding::ZERO });
    stack![home::backdrop(s, 0.0), shade, column![top, middle]].into()
}

fn card(s: &Aero, step: Step, at: usize, count: usize) -> El<'_> {
    let content = match step {
        Step::Welcome => return welcome(at, count),
        Step::Import => import(s),
        Step::Look => look(s),
        Step::Tabs => tabs(s),
        Step::Search => search(s),
        Step::Ready => ready(s),
    };
    let (title, about) = match step {
        Step::Import => ("Kaldığın yerden devam et", "Yer imlerin, geçmişin ve eklentilerin öteki tarayıcından kopyalanır. Orada hiçbir şey değişmez."),
        Step::Look => ("Görünüm", "Yeni sekmenin duvar kâğıdını ve Aero'nun rengini seç."),
        Step::Tabs => ("Sekmeler nerede dursun?", "Çok sekme açıyorsan soldaki sütun daha rahat."),
        Step::Search => ("Arama ve gizlilik", "Adres çubuğuna yazdıkların seçtiğin arama motoruna gider."),
        _ => ("Hazırsın", "Seçtiklerin kaydedildi. Hepsini sonradan Ayarlar'dan değiştirebilirsin."),
    };
    let head = column![text(title).size(27).font(SEMIBOLD), text(about).size(14).color(theme::MUTED_TEXT)].spacing(8);
    let content = column![head, content].spacing(24).width(Length::Fill);
    let content = smooth(scrollable(content).direction(scrollable::Direction::Vertical(scrollable::Scrollbar::hidden())).height(Length::Fill));
    // What comes next is on the right.
    let content = appear(("step", at), (44.0, 0.0), 620, content);
    let last = at + 1 == count;
    let restart = last && s.extensions.restart_due();
    let next = match () {
        _ if restart => "Bitir ve yeniden başlat",
        _ if last => "Taramaya başla",
        _ => "Devam",
    };
    column![container(content).height(Length::Fill), foot(at, count, next)].spacing(20).padding(PAD).into()
}

/// Back, how far one is, and on.
fn foot<'a>(at: usize, count: usize, next: &'a str) -> El<'a> {
    let side = |e, x| container(e).width(Length::Fill).align_x(x);
    let back = button(text("Geri").size(14).color(theme::TAB_TEXT)).padding([10, 16]).on_press(Message::SetupStep(at.max(1) - 1)).style(btn_style(None));
    let dots = Steps { count, at, color: theme::accent() };
    row![side(El::from(back), Alignment::Start), El::from(dots), side(main_button(next, Message::SetupNext), Alignment::End)]
        .align_y(Alignment::Center)
        .into()
}

fn main_button<'a>(label: &'a str, on: Message) -> El<'a> {
    button(text(label).size(14).font(SEMIBOLD).color(theme::go_text()))
        .padding([11, 24])
        .on_press(on)
        .style(|t, status| button::Style {
            border: Border { radius: 20.0.into(), ..Border::default() },
            ..btn_style(Some(theme::go_bg()))(t, status)
        })
        .into()
}

fn welcome<'a>(at: usize, count: usize) -> El<'a> {
    let come = |n: u64, e: El<'a>| appear(("welcome", n), (0.0, 22.0), 900, e).after(120 + n * 90);
    let skip = button(text("Kurulumu atla").size(13).color(theme::TAB_TEXT)).padding([9, 14]).on_press(Message::SetupDone).style(btn_style(None));
    let words = column![
        text("Aero'ya hoş geldin").size(38).font(SEMIBOLD),
        text("Birkaç seçimle sana göre kuralım. Bir dakika sürer, istediğin adımı geçebilirsin.").size(15).color(theme::MUTED_TEXT),
    ]
    .spacing(14)
    .align_x(Alignment::Center);
    let middle = column![
        come(0, svg(icons::logo()).width(92).height(92).into()),
        come(1, words.into()),
        come(2, column![main_button("Başlayalım", Message::SetupNext), skip].spacing(10).align_x(Alignment::Center).into()),
    ]
    .spacing(34)
    .align_x(Alignment::Center);
    let promise = note("Hesap açman gerekmez. Geçmişin, yer imlerin ve parolaların yalnızca bu bilgisayarda durur.");
    column![
        container(middle).center(Length::Fill),
        promise,
        Space::new().height(16),
        El::from(Steps { count, at, color: theme::accent() }),
    ]
    .align_x(Alignment::Center)
    .padding(PAD)
    .into()
}

/// A line with a frame of its own.
fn boxed<'a>(content: impl Into<El<'a>>) -> El<'a> {
    container(content)
        .width(Length::Fill)
        .padding([12, 16])
        .style(|_| container::Style {
            background: Some(Background::Color(Color { a: 0.045, ..Color::WHITE })),
            border: Border { radius: 14.0.into(), width: 1.0, color: theme::HAIRLINE },
            ..Default::default()
        })
        .into()
}

fn import(s: &Aero) -> El<'_> {
    let reading = matches!(&s.imported, Some(Ok(how)) if how.ends_with("okunuyor..."));
    let rows = s.others.iter().map(|o| {
        let take = (!reading).then(|| action("Aktar", true, Message::Import(o.clone())));
        let line = row![
            icon(icons::globe(), 20.0, theme::accent()),
            container(text(&o.name).size(15)).width(Length::Fill),
            take.unwrap_or_else(|| container(note("Bekle...")).padding([7, 12]).into()),
        ];
        boxed(line.spacing(14).align_y(Alignment::Center))
    });
    let said = match &s.imported {
        Some(Ok(how)) => text(how).size(13).color(theme::accent()),
        Some(Err(why)) => text(why).size(13).color(theme::DENIED_TEXT),
        None => text("Parolalar aktarılmaz; Ayarlar'daki parola sayfası onları dosyadan alabilir.").size(12).color(theme::PLACEHOLDER),
    };
    column(rows).spacing(10).push(Space::new().height(4)).push(said).into()
}

fn look(s: &Aero) -> El<'_> {
    let colors = row![home::colors(s), space::horizontal(), home::own_color(s)].align_y(Alignment::Center);
    column![home::pictures(s), colors].spacing(22).into()
}

fn tabs(s: &Aero) -> El<'_> {
    let one = |layout: TabLayout, name: &'static str, about: &'static str| {
        let on = s.settings.tab_layout == layout;
        let label = column![text(name).size(16).font(SEMIBOLD).color(if on { theme::accent() } else { Color::WHITE }), note(about)].spacing(4);
        button(column![sketch(layout), label].spacing(16))
            .width(Length::Fill)
            .padding(16)
            .on_press(Message::SetLayout(layout))
            .style(move |_, status| {
                let over = matches!(status, button::Status::Hovered | button::Status::Pressed);
                let color = if on { theme::accent() } else { theme::HAIRLINE };
                button::Style {
                    background: Some(Background::Color(Color { a: if over || on { 0.08 } else { 0.035 }, ..Color::WHITE })),
                    border: Border { radius: 18.0.into(), width: 2.0, color },
                    text_color: Color::WHITE,
                    ..Default::default()
                }
            })
    };
    row![
        one(TabLayout::Top, "Üstte", "Alışılmış yer. Sekme adları görünür."),
        one(TabLayout::Left, "Solda", "Yalnızca simgeler. Sayfaya daha çok yer kalır."),
    ]
    .spacing(16)
    .into()
}

/// A small window with its tabs where they would be.
fn sketch<'a>(layout: TabLayout) -> El<'a> {
    let part = |w: Length, h: Length, radius: f32, color: Color| -> El<'a> {
        container(Space::new())
            .width(w)
            .height(h)
            .style(move |_| container::Style {
                background: Some(Background::Color(color)),
                border: Border { radius: radius.into(), ..Border::default() },
                ..Default::default()
            })
            .into()
    };
    let grey = |a| Color { a, ..Color::WHITE };
    let (fill, px) = (Length::Fill, Length::Fixed);
    let address = || part(fill, px(14.0), 7.0, grey(0.1));
    let page = || part(fill, fill, 8.0, grey(0.07));
    let inside: El = match layout {
        TabLayout::Top => column![
            row![
                part(px(64.0), px(16.0), 5.0, theme::accent()),
                part(px(64.0), px(16.0), 5.0, grey(0.14)),
                part(px(64.0), px(16.0), 5.0, grey(0.14)),
            ]
            .spacing(5),
            address(),
            page(),
        ]
        .spacing(7)
        .into(),
        TabLayout::Left => row![
            column![
                part(px(20.0), px(20.0), 6.0, theme::accent()),
                part(px(20.0), px(20.0), 6.0, grey(0.14)),
                part(px(20.0), px(20.0), 6.0, grey(0.14)),
                part(px(20.0), px(20.0), 6.0, grey(0.14)),
            ]
            .spacing(6),
            column![address(), page()].spacing(7),
        ]
        .spacing(9)
        .into(),
    };
    container(inside)
        .width(Length::Fill)
        .height(170)
        .padding(10)
        .style(|_| container::Style {
            background: Some(Background::Color(theme::window_bg())),
            border: Border { radius: 12.0.into(), width: 1.0, color: theme::PANEL_BORDER },
            ..Default::default()
        })
        .into()
}

fn search(s: &Aero) -> El<'_> {
    let st = &s.settings;
    let on_off = |on: bool, msg: fn(bool) -> Message| chips([("Açık", on, msg(true)), ("Kapalı", !on, msg(false))]);
    let engines = SearchEngine::ALL.map(|e| (e.name(), st.search == e, Message::SetSearch(e)));
    column![
        boxed(item("Arama motoru", "", chips(engines))),
        boxed(item("Reklam ve izleyicileri engelle", "Sayfalar daha hızlı açılır, daha az bellek harcar.", on_off(st.adblock, Message::SetAdblock))),
        boxed(item("Açılışta son sekmeleri aç", "Kapalıyken Aero yeni sekmeyle başlar.", on_off(st.restore_session, Message::SetRestore))),
    ]
    .spacing(10)
    .into()
}

fn ready(s: &Aero) -> El<'_> {
    let key = |name: &'static str| {
        container(text(name).size(12).font(SEMIBOLD)).padding([4, 9]).style(|_| container::Style {
            background: Some(Background::Color(Color { a: 0.1, ..Color::WHITE })),
            border: Border { radius: 7.0.into(), ..Border::default() },
            ..Default::default()
        })
    };
    let line = |keys: &'static str, what: &'static str| {
        row![container(key(keys)).width(130), text(what).size(14).color(theme::MUTED_TEXT)].align_y(Alignment::Center)
    };
    let keys = column![
        line("Ctrl + T", "Yeni sekme"),
        line("Ctrl + Shift + T", "Kapattığın sekmeyi geri aç"),
        line("Ctrl + L", "Adres çubuğuna git"),
        line("Ctrl + Shift + N", "Gizli pencere"),
    ]
    .spacing(10);
    column![
        boxed(item(
            "Varsayılan tarayıcı",
            "Öteki programlardaki bağlantılar Aero'da açılsın. Açılan Windows sayfasında Aero'yu seç.",
            chips([("Varsayılan yap", false, Message::ChooseDefaultBrowser)]),
        )),
        s.extensions.restart_due().then(|| note("Aktarılan eklentilerin çalışması için Aero bir kez yeniden başlayacak.")),
        text("İşine yarayacak kısayollar").size(15).font(SEMIBOLD),
        keys,
    ]
    .spacing(18)
    .into()
}
