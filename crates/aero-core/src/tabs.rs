//! The ordered tab list: which tabs exist, which is active, what was closed, which
//! ones belong together. Pinned tabs come first; a group's tabs, and two tabs shown
//! side by side, always lie next to each other.

use crate::ids::{GroupId, TabId};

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
    pub group: Option<GroupId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub id: GroupId,
    pub name: String,
    /// Which of the shell's colours.
    pub color: u8,
    /// Its tabs are not shown in the strip.
    pub collapsed: bool,
}

/// Two tabs shown side by side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Split {
    pub left: TabId,
    pub right: TabId,
    /// The left one's part of the width.
    pub share: f32,
}

/// The narrowest a page may get beside another.
const MIN_SHARE: f32 = 0.2;
const MAX_CLOSED: usize = 25;

/// A tab on its way to another window, with the one shown beside it.
#[derive(Clone, Debug)]
pub struct Moving {
    pub tabs: Vec<Tab>,
    share: Option<f32>,
}

#[derive(Default)]
pub struct Tabs {
    list: Vec<Tab>,
    active: Option<TabId>,
    closed: Vec<(usize, Tab)>,
    groups: Vec<Group>,
    splits: Vec<Split>,
    next_id: u64,
}

impl Tabs {
    /// A list whose tabs and groups get numbers from `first` on: those of several
    /// windows must not have the same.
    pub fn numbered_from(first: u64) -> Tabs {
        Tabs { next_id: first, ..Default::default() }
    }

    /// Hands a tab over to another window. It keeps its number and leaves its group.
    pub fn give(&mut self, id: TabId) -> Option<Moving> {
        let ids = self.together(id);
        let at = self.index(ids[0])?;
        let share = self.split(id).map(|s| s.share);
        let mut tabs = self.take(&ids);
        for t in &mut tabs {
            t.group = None;
        }
        if self.active.is_some_and(|a| ids.contains(&a)) {
            self.active = self.nearest(at);
        }
        self.settle();
        Some(Moving { tabs, share })
    }

    /// Takes tabs of another window in, before `before` or at the end, and shows the first.
    pub fn take_in(&mut self, new: Moving, before: Option<TabId>) {
        let ids: Vec<TabId> = new.tabs.iter().map(|t| t.id).collect();
        let at = before.and_then(|b| self.index(b)).unwrap_or(self.list.len());
        self.place(new.tabs, at);
        if let (Some(share), [left, right]) = (new.share, &ids[..]) {
            self.set_side_by_side(*left, *right, share);
        }
        self.active = ids.first().copied().or(self.active);
        self.settle();
    }

    /// The tabs of a window that was closed can be reopened here.
    pub fn inherit(&mut self, other: Tabs) {
        let open = other.list.into_iter().filter(|t| t.state != TabState::NewTab);
        let all = other.closed.into_iter().map(|(_, t)| t).chain(open);
        self.closed.extend(all.map(|t| (self.list.len(), Tab { group: None, ..t })));
        self.closed.drain(..self.closed.len().saturating_sub(MAX_CLOSED));
    }

    /// The tab to show when the one that was at `i` is gone.
    fn nearest(&self, i: usize) -> Option<TabId> {
        let near = || self.list[i..].iter().chain(self.list[..i].iter().rev());
        near().find(|t| !self.is_hidden(t)).or_else(|| near().next()).map(|t| t.id)
    }

    /// Opens a tab right of the active one, but not in its group. `None` opens the
    /// new-tab page.
    pub fn open(&mut self, url: Option<String>, foreground: bool) -> TabId {
        self.add(url, foreground, self.active_index().map_or(self.list.len(), |i| i + 1), None)
    }

    /// Opens a tab right of the one it comes from, and in its group.
    pub fn open_from(&mut self, opener: TabId, url: String, foreground: bool) -> TabId {
        let Some(i) = self.index(opener) else { return self.open(Some(url), foreground) };
        self.add(Some(url), foreground, i + 1, self.list[i].group)
    }

