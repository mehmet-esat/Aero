//! `aero://settings`, drawn by the shell so that it costs no renderer process.

use crate::anim::{button, smooth};
use crate::app::{Aero, Message, Panel};
use crate::permissions;
use crate::report;
use crate::settings::{MEMORY_CHOICES, SLEEP_CHOICES, SearchEngine, TabLayout};
use crate::theme;
use crate::translate::Service;
use crate::update::{self, State as UpdateState};
use crate::view::{El, SEMIBOLD, btn_style, extension_icon, note, small_field};
use aero_core::lang::{self, tr, tr_with};
use iced::widget::{column, container, row, scrollable, text, text_input};
use iced::{Alignment, Background, Border, Color, Length, Padding};

/// Chromium's own page for them.
pub const PASSWORDS_URL: &str = "chrome://password-manager/passwords";
/// Chromium's own: with a time range, and it knows all that sites can store.
pub const CLEAR_URL: &str = "chrome://settings/clearBrowserData";

/// Names of the page and of parts of it, see `Aero::field`.
pub const LIST: &str = "settings";
pub const PRIVACY: &str = "privacy";
pub const EXTENSIONS: &str = "extensions";

pub fn view(s: &Aero) -> El<'_> {
    let st = &s.settings;
    let on_off = |on: bool, msg: fn(bool) -> Message| chips([(tr("On"), on, msg(true)), (tr("Off"), !on, msg(false))]);

    let search = SearchEngine::ALL.map(|e| (e.name(), st.search == e, Message::SetSearch(e)));
    let sleep = SLEEP_CHOICES.map(|m| {
        let label = if m == 0 { tr("Off").to_string() } else { tr_with("{0} min", &[&m]) };
        (label, st.sleep_minutes == m, Message::SetSleepMinutes(m))
    });
    let memory = MEMORY_CHOICES.map(|mb| {
        let label = if mb == 0 { tr("No limit").to_string() } else { format!("{mb} {}", lang::current().units[1]) };
        (label, st.memory_mb == mb, Message::SetMemoryLimit(mb))
    });
    let layout = [(tr("Top"), TabLayout::Top), (tr("Left"), TabLayout::Left)]
        .map(|(label, l)| (label, st.tab_layout == l, Message::SetLayout(l)));

    let off_sites = s.filter.off_sites();
    let mut blocking = column![item(
        tr("Block ads and trackers"),
        tr("Applies to open pages when they are reloaded."),
        on_off(st.adblock, Message::SetAdblock),
    )]
    .spacing(12);
    let guard = item(
        tr("Warn of fake and harmful sites"),
        tr("The lists are renewed twice a day and searched on this computer. Aero sends the addresses you visit nowhere."),
        on_off(st.guard, Message::SetGuard),
    );
    if !off_sites.is_empty() {
        blocking = blocking.push(note(tr("Blocking is off for these sites:")));
        for site in off_sites {
            let back = Message::SetBlocking(site.clone(), true);
            blocking = blocking.push(entry(site, None, tr("Turn on again"), back));
        }
    }

    let mut asked = column![].spacing(12);
    if s.permissions.saved.is_empty() {
        asked = asked.push(note(tr("No decisions are saved for any site. You are asked when a site wants a permission.")));
    }
    for (kind, origin, yes) in &s.permissions.saved {
        let state = if *yes { (tr("Allowed"), theme::accent()) } else { (tr("Blocked"), theme::DENIED_TEXT) };
        let label = format!("{origin}  ·  {}", permissions::label(*kind));
        asked = asked.push(entry(label, Some(state), tr("Delete"), Message::ForgetPermission(*kind, origin.clone())));
    }

    let clear = if s.clear_asked { tr("Are you sure? Delete") } else { tr("Clear the history") };
    let page = column![
        text(tr("Settings")).size(28).font(SEMIBOLD),
        s.private.then(|| note(tr("Changes made in a private window are forgotten when it closes."))),
        section(tr("General"), column![
            language(s),
            item(tr("Search engine"), tr("Searches typed in the address bar go here."), chips(search)),
            item(tr("Reopen the last tabs at the start"), tr("When this is off, Aero starts with a new tab."), on_off(st.restore_session, Message::SetRestore)),
            item(
                tr("Default browser"),
                tr("Choose Aero in the Windows settings so that links open in it."),
                chips([(tr("Open the Windows settings"), false, Message::ChooseDefaultBrowser)]),
            ),
        ].spacing(18).push(import(s)).push((!s.private).then(|| item(
            tr("Setup page"),
            tr("The steps of the first start: import, look, tabs, search."),
            chips([(tr("Open again"), false, Message::OpenSetup)]),
        )))),
        section(tr("Look"), column![
            item(
                tr("Home page and colours"),
                tr("Wallpaper, colour theme and what the home page shows."),
                chips([(tr("Customise"), false, Message::TogglePanel(Panel::Personalize))]),
            ),
            item(tr("Tab bar"), "", chips(layout)),
            item(tr("Clock"), tr("In the right corner while the tabs are on top."), on_off(st.clock, Message::SetClock)),
        ].spacing(18)),
        section(tr("Translation"), translation(s)),
        section(tr("Memory"), column![
            item(tr("Put unused tabs to sleep"), tr("A sleeping tab uses no memory and loads again when you click it."), chips(sleep)),
            item(tr("Memory limit"), tr("Above it, the tab you have not looked at for the longest time sleeps earlier, but not within 5 minutes."), chips(memory)),
        ].spacing(18)),
        section(tr("Blocking"), column![blocking, guard].spacing(12)),
        s.engine.has_second().then(|| section(tr("Engine"), compat(s))),
        // A private window runs without them, and without the profile's passwords.
        (!s.private).then(|| container(section(tr("Extensions"), extensions(s))).id(s.field(EXTENSIONS))),
        section(tr("Site permissions"), asked),
        (!s.private).then(|| section(tr("Sync"), syncing(s))),
        (!s.private).then(|| container(section(tr("Privacy"), column![
            if web_main(s) {
                let wipe = if s.passwords_asked { tr("Are you sure? Delete") } else { tr("Delete all") };
                item(
                    tr("Saved passwords"),
                    tr("Aero asks before it saves one and fills it in later. WebView2 cannot list them, only delete them all. Those you saved in Aero’s own engine have their own page."),
                    chips([
                        (tr("Open the older ones"), false, Message::Open(PASSWORDS_URL.into())),
                        (wipe, s.passwords_asked, Message::WipePasswords),
                    ]),
                )
            } else {
                item(
                    tr("Saved passwords"),
                    tr("See, change or delete the passwords you saved on sites."),
                    chips([(tr("Open the passwords"), false, Message::Open(PASSWORDS_URL.into()))]),
                )
            },
            if web_main(s) {
                item(
                    tr("Cookies and site data"),
                    tr("Deletes cookies, stored data and the cache of all sites. You are signed out of them. Passwords and extensions stay."),
                    wipe_chip(s),
                )
            } else {
                item(
                    tr("Cookies and site data"),
                    tr("On the page that opens you choose what is deleted and how far back. Without cookies you are signed out of sites."),
                    chips([(tr("Choose what to delete"), false, Message::Open(CLEAR_URL.into()))]),
                )
            },
            item(
                tr("Browsing history"),
                tr("Address suggestions are reset as well. Cookies and bookmarks stay."),
                chips([(clear, s.clear_asked, Message::ClearHistory)]),
            ),
        ].spacing(18))).id(s.field(PRIVACY))),
        (!s.private && update::possible()).then(|| section(tr("Updates"), updates(s))),
        section(tr("About"), about()),
    ]
    .spacing(18)
    .max_width(760);

    smooth(
        scrollable(container(page).center_x(Length::Fill).padding(Padding { top: 34.0, right: 30.0, bottom: 40.0, left: 30.0 }))
            .id(s.field(LIST))
            .width(Length::Fill)
            .height(Length::Fill),
    )
}

