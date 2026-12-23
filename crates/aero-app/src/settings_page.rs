//! `aero://settings`, drawn by the shell so that it costs no renderer process.

use crate::anim::{button, smooth};
use crate::app::{Aero, Message, Panel};
use crate::permissions;
use crate::report;
use crate::settings::{MEMORY_CHOICES, SLEEP_CHOICES, SearchEngine, TabLayout};
use crate::theme;
use crate::translate::{Service, TARGETS};
use crate::update::{self, State as UpdateState};
use crate::view::{El, SEMIBOLD, btn_style, extension_icon, note, small_field};
use iced::widget::{column, container, row, scrollable, text, text_input};
use iced::{Alignment, Background, Border, Color, Length, Padding};

/// Chromium's own page for them.
pub const PASSWORDS_URL: &str = "chrome://password-manager/passwords";
/// Chromium's own: with a time range, and it knows all that sites can store.
pub const CLEAR_URL: &str = "chrome://settings/clearBrowserData";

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
    let guard = item(
        "Sahte ve zararlı sitelerde uyar",
        "Listeler günde iki kez yenilenir ve bu bilgisayarda aranır. Gezdiğin adresler hiçbir yere gönderilmez.",
        on_off(st.guard, Message::SetGuard),
    );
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
        s.private.then(|| note("Gizli pencerede yapılan değişiklikler pencere kapanınca unutulur.")),
        section("Genel", column![
            item("Arama motoru", "Adres çubuğuna yazılan aramalar buraya gider.", chips(search)),
            item("Açılışta son sekmeleri aç", "Kapalıyken Aero yeni sekmeyle başlar.", on_off(st.restore_session, Message::SetRestore)),
            item(
                "Varsayılan tarayıcı",
                "Bağlantıların Aero'da açılması için Windows ayarlarında Aero'yu seç.",
                chips([("Windows ayarlarını aç", false, Message::ChooseDefaultBrowser)]),
            ),
        ].spacing(18).push(import(s)).push((!s.private).then(|| item(
            "Kurulum sayfası",
            "İlk açılıştaki adımlar: aktarma, görünüm, sekmeler, arama.",
            chips([("Yeniden aç", false, Message::OpenSetup)]),
        )))),
        section("Görünüm", column![
            item(
                "Ana sayfa ve renkler",
                "Duvar kâğıdı, renk teması ve ana sayfada görünenler.",
                chips([("Kişiselleştir", false, Message::TogglePanel(Panel::Personalize))]),
            ),
            item("Sekme çubuğu", "", chips(layout)),
            item("Saat", "Sekmeler üstteyken sağ köşede durur.", on_off(st.clock, Message::SetClock)),
        ].spacing(18)),
        section("Çeviri", translation(s)),
        section("Bellek", column![
            item("Kullanılmayan sekmeyi uyut", "Uyuyan sekme bellek harcamaz, tıklayınca yeniden yüklenir.", chips(sleep)),
            item("Bellek sınırı", "Aşılınca en uzun süredir bakılmayan sekme daha erken uyur.", chips(memory)),
        ].spacing(18)),
        section("Engelleme", column![blocking, guard].spacing(12)),
        // A private window runs without them, and without the profile's passwords.
        (!s.private).then(|| section("Eklentiler", extensions(s))),
        section("Site izinleri", asked),
        (!s.private).then(|| section("Eşitleme", syncing(s))),
        (!s.private).then(|| section("Gizlilik", column![
            item(
                "Kayıtlı parolalar",
                "Sitelerde kaydettiğin parolaları gör, değiştir ya da sil.",
                chips([("Parolaları aç", false, Message::Open(PASSWORDS_URL.into()))]),
            ),
            item(
                "Çerezler ve site verileri",
                "Neyin, ne kadar geriye doğru silineceğini açılan sayfada seçersin. Çerezler silinince sitelerdeki oturumların kapanır.",
                chips([("Silinecekleri seç", false, Message::Open(CLEAR_URL.into()))]),
            ),
            item(
                "Ziyaret geçmişi",
                "Adres önerileri de sıfırlanır. Çerezler ve yer imleri kalır.",
                chips([(clear, s.clear_asked, Message::ClearHistory)]),
            ),
        ].spacing(18))),
        (!s.private && update::possible()).then(|| section("Güncelleme", updates(s))),
        section("Hakkında", about()),
    ]
    .spacing(18)
    .max_width(760);

    smooth(
        scrollable(container(page).center_x(Length::Fill).padding(Padding { top: 34.0, right: 30.0, bottom: 40.0, left: 30.0 }))
            .width(Length::Fill)
            .height(Length::Fill),
    )
}

