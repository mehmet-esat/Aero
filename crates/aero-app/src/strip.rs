//! The tabs, in a row or a column. A tab in the user's hand stays under the mouse
//! and above the others, which make room; let go, it glides to its place. A group is
//! moved by its sign, and two tabs that are shown side by side move together.

use crate::anim::{LONGEST, LOOK_OUT, Spring, as_content, ease, frame_for_mouse, mix, next_frame, passed, whole};
use crate::app::Message;
use crate::app::windows::PULL;
use crate::view::El;
use aero_core::ids::{GroupId, TabId};
use iced::advanced::layout::flex;
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, overlay, renderer};
use iced::{Alignment, Border, Color, Element, Event, Length, Padding, Point, Rectangle, Renderer, Size, Theme, Vector, window};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Where each tab is and was. Kept by the app: iced knows widgets only by their
/// place in a row, and the place is what changes.
#[derive(Clone, Default)]
pub struct Tracks(Rc<RefCell<All>>);

#[derive(Default)]
struct All {
    tracks: HashMap<u64, Track>,
    /// When the first one was drawn.
    began: Option<Instant>,
    /// The tab under the last press, which may have been for its close button.
    pressed: Option<Held>,
    held: Option<Held>,
    /// The last press was the start of a move, not a click.
    moved: bool,
}

/// What lies in a strip.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Tab {
        id: TabId,
        pinned: bool,
        group: Option<GroupId>,
        /// The next one is shown beside it.
        joined: bool,
    },
    /// Stands before a group's tabs, of which `first` is the first.
    Sign { group: GroupId, first: TabId, collapsed: bool },
    /// Between two of them.
    Gap,
}

impl Kind {
    /// Groups and tabs never have the same number.
    fn id(self) -> Option<u64> {
        match self {
            Kind::Tab { id, .. } => Some(id.0),
            Kind::Sign { group, .. } => Some(group.0),
            Kind::Gap => None,
        }
    }

    fn pinned(self) -> bool {
        matches!(self, Kind::Tab { pinned: true, .. })
    }

    /// The group that something right after this one would be in, or at the end of.
    fn group_after(self) -> Option<GroupId> {
        match self {
            Kind::Tab { group, .. } => group,
            Kind::Sign { group, collapsed: false, .. } => Some(group),
            _ => None,
        }
    }

    /// The same for something right before it.
    fn group_before(self) -> Option<GroupId> {
        match self {
            Kind::Tab { group, .. } => group,
            _ => None,
        }
    }
}

/// Where something that is moved belongs: before a tab or at the end, in a group or not.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Target {
    pub before: Option<TabId>,
    pub group: Option<GroupId>,
}

#[derive(Clone, Copy)]
enum Axis {
    Horizontal,
    Vertical,
}

/// A tab in the user's hand.
struct Held {
    id: u64,
    axis: Axis,
    /// Where the mouse was pressed, and how far that is into the tab.
    from: f32,
    grab: f32,
    /// Where it was pressed in the other direction.
    across: f32,
    /// A press with a shaking hand is still a click.
    moves: bool,
    /// Where the tab is now.
    at: f32,
    /// All that moves, itself too, and how far each is from it.
    with: Vec<(u64, f32)>,
}

/// Where a tab belongs.
#[derive(Clone, Copy)]
struct Slot {
    kind: Kind,
    start: f32,
    len: f32,
}

/// So far the mouse may move in a click.
const SHAKE: f32 = 4.0;

