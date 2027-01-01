//! Both engines behind one: CEF for nearly everything, WebView2 for the sites that
//! need it. The shell knows only tabs; which engine shows a page, and going back from
//! one engine to the other, is decided here.
//!
//! Every view gets a number of its own, because a tab can have two: when a link leads
//! from CEF to the other engine, the page left stays loaded, silent and hidden, and
//! going back is instant and keeps its history. WebView2 pages are closed when they are
//! left, so that its processes can end; going back loads them again.

use aero_core::compat::CompatSites;
use aero_core::engine::{Engine, EngineEvent, PermissionAnswer, ViewShape, WantedExtension};
use aero_core::filter::RequestFilter;
use aero_core::geometry::PhysRect;
use aero_core::ids::TabId;
use aero_core::permission::Permission;
use aero_core::translate::Translator;
use aero_engine::{CefEngine, process_tree_private_bytes};
use aero_webview::WebViewEngine;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// How far to the side a page loads until it takes the place of the one it follows. Out
/// of sight, but not hidden: a hidden page does not start its video.
const ASIDE: i32 = 12_000;
/// From the new page's document being there to its first pictures.
const SETTLE: Duration = Duration::from_millis(700);
/// The old page goes at the latest after this.
const MOST_COVERED: Duration = Duration::from_secs(5);

/// Pages one can go back to in the other engine.
const MOST_BEHIND: usize = 20;

/// What a tab showed before its engine changed.
struct Behind {
    second: bool,
    /// Still loaded.
    view: Option<TabId>,
    url: String,
    title: String,
}

/// CEF's view of the same page, on the screen until the second engine's is ready.
struct Cover {
    view: TabId,
    /// It can go back and stays behind; otherwise it closes.
    goes_back: bool,
}

struct Tab {
    second: bool,
    view: TabId,
    url: String,
    title: String,
    /// The view itself can go back.
    can_back: bool,
    behind: Vec<Behind>,
    cover: Option<Cover>,
    parent: isize,
    rect: PhysRect,
    shape: Option<ViewShape>,
    visible: bool,
    zoom: f64,
    muted: bool,
}

#[derive(Default)]
struct State {
    tabs: HashMap<TabId, Tab>,
    /// Whose view it is, until it has closed.
    owner: HashMap<TabId, TabId>,
    last_view: u64,
    /// What sleeping tabs had behind them, and how far down they were.
    resting: HashMap<TabId, (Vec<Behind>, i32)>,
    sites: CompatSites,
}

struct Both<C, W> {
    cef: C,
    web: W,
    /// Windows has a WebView2.
    has_web: bool,
    /// It is the one that has the extensions, and with them their popups.
    web_main: bool,
    state: Mutex<State>,
    tx: Mutex<Sender<EngineEvent>>,
}

/// Cheap to clone; all clones drive the same pages.
pub struct Engines<C = CefEngine, W = WebViewEngine>(Arc<Both<C, W>>);

impl<C, W> Clone for Engines<C, W> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl State {
    fn new_view(&mut self, tab: TabId) -> TabId {
        self.last_view += 1;
        let view = TabId(self.last_view);
        self.owner.insert(view, tab);
        view
    }

    fn behind(&mut self, tab: TabId, view: TabId) -> Option<&mut Behind> {
        self.tabs.get_mut(&tab)?.behind.iter_mut().find(|b| b.view == Some(view))
    }
}

impl Tab {
    /// Where the view belongs now.
    fn place(&self) -> PhysRect {
        let aside = if self.cover.is_some() { ASIDE } else { 0 };
        PhysRect { x: self.rect.x + aside, ..self.rect }
    }

    fn enter(&mut self, view: TabId, second: bool, url: String) {
        self.view = view;
        self.second = second;
        self.url = url;
        self.title.clear();
        self.can_back = false;
    }
}

impl Engines {
    /// Joins the two and starts to pass on what they report.
    pub fn join(cef: CefEngine, from_cef: Receiver<EngineEvent>, web: aero_webview::Options, web_main: bool) -> (Self, Receiver<EngineEvent>) {
        let (web_tx, from_web) = mpsc::channel();
        let (tx, rx) = mpsc::channel();
        let has_web = aero_webview::version().is_some();
        let both = Self::new(cef, WebViewEngine::new(web, web_tx), has_web, web_main && has_web, tx);
        for (from, of_web) in [(from_cef, false), (from_web, true)] {
            let both = both.clone();
            std::thread::spawn(move || {
                while let Ok(ev) = from.recv() {
                    both.pass_on(ev, |ev| both.with_web_memory(ev), of_web);
                }
            });
        }
        (both, rx)
    }

    /// Adds the pages of the second engine to what the first has measured. Their
    /// processes are Aero's, too, and were counted as its own.
    fn with_web_memory(&self, ev: EngineEvent) -> EngineEvent {
        let EngineEvent::Memory(mut all) = ev else { return ev };
        let Some(process) = self.0.web.process() else { return EngineEvent::Memory(all) };
        let used = process_tree_private_bytes(process);
        let views: Vec<TabId> = self.state().tabs.values().filter(|t| t.second).map(|t| t.view).collect();
        if !views.is_empty() {
            all.own = all.own.saturating_sub(used);
            all.tabs.extend(views.iter().map(|v| (*v, used / views.len() as u64)));
        }
        EngineEvent::Memory(all)
    }

