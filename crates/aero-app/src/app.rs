//! The browser window: state, messages, and keeping CEF views in place.

use crate::settings::{Settings, TabLayout};
use crate::{theme, view};
use aero_core::engine::{Engine, EngineEvent, PopupKind};
use aero_core::geometry::logical_to_physical;
use aero_core::ids::TabId;
use aero_core::omnibox::{Resolved, resolve};
use aero_core::tabs::{TabState, Tabs};
use aero_engine::CefEngine;
use iced::futures::SinkExt;
use iced::widget::operation;
use iced::{Size, Subscription, Task, event, keyboard, window};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

pub const SEARCH: &str = "https://www.google.com/search?q={q}";
pub const ADDRESS_ID: &str = "address";
pub const NEWTAB_SEARCH_ID: &str = "newtab-search";

/// Per-tab UI state that the tab list itself does not hold.
#[derive(Default, Clone)]
pub struct TabView {
    pub loading: bool,
    pub can_back: bool,
    pub can_forward: bool,
    pub error: Option<(String, String)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Panel {
    Menu,
    Personalize,
}

pub struct Aero {
    pub engine: CefEngine,
    pub profile: PathBuf,
    pub settings: Settings,
    pub window: Option<window::Id>,
    pub hwnd: Option<isize>,
    pub scale: f32,
    pub size: Size,
    pub tabs: Tabs,
    pub views: HashMap<TabId, TabView>,
    pub created: HashSet<TabId>,
    pub address: String,
    pub editing: bool,
    pub newtab_query: String,
    pub panel: Option<Panel>,
    pub clock: String,
    pub closing: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    WindowOpened(window::Id),
    GotHwnd(isize),
    Scale(f32),
    Resized(Size),
    Engine(EngineEvent),
    AddressInput(String),
    AddressSubmit,
    NewTabInput(String),
    NewTabSubmit,
    Open(String),
    Back,
    Forward,
    ReloadOrStop,
    Retry,
    NewTab,
    CloseTab(TabId),
    Activate(TabId),
    FocusAddress,
    TogglePanel(Panel),
    ClosePanel,
    SetLayout(TabLayout),
    Tick,
    CloseRequested,
    FinishClose,
}

/// Hands the engine's event receiver to the subscription stream.
static EVENTS: OnceLock<Mutex<Option<Receiver<EngineEvent>>>> = OnceLock::new();

pub fn run(engine: CefEngine, events: Receiver<EngineEvent>, profile: PathBuf, open_urls: Vec<String>) -> iced::Result {
    EVENTS.get_or_init(|| Mutex::new(Some(events)));
    let boot = move || Aero::new(engine.clone(), profile.clone(), open_urls.clone());
    iced::application(boot, Aero::update, view::view)
        .title(|_: &Aero| "Aero".to_string())
        .subscription(Aero::subscription)
        .theme(|_: &Aero| iced::Theme::Dark)
        .style(|_, _| iced::theme::Style { background_color: theme::WINDOW_BG, text_color: iced::Color::WHITE })
        .default_font(iced::Font::with_name("Segoe UI"))
        .window(window::Settings {
            size: Size::new(1280.0, 820.0),
            min_size: Some(Size::new(560.0, 400.0)),
            exit_on_close_request: false,
            icon: window_icon(),
            ..Default::default()
        })
        .run()
}

/// Title-bar and taskbar icon; the exe's own icon comes from `build.rs`.
fn window_icon() -> Option<window::Icon> {
    let png = include_bytes!("../assets/logo/aero-64.png");
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    window::icon::from_rgba(img.into_raw(), w, h).ok()
}

impl Aero {
    fn new(engine: CefEngine, profile: PathBuf, open_urls: Vec<String>) -> (Self, Task<Message>) {
        let settings = Settings::load(&profile);
        let mut tabs = Tabs::default();
        if open_urls.is_empty() {
            tabs.open(None, true);
        }
        for u in &open_urls {
            let url = match resolve(u, SEARCH) {
                Some(Resolved::Url(x) | Resolved::Search(x)) => x,
                None => continue,
            };
            tabs.open(Some(url), true);
        }
        let views = tabs.iter().map(|t| (t.id, TabView::default())).collect();
        let me = Aero {
            engine,
            profile,
            settings,
            window: None,
            hwnd: None,
            scale: 1.0,
            size: Size::new(1280.0, 820.0),
            tabs,
            views,
            created: HashSet::new(),
            address: String::new(),
            editing: false,
            newtab_query: String::new(),
            panel: None,
            clock: clock_text(),
            closing: false,
        };
        let open = window::oldest().and_then(|id| Task::done(Message::WindowOpened(id)));
        (me, open)
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            Subscription::run(engine_events),
            iced::time::every(Duration::from_secs(10)).map(|_| Message::Tick),
            window::close_requests().map(|_| Message::CloseRequested),
            event::listen_with(|e, status, _| match e {
                iced::Event::Window(window::Event::Resized(s)) => Some(Message::Resized(s)),
                iced::Event::Window(window::Event::Rescaled(f)) => Some(Message::Scale(f)),
                iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                    shortcut(&key, modifiers, status)
                }
                _ => None,
            }),
        ])
    }

    pub fn active_id(&self) -> Option<TabId> {
        self.tabs.active().map(|t| t.id)
    }

    pub fn active_view(&self) -> TabView {
        self.active_id().and_then(|id| self.views.get(&id).cloned()).unwrap_or_default()
    }

    /// The logical rectangle the web page occupies, matching `view::page_area`.
    pub fn page_rect(&self) -> (f32, f32, f32, f32) {
        let (left, top) = match self.settings.tab_layout {
            TabLayout::Top => (theme::PAGE_PAD, theme::STRIP_H + theme::NAV_H),
            TabLayout::Left => (theme::RAIL_W, theme::NAV_H),
        };
        // +1: inside the section's 1 px border.
        let x = left + 1.0;
        let y = top + 1.0;
        let w = self.size.width - left - theme::PAGE_PAD - 2.0;
        let h = self.size.height - top - theme::PAGE_PAD - 2.0;
        (x, y, w, h)
    }

    /// Shows the active tab's CEF view in the page area and hides all others.
    /// A panel or an error page is drawn by iced, so the view hides for those.
    fn sync_views(&self) {
        let (x, y, w, h) = self.page_rect();
        let rect = logical_to_physical(x, y, w, h, self.scale as f64);
        let active = self.active_id();
        for id in &self.created {
            let show = Some(*id) == active
                && self.panel.is_none()
                && self.views.get(id).is_some_and(|v| v.error.is_none());
            if show {
                self.engine.set_bounds(*id, rect);
            }
            self.engine.set_visible(*id, show);
        }
    }

    fn navigate_active(&mut self, url: String) {
        let Some(id) = self.active_id() else { return };
        if let Some(t) = self.tabs.get_mut(id) {
            t.url = url.clone();
            t.state = TabState::Live;
        }
        let v = self.views.entry(id).or_default();
        v.error = None;
        v.loading = true;
        self.address = url.clone();
        self.editing = false;
        self.ensure_view(id, &url);
        self.sync_views();
    }

    /// Creates the tab's CEF view on first use; later calls just navigate.
    fn ensure_view(&mut self, id: TabId, url: &str) {
        let Some(hwnd) = self.hwnd else { return };
        if self.created.insert(id) {
            let (x, y, w, h) = self.page_rect();
            self.engine.create_tab(id, hwnd, logical_to_physical(x, y, w, h, self.scale as f64), url);
        } else {
            self.engine.navigate(id, url);
        }
    }

    fn show_active(&mut self) -> Task<Message> {
        let Some(tab) = self.tabs.active().cloned() else { return Task::none() };
        self.address = tab.url.clone();
        self.editing = false;
        if tab.state == TabState::Live && !self.created.contains(&tab.id) {
            self.ensure_view(tab.id, &tab.url);
        }
        self.sync_views();
        if tab.state == TabState::NewTab {
            operation::focus(NEWTAB_SEARCH_ID)
        } else {
            Task::none()
        }
    }

    fn open_tab(&mut self, url: Option<String>, foreground: bool) -> Task<Message> {
        let id = self.tabs.open(url, foreground);
        self.views.insert(id, TabView::default());
        if foreground {
            self.show_active()
        } else {
            if let Some(t) = self.tabs.get(id).cloned()
                && t.state == TabState::Live
            {
                self.ensure_view(id, &t.url);
                self.sync_views();
            }
            Task::none()
        }
    }

    fn close_tab(&mut self, id: TabId) -> Task<Message> {
        if self.created.remove(&id) {
            self.engine.close_tab(id);
        }
        self.views.remove(&id);
        if self.tabs.close(id).is_none() {
            // Closing the last tab leaves a fresh new-tab page, like the design.
            return self.open_tab(None, true);
        }
        self.show_active()
    }

    pub fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::WindowOpened(id) => {
                self.window = Some(id);
                return Task::batch([
                    window::run(id, |w| hwnd_of(w)).map(Message::GotHwnd),
                    window::scale_factor(id).map(Message::Scale),
                    window::size(id).map(Message::Resized),
                ]);
            }
            Message::GotHwnd(h) => {
                self.hwnd = Some(h);
                allow_child_views(h);
                return self.show_active();
            }
            Message::Scale(s) => {
                self.scale = s;
                self.sync_views();
            }
            Message::Resized(s) => {
                self.size = s;
                self.sync_views();
            }
            Message::Engine(ev) => return self.on_engine(ev),
            Message::AddressInput(s) => {
                self.address = s;
                self.editing = true;
            }
            Message::AddressSubmit => {
                if let Some(Resolved::Url(u) | Resolved::Search(u)) = resolve(&self.address, SEARCH) {
                    self.navigate_active(u);
                }
            }
            Message::NewTabInput(s) => self.newtab_query = s,
            Message::NewTabSubmit => {
                let q = std::mem::take(&mut self.newtab_query);
                if let Some(Resolved::Url(u) | Resolved::Search(u)) = resolve(&q, SEARCH) {
                    self.navigate_active(u);
                }
            }
            Message::Open(url) => self.navigate_active(url),
            Message::Back => {
                if let Some(id) = self.active_id() {
                    self.engine.go_back(id);
                }
            }
            Message::Forward => {
                if let Some(id) = self.active_id() {
                    self.engine.go_forward(id);
                }
            }
            Message::ReloadOrStop => {
                if let Some(id) = self.active_id().filter(|id| self.created.contains(id)) {
                    if self.active_view().loading {
                        self.engine.stop(id);
                    } else {
                        self.engine.reload(id);
                    }
                }
            }
            Message::Retry => {
                if let Some(t) = self.tabs.active().cloned() {
                    self.navigate_active(t.url);
                }
            }
            Message::NewTab => return self.open_tab(None, true),
            Message::CloseTab(id) => return self.close_tab(id),
            Message::Activate(id) => {
                self.tabs.activate(id);
                return self.show_active();
            }
            Message::FocusAddress => {
                return Task::batch([operation::focus(ADDRESS_ID), operation::select_all(ADDRESS_ID)]);
            }
            Message::TogglePanel(p) => {
                self.panel = if self.panel == Some(p) { None } else { Some(p) };
                self.sync_views();
            }
            Message::ClosePanel => {
                self.panel = None;
                self.sync_views();
            }
            Message::SetLayout(l) => {
                self.settings.tab_layout = l;
                self.settings.save(&self.profile);
                self.panel = None;
                self.sync_views();
            }
            Message::Tick => self.clock = clock_text(),
            Message::CloseRequested => {
                // Release every CEF browser before the window goes away. The
                // event loop must keep running meanwhile: destroying a CEF
                // child sends messages to this window's thread.
                if self.closing {
                    return Task::none();
                }
                self.closing = true;
                if let Some(id) = self.window {
                    let hide = window::set_mode::<Message>(id, window::Mode::Hidden);
                    self.engine.close_all();
                    if self.engine.live_count() == 0 {
                        return hide.chain(Task::done(Message::FinishClose));
                    }
                    let timeout = Task::perform(
                        async { tokio::time::sleep(Duration::from_secs(3)).await },
                        |_| Message::FinishClose,
                    );
                    return Task::batch([hide, timeout]);
                }
                return Task::done(Message::FinishClose);
            }
            Message::FinishClose => {
                return match self.window.take() {
                    Some(id) => window::close(id).chain(iced::exit()),
                    None => Task::none(),
                };
            }
        }
        Task::none()
    }

    fn on_engine(&mut self, ev: EngineEvent) -> Task<Message> {
        match ev {
            EngineEvent::AddressChanged { tab, url } => {
                if let Some(t) = self.tabs.get_mut(tab) {
                    t.url = url.clone();
                }
                if Some(tab) == self.active_id() && !self.editing {
                    self.address = url;
                }
            }
            EngineEvent::TitleChanged { tab, title } => {
                if let Some(t) = self.tabs.get_mut(tab) {
                    t.title = title;
                }
            }
            EngineEvent::LoadingState { tab, loading, can_back, can_forward } => {
                let v = self.views.entry(tab).or_default();
                v.loading = loading;
                v.can_back = can_back;
                v.can_forward = can_forward;
            }
            EngineEvent::LoadError { tab, url, text, .. } => {
                self.views.entry(tab).or_default().error = Some((url, text));
                self.sync_views();
            }
            EngineEvent::LoadEnd { tab, .. } => {
                let v = self.views.entry(tab).or_default();
                if v.error.take().is_some() {
                    self.sync_views();
                }
            }
            EngineEvent::OpenRequested { url, kind: PopupKind::Tab { foreground }, .. } => {
                return self.open_tab(Some(url), foreground);
            }
            EngineEvent::Closed { tab } => {
                self.created.remove(&tab);
                if self.closing && self.engine.live_count() == 0 {
                    return Task::done(Message::FinishClose);
                }
            }
            _ => {}
        }
        Task::none()
    }
}