fn about<'a>() -> El<'a> {
    let beside = |label, name| report::text_beside(name).map(|url| (label, false, Message::OpenOwn(url)));
    let privacy: Vec<_> = beside("Metni aç", "Gizlilik.html").into_iter().collect();
    let licenses: Vec<_> = [("Aero", "Lisanslar.html"), ("Chromium", "Chromium-CREDITS.html")]
        .into_iter()
        .filter_map(|(label, name)| beside(label, name))
        .collect();
    column![
        text(format!("Aero {} · Chromium {}", env!("CARGO_PKG_VERSION"), aero_engine::CHROMIUM)).size(14),
        item(
            "Sorun bildir",
            "GitHub’da bir form açılır, orada hesap gerekir. Yalnızca Aero ve Windows sürümü yazılı gelir; yazdıklarını herkes görebilir.",
            chips([("Formu aç", false, Message::OpenOwn(report::form()))]),
        ),
        item("Gizlilik", "Aero’nun neyi sakladığı ve nereye bağlandığı.", chips(privacy)),
        item("Lisanslar", "Aero’nun ve içindeki açık kaynak yazılımların lisansları.", chips(licenses)),
    ]
    .spacing(18)
    .into()
}

fn syncing(s: &Aero) -> El<'_> {
    let sync = &s.sync;
    let mut all = column![].spacing(14);
    if let (Some(place), None) = (&sync.place, &sync.chosen) {
        let when = match (&sync.last, sync.others()) {
            (None, _) => "Bakılıyor...".to_string(),
            (Some(at), 0) => format!("Son bakış {at}. Klasörde başka bilgisayar yok; ötekinde de aynı klasörü ve parolayı seç."),
            (Some(at), n) => format!("Son bakış {at}. Bu bilgisayarla birlikte {} bilgisayar.", n + 1),
        };
        let about = column![text("Yer imleri ve ayarlar eşitleniyor").size(14), note(place.folder.to_string_lossy().into_owned()), note(when)];
        let does = chips([("Şimdi bak", false, Message::SyncNow), ("Kapat", false, Message::SyncOff)]);
        all = all.push(row![container(about.spacing(3)).width(Length::Fill), does].spacing(16).align_y(Alignment::Center));
    } else {
        let folders = crate::sync::suggested().into_iter().map(|(name, dir)| (name, false, Message::SyncFolder(Some(dir))));
        all = all.push(item(
            "Öteki bilgisayarınla eşitle",
            "Yer imleri ve ayarlar seçtiğin klasöre şifreli yazılır, oradan alınır. Hesap ve sunucu yok; dosyaları OneDrive gibi bir program taşır.",
            chips(folders.chain([("Klasör seç", false, Message::SyncPick)])),
        ));
    }
    if let Some(chosen) = &sync.chosen {
        let ask = match (&chosen.first, chosen.joins) {
            _ if sync.busy => "Bekle...",
            (_, true) => "Öteki bilgisayarda belirlediğin parola, sonra Enter",
            (None, _) => "Bir parola belirle, sonra Enter",
            (Some(_), _) => "Aynı parolayı bir daha yaz, sonra Enter",
        };
        all = all.push(note(chosen.folder.to_string_lossy().into_owned()));
        let input = text_input(ask, &sync.input)
            .secure(true)
            .on_input(Message::SyncInput)
            .on_submit(Message::SyncPassword)
            .size(13)
            .padding([8, 14]);
        all = all.push(small_field(s, input));
        all = all.push(note("Dosyalar bu parola olmadan açılamaz. Unutursan geri getirilemez."));
    }
    if let Some(why) = &sync.error {
        all = all.push(text(why).size(12).color(theme::DENIED_TEXT));
    }
    all.into()
}

fn updates(s: &Aero) -> El<'_> {
    let look = || chips([("Şimdi bak", false, Message::LookForUpdate)]);
    let (title, about, choices) = match &s.update {
        UpdateState::Unknown => ("Yeni sürüm", "Aero açıkken birkaç saatte bir kendiliğinden bakılır.".to_string(), look()),
        UpdateState::Looking => ("Yeni sürüm", "Bakılıyor...".into(), row![].into()),
        UpdateState::Current => ("Yeni sürüm", "Daha yeni bir sürüm yok.".into(), look()),
        UpdateState::Found(u) => (
            "Yeni sürüm çıktı",
            format!("Aero {}. Önce indirilir, sonra Aero yeniden açılır ve sekmelerin geri gelir.", u.version),
            chips([("İndir ve kur", true, Message::InstallUpdate)]),
        ),
        UpdateState::Ready(u, _) => (
            "Yeni sürüm hazır",
            format!("Aero {} indirildi. Kurulunca Aero yeniden açılır, sekmelerin geri gelir.", u.version),
            chips([("Kur ve yeniden başlat", true, Message::InstallUpdate)]),
        ),
        UpdateState::Loading(u) => ("Yeni sürüm", format!("Aero {} indiriliyor...", u.version), row![].into()),
        UpdateState::Failed(why) => ("Yeni sürüm", why.clone(), look()),
    };
    let state = row![container(column![text(title).size(14), note(about)].spacing(3)).width(Length::Fill), choices];
    let auto = s.settings.auto_update;
    column![
        state.spacing(16).align_y(Alignment::Center),
        item(
            "Kendiliğinden indir",
            "Yeni sürüm arkada iner, hazır olunca haber verilir. Kapalıyken yalnızca haber verilir.",
            chips([("Açık", auto, Message::SetAutoUpdate(true)), ("Kapalı", !auto, Message::SetAutoUpdate(false))]),
        ),
    ]
    .spacing(18)
    .into()
}