    /// Asks every page to close, without waiting; each reports it.
    pub fn close_all(&self) {
        self.0.cef.close_all();
        self.0.web.close_all();
    }

    /// The same for the tabs of one window of several.
    pub fn close_window(&self, parent: isize, tabs: Vec<TabId>) {
        let (mut cef, mut web) = (Vec::new(), Vec::new());
        {
            let state = self.state();
            for t in tabs.iter().filter_map(|t| state.tabs.get(t)) {
                if t.second { web.push(t.view) } else { cef.push(t.view) }
                cef.extend(t.cover.iter().filter(|c| !c.goes_back).map(|c| c.view));
                cef.extend(t.behind.iter().filter_map(|b| b.view));
            }
        }
        self.0.cef.close_window(parent, cef);
        self.0.web.close_tabs(web);
    }

    /// Pages and popups that are still there.
    pub fn live_count(&self) -> usize {
        self.0.cef.live_count() + self.0.web.live_count()
    }

    /// Deletes all that the second engine has stored.
    pub fn wipe_second(&self) {
        self.0.web.wipe();
    }

    /// Deletes every password saved in the second engine.
    pub fn wipe_passwords(&self) {
        self.0.web.wipe_passwords();
    }

    /// Ends CEF. Call once, when nothing is left.
    pub fn shutdown(self) {
        self.0.cef.clone().shutdown();
    }
}