fn shortcut(key: &keyboard::Key, m: keyboard::Modifiers, _status: event::Status) -> Option<Message> {
    use keyboard::key::Named;
    match key.as_ref() {
        keyboard::Key::Character("t") if m.control() => Some(Message::NewTab),
        keyboard::Key::Character("l") if m.control() => Some(Message::FocusAddress),
        keyboard::Key::Named(Named::F5) => Some(Message::ReloadOrStop),
        keyboard::Key::Named(Named::ArrowLeft) if m.alt() => Some(Message::Back),
        keyboard::Key::Named(Named::ArrowRight) if m.alt() => Some(Message::Forward),
        keyboard::Key::Named(Named::Escape) => Some(Message::ClosePanel),
        _ => None,
    }
}

/// Lets the CEF child windows show through the shell's own drawing. Note: the
/// shell uses iced's tiny-skia renderer; wgpu's flip-model swap chain covered
/// the CEF children no matter what (tested 2026-12-21).
fn allow_child_views(hwnd: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GWL_STYLE, GetWindowLongPtrW, SetWindowLongPtrW, WS_CLIPCHILDREN};
    unsafe {
        let style = GetWindowLongPtrW(hwnd as _, GWL_STYLE);
        SetWindowLongPtrW(hwnd as _, GWL_STYLE, style & !(WS_CLIPCHILDREN as isize));
    }
}

fn hwnd_of(w: &dyn window::Window) -> isize {
    use raw_window_handle::RawWindowHandle;
    match w.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

/// Forwards engine events (std channel, CEF threads) into iced.
fn engine_events() -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(64, async |output| {
        let rx = EVENTS.get().and_then(|m| m.lock().ok()?.take());
        if let Some(rx) = rx {
            std::thread::spawn(move || {
                let mut out = output;
                while let Ok(ev) = rx.recv() {
                    if iced::futures::executor::block_on(out.send(Message::Engine(ev))).is_err() {
                        break;
                    }
                }
            });
        }
        std::future::pending::<()>().await;
    })
}

fn clock_text() -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}