fn language(s: &Aero) -> El<'_> {
    let restart = lang::restart_due().then(|| (tr("Restart"), true, Message::Restart));
    column![
        item(
            tr("Language"),
            tr("Aero changes at once. Chromium’s own dialogs and the language sites are asked for change after a restart."),
            chips(restart),
        ),
        languages(s),
    ]
    .spacing(10)
    .into()
}

pub fn languages(s: &Aero) -> El<'_> {
    chip_lines(lang::ALL.map(|l| (l.name, s.settings.language == l, Message::SetLanguage(l))))
}

fn about<'a>() -> El<'a> {
    let privacy = if lang::current().code == "tr" { "Gizlilik.html" } else { "Privacy.html" };
    let beside = |label, name| report::text_beside(name).map(|url| (label, false, Message::OpenOwn(url)));
    let privacy: Vec<_> = beside(tr("Open the text"), privacy).into_iter().collect();
    let licenses: Vec<_> = [("Aero", "Lisanslar.html"), ("Chromium", "Chromium-CREDITS.html")]
        .into_iter()
        .filter_map(|(label, name)| beside(label, name))
        .collect();
    column![
        text(report::engines()).size(14),
        item(
            tr("Report a problem"),
            tr("Opens a form on GitHub, where an account is needed. Only the versions of Aero and Windows are filled in; everyone can read what you write."),
            chips([(tr("Open the form"), false, Message::OpenOwn(report::form()))]),
        ),
        item(tr("Privacy"), tr("What Aero stores and where it connects to."), chips(privacy)),
        item(tr("Licences"), tr("The licences of Aero and of the open source software in it."), chips(licenses)),
    ]
    .spacing(18)
    .into()
}