    fn add(&mut self, url: Option<String>, foreground: bool, at: usize, group: Option<GroupId>) -> TabId {
        let id = self.new_id();
        let url = url.unwrap_or_default();
        let state = TabState::for_url(&url, TabState::Live);
        self.place(vec![Tab { id, url, title: String::new(), pinned: false, state, group }], at);
        if foreground || self.active.is_none() {
            self.active = Some(id);
        }
        self.settle();
        id
    }

    /// Closes `id` and returns the tab that is active afterwards.
    pub fn close(&mut self, id: TabId) -> Option<TabId> {
        let Some(i) = self.index(id) else { return self.active };
        let beside = self.partner(id);
        let tab = self.list.remove(i);
        if tab.state != TabState::NewTab {
            self.closed.push((i, tab));
            if self.closed.len() > MAX_CLOSED {
                self.closed.remove(0);
            }
        }
        if self.active == Some(id) {
            self.active = beside.or_else(|| self.nearest(i));
        }
        self.settle();
        self.active
    }

    /// Reopens the most recently closed tab at its old position (Ctrl+Shift+T).
    pub fn reopen_closed(&mut self) -> Option<TabId> {
        let (i, mut tab) = self.closed.pop()?;
        tab.id = self.new_id();
        tab.state = TabState::for_url(&tab.url, TabState::Live);
        tab.group = tab.group.filter(|g| self.group(*g).is_some());
        let id = tab.id;
        self.place(vec![tab], i);
        self.active = Some(id);
        self.settle();
        Some(id)
    }

    /// Adds a tab from a saved session at the end, asleep and not activated.
    pub fn restore(&mut self, url: String, title: String, pinned: bool) -> TabId {
        let id = self.new_id();
        let state = TabState::for_url(&url, TabState::Sleeping);
        self.place(vec![Tab { id, url, title, pinned, state, group: None }], self.list.len());
        id
    }

    /// Moves a tab in front of another, or to the end, into `group` or out of any.
    /// The one beside it comes along. Where it may not go, it goes near there.
    pub fn move_before(&mut self, id: TabId, before: Option<TabId>, group: Option<GroupId>) {
        let ids = self.together(id);
        if before.is_some_and(|b| ids.contains(&b)) {
            return;
        }
        self.move_block(&ids, before, |t| t.group = group.filter(|_| !t.pinned));
    }

    /// Moves a whole group.
    pub fn move_group_before(&mut self, group: GroupId, before: Option<TabId>) {
        let ids: Vec<TabId> = self.in_group(group).map(|t| t.id).collect();
        if before.is_some_and(|b| ids.contains(&b)) {
            return;
        }
        self.move_block(&ids, before, |_| {});
    }

    /// Pins (to the end of the pinned ones) or unpins (right after them).
    pub fn set_pinned(&mut self, id: TabId, pinned: bool) {
        if self.get(id).is_none_or(|t| t.pinned == pinned) {
            return;
        }
        let mut block = self.take(&self.together(id));
        for t in &mut block {
            (t.pinned, t.group) = (pinned, None);
        }
        self.place(block, self.pinned_count());
        self.settle();
    }

    /// Activates the next or previous tab, wrapping around (Ctrl+Tab).
    pub fn step(&mut self, forward: bool) {
        let shown: Vec<TabId> = self.list.iter().filter(|t| !self.is_hidden(t)).map(|t| t.id).collect();
        if let Some(i) = shown.iter().position(|id| Some(*id) == self.active) {
            let n = shown.len();
            self.active = Some(shown[if forward { i + 1 } else { i + n - 1 } % n]);
        }
    }

    pub fn activate(&mut self, id: TabId) {
        if self.index(id).is_some() {
            self.active = Some(id);
            self.settle();
        }
    }

