//! Several windows of one Aero. Each is an [`Aero`] of its own with its own tabs;
//! what they have in common (`Common`) all of them share. This is what iced talks to:
//! it hands every message to the window it is for.

use super::*;
use crate::view::{self, El};
use aero_core::lang::tr;
use aero_core::tabs::Moving;
use iced::futures::SinkExt;
use iced::{Element, Subscription, event, mouse};
use iced::widget::Space;
use std::cmp::Reverse;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{GW_HWNDNEXT, GetCursorPos, GetTopWindow, GetWindow, GetWindowRect, IsWindowVisible};

#[derive(Clone, Debug)]
pub enum Sent {
    /// To a window by its number, which it has from the beginning.
    To(u64, Message),
    /// The same by iced's name for it.
    At(window::Id, Message),
    All(Message),
    /// What only one window has to do, whichever.
    One(Message),
    Engine(EngineEvent),
    SleepTick,
    /// The user has let go of a window that was moved. The place is only given in tests.
    LetGo(isize, Option<(i32, i32)>),
}

/// How a window that is about to open begins.
pub(super) struct Start {
    place: Place,
    /// Tabs whose pages still lie in the window they come from.
    moved: Vec<TabId>,
}

struct Place {
    /// Left, top, width, height in pixels of the screen.
    rect: [i32; 4],
    /// It was made out of a tab in the user's hand and stays in it: where in the window
    /// the mouse is.
    grip: Option<(i32, i32)>,
}

/// Tabs on their way from one window to another, and what is known about them.
struct Parcel {
    tabs: Moving,
    views: Vec<(TabId, TabView)>,
    created: Vec<TabId>,
    permissions: Permissions,
}

pub struct Windows {
    all: Vec<Aero>,
    /// Numbers of the windows, the one used last at the end.
    used: Vec<u64>,
    /// How many there have been.
    count: u64,
    /// All of Aero is closing; the session is written already.
    ending: bool,
}

/// Room for the tabs of one window before the numbers of the next begin.
pub(super) const NUMBERS: u64 = 1 << 32;

/// How far below its strip a tab is pulled out of it.
pub const PULL: f32 = 34.0;

fn open_window(size: Size) -> (window::Id, Task<window::Id>) {
    window::open(window::Settings {
        size,
        min_size: Some(Size::new(560.0, 400.0)),
        exit_on_close_request: false,
        icon: window_icon(),
        // Shown once it has its frame, see `GotHwnd`.
        visible: false,
        ..Default::default()
    })
}

pub fn run(
    engine: CefEngine,
    events: Receiver<EngineEvent>,
    profile: PathBuf,
    private: bool,
    open_urls: Vec<String>,
    open: Vec<String>,
) -> iced::Result {
    EVENTS.get_or_init(|| Mutex::new(Some(events)));
    let boot = move || {
        let (mut first, task) = Aero::new(engine.clone(), profile.clone(), private, open_urls.clone(), open.clone());
        let (id, open) = open_window(first.size);
        first.window = Some(id);
        let open = open.map(|id| Sent::To(0, Message::WindowOpened(id)));
        (Windows { all: vec![first], used: vec![0], count: 1, ending: false }, Task::batch([open, task.map(|m| Sent::To(0, m))]))
    };
    iced::daemon(boot, Windows::update, Windows::view)
        .title(|w: &Windows, _| if w.all[0].private { tr("Aero (private window)") } else { "Aero" }.to_string())
        .subscription(Windows::subscription)
        .theme(|_: &Windows, _| iced::Theme::Dark)
        .style(|_, _| iced::theme::Style { background_color: theme::window_bg(), text_color: iced::Color::WHITE })
        .default_font(iced::Font::with_name("Segoe UI"))
        .run()
}

