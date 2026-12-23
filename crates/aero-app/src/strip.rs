//! The tabs, in a row or a column. A tab in the user's hand stays under the mouse
//! and above the others, which make room; let go, it glides to its place.

use crate::anim::{LONGEST, LOOK_OUT, Spring, as_content, ease, frame_for_mouse, mix, next_frame, passed, whole};
use crate::app::Message;
use crate::view::El;
use aero_core::ids::TabId;
use iced::advanced::layout::flex;
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, overlay, renderer};
use iced::{Alignment, Border, Color, Element, Event, Length, Padding, Rectangle, Renderer, Size, Theme, Vector, window};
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
    /// A press with a shaking hand is still a click.
    moves: bool,
    /// Where the tab is now.
    at: f32,
}

/// Where a tab belongs.
#[derive(Clone, Copy)]
struct Slot {
    id: u64,
    pinned: bool,
    start: f32,
}

/// So far the mouse may move in a click.
const SHAKE: f32 = 4.0;

impl All {
    /// The mouse is at `to`. The tab stays under it, as far as the strip goes.
    /// Tells where the tab belongs now, if that is another place than before.
    fn drag(&mut self, to: f32, slots: &[Slot]) -> Option<usize> {
        let held = self.held.as_mut()?;
        if !held.moves {
            if (to - held.from).abs() < SHAKE {
                return None;
            }
            held.moves = true;
            held.grab += (to - held.from).clamp(-SHAKE, SHAKE);
        }
        let own = slots.iter().position(|s| s.id == held.id)?;
        // Pinned tabs stay among themselves.
        let group = || slots.iter().enumerate().filter(|(_, s)| s.pinned == slots[own].pinned);
        let (first, last) = (group().next()?.1.start, group().next_back()?.1.start);
        held.at = (to - held.grab).clamp(first, last);
        let near = group().min_by(|a, b| (a.1.start - held.at).abs().total_cmp(&(b.1.start - held.at).abs()))?.0;
        (near != own).then_some(near)
    }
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

    /// The press was for the tab itself: it follows the mouse from now on.
    pub fn hold(&self, id: u64) {
        let mut all = self.0.borrow_mut();
        all.held = all.pressed.take().filter(|h| h.id == id);
    }

    /// The tab glides from where it is to where it belongs.
    fn release(&self) {
        let all = &mut *self.0.borrow_mut();
        all.pressed = None;
        if let Some(held) = all.held.take().filter(|h| h.moves)
            && let Some(t) = all.tracks.get_mut(&held.id)
        {
            t.last = Some(Instant::now());
        }
    }

    /// The tab that is being moved.
    fn moving(&self) -> Option<u64> {
        self.0.borrow().held.as_ref().filter(|h| h.moves).map(|h| h.id)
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
        let held = all.held.as_ref().filter(|h| h.moves && h.id == self.id).map(|h| (h.axis, h.at));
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

/// What a strip holds: a tab with its number and whether it is pinned, or
/// something between two tabs.
pub type Piece<'a> = (Option<(TabId, bool)>, El<'a>);

pub fn row<'a>(tracks: &Tracks, pieces: impl IntoIterator<Item = Piece<'a>>) -> El<'a> {
    strip(Axis::Horizontal, 0.0, tracks, pieces)
}

pub fn column<'a>(tracks: &Tracks, spacing: f32, pieces: impl IntoIterator<Item = Piece<'a>>) -> El<'a> {
    strip(Axis::Vertical, spacing, tracks, pieces)
}

fn strip<'a>(axis: Axis, spacing: f32, tracks: &Tracks, pieces: impl IntoIterator<Item = Piece<'a>>) -> El<'a> {
    let (tabs, children) = pieces.into_iter().unzip();
    Element::new(Strip { children, tabs, axis, spacing, tracks: tracks.clone() })
}

struct Strip<'a> {
    children: Vec<El<'a>>,
    tabs: Vec<Option<(TabId, bool)>>,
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
        all.pressed = None;
        let Some(p) = cursor.position() else { return };
        for (tab, place) in self.tabs.iter().zip(layout.children()) {
            if let Some((id, _)) = tab.filter(|_| place.bounds().contains(p))
                && let Some(t) = all.tracks.get(&id.0)
            {
                let start = self.along(t.bounds.x + t.x.off, t.bounds.y + t.y.off);
                let from = self.along(p.x, p.y);
                all.pressed = Some(Held { id: id.0, axis: self.axis, from, grab: from - start, moves: false, at: start });
                return;
            }
        }
    }

    fn drag(&self, layout: Layout<'_>, cursor: mouse::Cursor, shell: &mut Shell<'_, Message>) {
        let Some(p) = cursor.land().position() else { return };
        let mut all = self.tracks.0.borrow_mut();
        let Some(id) = all.held.as_ref().map(|h| h.id) else { return };
        let places = self.tabs.iter().zip(layout.children());
        let slots: Vec<Slot> = places
            .filter_map(|(tab, place)| {
                let ((id, pinned), b) = ((*tab)?, place.bounds());
                Some(Slot { id: id.0, pinned, start: self.along(b.x, b.y) })
            })
            .collect();
        if let Some(to) = all.drag(self.along(p.x, p.y), &slots) {
            shell.publish(Message::TabMoved(TabId(id), to));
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
            Event::Mouse(mouse::Event::CursorMoved { .. }) => self.drag(layout, cursor, shell),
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
        let mut above = None;
        for (((child, state), layout), tab) in self.children.iter().zip(&tree.children).zip(layout.children()).zip(&self.tabs) {
            if moving.is_some() && tab.map(|(id, _)| id.0) == moving {
                above = Some((child, state, layout));
            } else {
                child.as_widget().draw(state, renderer, theme, style, layout, cursor, viewport);
            }
        }
        if let Some((child, state, place)) = above {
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

    /// One pinned tab of 40, then three of 100.
    fn slots() -> [Slot; 4] {
        [(1, true, 0.0), (2, false, 40.0), (3, false, 140.0), (4, false, 240.0)].map(|(id, pinned, start)| Slot { id, pinned, start })
    }

    fn held(id: u64, from: f32, start: f32) -> All {
        let held = Held { id, axis: Axis::Horizontal, from, grab: from - start, moves: false, at: start };
        All { held: Some(held), ..All::default() }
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
        assert_eq!(all.drag(64.0 + 51.0, &slots()), Some(2));
        assert_eq!(all.drag(64.0 + 151.0, &slots()), Some(3));
    }

    #[test]
    fn it_does_not_leave_its_kind_or_the_strip() {
        let mut all = held(4, 250.0, 240.0);
        assert_eq!(all.drag(-500.0, &slots()), Some(1), "not among the pinned ones");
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
        assert_eq!(all.drag(115.0, &slots()), Some(2));
        let mut after = slots();
        (after[1].id, after[2].id) = (3, 2);
        assert_eq!(all.drag(115.0, &after), None);
        assert_eq!(all.held.as_ref().unwrap().at, 91.0);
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