impl All {
    /// The mouse is at `to`. The tab stays under it, as far as the strip goes.
    /// Tells where the tab belongs now, if that is another place than before.
    fn drag(&mut self, to: f32, slots: &[Slot]) -> Option<Target> {
        let held = self.held.as_mut()?;
        if !held.moves {
            if (to - held.from).abs() < SHAKE {
                return None;
            }
            held.moves = true;
            self.moved = true;
            held.grab += (to - held.from).clamp(-SHAKE, SHAKE);
        }
        let own = slots.iter().position(|s| s.kind.id() == Some(held.id))?;
        let block = block(slots, own);
        let (kind, first) = (slots[own].kind, slots[block.start].start);
        held.with = slots[block.clone()].iter().filter_map(|s| Some((s.kind.id()?, s.start - slots[own].start))).collect();
        let len = slots[block.end - 1].start + slots[block.end - 1].len - first;
        let gap = slots.get(1).map_or(0.0, |s| s.start - slots[0].start - slots[0].len);
        let others: Vec<Slot> = slots[..block.start].iter().chain(&slots[block.end..]).copied().collect();
        // Where the first of what moves would be.
        let want = to - held.grab - (slots[own].start - first);
        let mut places = Vec::new();
        let mut start = slots[0].start;
        for at in 0..=others.len() {
            let (before, after) = (at.checked_sub(1).map(|i| others[i].kind), others.get(at).map(|s| s.kind));
            if let Some(group) = place(kind, before, after, want > start + len / 2.0) {
                places.push((start, at, group));
            }
            start += others.get(at).map_or(0.0, |s| s.len + gap);
        }
        held.at = want.clamp(places.first()?.0, places.last()?.0) + slots[own].start - first;
        let near = |p: &(f32, usize, Option<GroupId>)| (p.0 - want).abs();
        let (_, at, group) = *places.iter().min_by(|a, b| near(a).total_cmp(&near(b)))?;
        if at == block.start && group == kind.group_before() {
            return None;
        }
        let moves = |id: TabId| held.with.iter().any(|w| w.0 == id.0);
        let before = others[at..].iter().find_map(|s| match s.kind {
            Kind::Tab { id, .. } => Some(id),
            // The group's first may be the one that leaves it.
            Kind::Sign { first, .. } => Some(first).filter(|id| !moves(*id)),
            Kind::Gap => None,
        });
        Some(Target { before, group })
    }
}

/// What moves together with the one at `own`.
fn block(slots: &[Slot], own: usize) -> std::ops::Range<usize> {
    let joined = |i: usize| matches!(slots[i].kind, Kind::Tab { joined: true, .. });
    match slots[own].kind {
        Kind::Sign { group, .. } => {
            let tabs = slots[own + 1..].iter().take_while(|s| s.kind.group_before() == Some(group)).count();
            own..own + 1 + tabs
        }
        _ if joined(own) => own..(own + 2).min(slots.len()),
        _ if own > 0 && joined(own - 1) => own - 1..own + 1,
        _ => own..own + 1,
    }
}

/// Whether `kind` may lie between these two, and the group it is in there. `past`:
/// it is held far beyond that place.
fn place(kind: Kind, before: Option<Kind>, after: Option<Kind>, past: bool) -> Option<Option<GroupId>> {
    let pinned = [before, after].map(|k| k.is_some_and(Kind::pinned));
    // Pinned tabs stay among themselves.
    let apart = if kind.pinned() { before.is_some() && !pinned[0] } else { pinned[1] };
    if apart || matches!(before, Some(Kind::Tab { joined: true, .. })) {
        return None;
    }
    let (left, right) = (before.and_then(Kind::group_after), after.and_then(Kind::group_before));
    if left.is_some() && left == right {
        return (!matches!(kind, Kind::Sign { .. })).then_some(left);
    }
    // At a group's end: its own stay in it until they are pulled out.
    Some(left.filter(|_| left == kind.group_before() && !past))
}

struct Track {
    /// Where it belongs.
    bounds: Rectangle,
    x: Spring,
    y: Spring,
    w: Spring,
    last: Option<Instant>,
    /// The window's size: with it, tabs change at once.
    window: Size,
    /// Fades in since then.
    born: Option<Instant>,
    bg: Color,
    bg_before: Color,
    bg_since: Option<Instant>,
}