/// Forwards engine events (std channel, CEF threads) into iced.
fn engine_events() -> impl iced::futures::Stream<Item = Sent> {
    iced::stream::channel(64, async |output| {
        let rx = EVENTS.get().and_then(|m| m.lock().ok()?.take());
        if let Some(rx) = rx {
            std::thread::spawn(move || {
                let mut out = output;
                while let Ok(ev) = rx.recv() {
                    if iced::futures::executor::block_on(out.send(Sent::Engine(ev))).is_err() {
                        break;
                    }
                }
            });
        }
        std::future::pending::<()>().await;
    })
}

fn moves() -> impl iced::futures::Stream<Item = Sent> {
    use iced::futures::StreamExt;
    frame::let_go().map(|(hwnd, at)| Sent::LetGo(hwnd, at))
}

impl Windows {
    fn index(&self, key: u64) -> Option<usize> {
        self.all.iter().position(|a| a.key == key)
    }

    fn at(&self, id: window::Id) -> Option<usize> {
        self.all.iter().position(|a| a.window == Some(id))
    }

    /// The window that was used last, of those that stay.
    fn front(&self, but: Option<u64>) -> Option<usize> {
        let place = |a: &Aero| self.used.iter().position(|k| *k == a.key);
        let all = self.all.iter().enumerate().filter(|(_, a)| !a.closing && Some(a.key) != but);
        all.min_by_key(|(_, a)| Reverse(place(a))).map(|(i, _)| i)
    }

