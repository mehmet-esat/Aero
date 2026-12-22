//! The ordered tab list: which tabs exist, which is active, what was closed.

use crate::ids::TabId;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TabState {
    /// Shows Aero's own new-tab page; no engine view exists.
    NewTab,
    /// Shows Aero's settings; no engine view exists.
    Settings,
    /// Has an engine view.
    Live,
    /// Engine view released to save memory; reopens at `url`.
    Sleeping,
}

/// Address of the settings page.
pub const SETTINGS_URL: &str = "aero://settings";

impl TabState {
    /// Shows a web page, now or once it wakes up.
    pub fn is_web(self) -> bool {
        matches!(self, TabState::Live | TabState::Sleeping)
    }

    fn for_url(url: &str, web: TabState) -> TabState {
        match url {
            "" => TabState::NewTab,
            SETTINGS_URL => TabState::Settings,
            _ => web,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Tab {
    pub id: TabId,
    pub url: String,
    pub title: String,
    pub pinned: bool,
    pub state: TabState,
}

const MAX_CLOSED: usize = 25;

#[derive(Default)]
pub struct Tabs {
    list: Vec<Tab>,
    active: Option<TabId>,
    closed: Vec<(usize, Tab)>,
    next_id: u64,
}

impl Tabs {
    /// Opens a tab right of the active one. `None` opens the new-tab page.
    pub fn open(&mut self, url: Option<String>, foreground: bool) -> TabId {
        self.next_id += 1;
        let id = TabId(self.next_id);
        let url = url.unwrap_or_default();
        let state = TabState::for_url(&url, TabState::Live);
        let tab = Tab { id, url, title: String::new(), pinned: false, state };
        let at = self.active_index().map_or(self.list.len(), |i| i + 1).max(self.pinned_count());
        self.list.insert(at, tab);
        if foreground || self.active.is_none() {
            self.active = Some(id);
        }
        id
    }

    /// Closes `id` and returns the tab that is active afterwards.
    pub fn close(&mut self, id: TabId) -> Option<TabId> {
        let Some(i) = self.index(id) else { return self.active };
        let tab = self.list.remove(i);
        if tab.state != TabState::NewTab {
            self.closed.push((i, tab));
            if self.closed.len() > MAX_CLOSED {
                self.closed.remove(0);
            }
        }
        if self.active == Some(id) {
            self.active = self.list.get(i).or_else(|| i.checked_sub(1).and_then(|j| self.list.get(j))).map(|t| t.id);
        }
        self.active
    }

    /// Reopens the most recently closed tab at its old position (Ctrl+Shift+T).
    pub fn reopen_closed(&mut self) -> Option<TabId> {
        let (i, mut tab) = self.closed.pop()?;
        self.next_id += 1;
        tab.id = TabId(self.next_id);
        tab.state = TabState::for_url(&tab.url, TabState::Live);
        let id = tab.id;
        let at = self.clamp_index(i, tab.pinned, self.list.len());
        self.list.insert(at, tab);
        self.active = Some(id);
        Some(id)
    }

    /// Adds a tab from a saved session at the end, asleep and not activated.
    pub fn restore(&mut self, url: String, title: String, pinned: bool) -> TabId {
        self.next_id += 1;
        let id = TabId(self.next_id);
        let at = self.clamp_index(self.list.len(), pinned, self.list.len());
        let state = TabState::for_url(&url, TabState::Sleeping);
        self.list.insert(at, Tab { id, url, title, pinned, state });
        id
    }

    /// Moves a tab to `index`; pinned tabs always stay left of the others.
    pub fn move_to(&mut self, id: TabId, index: usize) {
        let Some(from) = self.index(id) else { return };
        let tab = self.list.remove(from);
        let at = self.clamp_index(index, tab.pinned, self.list.len());
        self.list.insert(at, tab);
    }

    /// Pins (to the end of the pinned group) or unpins (right after it).
    pub fn set_pinned(&mut self, id: TabId, pinned: bool) {
        let Some(from) = self.index(id).filter(|i| self.list[*i].pinned != pinned) else { return };
        let mut tab = self.list.remove(from);
        tab.pinned = pinned;
        self.list.insert(self.pinned_count(), tab);
    }

    /// Activates the next or previous tab, wrapping around (Ctrl+Tab).
    pub fn step(&mut self, forward: bool) {
        let n = self.list.len();
        if let Some(i) = self.active_index() {
            let j = if forward { i + 1 } else { i + n - 1 } % n;
            self.active = Some(self.list[j].id);
        }
    }

    pub fn activate(&mut self, id: TabId) {
        if self.index(id).is_some() {
            self.active = Some(id);
        }
    }

    pub fn active(&self) -> Option<&Tab> {
        self.active.and_then(|id| self.get(id))
    }

    pub fn get(&self, id: TabId) -> Option<&Tab> {
        self.list.iter().find(|t| t.id == id)
    }

    pub fn get_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.list.iter_mut().find(|t| t.id == id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Tab> {
        self.list.iter()
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn index(&self, id: TabId) -> Option<usize> {
        self.list.iter().position(|t| t.id == id)
    }

    fn pinned_count(&self) -> usize {
        self.list.iter().take_while(|t| t.pinned).count()
    }

    /// Where a tab may go in a list of `len` others: pinned ones first.
    fn clamp_index(&self, index: usize, pinned: bool, len: usize) -> usize {
        let p = self.pinned_count();
        if pinned { index.min(p) } else { index.clamp(p, len) }
    }

    fn active_index(&self) -> Option<usize> {
        self.active.and_then(|id| self.index(id))
    }
}