impl Track {
    fn end(&self) -> f32 {
        self.bounds.x + self.x.off + self.bounds.width + self.w.off
    }
}

impl Tracks {
    pub fn place(&self, id: u64) -> Option<Rectangle> {
        self.0.borrow().tracks.get(&id).map(|t| t.bounds)
    }

    pub fn forget(&self, id: u64) {
        let mut all = self.0.borrow_mut();
        all.tracks.remove(&id);
        if all.held.as_ref().is_some_and(|h| h.id == id) {
            all.held = None;
        }
    }

    /// What was let go last had been moved.
    pub fn was_moved(&self) -> bool {
        self.0.borrow().moved
    }

    /// The press was for the tab itself: it follows the mouse from now on.
    pub fn hold(&self, id: u64) {
        let mut all = self.0.borrow_mut();
        all.held = all.pressed.take().filter(|h| h.id == id);
    }

    /// The tab glides from where it is to where it belongs.
    fn release(&self) {
        let all = &mut *self.0.borrow_mut();
        all.pressed = None;
        for (id, _) in all.held.take().filter(|h| h.moves).into_iter().flat_map(|h| h.with) {
            if let Some(t) = all.tracks.get_mut(&id) {
                t.last = Some(Instant::now());
            }
        }
    }

    /// What is being moved.
    fn moving(&self) -> Option<Vec<u64>> {
        self.0.borrow().held.as_ref().filter(|h| h.moves).map(|h| h.with.iter().map(|w| w.0).collect())
    }
}

/// How a new one comes in.
#[derive(Clone, Copy, PartialEq)]
pub enum Birth {
    /// From no width at all, pushing the others aside.
    Grows,
    Fades,
    /// It was always there.
    Never,
}

/// A tab: slides to its place when that changes, and its background passes from
/// one colour to the next.
pub fn glide<'a>(id: u64, tracks: &Tracks, birth: Birth, colors: [Color; 2], radius: f32, content: impl Into<El<'a>>) -> El<'a> {
    Element::new(Glide { content: content.into(), id, tracks: tracks.clone(), birth, colors, radius })
}

struct Glide<'a> {
    content: El<'a>,
    id: u64,
    tracks: Tracks,
    birth: Birth,
    /// Background, and the same with the mouse on it.
    colors: [Color; 2],
    radius: f32,
}

const BORN: Duration = Duration::from_millis(320);