impl<C: Engine + 'static, W: Engine + 'static> Engines<C, W> {
    fn new(cef: C, web: W, has_web: bool, web_main: bool, tx: Sender<EngineEvent>) -> Self {
        Self(Arc::new(Both { cef, web, has_web, web_main, state: Mutex::default(), tx: Mutex::new(tx) }))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn send(&self, ev: EngineEvent) {
        let _ = self.0.tx.lock().unwrap_or_else(|e| e.into_inner()).send(ev);
    }

    fn engine(&self, second: bool) -> &dyn Engine {
        if second { &self.0.web } else { &self.0.cef }
    }

    /// The one popups of extensions are in.
    fn main(&self) -> &dyn Engine {
        self.engine(self.0.web_main)
    }

    /// There is a second engine to choose.
    pub fn has_second(&self) -> bool {
        self.0.has_web
    }

    /// Whether the second engine shows this tab.
    pub fn is_second(&self, tab: TabId) -> bool {
        self.state().tabs.get(&tab).is_some_and(|t| t.second)
    }

    /// The engine that has the tab, and the tab's number there. Popups of extensions
    /// are not in the list and belong to the main one.
    fn on(&self, tab: TabId, f: impl FnOnce(&dyn Engine, TabId)) {
        let state = self.state();
        match state.tabs.get(&tab) {
            Some(t) => f(self.engine(t.second), t.view),
            None => f(self.main(), tab),
        }
    }

    /// Makes the tab's view in the engine that is to show it.
    fn make_view(&self, tab: TabId, t: &Tab) {
        let e = self.engine(t.second);
        e.create_tab(t.view, t.parent, t.place(), &t.url);
        if let Some(s) = t.shape {
            e.set_shape(t.view, s);
        }
        e.set_visible(t.view, t.visible);
        if t.second && t.zoom != 0.0 {
            e.set_zoom(t.view, t.zoom);
        }
        if t.muted {
            e.set_muted(t.view, true);
        }
        self.send(EngineEvent::AddressChanged { tab, url: t.url.clone() });
        self.send(EngineEvent::LoadingState { tab, loading: true, can_back: !t.behind.is_empty(), can_forward: false });
    }

    /// Goes to `url` in the other engine; the page shown now lies behind it.
    fn change(&self, state: &mut State, tab: TabId, url: &str) {
        self.uncover(state, tab);
        let view = state.new_view(tab);
        let Some(t) = state.tabs.get_mut(&tab) else { return };
        let (left, was_second) = (t.view, t.second);
        // The same page in the other engine: back leads to the one before it.
        let same = t.url == url;
        let before = same && !was_second && std::mem::take(&mut t.can_back);
        let cover = same && !was_second && t.visible;
        if before && !cover {
            self.0.cef.go_back(left);
        }
        let keep = !was_second && !t.url.is_empty() && (!same || before);
        let old = Behind {
            second: was_second,
            view: keep.then_some(left),
            url: std::mem::take(&mut t.url),
            title: std::mem::take(&mut t.title),
        };
        if old.view.is_some() {
            // Only one page is kept loaded.
            for b in &mut t.behind {
                if let Some(v) = b.view.take() {
                    self.0.cef.close_tab(v);
                }
            }
            if !cover {
                self.0.cef.set_visible(left, false);
            }
            self.0.cef.set_muted(left, true);
        } else if cover {
            self.0.cef.set_muted(left, true);
        } else {
            self.engine(was_second).close_tab(left);
        }
        if !old.url.is_empty() && (keep || was_second && !same) {
            t.behind.push(old);
            if t.behind.len() > MOST_BEHIND {
                let b = t.behind.remove(0);
                b.view.into_iter().for_each(|v| self.0.cef.close_tab(v));
            }
        }
        t.enter(view, !was_second, url.to_string());
        t.cover = cover.then_some(Cover { view: left, goes_back: before });
        self.make_view(tab, t);
        if cover {
            self.uncover_after(MOST_COVERED, tab, view);
        }
    }

    /// Shows the tab's own view instead of the one that covers for it.
    fn uncover(&self, state: &mut State, tab: TabId) {
        let Some(t) = state.tabs.get_mut(&tab) else { return };
        let Some(c) = t.cover.take() else { return };
        self.engine(t.second).set_bounds(t.view, t.rect);
        if c.goes_back {
            self.0.cef.set_visible(c.view, false);
            self.0.cef.go_back(c.view);
        } else {
            self.0.cef.close_tab(c.view);
        }
    }

    fn uncover_after(&self, wait: Duration, tab: TabId, view: TabId) {
        let both = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(wait);
            let mut state = both.state();
            if state.tabs.get(&tab).is_some_and(|t| t.view == view) {
                both.uncover(&mut state, tab);
            }
        });
    }

    /// Back over the change of engine.
    fn change_back(&self, state: &mut State, tab: TabId) {
        self.uncover(state, tab);
        let fresh = state.new_view(tab);
        let Some(t) = state.tabs.get_mut(&tab) else { return };
        let Some(b) = t.behind.pop() else { return };
        let (left, was_second) = (t.view, t.second);
        t.enter(b.view.unwrap_or(fresh), b.second, b.url);
        if b.view.is_none() {
            self.make_view(tab, t);
        } else {
            state.owner.remove(&fresh);
            let Some(t) = state.tabs.get_mut(&tab) else { return };
            t.title = b.title;
            // The link that led away was followed from here, so there is no telling whether
            // it can go back; trying does no harm.
            t.can_back = true;
            let e = self.engine(t.second);
            e.set_bounds(t.view, t.rect);
            if let Some(s) = t.shape {
                e.set_shape(t.view, s);
            }
            e.set_visible(t.view, t.visible);
            e.set_muted(t.view, t.muted);
            self.send(EngineEvent::AddressChanged { tab, url: t.url.clone() });
            self.send(EngineEvent::TitleChanged { tab, title: t.title.clone() });
            self.send(EngineEvent::LoadStart { tab });
            self.send(EngineEvent::LoadingState { tab, loading: false, can_back: true, can_forward: false });
        }
        self.engine(was_second).close_tab(left);
        if let Some(t) = state.tabs.get(&tab).filter(|t| t.visible) {
            self.engine(t.second).focus(t.view);
        }
    }

    /// Turns a view's report into one about its tab, or keeps it: the shell does not
    /// hear of pages that lie behind.
    fn pass_on(&self, ev: EngineEvent, memory: impl Fn(EngineEvent) -> EngineEvent, of_web: bool) {
        use EngineEvent::*;
        if let Memory(_) = &ev {
            let Memory(mut all) = memory(ev) else { return };
            let state = self.state();
            let mut tabs: Vec<(TabId, u64)> = Vec::new();
            for (view, bytes) in all.tabs {
                let tab = state.owner.get(&view).copied().unwrap_or(view);
                match tabs.iter_mut().find(|(t, _)| *t == tab) {
                    Some((_, sum)) => *sum += bytes,
                    None => tabs.push((tab, bytes)),
                }
            }
            all.tabs = tabs;
            drop(state);
            return self.send(Memory(all));
        }
        let Some(view) = ev.tab() else { return self.send(ev) };
        let mut state = self.state();
        let Some(tab) = state.owner.get(&view).copied() else {
            drop(state);
            return self.send(ev);
        };
        let shown = state.tabs.get(&tab).is_some_and(|t| t.view == view);
        let mut ev = ev;
        match &mut ev {
            Closed { .. } | Slept { .. } => {
                state.owner.remove(&view);
                if !shown {
                    if let Some(t) = state.tabs.get_mut(&tab) {
                        t.behind.iter_mut().filter(|b| b.view == Some(view)).for_each(|b| b.view = None);
                    }
                    drop(state);
                    // Aero may be waiting for the last page to close.
                    return self.send(PopupClosed);
                }
                self.uncover(&mut state, tab);
                if let Some(t) = state.tabs.remove(&tab) {
                    t.behind.iter().filter_map(|b| b.view).for_each(|v| self.0.cef.close_tab(v));
                }
            }
            Rests { past, scroll, .. } => {
                if let Some(t) = state.tabs.get_mut(&tab).filter(|_| shown) {
                    let mut all = std::mem::take(&mut t.behind);
                    for b in &mut all {
                        if let Some(v) = b.view.take() {
                            self.0.cef.close_tab(v);
                        }
                    }
                    let second = t.second;
                    all.extend(past.drain(..).map(|url| Behind { second, view: None, url, title: String::new() }));
                    all.drain(..all.len().saturating_sub(MOST_BEHIND));
                    let rest = (all, *scroll);
                    state.resting.insert(tab, rest);
                }
                return;
            }
            PermissionAsked { id, .. } if !shown => {
                self.engine(of_web).answer_permission(*id, PermissionAnswer::Dismiss);
                return;
            }
            // It may still be on its way to the page before.
            AddressChanged { url, .. } if !shown => {
                if let Some(b) = state.behind(tab, view) {
                    b.url = std::mem::take(url);
                }
                return;
            }
            TitleChanged { title, .. } if !shown => {
                if let Some(b) = state.behind(tab, view) {
                    b.title = std::mem::take(title);
                }
                return;
            }
            _ if !shown => return,
            CannotPlay { .. } if !self.0.has_web => return,
            ChangesEngine { url, .. } => {
                let url = std::mem::take(url);
                if self.0.has_web {
                    let keyboard = state.tabs.get(&tab).is_some_and(|t| t.visible);
                    self.change(&mut state, tab, &url);
                    if let Some(t) = state.tabs.get(&tab).filter(|_| keyboard) {
                        self.engine(t.second).focus(t.view);
                    }
                }
                return;
            }
            Progress { done, .. } if *done >= 0.8 && state.tabs.get(&tab).is_some_and(|t| t.cover.is_some()) => {
                self.uncover_after(SETTLE, tab, view);
            }
            LoadError { .. } | Crashed { .. } | Dangerous { .. } | PermissionAsked { .. } => self.uncover(&mut state, tab),
            AddressChanged { url, .. } => {
                if let Some(t) = state.tabs.get_mut(&tab) {
                    t.url = url.clone();
                }
            }
            TitleChanged { title, .. } => {
                if let Some(t) = state.tabs.get_mut(&tab) {
                    t.title = title.clone();
                }
            }
            LoadingState { can_back, .. } => {
                if let Some(t) = state.tabs.get_mut(&tab) {
                    t.can_back = *can_back;
                    *can_back |= !t.behind.is_empty();
                }
            }
            _ => {}
        }
        drop(state);
        self.send(ev.for_tab(tab));
    }
}