fn syncing(s: &Aero) -> El<'_> {
    let sync = &s.sync;
    let mut all = column![].spacing(14);
    if let (Some(place), None) = (&sync.place, &sync.chosen) {
        let when = match (&sync.last, sync.others()) {
            (None, _) => tr("Checking...").to_string(),
            (Some(at), 0) => tr_with(
                "Last checked {0}. No other computer in the folder yet; choose the same folder and password on the other one.",
                &[at],
            ),
            (Some(at), n) => tr_with("Last checked {0}. Computers, with this one: {1}.", &[at, &(n + 1)]),
        };
        let about = column![text(tr("Bookmarks and settings are synced")).size(14), note(place.folder.to_string_lossy().into_owned()), note(when)];
        let does = chips([(tr("Check now"), false, Message::SyncNow), (tr("Turn off"), false, Message::SyncOff)]);
        all = all.push(row![container(about.spacing(3)).width(Length::Fill), does].spacing(16).align_y(Alignment::Center));
    } else {
        let folders = crate::sync::suggested().into_iter().map(|(name, dir)| (name, false, Message::SyncFolder(Some(dir))));
        all = all.push(item(
            tr("Sync with your other computer"),
            tr("Bookmarks and settings are written encrypted into a folder you choose and read from there. No account, no server; a program like OneDrive carries the files."),
            chips(folders.chain([(tr("Choose a folder"), false, Message::SyncPick)])),
        ));
    }
    if let Some(chosen) = &sync.chosen {
        let ask = match (&chosen.first, chosen.joins) {
            _ if sync.busy => tr("Wait..."),
            (_, true) => tr("The password you set on the other computer, then Enter"),
            (None, _) => tr("Set a password, then Enter"),
            (Some(_), _) => tr("Type the same password again, then Enter"),
        };
        all = all.push(note(chosen.folder.to_string_lossy().into_owned()));
        let input = text_input(ask, &sync.input)
            .secure(true)
            .on_input(Message::SyncInput)
            .on_submit(Message::SyncPassword)
            .size(13)
            .padding([8, 14]);
        all = all.push(small_field(s, input));
        all = all.push(note(tr("The files cannot be opened without this password. If you forget it, it cannot be recovered.")));
    }
    if let Some(why) = &sync.error {
        all = all.push(text(why).size(12).color(theme::DENIED_TEXT));
    }
    all.into()
}