impl Widget<Message, Theme, Renderer> for Glide<'_> {
    fn tag(&self) -> tree::Tag {
        // Its own kind, so that no other wrapper's tree is taken for it.
        struct Mark;
        tree::Tag::of::<Mark>()
    }

    as_content!();

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
        let drawing = matches!(event, Event::Window(window::Event::RedrawRequested(_)));
        if !drawing && !matches!(event, Event::Mouse(_)) {
            return;
        }
        let bounds = layout.bounds();
        let over = cursor.is_over(bounds);
        let bg = self.colors[over as usize];
        let now = Instant::now();
        let mut all = self.tracks.0.borrow_mut();
        let held = all.held.as_ref().filter(|h| h.moves);
        let held = held.and_then(|h| Some((h.axis, h.at + h.with.iter().find(|w| w.0 == self.id)?.1)));
        // The tabs of the start are simply there.
        let start = all.began.get_or_insert(now).elapsed() < Duration::from_millis(300);
        if !all.tracks.contains_key(&self.id) {
            let new = !start && self.birth != Birth::Never;
            // Where the tab beside it ends at this moment.
            let beside = all.tracks.values().filter(|t| t.bounds.y == bounds.y && t.bounds.x < bounds.x);
            let beside = beside.max_by(|a, b| a.bounds.x.total_cmp(&b.bounds.x)).map(|t| t.end() + bounds.x - t.bounds.x - t.bounds.width);
            let (x, w) = match self.birth {
                Birth::Grows if new => (beside.map_or(0.0, |end| end - bounds.x), -bounds.width),
                Birth::Fades if new => (-14.0, 0.0),
                _ => (0.0, 0.0),
            };
            let spring = |off| Spring { off, speed: 0.0 };
            let track = Track {
                bounds,
                x: spring(x),
                y: spring(0.0),
                w: spring(w),
                last: Some(now),
                window: viewport.size(),
                born: new.then_some(now),
                bg,
                bg_before: bg,
                bg_since: None,
            };
            all.tracks.insert(self.id, track);
        }
        let Some(t) = all.tracks.get_mut(&self.id) else { return };
        if t.bg != bg {
            t.bg_before = mix(t.bg_before, t.bg, t.bg_since.map_or(1.0, |s| ease(passed(s, LOOK_OUT))));
            t.bg = bg;
            t.bg_since = Some(now);
            shell.request_redraw();
        }
        if !drawing {
            return;
        }
        if t.bounds != bounds {
            t.x.off += t.bounds.x - bounds.x;
            t.y.off += t.bounds.y - bounds.y;
            t.w.off += t.bounds.width - bounds.width;
            t.bounds = bounds;
            t.last.get_or_insert(now);
        }
        if t.window != viewport.size() {
            t.window = viewport.size();
            (t.x, t.y, t.w) = Default::default();
        }
        if let Some((axis, at)) = held {
            let still = Spring::default();
            let away = |slot| Spring { off: at - slot, speed: 0.0 };
            (t.x, t.y) = match axis {
                Axis::Horizontal => (away(bounds.x), still),
                Axis::Vertical => (still, away(bounds.y)),
            };
            (t.w, t.last) = (still, None);
        }
        if let Some(last) = t.last {
            let dt = (now - last).min(LONGEST).as_secs_f32();
            for spring in [&mut t.x, &mut t.y, &mut t.w] {
                spring.step(dt);
            }
            let moves = !(t.x.rests() && t.y.rests() && t.w.rests());
            t.last = moves.then_some(now);
        }
        let ended = |s: &mut Option<Instant>, time| {
            if s.is_some_and(|s| passed(s, time) >= 1.0) {
                *s = None;
            }
            s.is_none()
        };
        let still = [t.last.is_none(), ended(&mut t.born, BORN), ended(&mut t.bg_since, LOOK_OUT)];
        if still.contains(&false) {
            next_frame(shell);
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let all = self.tracks.0.borrow();
        let Some(t) = all.tracks.get(&self.id) else { return };
        let bounds = layout.bounds();
        let offset = whole(Vector::new(t.x.off, t.y.off));
        let seen = t.born.map_or(1.0, |s| ease(passed(s, BORN)));
        let bg = t.bg_since.map_or(t.bg, |s| mix(t.bg_before, t.bg, ease(passed(s, LOOK_OUT))));
        // Above the others in the hand: they must not be seen through it.
        let held = all.held.as_ref().is_some_and(|h| h.moves && h.with.iter().any(|w| w.0 == self.id));
        let bg = if held { over(bg, crate::theme::tab_active_bg()) } else { bg };
        let width = whole(Vector::new((bounds.width + t.w.off).max(0.0), 0.0)).x;
        let shown = Rectangle { width, ..bounds };
        // What lies one above the other in the tab is drawn in the bounds of what is
        // visible. If those were the window's, all of it would change with every step.
        let Some(visible) = (*viewport - offset).intersection(&bounds) else { return };
        let before = renderer.fade(seen);
        renderer.with_translation(offset, |r| {
            if bg.a > 0.0 {
                let border = Border { radius: self.radius.into(), ..Border::default() };
                r.fill_quad(renderer::Quad { bounds: shown, border, ..Default::default() }, bg);
            }
            let draw = |r: &mut Renderer| self.content.as_widget().draw(&tree.children[0], r, theme, style, layout, cursor, &visible);
            if width < bounds.width { r.with_layer(shown, draw) } else { draw(r) }
        });
        renderer.set_opacity(before);
    }
}