impl<C: Engine + 'static, W: Engine + 'static> Engine for Engines<C, W> {
    fn create_tab(&self, tab: TabId, parent_hwnd: isize, rect: PhysRect, url: &str) {
        let mut state = self.state();
        let second = self.0.has_web && state.sites.has(url);
        let view = state.new_view(tab);
        self.engine(second).create_tab(view, parent_hwnd, rect, url);
        let (behind, scroll) = state.resting.remove(&tab).unwrap_or_default();
        if scroll > 0 {
            self.engine(second).scroll_to(view, scroll);
        }
        // The address follows once there is a page: a link that only leads on must not be
        // gone back to.
        let t = Tab {
            second,
            view,
            url: String::new(),
            title: String::new(),
            can_back: false,
            behind,
            cover: None,
            parent: parent_hwnd,
            rect,
            shape: None,
            visible: false,
            zoom: 0.0,
            muted: false,
        };
        state.tabs.insert(tab, t);
    }

    fn open_extension_popup(&self, tab: TabId, parent_hwnd: isize, rect: PhysRect, url: &str, page: &str) {
        // It asks for the page by its address, which only pages of the same engine have.
        self.main().open_extension_popup(tab, parent_hwnd, rect, url, page);
    }

    fn move_tab(&self, tab: TabId, parent_hwnd: isize) {
        let mut state = self.state();
        self.uncover(&mut state, tab);
        let Some(t) = state.tabs.get_mut(&tab) else { return self.main().move_tab(tab, parent_hwnd) };
        t.parent = parent_hwnd;
        let (view, second) = (t.view, t.second);
        let behind: Vec<TabId> = t.behind.iter().filter_map(|b| b.view).collect();
        // It waits for CEF's thread, which must not wait for this lock.
        drop(state);
        self.engine(second).move_tab(view, parent_hwnd);
        behind.into_iter().for_each(|v| self.0.cef.move_tab(v, parent_hwnd));
    }

    fn navigate(&self, tab: TabId, url: &str) {
        let mut state = self.state();
        let wanted = self.0.has_web && state.sites.has(url);
        self.uncover(&mut state, tab);
        match state.tabs.get(&tab) {
            None => self.main().navigate(tab, url),
            // Aero's own and Chromium's pages, and scripts, are for the engine that is there.
            // Where the second engine has everything, that is only true of scripts.
            Some(t) if t.second == wanted
                || url.starts_with("javascript:")
                || !url.starts_with("http") && !t.second && !state.sites.is_all() => self.engine(t.second).navigate(t.view, url),
            Some(_) => self.change(&mut state, tab, url),
        }
    }

    fn go_back(&self, tab: TabId) {
        let mut state = self.state();
        self.uncover(&mut state, tab);
        match state.tabs.get(&tab) {
            None => self.main().go_back(tab),
            Some(t) if t.can_back || t.behind.is_empty() => self.engine(t.second).go_back(t.view),
            Some(_) => self.change_back(&mut state, tab),
        }
    }

    fn go_forward(&self, tab: TabId) {
        self.on(tab, |e, v| e.go_forward(v));
    }

    fn reload(&self, tab: TabId, fresh: bool) {
        self.on(tab, |e, v| e.reload(v, fresh));
    }

    fn resend(&self, tab: TabId, fresh: bool) {
        self.on(tab, |e, v| e.resend(v, fresh));
    }

