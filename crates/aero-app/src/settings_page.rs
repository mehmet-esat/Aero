//! `aero://settings`, drawn by the shell so that it costs no renderer process.

use crate::app::{Aero, Message, Panel};
use crate::permissions;
use crate::settings::{MEMORY_CHOICES, SLEEP_CHOICES, SearchEngine, TabLayout};
use crate::theme;
use crate::view::{El, SEMIBOLD, btn_style, note};
use iced::widget::{button, column, container, row, scrollable, text};
use iced::{Alignment, Background, Border, Color, Length, Padding};

pub fn view(s: &Aero) -> El<'_> {
    let st = &s.settings;
    let on_off = |on: bool, msg: fn(bool) -> Message| chips([("Açık", on, msg(true)), ("Kapalı", !on, msg(false))]);

    let search = SearchEngine::ALL.map(|e| (e.name(), st.search == e, Message::SetSearch(e)));
    let sleep = SLEEP_CHOICES.map(|m| {
        let label = if m == 0 { "Kapalı".to_string() } else { format!("{m} dk") };
        (label, st.sleep_minutes == m, Message::SetSleepMinutes(m))
    });
    let memory = MEMORY_CHOICES.map(|mb| {
        let label = if mb == 0 { "Sınırsız".to_string() } else { format!("{mb} MB") };
        (label, st.memory_mb == mb, Message::SetMemoryLimit(mb))
    });
    let layout = [("Üstte", TabLayout::Top), ("Solda", TabLayout::Left)]
        .map(|(label, l)| (label, st.tab_layout == l, Message::SetLayout(l)));

    let off_sites = s.filter.off_sites();
    let mut blocking = column![item(
        "Reklam ve izleyicileri engelle",
        "Açık sayfalar yenilenince uygulanır.",
        on_off(st.adblock, Message::SetAdblock),
    )]
    .spacing(12);
    if !off_sites.is_empty() {
        blocking = blocking.push(note("Şu sitelerde engelleme kapalı:"));
        for site in off_sites {
            let back = Message::SetBlocking(site.clone(), true);
            blocking = blocking.push(entry(site, None, "Yeniden aç", back));
        }
    }

    let mut asked = column![].spacing(12);
    if s.permissions.saved.is_empty() {
        asked = asked.push(note("Hiçbir site için kayıtlı karar yok. Siteler izin istediğinde sorulur."));
    }
    for (kind, origin, yes) in &s.permissions.saved {
        let state = if *yes { ("İzin verildi", theme::accent()) } else { ("Engellendi", theme::DENIED_TEXT) };
        let label = format!("{origin}  ·  {}", permissions::label(*kind));
        asked = asked.push(entry(label, Some(state), "Sil", Message::ForgetPermission(*kind, origin.clone())));
    }

    let clear = if s.clear_asked { "Emin misin? Sil" } else { "Geçmişi temizle" };
    let page = column![
        text("Ayarlar").size(28).font(SEMIBOLD),
        section("Genel", column![
            item("Arama motoru", "Adres çubuğuna yazılan aramalar buraya gider.", chips(search)),
            item("Açılışta son sekmeleri aç", "Kapalıyken Aero yeni sekmeyle başlar.", on_off(st.restore_session, Message::SetRestore)),
            item(
                "Varsayılan tarayıcı",
                "Bağlantıların Aero'da açılması için Windows ayarlarında Aero'yu seç.",
                chips([("Windows ayarlarını aç", false, Message::ChooseDefaultBrowser)]),
            ),
        ].spacing(18)),
        section("Görünüm", column![
            item(
                "Ana sayfa ve renkler",
                "Duvar kâğıdı, renk teması ve ana sayfada görünenler.",
                chips([("Kişiselleştir", false, Message::TogglePanel(Panel::Personalize))]),
            ),
            item("Sekme çubuğu", "", chips(layout)),
            item("Saat", "Sekmeler üstteyken sağ köşede durur.", on_off(st.clock, Message::SetClock)),
        ].spacing(18)),
        section("Bellek", column![
            item("Kullanılmayan sekmeyi uyut", "Uyuyan sekme bellek harcamaz, tıklayınca yeniden yüklenir.", chips(sleep)),
            item("Bellek sınırı", "Aşılınca en uzun süredir bakılmayan sekme daha erken uyur.", chips(memory)),
        ].spacing(18)),
        section("Engelleme", blocking),
        section("Site izinleri", asked),
        section("Gizlilik", item(
            "Ziyaret geçmişi",
            "Adres önerileri de sıfırlanır. Çerezler ve yer imleri kalır.",
            chips([(clear, s.clear_asked, Message::ClearHistory)]),
        )),
        note(format!("Aero {} · Chromium {}", env!("CARGO_PKG_VERSION"), aero_engine::CHROMIUM)),
    ]
    .spacing(18)
    .max_width(760);

    scrollable(container(page).center_x(Length::Fill).padding(Padding { top: 34.0, right: 30.0, bottom: 40.0, left: 30.0 }))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn section<'a>(title: &'a str, content: impl Into<El<'a>>) -> El<'a> {
    container(column![text(title).size(16).font(SEMIBOLD), content.into()].spacing(16))
        .width(Length::Fill)
        .padding(20)
        .style(|_| container::Style {
            background: Some(Background::Color(theme::suggest_bg())),
            border: Border { radius: 16.0.into(), width: 1.0, color: theme::HAIRLINE },
            ..Default::default()
        })
        .into()
}

/// A setting: what it does on the left, the choices on the right.
fn item<'a>(title: &'a str, about: &'a str, choices: El<'a>) -> El<'a> {
    let mut left = column![text(title).size(14)].spacing(3);
    if !about.is_empty() {
        left = left.push(note(about));
    }
    row![container(left).width(Length::Fill), choices].spacing(16).align_y(Alignment::Center).into()
}

/// A stored entry with one button that removes it.
fn entry<'a>(label: String, state: Option<(&'a str, Color)>, action: &'a str, on: Message) -> El<'a> {
    let state = state.map(|(t, c)| text(t).size(12).color(c));
    row![
        container(text(label).size(13).wrapping(text::Wrapping::None)).clip(true).width(Length::Fill),
        state,
        chip(action, false, on),
    ]
    .spacing(14)
    .align_y(Alignment::Center)
    .into()
}

pub fn chips<'a, T: text::IntoFragment<'a>>(all: impl IntoIterator<Item = (T, bool, Message)>) -> El<'a> {
    row(all.into_iter().map(|(label, on, msg)| chip(label, on, msg))).spacing(6).into()
}

fn chip<'a>(label: impl text::IntoFragment<'a>, on: bool, msg: Message) -> El<'a> {
    if !on {
        return button(text(label).size(13))
            .padding([7, 12])
            .on_press(msg)
            .style(|t, status| button::Style {
                border: Border { radius: theme::BTN_RADIUS.into(), width: 1.0, color: theme::PANEL_BORDER },
                ..btn_style(None)(t, status)
            })
            .into();
    }
    button(text(label).size(13).color(theme::go_text())).padding([7, 12]).on_press(msg).style(btn_style(Some(theme::go_bg()))).into()
}
