//! The ordered tab list: which tabs exist, which is active, what was closed.

use crate::ids::TabId;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TabState {
    /// Shows Aero's own new-tab page; no engine view exists.
    NewTab,
    /// Has an engine view.
    Live,
    /// Engine view released to save memory; reopens at `url`.
    Sleeping,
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
        let state = if url.is_some() { TabState::Live } else { TabState::NewTab };
        let tab = Tab { id, url: url.unwrap_or_default(), title: String::new(), pinned: false, state };
        let at = self.active_index().map_or(self.list.len(), |i| i + 1);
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
        tab.state = TabState::Live;
        let id = tab.id;
        self.list.insert(i.min(self.list.len()), tab);
        self.active = Some(id);
        Some(id)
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

    fn index(&self, id: TabId) -> Option<usize> {
        self.list.iter().position(|t| t.id == id)
    }

    fn active_index(&self) -> Option<usize> {
        self.active.and_then(|id| self.index(id))
    }
}