    fn stop(&self, tab: TabId) {
        self.on(tab, |e, v| e.stop(v));
    }

    fn set_bounds(&self, tab: TabId, rect: PhysRect) {
        let mut state = self.state();
        let Some(t) = state.tabs.get_mut(&tab) else { return self.main().set_bounds(tab, rect) };
        t.rect = rect;
        self.engine(t.second).set_bounds(t.view, t.place());
        if let Some(c) = &t.cover {
            self.0.cef.set_bounds(c.view, rect);
        }
    }

    fn set_visible(&self, tab: TabId, visible: bool) {
        if let Some(t) = self.state().tabs.get_mut(&tab) {
            t.visible = visible;
        }
        if !visible {
            self.uncover(&mut self.state(), tab);
        }
        self.on(tab, |e, v| e.set_visible(v, visible));
    }

    /// The pages behind go once this one has: it may ask to stay.
    fn close_tab(&self, tab: TabId) {
        self.uncover(&mut self.state(), tab);
        self.on(tab, |e, v| e.close_tab(v));
    }

    fn sleep_tab(&self, tab: TabId, asked: bool) {
        self.uncover(&mut self.state(), tab);
        self.on(tab, |e, v| e.sleep_tab(v, asked));
    }

    fn measure_tabs(&self) {
        self.0.cef.measure_tabs();
    }

    fn find(&self, tab: TabId, text: &str, forward: bool, next: bool) {
        self.on(tab, |e, v| e.find(v, text, forward, next));
    }

    fn stop_find(&self, tab: TabId) {
        self.on(tab, |e, v| e.stop_find(v));
    }

    fn set_zoom(&self, tab: TabId, level: f64) {
        if let Some(t) = self.state().tabs.get_mut(&tab) {
            t.zoom = level;
        }
        self.on(tab, |e, v| e.set_zoom(v, level));
    }

    fn translate(&self, tab: TabId, by: Arc<dyn Translator>) {
        self.on(tab, |e, v| e.translate(v, by));
    }

    fn undo_translation(&self, tab: TabId) {
        self.on(tab, |e, v| e.undo_translation(v));
    }

    fn set_reader(&self, tab: TabId, look: Option<&str>) {
        self.on(tab, |e, v| e.set_reader(v, look));
    }

    fn set_extensions(&self, want: Vec<WantedExtension>) {
        self.main().set_extensions(want);
    }

    fn exit_fullscreen(&self, tab: TabId) {
        self.on(tab, |e, v| e.exit_fullscreen(v));
    }

    fn set_muted(&self, tab: TabId, muted: bool) {
        if let Some(t) = self.state().tabs.get_mut(&tab) {
            t.muted = muted;
        }
        self.on(tab, |e, v| e.set_muted(v, muted));
    }

    fn read_icons(&self, tab: TabId, page: String, urls: Vec<String>) {
        self.on(tab, |e, v| e.read_icons(v, page, urls));
    }

    fn clear_site(&self, tab: TabId, site: &str) {
        self.on(tab, |e, v| e.clear_site(v, site));
    }

    fn print(&self, tab: TabId) {
        self.on(tab, |e, v| e.print(v));
    }

    fn open_dev_tools(&self, tab: TabId) {
        self.on(tab, |e, v| e.open_dev_tools(v));
    }

    fn set_download_dir(&self, dir: PathBuf) {
        self.0.cef.set_download_dir(dir.clone());
        self.0.web.set_download_dir(dir);
    }

    fn cancel_download(&self, id: u32) {
        self.engine(id >= aero_webview::FIRST_DOWNLOAD).cancel_download(id);
    }

    fn review_downloads(&self, tab: TabId) {
        self.on(tab, |e, v| e.review_downloads(v));
    }

    fn answer_permission(&self, id: u64, answer: PermissionAnswer) {
        self.engine(id >= aero_webview::FIRST_ASK).answer_permission(id, answer);
    }

    fn forget_permission(&self, origin: &str, kind: Permission) {
        self.0.cef.forget_permission(origin, kind);
        self.0.web.forget_permission(origin, kind);
    }

    fn focus(&self, tab: TabId) {
        // Outside the lock: it can wait for a page's thread.
        let to = self.state().tabs.get(&tab).map(|t| (t.second, t.view));
        let (second, view) = to.unwrap_or((self.0.web_main, tab));
        self.engine(second).focus(view);
    }

    fn set_shape(&self, tab: TabId, shape: ViewShape) {
        if let Some(t) = self.state().tabs.get_mut(&tab) {
            t.shape = Some(shape);
            if let Some(c) = &t.cover {
                self.0.cef.set_shape(c.view, shape);
            }
        }
        self.on(tab, |e, v| e.set_shape(v, shape));
    }

    fn set_filter(&self, filter: Arc<dyn RequestFilter>) {
        self.0.cef.set_filter(filter.clone());
        self.0.web.set_filter(filter);
    }

    fn set_compat(&self, sites: CompatSites) {
        if self.0.has_web {
            self.0.cef.set_compat(sites.clone());
            self.0.web.set_compat(sites.clone());
        }
        self.state().sites = sites;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes down what it is told.
    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<Vec<String>>>);

    impl Fake {
        fn note(&self, what: String) {
            self.0.lock().unwrap().push(what);
        }