    fn view(&self, id: window::Id) -> Element<'_, Sent> {
        let Some(a) = self.at(id).map(|i| &self.all[i]) else { return Space::new().into() };
        let key = a.key;
        let el: El = view::view(a);
        el.map(move |m| Sent::To(key, m))
    }

    fn subscription(&self) -> Subscription<Sent> {
        let every = |s| iced::time::every(Duration::from_secs(s));
        let any = |is: fn(&Aero) -> bool| self.all.iter().any(is);
        Subscription::batch([
            Subscription::run(engine_events),
            Subscription::run(moves),
            every(10).map(|_| Sent::All(Message::Tick)),
            every(30).map(|_| Sent::SleepTick),
            if any(|a| a.sync.place.is_some()) { every(20).map(|_| Sent::One(Message::SyncNow)) } else { Subscription::none() },
            if any(|a| a.panel == Some(Panel::Memory)) { every(2).map(|_| Sent::One(Message::MeasureTabs)) } else { Subscription::none() },
            window::close_requests().map(|id| Sent::At(id, Message::CloseRequested)),
            if !any(|a| a.setup.is_some()) { Subscription::none() } else {
                event::listen_with(|e, status, id| {
                    let enter = keyboard::Key::Named(keyboard::key::Named::Enter);
                    let pressed = matches!(&e, iced::Event::Keyboard(keyboard::Event::KeyPressed { key, repeat: false, .. }) if *key == enter);
                    (pressed && status == event::Status::Ignored).then_some(Sent::At(id, Message::SetupNext))
                })
            },
            event::listen_with(|e, _, id| {
                let message = match e {
                    iced::Event::Window(window::Event::Resized(s)) => Message::Resized(s),
                    iced::Event::Window(window::Event::Rescaled(f)) => Message::Scale(f),
                    iced::Event::Window(window::Event::Focused) => Message::WindowFocused,
                    iced::Event::Mouse(mouse::Event::ButtonPressed(_)) => Message::ShellPressed,
                    iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => shell_key(&key, modifiers)?,
                    iced::Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => Message::Shift(m.shift()),
                    _ => return None,
                };
                Some(Sent::At(id, message))
            }),
        ])
    }

    fn update(&mut self, sent: Sent) -> Task<Sent> {
        match sent {
            Sent::To(key, msg) => match self.index(key) {
                Some(i) => self.send(i, msg),
                // The window that asked for it is gone; what all share still waits for it.
                None if msg.is_for_all() => self.send(0, msg),
                None => Task::none(),
            },
            Sent::At(id, msg) => self.at(id).map_or_else(Task::none, |i| self.send(i, msg)),
            Sent::All(msg) => Task::batch((0..self.all.len()).map(|i| self.send(i, msg.clone())).collect::<Vec<_>>()),
            Sent::One(msg) => self.send(0, msg),
            Sent::Engine(ev) => self.on_engine(ev),
            Sent::SleepTick => {
                let due = self.send(0, Message::SleepTick);
                if self.all.iter().all(|a| a.created.is_empty()) {
                    return due;
                }
                let all = in_background(|| process_tree_private_bytes(std::process::id()));
                Task::batch([due, all.map(|bytes| Sent::All(Message::SleepMeasured(bytes.unwrap_or(0))))])
            }
            Sent::LetGo(hwnd, at) => self.let_go(hwnd, at),
        }
    }

    fn on_engine(&mut self, ev: EngineEvent) -> Task<Sent> {
        if let Some(tab) = ev.tab() {
            let i = self.all.iter().position(|a| a.has(tab)).unwrap_or(0);
            if matches!(ev, EngineEvent::PageFocused { .. }) {
                self.uses(self.all[i].key);
            }
            return self.send(i, Message::Engine(ev));
        }
        match ev {
            EngineEvent::PermissionGone { .. } | EngineEvent::PopupClosed => self.update(Sent::All(Message::Engine(ev))),
            EngineEvent::Relaunched { .. } | EngineEvent::ExtensionTab { .. } => {
                self.front(None).map_or_else(Task::none, |i| self.send(i, Message::Engine(ev)))
            }
            _ => self.send(0, Message::Engine(ev)),
        }
    }

    fn uses(&mut self, key: u64) {
        if self.used.last() != Some(&key) {
            self.used.retain(|k| *k != key);
            self.used.push(key);
        }
    }

    fn send(&mut self, i: usize, msg: Message) -> Task<Sent> {
        let key = self.all[i].key;
        match msg {
            Message::SaveSession => {
                self.all[i].session_save_pending = false;
                self.save_session(None);
                return Task::none();
            }
            Message::NewWindow => {
                let menu = self.pass(i, Message::ClosePanel);
                return Task::batch([menu, self.open(i, None, None)]);
            }
            Message::TornOff(id, at, grab) => return self.tear_off(i, id, at, grab),
            Message::ToNewWindow(id) => {
                let menu = self.pass(i, Message::ClosePanel);
                return Task::batch([menu, self.move_out(i, id, None)]);
            }
            Message::ToOtherWindow(id) => {
                let menu = self.pass(i, Message::ClosePanel);
                let Some(to) = self.front(Some(key)) else { return menu };
                return Task::batch([menu, self.move_over(i, id, to, None)]);
            }
            Message::WindowFocused | Message::ShellPressed => self.uses(key),
            _ => {}
        }
        self.pass(i, msg)
    }

    /// Lets a window deal with a message, and the others know what came of it.
    fn pass(&mut self, i: usize, msg: Message) -> Task<Sent> {
        let open = self.all.iter().filter(|a| !a.closing).count();
        let a = &mut self.all[i];
        let (key, was_closing) = (a.key, a.closing);
        if !was_closing {
            a.alone = open == 1;
        }
        let task = a.update(msg).map(move |m| Sent::To(key, m));
        self.share(i);
        if self.all[i].closing && !was_closing {
            return Task::batch([task, self.leaves(i)]);
        }
        if was_closing && self.all[i].window.is_none() {
            if self.all.len() == 1 {
                return task.chain(iced::exit());
            }
            self.remove(i);
        }
        task
    }

    /// What all have in common has perhaps changed in one of them.
    fn share(&mut self, i: usize) {
        if self.all.len() == 1 {
            return;
        }
        let (common, saved) = (self.all[i].common.clone(), self.all[i].permissions.saved.clone());
        for a in &mut self.all {
            if a.permissions.saved != saved {
                a.permissions.saved.clone_from(&saved);
            }
            if !Rc::ptr_eq(&a.common, &common) {
                if a.settings.tab_layout != common.settings.tab_layout {
                    a.tracks = strip::Tracks::default();
                }
                a.common = common.clone();
                a.sync_views();
            }
        }
    }

    /// A window has begun to close.
    fn leaves(&mut self, i: usize) -> Task<Sent> {
        if self.ending {
            return Task::none();
        }
        if !is_starting_again() && !self.all[i].alone {
            self.save_session(None);
            self.tell_count();
            return Task::none();
        }
        self.ending = true;
        self.save_session(Some(i));
        let mut tasks = Vec::new();
        for j in 0..self.all.len() {
            if !self.all[j].closing {
                self.all[j].alone = self.all.iter().filter(|a| !a.closing).count() == 1;
                let key = self.all[j].key;
                tasks.push(self.all[j].quit().map(move |m| Sent::To(key, m)));
            }
        }
        Task::batch(tasks)
    }

    /// Its tabs can be reopened in the window that is used next.
    fn remove(&mut self, i: usize) {
        let gone = self.all.remove(i);
        self.used.retain(|k| *k != gone.key);
        if let Some(h) = gone.hwnd {
            frame::forget(h);
        }
        if let Some(i) = self.front(None) {
            self.all[i].tabs.inherit(gone.tabs);
        }
        self.tell_count();
    }

    fn tell_count(&mut self) {
        let open = self.all.iter().filter(|a| !a.closing).count();
        self.all.iter_mut().for_each(|a| a.several = open > 1);
    }

    /// The tabs of all windows, one after the other. `last` is one that is closing, but
    /// whose tabs are to be there again.
    fn save_session(&self, last: Option<usize>) {
        if self.ending && last.is_none() {
            return;
        }
        let front = last.or_else(|| self.front(None));
        let (mut tabs, mut groups) = (Vec::new(), Vec::new());
        for (i, a) in self.all.iter().enumerate().filter(|(i, a)| !a.closing || Some(*i) == last) {
            let (mut t, g) = a.session();
            if Some(i) != front {
                t.iter_mut().for_each(|t| t.active = false);
            }
            tabs.extend(t);
            groups.extend(g);
        }
        let a = &self.all[0];
        if a.keep_session
            && let Err(e) = a.store.save_session(&tabs, &groups)
        {
            eprintln!("session: {e}");
        }
    }

    /// Opens another window beside `i`, with these tabs or an empty one.
    fn open(&mut self, i: usize, parcel: Option<Parcel>, place: Option<Place>) -> Task<Sent> {
        let from = &self.all[i];
        let key = self.count;
        let place = place.unwrap_or_else(|| from.place_beside());
        let [_, _, w, h] = place.rect;
        let mut new = from.another(key);
        new.size = Size::new(w as f32 / from.scale, h as f32 / from.scale);
        new.scale = from.scale;
        let moved = parcel.as_ref().map(|p| p.created.clone()).unwrap_or_default();
        new.start = Some(Start { place, moved });
        match parcel {
            Some(p) => new.unpack(p, None),
            None => {
                let id = new.tabs.open(None, true);
                new.views.insert(id, TabView::opened());
            }
        }
        let (id, open) = open_window(new.size);
        new.window = Some(id);
        self.count += 1;
        self.all.push(new);
        self.uses(key);
        self.tell_count();
        open.map(move |id| Sent::To(key, Message::WindowOpened(id)))
    }

    /// A tab was pulled out of its strip. `at` is where the mouse is in the window,
    /// `grab` how far from the tab's beginning it was pressed.
    fn tear_off(&mut self, i: usize, id: TabId, at: iced::Point, grab: f32) -> Task<Sent> {
        let a = &mut self.all[i];
        let held = is_button_down();
        if a.tabs.len() == a.tabs.together(id).len() {
            // There is nothing else in this window: all of it goes along.
            let Some(window) = a.window.filter(|_| held && a.fullscreen.is_none()) else { return Task::none() };
            a.carried = true;
            return window::drag(window);
        }
        let mut place = a.place_under(at, grab);
        place.grip.take_if(|_| !held);
        self.move_out(i, id, Some(place))
    }

    /// Makes a window of a tab.
    fn move_out(&mut self, i: usize, id: TabId, place: Option<Place>) -> Task<Sent> {
        if self.all[i].tabs.len() == self.all[i].tabs.together(id).len() {
            return Task::none();
        }
        let key = self.all[i].key;
        let Some(parcel) = self.all[i].pack(id) else { return Task::none() };
        let next = self.all[i].show_active().map(move |m| Sent::To(key, m));
        self.share(i);
        Task::batch([next, self.open(i, Some(parcel), place)])
    }

    /// Moves a tab into another window; one that is empty then closes.
    fn move_over(&mut self, i: usize, id: TabId, to: usize, before: Option<TabId>) -> Task<Sent> {
        let Some(parcel) = self.all[i].pack(id) else { return Task::none() };
        let [from, other] = [i, to].map(|i| self.all[i].key);
        let moved = parcel.created.clone();
        self.all[to].unpack(parcel, before);
        if let Some(h) = self.all[to].hwnd {
            moved.iter().for_each(|id| self.all[to].engine.move_tab(*id, h));
            raise(h);
        }
        let there = self.all[to].show_active().map(move |m| Sent::To(other, m));
        self.uses(other);
        let here = if self.all[i].tabs.is_empty() {
            self.pass(i, Message::CloseEmpty)
        } else {
            self.all[i].show_active().map(move |m| Sent::To(from, m))
        };
        Task::batch([there, here])
    }

    /// Let go over the tabs of another window, a window that was carried by its tab
    /// becomes a tab there.
    fn let_go(&mut self, hwnd: isize, at: Option<(i32, i32)>) -> Task<Sent> {
        let Some(i) = self.all.iter().position(|a| a.hwnd == Some(hwnd)) else { return Task::none() };
        let carried = std::mem::take(&mut self.all[i].carried);
        let Some(tab) = self.all[i].active_id().filter(|_| (carried || at.is_some()) && !self.all[i].closing) else { return Task::none() };
        let p = at.map_or_else(pointer, |(x, y)| POINT { x, y });
        let Some(to) = self.under(p, i) else { return Task::none() };
        let a = &self.all[to];
        let corner = corner_of_window(a.hwnd.unwrap_or_default());
        let inside = iced::Point::new((p.x - corner.x) as f32 / a.scale, (p.y - corner.y) as f32 / a.scale);
        let Some(before) = a.drop_place(inside) else { return Task::none() };
        self.move_over(i, tab, to, before)
    }

    /// The window that is seen at `p` once `i` is taken away.
    fn under(&self, p: POINT, i: usize) -> Option<usize> {
        let own = self.all[i].hwnd? as HWND;
        // A test runs behind the windows of whoever uses the computer.
        let test = aero_engine::NEVER_FOCUS.load(Ordering::Relaxed);
        // SAFETY: questions about windows; one that is gone only makes them fail.
        let next = |h: &HWND| Some(unsafe { GetWindow(*h, GW_HWNDNEXT) }).filter(|h| !h.is_null());
        let top = Some(unsafe { GetTopWindow(std::ptr::null_mut()) }).filter(|h| !h.is_null());
        let there = |h: &HWND| {
            let inside = |r: RECT| (r.left..r.right).contains(&p.x) && (r.top..r.bottom).contains(&p.y);
            *h != own && unsafe { IsWindowVisible(*h) } != 0 && !is_cloaked(*h) && rect_of_window(*h as isize).is_some_and(inside)
        };
        let ours = |h: HWND| self.all.iter().position(|a| a.hwnd == Some(h as isize) && !a.closing);
        // No screen has that many windows.
        let mut seen = std::iter::successors(top, next).take(2000).filter(there).map(ours);
        if test { seen.flatten().next() } else { seen.next()? }
    }
}