/// Bookmarks, history and extensions of another browser, if there is one.
fn import(s: &Aero) -> Option<El<'_>> {
    if s.others.is_empty() {
        return None;
    }
    let from = s.others.iter().map(|o| (o.name.as_str(), false, Message::Import(o.clone())));
    let mut all = column![item(
        "Başka tarayıcıdan aktar",
        "Yer imleri, geçmiş ve eklentiler. Parolalar aktarılmaz, Gizlilik bölümündeki parola sayfası dosyadan alabilir.",
        row(from.map(|c| chips([c]))).spacing(6).wrap().into(),
    )]
    .spacing(8);
    match &s.imported {
        Some(Ok(how)) => all = all.push(text(how).size(12).color(theme::accent())),
        Some(Err(why)) => all = all.push(text(why).size(12).color(theme::DENIED_TEXT)),
        None => {}
    }
    Some(all.into())
}

fn extensions(s: &Aero) -> El<'_> {
    let mut all = column![item(
        "Eklenti ekle",
        "Mağazada bir eklentinin sayfasını açınca Aero ekleme düğmesini gösterir.",
        chips([
            ("Chrome Web Mağazası", false, Message::Open(crate::extensions::STORE.into())),
            ("Klasörden", false, Message::PickExtension),
        ]),
    )]
    .spacing(14);
    for e in &s.extensions.list {
        let name = column![
            text(&e.name).size(14).wrapping(text::Wrapping::None),
            note(format!("Sürüm {}{}", e.version, if e.from_store { "" } else { "  ·  klasörden" })),
        ]
        .spacing(2);
        let mut does = Vec::new();
        if e.options.is_some() && s.extensions.working().any(|w| w.id == e.id) {
            does.push(("Seçenekler", false, Message::ExtensionOptions(e.id.clone())));
        }
        does.push(("Açık", e.on, Message::SwitchExtension(e.id.clone(), true)));
        does.push(("Kapalı", !e.on, Message::SwitchExtension(e.id.clone(), false)));
        does.push(("Kaldır", false, Message::RemoveExtension(e.id.clone())));
        all = all.push(
            row![extension_icon(e, 28.0), container(name).clip(true).width(Length::Fill), chips(does)]
                .spacing(14)
                .align_y(Alignment::Center),
        );
    }
    if s.extensions.restart_due() {
        all = all.push(item(
            "Yeniden başlatma gerekiyor",
            "Değişiklikler Aero yeniden başlayınca geçerli olur. Sekmelerin geri açılır.",
            chips([("Yeniden başlat", true, Message::Restart)]),
        ));
    }
    all.into()
}

fn translation(s: &Aero) -> El<'_> {
    let st = &s.settings;
    let services = Service::ALL.map(|t| (t.name(), st.translator == t, Message::SetTranslator(t)));
    let targets = TARGETS.map(|(code, name, _)| (name, st.translate_to == code, Message::SetTranslateTo(code)));
    let mut all = column![
        item("Çeviren", st.translator.about(), chips(services)),
        item("Çevrilecek dil", "Başka dildeki sayfalarda adres çubuğunda çeviri düğmesi çıkar.", chips(targets)),
    ]
    .spacing(18);
    if st.translator != Service::Google {
        all = all.push(if s.has_key {
            entry(format!("{} anahtarı kayıtlı", st.translator.name()), None, "Sil", Message::KeyForget)
        } else {
            let input = text_input("Anahtarı yapıştır, Enter’a bas", &s.key_input)
                .secure(true)
                .on_input(Message::KeyInput)
                .on_submit(Message::KeySave)
                .size(13)
                .padding([8, 14]);
            small_field(s, input)
        });
    }
    all.into()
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
pub fn item<'a>(title: &'a str, about: &'a str, choices: El<'a>) -> El<'a> {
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