fn updates(s: &Aero) -> El<'_> {
    let look = || chips([(tr("Check now"), false, Message::LookForUpdate)]);
    let (title, about, choices) = match &s.update {
        UpdateState::Unknown => (tr("New version"), tr("Aero looks for one every few hours while it is open.").to_string(), look()),
        UpdateState::Looking => (tr("New version"), tr("Checking...").into(), row![].into()),
        UpdateState::Current => (tr("New version"), tr("There is no newer version.").into(), look()),
        UpdateState::Found(u) => (
            tr("A new version is out"),
            tr_with("Aero {0}. It is downloaded first, then Aero opens again with your tabs.", &[&u.version]),
            chips([(tr("Download and install"), true, Message::InstallUpdate)]),
        ),
        UpdateState::Ready(u, _) => (
            tr("A new version is ready"),
            tr_with("Aero {0} is downloaded. After the installation Aero opens again with your tabs.", &[&u.version]),
            chips([(tr("Install and restart"), true, Message::InstallUpdate)]),
        ),
        UpdateState::Loading(u) => (tr("New version"), tr_with("Downloading Aero {0}...", &[&u.version]), row![].into()),
        UpdateState::Failed(why) => (tr("New version"), why.clone(), look()),
    };
    let state = row![container(column![text(title).size(14), note(about)].spacing(3)).width(Length::Fill), choices];
    let auto = s.settings.auto_update;
    column![
        state.spacing(16).align_y(Alignment::Center),
        item(
            tr("Download by itself"),
            tr("A new version is downloaded in the background and you are told when it is ready. When this is off, you are only told."),
            chips([(tr("On"), auto, Message::SetAutoUpdate(true)), (tr("Off"), !auto, Message::SetAutoUpdate(false))]),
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
        tr("Import from another browser"),
        if web_main(s) {
            tr("Bookmarks, history and extensions. Passwords are not imported.")
        } else {
            tr("Bookmarks, history and extensions. Passwords are not imported; the password page under Privacy can read them from a file.")
        },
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
        tr("Add an extension"),
        tr("When you open the page of an extension in the store, Aero shows a button that adds it."),
        chips([
            (tr("Chrome Web Store"), false, Message::Open(crate::extensions::STORE.into())),
            (tr("From a folder"), false, Message::PickExtension),
        ]),
    )]
    .spacing(14);
    for e in &s.extensions.list {
        let version = tr_with("Version {0}", &[&e.version]);
        let name = column![
            text(&e.name).size(14).wrapping(text::Wrapping::None),
            note(if e.from_store { version } else { version + "  ·  " + tr("from a folder") }),
        ]
        .spacing(2);
        let mut does = Vec::new();
        if e.options.is_some() && s.extensions.working().any(|w| w.id == e.id) {
            does.push((tr("Options"), false, Message::ExtensionOptions(e.id.clone())));
        }
        does.push((tr("On"), e.on, Message::SwitchExtension(e.id.clone(), true)));
        does.push((tr("Off"), !e.on, Message::SwitchExtension(e.id.clone(), false)));
        does.push((tr("Remove"), false, Message::RemoveExtension(e.id.clone())));
        all = all.push(
            row![extension_icon(e, 28.0), container(name).clip(true).width(Length::Fill), chips(does)]
                .spacing(14)
                .align_y(Alignment::Center),
        );
    }
    if s.extensions.restart_due() {
        all = all.push(item(
            tr("A restart is needed"),
            tr("The changes take effect when Aero restarts. Your tabs open again."),
            chips([(tr("Restart"), true, Message::Restart)]),
        ));
    }
    all.into()
}