impl Message {
    /// The answer to something that was asked for all windows.
    fn is_for_all(&self) -> bool {
        use Message::*;
        matches!(self, UpdateLooked(_) | UpdateLoaded(_) | SyncRead(_) | SyncWritten(_) | ExtensionUpdates(_) | Imported(..) | SaveSession)
    }
}

impl Aero {
    /// A tab, or a page that is closing, or an extension's popup of this window.
    fn has(&self, tab: TabId) -> bool {
        let popup = tab.0 >= FIRST_POPUP && (tab.0 - FIRST_POPUP) / NUMBERS == self.key;
        popup || self.tabs.get(tab).is_some() || self.created.contains(&tab)
    }

    /// A window with nothing in it yet that shares what all have in common.
    fn another(&self, key: u64) -> Aero {
        let tabs = Tabs::numbered_from(key * NUMBERS);
        let (common, engine, store) = (self.common.clone(), self.engine.clone(), self.store.clone());
        let mut me = Aero {
            shared: self.shared.clone(),
            private: self.private,
            keep_session: self.keep_session,
            permissions: Permissions::knowing(self.permissions.saved.clone()),
            ..Aero::empty(key, tabs, common, engine, store, self.filter.clone(), self.profile.clone())
        };
        me.load_home();
        me
    }