        fn told(&self) -> Vec<String> {
            std::mem::take(&mut self.0.lock().unwrap())
        }
    }

    impl Engine for Fake {
        fn create_tab(&self, t: TabId, _: isize, _: PhysRect, url: &str) { self.note(format!("create {} {url}", t.0)); }
        fn navigate(&self, t: TabId, url: &str) { self.note(format!("navigate {} {url}", t.0)); }
        fn go_back(&self, t: TabId) { self.note(format!("back {}", t.0)); }
        fn close_tab(&self, t: TabId) { self.note(format!("close {}", t.0)); }
        fn set_visible(&self, t: TabId, on: bool) { self.note(format!("visible {} {on}", t.0)); }
        fn set_muted(&self, t: TabId, on: bool) { self.note(format!("muted {} {on}", t.0)); }
        fn answer_permission(&self, id: u64, _: PermissionAnswer) { self.note(format!("answer {id}")); }
        fn open_extension_popup(&self, _: TabId, _: isize, _: PhysRect, _: &str, _: &str) {}
        fn move_tab(&self, _: TabId, _: isize) {}
        fn go_forward(&self, _: TabId) {}
        fn reload(&self, _: TabId, _: bool) {}
        fn stop(&self, _: TabId) {}
        fn set_bounds(&self, t: TabId, r: PhysRect) { self.note(format!("at {} {}", t.0, r.x)); }
        fn sleep_tab(&self, _: TabId, _: bool) {}
        fn measure_tabs(&self) {}
        fn find(&self, _: TabId, _: &str, _: bool, _: bool) {}
        fn stop_find(&self, _: TabId) {}
        fn set_zoom(&self, _: TabId, _: f64) {}
        fn translate(&self, _: TabId, _: Arc<dyn Translator>) {}
        fn undo_translation(&self, _: TabId) {}
        fn set_reader(&self, _: TabId, _: Option<&str>) {}
        fn set_extensions(&self, _: Vec<WantedExtension>) {}
        fn exit_fullscreen(&self, _: TabId) {}
        fn clear_site(&self, _: TabId, _: &str) {}
        fn print(&self, _: TabId) {}
        fn open_dev_tools(&self, _: TabId) {}
        fn set_download_dir(&self, _: PathBuf) {}
        fn cancel_download(&self, _: u32) {}
        fn forget_permission(&self, _: &str, _: Permission) {}
        fn focus(&self, _: TabId) {}
        fn set_shape(&self, _: TabId, _: ViewShape) {}
        fn set_filter(&self, _: Arc<dyn RequestFilter>) {}
        fn set_compat(&self, _: CompatSites) {}
    }

    const SEARCH: &str = "https://www.google.com/search?q=cat";
    const REEL: &str = "https://www.instagram.com/reel/1/";
    /// The shell's number; views count from 1.
    const T: TabId = TabId(70);

    struct Test {
        cef: Fake,
        web: Fake,
        both: Engines<Fake, Fake>,
        rx: Receiver<EngineEvent>,
    }

    fn start(has_web: bool, url: &str) -> Test {
        start_with(has_web, false, url)
    }

    fn start_with(has_web: bool, web_main: bool, url: &str) -> Test {
        let (tx, rx) = mpsc::channel();
        let (cef, web) = (Fake::default(), Fake::default());
        let both = Engines::new(cef.clone(), web.clone(), has_web, web_main, tx);
        both.set_compat(CompatSites::default());
        both.create_tab(T, 0, PhysRect::default(), url);
        both.set_visible(T, true);
        Test { cef, web, both, rx }
    }

    impl Test {
        fn says(&self, ev: EngineEvent) {
            self.both.pass_on(ev, |e| e, false);
        }

        fn shows(&self, view: u64, url: &str) {
            self.says(EngineEvent::AddressChanged { tab: TabId(view), url: url.into() });
            self.says(EngineEvent::LoadingState { tab: TabId(view), loading: false, can_back: false, can_forward: false });
        }

        fn heard(&self) -> Vec<EngineEvent> {
            self.rx.try_iter().collect()
        }

        fn quiet(&self) {
            self.cef.told();
            self.web.told();
            self.heard();
        }
    }

    #[test]
    fn the_address_chooses_the_engine() {
        let t = start(true, REEL);
        assert_eq!((t.cef.told(), t.web.told()), (vec![], vec![format!("create 1 {REEL}"), "visible 1 true".into()]));
        assert!(t.both.is_second(T));
        let t = start(true, SEARCH);
        assert_eq!(t.web.told(), Vec::<String>::new());
        assert!(!t.both.is_second(T));
        // Without a WebView2 everything stays as it was.
        assert_eq!(start(false, REEL).web.told(), Vec::<String>::new());
    }