fn translation(s: &Aero) -> El<'_> {
    let st = &s.settings;
    let services = Service::ALL.map(|t| (t.name(), st.translator == t, Message::SetTranslator(t)));
    let targets = lang::ALL.map(|l| (l.name, st.translate_to == l.code, Message::SetTranslateTo(l.code)));
    let mut all = column![
        item(tr("Translator"), st.translator.about(), chips(services)),
        column![
            item(tr("Translate into"), tr("On pages in another language, a translate button appears in the address bar."), row![].into()),
            chip_lines(targets),
        ]
        .spacing(10),
    ]
    .spacing(18);
    if st.translator != Service::Google {
        all = all.push(if s.has_key {
            entry(tr_with("The {0} key is saved", &[&st.translator.name()]), None, tr("Delete"), Message::KeyForget)
        } else {
            let input = text_input(tr("Paste the key, then press Enter"), &s.key_input)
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

/// Which engine shows what.
fn compat(s: &Aero) -> El<'_> {
    let windows = s.settings.windows_engine;
    let mut all = column![item(
        tr("Engine for pages"),
        tr("WebView2 comes with Windows and plays every video. Aero’s own engine lacks some formats and copy protection. You sign in to sites separately in each. Windows may check the addresses of WebView2 with Microsoft."),
        chips([
            ("WebView2", s.windows_engine, Message::SetWindowsEngine(true)),
            (tr("Aero’s own"), !s.windows_engine, Message::SetWindowsEngine(false)),
        ]),
    )]
    .spacing(12);
    if s.windows_engine != windows {
        all = all.push(row![
            container(note(tr("The other engine is used after a restart."))).width(Length::Fill),
            chips([(tr("Restart"), true, Message::Restart)]),
        ].spacing(16).align_y(Alignment::Center));
    }
    if windows {
        all = all.push(note(tr("These sites open with Aero’s own engine all the same, without extensions:")));
    } else {
        all = all.push(note(tr("These sites open with WebView2 all the same. Extensions do not work there.")));
        let auto = s.settings.compat_auto;
        all = all.push(item(
            tr("Find these sites by itself"),
            tr("Well-known video sites such as Kick, Twitch and TikTok always open this way. If the main video of another page cannot play, its site joins this list. For smaller videos Aero asks."),
            chips([(tr("On"), auto, Message::SetCompatAuto(true)), (tr("Off"), !auto, Message::SetCompatAuto(false))]),
        ));
    }
    let sites = if windows { &s.settings.own_sites } else { &s.settings.compat };
    for site in sites.iter() {
        let off = Message::SetCompat(format!("https://{site}"), windows, None);
        all = all.push(entry(site.to_string(), None, tr("Remove"), off));
    }
    let input = text_input(tr("Address of a site, then Enter"), &s.compat_input)
        .on_input(Message::CompatInput)
        .on_submit(Message::CompatAdd)
        .size(13)
        .padding([8, 14]);
    all.push(small_field(s, input))
        .push((!windows).then(|| item(
            tr("Data of WebView2"),
            tr("Cookies, history and stored data of these sites are kept apart. Deleting them signs you out there."),
            wipe_chip(s),
        )))
        .into()
}

/// WebView2 is the engine of all pages in this run.
pub fn web_main(s: &Aero) -> bool {
    s.settings.windows_engine && s.engine.has_second()
}

fn wipe_chip(s: &Aero) -> El<'_> {
    let wipe = if s.wipe_asked { tr("Are you sure? Delete") } else { tr("Delete") };
    chips([(wipe, s.wipe_asked, Message::WipeCompat)])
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

/// For chips that have the width to themselves: what does not fit goes below.
pub fn chip_lines<'a, T: text::IntoFragment<'a>>(all: impl IntoIterator<Item = (T, bool, Message)>) -> El<'a> {
    row(all.into_iter().map(|(label, on, msg)| chip(label, on, msg))).spacing(6).wrap().into()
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