/// `color` on a ground that nothing is seen through.
fn over(color: Color, ground: Color) -> Color {
    Color { a: 1.0, ..mix(Color { a: 1.0 - color.a, ..ground }, color, 0.5) }
}

pub type Piece<'a> = (Kind, El<'a>);

pub fn row<'a>(tracks: &Tracks, pieces: impl IntoIterator<Item = Piece<'a>>) -> El<'a> {
    strip(Axis::Horizontal, 0.0, tracks, pieces)
}

pub fn column<'a>(tracks: &Tracks, spacing: f32, pieces: impl IntoIterator<Item = Piece<'a>>) -> El<'a> {
    strip(Axis::Vertical, spacing, tracks, pieces)
}

fn strip<'a>(axis: Axis, spacing: f32, tracks: &Tracks, pieces: impl IntoIterator<Item = Piece<'a>>) -> El<'a> {
    let (kinds, children) = pieces.into_iter().unzip();
    Element::new(Strip { children, kinds, axis, spacing, tracks: tracks.clone() })
}

struct Strip<'a> {
    children: Vec<El<'a>>,
    kinds: Vec<Kind>,
    axis: Axis,
    spacing: f32,
    tracks: Tracks,
}

impl Strip<'_> {
    fn along(&self, x: f32, y: f32) -> f32 {
        match self.axis {
            Axis::Horizontal => x,
            Axis::Vertical => y,
        }
    }

    /// The tab under the mouse, in case the press turns out to be for it.
    fn press(&self, layout: Layout<'_>, cursor: mouse::Cursor) {
        let mut all = self.tracks.0.borrow_mut();
        (all.pressed, all.moved) = (None, false);
        let Some(p) = cursor.position() else { return };
        for (kind, place) in self.kinds.iter().zip(layout.children()) {
            if let Some(id) = kind.id().filter(|_| place.bounds().contains(p))
                && let Some(t) = all.tracks.get(&id)
            {
                let start = self.along(t.bounds.x + t.x.off, t.bounds.y + t.y.off);
                let from = self.along(p.x, p.y);
                let across = self.along(p.y, p.x);
                all.pressed = Some(Held { id, axis: self.axis, from, grab: from - start, across, moves: false, at: start, with: Vec::new() });
                return;
            }
        }
    }

    /// Whether the tab in hand has left the strip, with the mouse at `p`. The only one of
    /// a window takes the window along at once.
    fn is_out(&self, held: &Held, p: Point, strip: Rectangle, window: Rectangle) -> bool {
        let tabs = self.kinds.iter().filter(|k| **k != Kind::Gap);
        let alone = tabs.clone().all(|k| matches!(k, Kind::Tab { .. }))
            && match tabs.collect::<Vec<_>>()[..] {
                [_] => true,
                [Kind::Tab { joined, .. }, _] => *joined,
                _ => false,
            };
        if alone {
            return (self.along(p.x, p.y) - held.from).abs().max((self.along(p.y, p.x) - held.across).abs()) > SHAKE;
        }
        let beyond = |at: f32, start: f32, len: f32| (start - at).max(at - start - len) > PULL;
        match self.axis {
            Axis::Horizontal => beyond(p.y, strip.y, strip.height) || beyond(p.x, window.x, window.width),
            Axis::Vertical => beyond(p.x, strip.x, strip.width),
        }
    }

    fn drag(&self, layout: Layout<'_>, cursor: mouse::Cursor, shell: &mut Shell<'_, Message>, window: Rectangle) {
        let Some(p) = cursor.land().position() else { return };
        let mut all = self.tracks.0.borrow_mut();
        let Some(id) = all.held.as_ref().map(|h| h.id) else { return };
        let is_tab = self.kinds.iter().any(|k| matches!(k, Kind::Tab { id: tab, .. } if tab.0 == id));
        if let Some(held) = all.held.take_if(|h| is_tab && self.is_out(h, p, layout.bounds(), window)) {
            // Back to its place, should it stay after all.
            for (id, _) in &held.with {
                if let Some(t) = all.tracks.get_mut(id) {
                    t.last = Some(Instant::now());
                }
            }
            shell.publish(Message::TornOff(TabId(id), p, held.grab));
            shell.request_redraw();
            return;
        }
        let places = self.kinds.iter().zip(layout.children()).filter(|(kind, _)| **kind != Kind::Gap);
        let slots: Vec<Slot> = places
            .map(|(kind, place)| {
                let b = place.bounds();
                Slot { kind: *kind, start: self.along(b.x, b.y), len: self.along(b.width, b.height) }
            })
            .collect();
        if let Some(to) = all.drag(self.along(p.x, p.y), &slots) {
            shell.publish(Message::Moved(id, to));
        }
        frame_for_mouse(shell);
    }
}