    #[test]
    fn a_tab_that_slept_can_still_go_back() {
        let t = start(false, SEARCH);
        t.shows(1, SEARCH);
        t.says(EngineEvent::Rests { tab: TabId(1), past: vec!["https://a.b/".into(), "https://c.d/".into()], scroll: 40 });
        t.says(EngineEvent::Slept { tab: TabId(1) });
        assert!(!t.heard().iter().any(|e| matches!(e, EngineEvent::Rests { .. })));
        t.both.create_tab(T, 0, PhysRect::default(), SEARCH);
        t.shows(2, SEARCH);
        assert!(t.heard().contains(&EngineEvent::LoadingState { tab: T, loading: false, can_back: true, can_forward: false }));
        t.quiet();
        t.both.go_back(T);
        assert_eq!(t.cef.told()[0], "create 3 https://c.d/");
        t.shows(3, "https://c.d/");
        t.both.go_back(T);
        t.shows(4, "https://a.b/");
        assert!(t.heard().contains(&EngineEvent::LoadingState { tab: T, loading: false, can_back: false, can_forward: false }));
    }

    #[test]
    fn a_link_changes_the_engine_and_back_brings_the_page_again() {
        let t = start(true, SEARCH);
        t.shows(1, SEARCH);
        t.quiet();
        t.says(EngineEvent::ChangesEngine { tab: TabId(1), url: REEL.into() });
        assert_eq!(t.cef.told(), ["visible 1 false", "muted 1 true"]);
        assert_eq!(t.web.told(), [format!("create 2 {REEL}"), "visible 2 true".into()]);
        assert!(t.heard().contains(&EngineEvent::LoadingState { tab: T, loading: true, can_back: true, can_forward: false }));
        t.shows(2, REEL);
        // The page behind is not the tab's any more.
        t.says(EngineEvent::TitleChanged { tab: TabId(1), title: "cat".into() });
        assert!(!t.heard().iter().any(|e| matches!(e, EngineEvent::TitleChanged { .. })));

        t.both.go_back(T);
        assert_eq!(t.cef.told(), ["at 1 0", "visible 1 true", "muted 1 false"]);
        assert_eq!(t.web.told(), ["close 2"]);
        assert!(t.heard().contains(&EngineEvent::AddressChanged { tab: T, url: SEARCH.into() }));
        // The shell must not take the end of the view for the end of the tab.
        t.says(EngineEvent::Closed { tab: TabId(2) });
        assert_eq!(t.heard(), [EngineEvent::PopupClosed]);
        assert!(!t.both.is_second(T));
    }

    #[test]
    fn the_way_back_first_goes_through_the_pages_of_the_same_engine() {
        let t = start(true, SEARCH);
        t.shows(1, SEARCH);
        t.both.navigate(T, REEL);
        t.says(EngineEvent::LoadingState { tab: TabId(2), loading: false, can_back: true, can_forward: false });
        t.quiet();
        t.both.go_back(T);
        assert_eq!((t.cef.told(), t.web.told()), (vec![], vec!["back 2".to_string()]));
    }

    #[test]
    fn a_page_of_the_second_engine_closes_when_it_is_left() {
        let t = start(true, REEL);
        t.shows(1, REEL);
        t.quiet();
        t.both.navigate(T, "https://example.com/");
        assert_eq!(t.web.told(), ["close 1"]);
        assert_eq!(t.cef.told(), ["create 2 https://example.com/", "visible 2 true"]);
        t.shows(2, "https://example.com/");
        t.both.go_back(T);
        assert_eq!(t.web.told(), [format!("create 3 {REEL}"), "visible 3 true".into()]);
        assert_eq!(t.cef.told(), ["close 2"]);
    }

    #[test]
    fn a_link_that_only_leads_on_is_not_gone_back_to() {
        let t = start(true, "https://t.example/abc");
        t.quiet();
        t.says(EngineEvent::ChangesEngine { tab: TabId(1), url: REEL.into() });
        assert_eq!(t.cef.told(), ["close 1"]);
        t.shows(2, REEL);
        assert!(t.heard().contains(&EngineEvent::LoadingState { tab: T, loading: false, can_back: false, can_forward: false }));
    }

    #[test]
    fn the_same_page_in_the_other_engine_is_not_gone_back_to() {
        const LIVE: &str = "https://kick.com/someone";
        let t = start(true, LIVE);
        t.shows(1, LIVE);
        t.both.set_compat(CompatSites::from_text("kick.com"));
        t.quiet();
        t.both.navigate(T, LIVE);
        // It stays on the screen, silent, until the other one can take its place.
        assert_eq!((t.cef.told(), t.web.told()), (vec!["muted 1 true".to_string()], vec![format!("create 2 {LIVE}"), "visible 2 true".into()]));
        t.both.set_bounds(T, PhysRect { x: 5, ..PhysRect::default() });
        assert_eq!((t.cef.told(), t.web.told()), (vec!["at 1 5".to_string()], vec![format!("at 2 {}", 5 + ASIDE)]));
        t.both.uncover(&mut t.both.state(), T);
        assert_eq!((t.cef.told(), t.web.told()), (vec!["close 1".to_string()], vec!["at 2 5".to_string()]));
        t.shows(2, LIVE);
        assert!(t.heard().contains(&EngineEvent::LoadingState { tab: T, loading: false, can_back: false, can_forward: false }));
        // And the other way round.
        t.both.set_compat(CompatSites::from_text(""));
        t.both.navigate(T, LIVE);
        t.shows(3, LIVE);
        assert!(t.heard().contains(&EngineEvent::LoadingState { tab: T, loading: false, can_back: false, can_forward: false }));
    }