    /// Takes a tab out of this window, with the one beside it.
    fn pack(&mut self, id: TabId) -> Option<Parcel> {
        let ids = self.tabs.together(id);
        if self.shown.first().is_some_and(|id| ids.contains(id)) {
            self.close_find(self.shown[0]);
        }
        self.shown.retain(|id| !ids.contains(id));
        self.close_popup();
        self.close_suggestions();
        let tabs = self.tabs.give(id)?;
        let views = ids.iter().filter_map(|id| Some((*id, self.views.remove(id)?))).collect();
        let created: Vec<TabId> = ids.iter().copied().filter(|id| self.created.remove(id)).collect();
        for id in &created {
            self.engine.set_visible(*id, false);
        }
        ids.iter().for_each(|id| self.tracks.forget(id.0));
        let pages: Vec<&str> = tabs.tabs.iter().map(|t| t.url.as_str()).collect();
        let permissions = self.permissions.give(&ids, &pages);
        self.session_dirty = true;
        Some(Parcel { tabs, views, created, permissions })
    }

    fn unpack(&mut self, p: Parcel, before: Option<TabId>) {
        self.views.extend(p.views);
        self.created.extend(p.created);
        self.permissions.take_in(p.permissions);
        self.tabs.take_in(p.tabs, before);
        self.session_dirty = true;
    }