impl Widget<Message, Theme, Renderer> for Strip<'_> {
    fn children(&self) -> Vec<Tree> {
        self.children.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.children);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let (w, h) = (Length::Shrink, Length::Shrink);
        let (items, trees) = (&mut self.children, &mut tree.children);
        let axis = match self.axis {
            Axis::Horizontal => flex::Axis::Horizontal,
            Axis::Vertical => flex::Axis::Vertical,
        };
        flex::resolve(axis, renderer, limits, w, h, Padding::ZERO, self.spacing, Alignment::Center, items, trees)
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            for ((child, state), layout) in self.children.iter_mut().zip(&mut tree.children).zip(layout.children()) {
                child.as_widget_mut().operate(state, layout, renderer, operation);
            }
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => self.press(layout, cursor),
            Event::Mouse(mouse::Event::CursorMoved { .. }) => self.drag(layout, cursor, shell, *viewport),
            // Without the focus the button may be let go unseen.
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) | Event::Window(window::Event::Unfocused) => {
                if self.tracks.moving().is_some() {
                    shell.request_redraw();
                }
                self.tracks.release();
            }
            _ => {}
        }
        // The tabs that are passed do not light up.
        let cursor = if self.tracks.moving().is_some() { mouse::Cursor::Unavailable } else { cursor };
        for ((child, state), layout) in self.children.iter_mut().zip(&mut tree.children).zip(layout.children()) {
            child.as_widget_mut().update(state, event, layout, cursor, renderer, clipboard, shell, viewport);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if self.tracks.moving().is_some() {
            return mouse::Interaction::default();
        }
        let all = self.children.iter().zip(&tree.children).zip(layout.children());
        all.map(|((child, state), layout)| child.as_widget().mouse_interaction(state, layout, cursor, viewport, renderer))
            .max()
            .unwrap_or_default()
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let moving = self.tracks.moving();
        let cursor = if moving.is_some() { mouse::Cursor::Unavailable } else { cursor };
        let mut above = Vec::new();
        for (((child, state), layout), kind) in self.children.iter().zip(&tree.children).zip(layout.children()).zip(&self.kinds) {
            if kind.id().is_some_and(|id| moving.as_ref().is_some_and(|all| all.contains(&id))) {
                above.push((child, state, layout));
            } else {
                child.as_widget().draw(state, renderer, theme, style, layout, cursor, viewport);
            }
        }
        for (child, state, place) in above {
            renderer.with_layer(layout.bounds(), |r| child.as_widget().draw(state, r, theme, style, place, cursor, viewport));
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        overlay::from_children(&mut self.children, tree, layout, renderer, viewport, translation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: u64) -> Kind {
        Kind::Tab { id: TabId(id), pinned: false, group: None, joined: false }
    }

    fn slots_of(all: &[(Kind, f32)]) -> Vec<Slot> {
        let mut start = 0.0;
        let place = |&(kind, len): &(Kind, f32)| {
            let slot = Slot { kind, start, len };
            start += len;
            slot
        };
        all.iter().map(place).collect()
    }

    /// One pinned tab of 40, then three of 100.
    fn slots() -> Vec<Slot> {
        let pinned = Kind::Tab { id: TabId(1), pinned: true, group: None, joined: false };
        slots_of(&[(pinned, 40.0), (tab(2), 100.0), (tab(3), 100.0), (tab(4), 100.0)])
    }

    /// A tab, a group of two with a sign of 50, a tab.
    fn grouped() -> Vec<Slot> {
        let [a, b] = [2, 3].map(|id| Kind::Tab { id: TabId(id), pinned: false, group: Some(GroupId(9)), joined: false });
        let sign = Kind::Sign { group: GroupId(9), first: TabId(2), collapsed: false };
        slots_of(&[(tab(1), 100.0), (sign, 50.0), (a, 100.0), (b, 100.0), (tab(4), 100.0)])
    }

    fn held(id: u64, from: f32, start: f32) -> All {
        let held = Held { id, axis: Axis::Horizontal, from, grab: from - start, across: 0.0, moves: false, at: start, with: Vec::new() };
        All { held: Some(held), ..All::default() }
    }

    /// Before tab `id`, or at the end with 0, in no group.
    fn before(id: u64) -> Option<Target> {
        Some(Target { before: (id > 0).then_some(TabId(id)), group: None })
    }

    fn inside(id: u64) -> Option<Target> {
        Some(Target { before: (id > 0).then_some(TabId(id)), group: Some(GroupId(9)) })
    }

    #[test]
    fn a_tab_stays_under_the_mouse() {
        let mut all = held(2, 60.0, 40.0);
        assert_eq!(all.drag(63.0, &slots()), None);
        assert!(!all.held.as_ref().unwrap().moves, "a click with a shaking hand");
        // It starts where it is, not with a jump.
        all.drag(64.0, &slots());
        assert_eq!(all.held.as_ref().unwrap().at, 40.0);
        for step in 1..45 {
            assert_eq!(all.drag(64.0 + step as f32, &slots()), None, "{step}");
            assert_eq!(all.held.as_ref().unwrap().at, 40.0 + step as f32);
        }
        // Past the middle between two places it belongs to the next one.
        assert_eq!(all.drag(64.0 + 51.0, &slots()), before(4));
        assert_eq!(all.drag(64.0 + 151.0, &slots()), before(0));
    }

    #[test]
    fn it_does_not_leave_its_kind_or_the_strip() {
        let mut all = held(4, 250.0, 240.0);
        assert_eq!(all.drag(-500.0, &slots()), before(2), "not among the pinned ones");
        assert_eq!(all.held.as_ref().unwrap().at, 40.0);
        assert_eq!(all.drag(900.0, &slots()), None);
        assert_eq!(all.held.as_ref().unwrap().at, 240.0);
        let mut pinned = held(1, 10.0, 0.0);
        assert_eq!(pinned.drag(300.0, &slots()), None);
        assert_eq!(pinned.held.as_ref().unwrap().at, 0.0);
    }

    #[test]
    fn two_places_do_not_fight_for_it() {
        // After the move the slots are the same, only the tab's own is another.
        let mut all = held(2, 60.0, 40.0);
        all.drag(64.0, &slots());
        assert_eq!(all.drag(115.0, &slots()), before(4));
        let mut after = slots();
        (after[1].kind, after[2].kind) = (tab(3), tab(2));
        assert_eq!(all.drag(115.0, &after), None);
        assert_eq!(all.held.as_ref().unwrap().at, 91.0);
    }

    #[test]
    fn a_tab_joins_a_group_where_it_is_put_and_leaves_it() {
        // `moved` from where it was pressed, 4 of it to notice that it is a move.
        let drag = |id, start: f32, moved: f32| held(id, start + 10.0, start).drag(start + 10.0 + moved + 4.0f32.copysign(moved), &grouped());
        assert_eq!(drag(1, 0.0, 20.0), None);
        assert_eq!(drag(1, 0.0, 40.0), inside(2), "behind the sign");
        assert_eq!(drag(1, 0.0, 140.0), inside(3));
        assert_eq!(drag(1, 0.0, 240.0), before(4), "past the group");
        assert_eq!(drag(4, 350.0, -40.0), None);
        assert_eq!(drag(4, 350.0, -60.0), inside(3));
        assert_eq!(drag(4, 350.0, -230.0), before(2), "before the sign");
        assert_eq!(drag(2, 150.0, 60.0), inside(4));
        assert_eq!(drag(2, 150.0, -40.0), before(2 + 1), "before the sign, which is the next one's now");
        assert_eq!(drag(3, 250.0, 60.0), before(0));
        // The last of all: pulled out of the group without passing another.
        let last = &grouped()[..4];
        let pull = |moved: f32| held(3, 260.0, 250.0).drag(264.0 + moved, last);
        assert_eq!(pull(40.0), None);
        assert_eq!(pull(60.0), before(0));
    }

    #[test]
    fn a_sign_takes_its_tabs_along() {
        let mut all = held(9, 110.0, 100.0);
        assert_eq!(all.drag(114.0 + 60.0, &grouped()), before(0));
        assert_eq!(all.held.as_ref().unwrap().with, [(9, 0.0), (2, 50.0), (3, 150.0)]);
        assert!(all.moved);
        assert_eq!(held(9, 110.0, 100.0).drag(106.0 - 60.0, &grouped()), before(1));
        // Another group's tabs are not torn apart by it.
        let mut two = grouped();
        two.insert(0, Slot { kind: Kind::Sign { group: GroupId(8), first: TabId(1), collapsed: false }, start: -50.0, len: 50.0 });
        two[1].kind = Kind::Tab { id: TabId(1), pinned: false, group: Some(GroupId(8)), joined: false };
        for moved in [-30.0, -60.0, -74.0] {
            assert_eq!(held(9, 110.0, 100.0).drag(106.0 + moved, &two), None, "{moved}");
        }
        assert_eq!(held(9, 110.0, 100.0).drag(106.0 - 76.0, &two), before(1));
    }

    #[test]
    fn two_side_by_side_move_together_and_let_nothing_between() {
        let mut slots = slots();
        slots[1].kind = Kind::Tab { id: TabId(2), pinned: false, group: None, joined: true };
        let mut all = held(3, 150.0, 140.0);
        assert_eq!(all.drag(154.0 + 51.0, &slots), before(0));
        assert_eq!(all.held.as_ref().unwrap().with, [(2, -100.0), (3, 0.0)]);
        let left = |moved: f32| held(4, 250.0, 240.0).drag(246.0 - moved, &slots);
        assert_eq!(left(60.0), None);
        assert_eq!(left(99.0), None);
        assert_eq!(left(101.0), before(2));
    }

    #[test]
    fn only_the_tab_that_was_pressed_is_held() {
        let tracks = Tracks::default();
        let pressed = || held(2, 60.0, 40.0).held;
        tracks.0.borrow_mut().pressed = pressed();
        tracks.hold(3);
        assert!(tracks.0.borrow().held.is_none());
        tracks.0.borrow_mut().pressed = pressed();
        tracks.hold(2);
        assert!(tracks.0.borrow().held.is_some());
        tracks.forget(2);
        assert!(tracks.0.borrow().held.is_none());
        // Let go before the app heard of the press.
        tracks.0.borrow_mut().pressed = pressed();
        tracks.release();
        tracks.hold(2);
        assert!(tracks.0.borrow().held.is_none());
    }
}