    #[test]
    fn a_page_that_changes_its_engine_keeps_the_way_back() {
        const LIST: &str = "https://kick.com/browse";
        const LIVE: &str = "https://kick.com/someone";
        let t = start(true, LIST);
        t.shows(1, LIST);
        t.says(EngineEvent::AddressChanged { tab: TabId(1), url: LIVE.into() });
        t.says(EngineEvent::LoadingState { tab: TabId(1), loading: false, can_back: true, can_forward: false });
        t.both.set_compat(CompatSites::from_text("kick.com"));
        t.quiet();
        t.both.navigate(T, LIVE);
        assert_eq!(t.cef.told(), ["muted 1 true"]);
        // A page that cannot be shown must not be covered up.
        t.says(EngineEvent::LoadError { tab: TabId(2), url: LIVE.into(), code: 1, text: String::new() });
        assert_eq!(t.cef.told(), ["visible 1 false", "back 1"]);
        t.says(EngineEvent::AddressChanged { tab: TabId(1), url: LIST.into() });
        t.shows(2, LIVE);
        t.quiet();
        t.both.go_back(T);
        assert!(t.heard().contains(&EngineEvent::AddressChanged { tab: T, url: LIST.into() }));
    }

    #[test]
    fn leaving_a_covered_tab_ends_the_cover() {
        const LIVE: &str = "https://kick.com/someone";
        for leave in [|b: &Engines<Fake, Fake>| b.set_visible(T, false), |b: &Engines<Fake, Fake>| b.close_tab(T)] {
            let t = start(true, LIVE);
            t.shows(1, LIVE);
            t.both.set_compat(CompatSites::from_text("kick.com"));
            t.both.navigate(T, LIVE);
            t.quiet();
            leave(&t.both);
            assert_eq!(t.cef.told(), ["close 1"]);
        }
    }

    #[test]
    fn closing_a_tab_closes_what_lies_behind() {
        let t = start(true, SEARCH);
        t.shows(1, SEARCH);
        t.both.navigate(T, REEL);
        t.quiet();
        t.both.close_tab(T);
        assert_eq!((t.cef.told(), t.web.told()), (vec![], vec!["close 2".to_string()]));
        t.says(EngineEvent::Closed { tab: TabId(2) });
        assert_eq!(t.cef.told(), ["close 1"]);
        t.says(EngineEvent::Closed { tab: TabId(1) });
        assert_eq!(t.heard(), [EngineEvent::Closed { tab: T }, EngineEvent::PopupClosed]);
    }

    #[test]
    fn a_hidden_page_gets_no_permission() {
        let t = start(true, SEARCH);
        t.shows(1, SEARCH);
        t.both.navigate(T, REEL);
        t.quiet();
        t.says(EngineEvent::PermissionAsked { tab: TabId(1), id: 5, origin: SEARCH.into(), kinds: vec![] });
        assert_eq!(t.cef.told(), ["answer 5"]);
        assert_eq!(t.heard(), []);
    }

    #[test]
    fn popups_of_extensions_keep_their_number() {
        let t = start(true, SEARCH);
        t.quiet();
        let popup = TabId(1 << 63);
        t.both.close_tab(popup);
        assert_eq!(t.cef.told(), [format!("close {}", popup.0)]);
        t.says(EngineEvent::Closed { tab: popup });
        assert_eq!(t.heard(), [EngineEvent::Closed { tab: popup }]);
    }

    #[test]
    fn popups_are_where_the_extensions_are() {
        let t = start_with(true, true, SEARCH);
        t.quiet();
        t.both.set_bounds(TabId(1 << 63), PhysRect::default());
        t.both.close_tab(TabId(1 << 63));
        assert_eq!((t.cef.told(), t.web.told().len()), (vec![], 2));
    }

    #[test]
    fn everything_can_belong_to_the_second_engine() {
        const OWN: &str = "chrome://settings/clearBrowserData";
        let t = start(true, OWN);
        t.shows(1, OWN);
        t.both.set_compat(CompatSites::all_but(&CompatSites::from_text("example.com")));
        t.quiet();
        t.both.navigate(T, SEARCH);
        assert_eq!(t.web.told(), [format!("create 2 {SEARCH}"), "visible 2 true".into()]);
        t.shows(2, SEARCH);
        t.quiet();
        for url in ["javascript:x()", "file:///C:/a.html", "chrome-extension://abc/a.html"] {
            t.both.navigate(T, url);
            assert_eq!((t.cef.told(), t.web.told()), (vec![], vec![format!("navigate 2 {url}")]));
        }
        t.both.navigate(T, "https://example.com/");
        assert_eq!(t.web.told(), ["close 2"]);
    }

    #[test]
    fn memory_is_told_by_tab() {
        let t = start(true, SEARCH);
        t.shows(1, SEARCH);
        t.both.navigate(T, REEL);
        t.quiet();
        let all = aero_core::engine::MemoryUse { tabs: vec![(TabId(1), 10), (TabId(2), 30)], extensions: 0, own: 5 };
        t.says(EngineEvent::Memory(all));
        let [EngineEvent::Memory(all)] = &t.heard()[..] else { panic!() };
        assert_eq!((&all.tabs[..], all.total()), (&[(T, 40)][..], 45));
    }
}