    /// The window is there: puts it in its place, and the pages it was given into it.
    pub(super) fn arrive(&mut self, h: isize) -> Task<Message> {
        let Some(Start { mut place, moved }) = self.start.take() else { return Task::none() };
        let grip = place.grip.filter(|_| is_button_down());
        if let Some((x, y)) = grip {
            // The mouse went on while the window was being made.
            let p = pointer();
            (place.rect[0], place.rect[1]) = (p.x - x, p.y - y);
        }
        place_window(h, place.rect);
        for id in moved.iter().filter(|id| self.created.contains(id)) {
            self.engine.move_tab(*id, h);
        }
        match self.window {
            Some(id) if grip.is_some() => {
                self.carried = true;
                window::drag(id)
            }
            _ => Task::none(),
        }
    }

    /// Where a new window goes: a little to the right and below.
    fn place_beside(&self) -> Place {
        let step = (32.0 * self.scale) as i32;
        let [x, y, w, h] = self.place();
        Place { rect: [x + step, y + step, w, h], grip: None }
    }

    /// Where a new window goes so that its tab lies under the mouse as it did here, and
    /// where in that window the mouse then is.
    fn place_under(&self, at: iced::Point, grab: f32) -> Place {
        let [_, _, w, h] = self.place();
        let hwnd = self.hwnd.unwrap_or_default();
        let corner = corner_of_window(hwnd);
        // At the sides Windows keeps a strip that nobody sees, to resize the window by.
        let edge = corner.x - rect_of_window(hwnd).unwrap_or_default().left;
        // The first tab here lies where the only one will there.
        let first = self.tabs.iter().find_map(|t| self.tracks.place(t.id.0)).unwrap_or_default();
        let (left, top) = match self.settings.tab_layout {
            TabLayout::Top => (first.x + grab.min(theme::TAB_MIN_W), first.center_y()),
            TabLayout::Left => (first.center_x(), first.y + grab),
        };
        let px = |v: f32| (v * self.scale).round() as i32;
        let grip = (px(left) + edge, px(top));
        Place { rect: [corner.x + px(at.x) - grip.0, corner.y + px(at.y) - grip.1, w, h], grip: Some(grip) }
    }