    // ---------- groups ----------

    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    pub fn group(&self, id: GroupId) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }

    pub fn group_mut(&mut self, id: GroupId) -> Option<&mut Group> {
        self.groups.iter_mut().find(|g| g.id == id)
    }

    pub fn in_group(&self, id: GroupId) -> impl Iterator<Item = &Tab> {
        self.list.iter().filter(move |t| t.group == Some(id))
    }

    /// The strip leaves it out: its group is collapsed.
    pub fn is_hidden(&self, t: &Tab) -> bool {
        t.group.and_then(|g| self.group(g)).is_some_and(|g| g.collapsed)
    }

    /// Makes a group of one tab, where it is.
    pub fn new_group(&mut self, id: TabId, name: String, color: u8) -> Option<GroupId> {
        self.index(id)?;
        let group = GroupId(self.new_id().0);
        self.groups.push(Group { id: group, name, color, collapsed: false });
        self.join(id, group);
        Some(group)
    }

    /// Puts a tab at the end of a group.
    pub fn join(&mut self, id: TabId, group: GroupId) {
        if self.group(group).is_none() || self.get(id).is_none_or(|t| t.group == Some(group)) {
            return;
        }
        let ids = self.together(id);
        let from = self.index(ids[0]).unwrap_or(0);
        let mut block = self.take(&ids);
        for t in &mut block {
            (t.pinned, t.group) = (false, Some(group));
        }
        let end = self.list.iter().rposition(|t| t.group == Some(group)).map(|i| i + 1);
        self.place(block, end.unwrap_or(from));
        self.settle();
    }

    /// Takes a tab out of its group and puts it beside that.
    pub fn leave_group(&mut self, id: TabId) {
        let ids = self.together(id);
        if let Some(at) = self.index(ids[0]) {
            let mut block = self.take(&ids);
            for t in &mut block {
                t.group = None;
            }
            self.place(block, at);
            self.settle();
        }
    }

    /// The tabs stay, the group goes.
    pub fn dissolve(&mut self, group: GroupId) {
        for t in self.list.iter_mut().filter(|t| t.group == Some(group)) {
            t.group = None;
        }
        self.settle();
    }

    /// Hides a group's tabs or shows them. The active tab is never hidden, so
    /// another becomes active; a new one if there is no other.
    pub fn set_collapsed(&mut self, group: GroupId, collapsed: bool) {
        if collapsed && self.active().is_some_and(|t| t.group == Some(group)) {
            let last = self.list.iter().rposition(|t| t.group == Some(group)).unwrap_or(0);
            let near = self.list[last + 1..].iter().chain(self.list[..last].iter().rev());
            let other = near.filter(|t| t.group != Some(group) && !self.is_hidden(t)).map(|t| t.id).next();
            match other {
                Some(id) => self.active = Some(id),
                None => _ = self.open(None, true),
            }
        }
        if let Some(g) = self.group_mut(group) {
            g.collapsed = collapsed;
        }
        self.settle();
    }

    // ---------- side by side ----------

    /// The two tabs that are shown together, if `id` is one of them.
    pub fn split(&self, id: TabId) -> Option<Split> {
        self.splits.iter().find(|s| s.left == id || s.right == id).copied()
    }

    /// The tab beside this one.
    pub fn partner(&self, id: TabId) -> Option<TabId> {
        self.split(id).map(|s| if s.left == id { s.right } else { s.left })
    }

    /// Shows `right` beside `left`, and puts it there in the strip, too.
    pub fn set_side_by_side(&mut self, left: TabId, right: TabId, share: f32) {
        if left == right || self.index(left).is_none() || self.index(right).is_none() {
            return;
        }
        self.end_split(left);
        self.end_split(right);
        let mut tab = self.take(&[right]);
        let Some(at) = self.index(left) else { return };
        (tab[0].group, tab[0].pinned) = (self.list[at].group, self.list[at].pinned);
        self.list.splice(at + 1..at + 1, tab);
        self.splits.push(Split { left, right, share: 0.5 });
        self.set_share(left, share);
        self.settle();
    }

    pub fn end_split(&mut self, id: TabId) {
        self.splits.retain(|s| s.left != id && s.right != id);
    }

    pub fn swap_sides(&mut self, id: TabId) {
        let Some(s) = self.splits.iter_mut().find(|s| s.left == id || s.right == id) else { return };
        (s.left, s.right, s.share) = (s.right, s.left, 1.0 - s.share);
        let (a, b) = (s.left, s.right);
        if let (Some(i), Some(j)) = (self.index(a), self.index(b)) {
            self.list.swap(i, j);
        }
    }

    pub fn set_share(&mut self, id: TabId, share: f32) {
        if let Some(s) = self.splits.iter_mut().find(|s| s.left == id || s.right == id) {
            s.share = share.clamp(MIN_SHARE, 1.0 - MIN_SHARE);
        }
    }

    /// Is on the screen: the active tab and the one beside it.
    pub fn is_shown(&self, id: TabId) -> bool {
        self.active.is_some_and(|a| a == id || self.partner(a) == Some(id))
    }

    // ---------- looking things up ----------

    pub fn active(&self) -> Option<&Tab> {
        self.active.and_then(|id| self.get(id))
    }

    pub fn get(&self, id: TabId) -> Option<&Tab> {
        self.list.iter().find(|t| t.id == id)
    }

    pub fn get_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.list.iter_mut().find(|t| t.id == id)
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Tab> {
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

    fn active_index(&self) -> Option<usize> {
        self.active.and_then(|id| self.index(id))
    }

    fn new_id(&mut self) -> TabId {
        self.next_id += 1;
        TabId(self.next_id)
    }

    /// What moves together with `id`, in order.
    pub fn together(&self, id: TabId) -> Vec<TabId> {
        self.split(id).map_or_else(|| vec![id], |s| vec![s.left, s.right])
    }

    fn move_block(&mut self, ids: &[TabId], before: Option<TabId>, change: impl FnMut(&mut Tab)) {
        let mut block = self.take(ids);
        if block.is_empty() {
            return;
        }
        block.iter_mut().for_each(change);
        let at = before.and_then(|b| self.index(b)).unwrap_or(self.list.len());
        self.place(block, at);
        self.settle();
    }

    fn take(&mut self, ids: &[TabId]) -> Vec<Tab> {
        self.list.extract_if(.., |t| ids.contains(&t.id)).collect()
    }

    /// Puts tabs that belong together at the place next to `at` that suits them,
    /// rather to the right than to the left.
    fn place(&mut self, block: Vec<Tab>, at: usize) {
        let Some((pinned, group)) = block.first().map(|t| (t.pinned, t.group)) else { return };
        let at = at.min(self.list.len());
        let at = (at..=self.list.len()).chain((0..at).rev()).find(|i| self.fits(*i, pinned, group)).unwrap_or(at);
        self.list.splice(at..at, block);
    }

    fn fits(&self, at: usize, pinned: bool, group: Option<GroupId>) -> bool {
        let p = self.pinned_count();
        if if pinned { at > p } else { at < p } {
            return false;
        }
        let (before, after) = (at.checked_sub(1).map(|i| &self.list[i]), self.list.get(at));
        if before.zip(after).is_some_and(|(b, a)| self.partner(b.id) == Some(a.id)) {
            return false;
        }
        let (before, after) = (before.and_then(|t| t.group), after.and_then(|t| t.group));
        match group.filter(|g| self.in_group(*g).next().is_some()) {
            Some(_) => before == group || after == group,
            None => before.is_none() || before != after,
        }
    }

    /// Drops what has lost its tabs, and shows the active tab's group.
    fn settle(&mut self) {
        let list = &self.list;
        self.groups.retain(|g| list.iter().any(|t| t.group == Some(g.id)));
        self.splits.retain(|s| [s.left, s.right].iter().all(|id| list.iter().any(|t| t.id == *id)));
        if let Some(g) = self.active().and_then(|t| t.group).and_then(|g| self.group_mut(g)) {
            g.collapsed = false;
        }
    }
}