    /// Where the window is; for a maximized one, a smaller place on the same screen.
    fn place(&self) -> [i32; 4] {
        let hwnd = self.hwnd.unwrap_or_default();
        normal_rect(hwnd).unwrap_or_else(|| {
            let r = rect_of_window(hwnd).unwrap_or_default();
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            [r.left + w / 10, r.top + h / 10, w * 4 / 5, h * 4 / 5]
        })
    }

    /// Before which tab something goes that is let go at `p`; `None` if that is not in
    /// the strip.
    fn drop_place(&self, p: iced::Point) -> Option<Option<TabId>> {
        let top = self.settings.tab_layout == TabLayout::Top;
        if self.fullscreen.is_some() || self.setup.is_some() || (if top { p.y >= theme::STRIP_H + PULL / 2.0 } else { p.x >= theme::RAIL_W + PULL / 2.0 }) {
            return None;
        }
        let shown = self.tabs.iter().filter(|t| !self.tabs.is_hidden(t));
        let after = |t: &&aero_core::tabs::Tab| {
            self.tracks.place(t.id.0).is_some_and(|r| if top { p.x < r.center_x() } else { p.y < r.center_y() })
        };
        Some(shown.filter(after).map(|t| t.id).next())
    }
}

fn pointer() -> POINT {
    let mut p = POINT::default();
    // SAFETY: a valid out pointer.
    unsafe { GetCursorPos(&mut p) };
    p
}

/// Whether the left button is down right now, whatever messages say.
fn is_button_down() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};
    // Moving a test window would tie it to the real mouse.
    if aero_engine::NEVER_FOCUS.load(Ordering::Relaxed) {
        return false;
    }
    // SAFETY: plain questions. Left-handed people have the buttons swapped.
    unsafe {
        let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        GetAsyncKeyState(button as i32) < 0
    }
}

fn rect_of_window(h: isize) -> Option<RECT> {
    let mut r = RECT::default();
    // SAFETY: a valid out pointer; a window that is gone makes it fail.
    (unsafe { GetWindowRect(h as HWND, &mut r) } != 0).then_some(r)
}

/// Where what we draw in the window begins.
fn corner_of_window(h: isize) -> POINT {
    let mut p = POINT::default();
    // SAFETY: a valid pointer; a window that is gone leaves it as it is.
    unsafe { windows_sys::Win32::Graphics::Gdi::ClientToScreen(h as HWND, &mut p) };
    p
}

/// Windows keeps some windows "visible" that nobody sees.
fn is_cloaked(h: HWND) -> bool {
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    let mut cloaked = 0u32;
    // SAFETY: `cloaked` is as large as said.
    unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), size_of::<u32>() as u32) };
    cloaked != 0
}
