//! Movement. Everything here draws itself frame by frame and asks for the next
//! frame only while something moves; the app does not hear of it.

use crate::app::Message;
use crate::frame::{self, Part};
use crate::view::El;
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, overlay, renderer};
use iced::{Background, Border, Color, Element, Event, Length, Padding, Rectangle, Renderer, Size, Theme, Vector, window};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

const FRAME: Duration = Duration::from_millis(8);
const HOVER: Duration = Duration::from_millis(130);
const GLIDE: Duration = Duration::from_millis(210);

/// Quick at first, then settling.
fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

fn passed(since: Instant, time: Duration) -> f32 {
    (since.elapsed().as_secs_f32() / time.as_secs_f32()).min(1.0)
}

fn next_frame(shell: &mut Shell<'_, Message>) {
    shell.request_redraw_at(Instant::now() + FRAME);
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    // Each colour counts as much as it can be seen; else a faint white on its
    // way to a dark grey would light up in between.
    let (x, y) = (a.a * (1.0 - t), b.a * t);
    let all = x + y;
    if all <= 0.0 {
        return Color { a: 0.0, ..b };
    }
    let m = |p: f32, q: f32| (p * x + q * y) / all;
    Color { r: m(a.r, b.r), g: m(a.g, b.g), b: m(a.b, b.b), a: all }
}

/// The parts of a wrapper that are those of what it wraps.
macro_rules! as_content {
    () => {
        fn size(&self) -> Size<Length> {
            self.content.as_widget().size()
        }
        fn size_hint(&self) -> Size<Length> {
            self.content.as_widget().size_hint()
        }
        fn children(&self) -> Vec<Tree> {
            vec![Tree::new(&self.content)]
        }
        fn diff(&self, tree: &mut Tree) {
            tree.diff_children(std::slice::from_ref(&self.content));
        }
        fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
            self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
        }
        fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
            self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
        }
        fn mouse_interaction(
            &self,
            tree: &Tree,
            layout: Layout<'_>,
            cursor: mouse::Cursor,
            viewport: &Rectangle,
            renderer: &Renderer,
        ) -> mouse::Interaction {
            self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
        }
        fn overlay<'b>(
            &'b mut self,
            tree: &'b mut Tree,
            layout: Layout<'b>,
            renderer: &Renderer,
            viewport: &Rectangle,
            translation: Vector,
        ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
            self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
        }
    };
}

// ---------- buttons ----------

/// iced's button, but its look passes from one state to the next.
pub fn button<'a>(content: impl Into<El<'a>>) -> Button<'a> {
    let content = content.into();
    let size = content.as_widget().size_hint();
    Button {
        content,
        on_press: None,
        width: size.width.fluid(),
        height: size.height.fluid(),
        padding: iced::widget::button::DEFAULT_PADDING,
        style: Box::new(iced::widget::button::primary),
    }
}

pub mod button {
    pub use iced::widget::button::{Status, Style};
}

type StyleFn<'a> = Box<dyn Fn(&Theme, button::Status) -> button::Style + 'a>;

pub struct Button<'a> {
    content: El<'a>,
    on_press: Option<Message>,
    width: Length,
    height: Length,
    padding: Padding,
    style: StyleFn<'a>,
}

impl<'a> Button<'a> {
    pub fn on_press(self, m: Message) -> Self {
        self.on_press_maybe(Some(m))
    }
    pub fn on_press_maybe(mut self, m: Option<Message>) -> Self {
        self.on_press = m;
        self
    }
    pub fn width(mut self, w: impl Into<Length>) -> Self {
        self.width = w.into();
        self
    }
    pub fn height(mut self, h: impl Into<Length>) -> Self {
        self.height = h.into();
        self
    }
    pub fn padding(mut self, p: impl Into<Padding>) -> Self {
        self.padding = p.into();
        self
    }
    pub fn style(mut self, style: impl Fn(&Theme, button::Status) -> button::Style + 'a) -> Self {
        self.style = Box::new(style);
        self
    }

    fn status(&self, held: bool, layout: Layout<'_>, cursor: mouse::Cursor) -> button::Status {
        match (&self.on_press, cursor.is_over(layout.bounds())) {
            (None, _) => button::Status::Disabled,
            (_, false) => button::Status::Active,
            (_, true) if held => button::Status::Pressed,
            _ => button::Status::Hovered,
        }
    }
}

struct Pressing {
    held: bool,
    now: button::Status,
    before: button::Status,
    since: Option<Instant>,
}

fn styles_between(a: button::Style, b: button::Style, t: f32) -> button::Style {
    let color = |s: &button::Style| match s.background {
        Some(Background::Color(c)) => Some(c),
        None => Some(Color::TRANSPARENT),
        Some(_) => None,
    };
    let background = match (color(&a), color(&b)) {
        (Some(x), Some(y)) => Some(Background::Color(mix(x, y, t))),
        _ => b.background,
    };
    button::Style {
        background,
        text_color: mix(a.text_color, b.text_color, t),
        border: Border { color: mix(a.border.color, b.border.color, t), ..b.border },
        ..b
    }
}

impl Widget<Message, Theme, Renderer> for Button<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Pressing>()
    }

    fn state(&self) -> tree::State {
        let rest = if self.on_press.is_some() { button::Status::Active } else { button::Status::Disabled };
        tree::State::new(Pressing { held: false, now: rest, before: rest, since: None })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size { width: self.width, height: self.height }
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::padded(limits, self.width, self.height, self.padding, |limits| {
            self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
        })
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            let inside = layout.children().next().unwrap();
            self.content.as_widget_mut().operate(&mut tree.children[0], inside, renderer, operation);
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
        let inside = layout.children().next().unwrap();
        self.content.as_widget_mut().update(&mut tree.children[0], event, inside, cursor, renderer, clipboard, shell, viewport);
        let state = tree.state.downcast_mut::<Pressing>();
        if !shell.is_event_captured() {
            match event {
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                    if self.on_press.is_some() && cursor.is_over(layout.bounds()) =>
                {
                    state.held = true;
                    shell.capture_event();
                }
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.held => {
                    state.held = false;
                    if let Some(m) = self.on_press.as_ref().filter(|_| cursor.is_over(layout.bounds())) {
                        shell.publish(m.clone());
                    }
                    shell.capture_event();
                }
                _ => {}
            }
        }
        let status = self.status(state.held, layout, cursor);
        if status != state.now {
            // Turning round halfway starts from halfway.
            let left = state.since.map_or(0.0, |s| 1.0 - passed(s, HOVER));
            let back = if status == state.before { HOVER.mul_f32(left) } else { Duration::ZERO };
            state.before = state.now;
            state.now = status;
            state.since = Instant::now().checked_sub(back);
            shell.request_redraw();
        }
        if matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            match state.since {
                Some(s) if passed(s, HOVER) < 1.0 => next_frame(shell),
                _ => state.since = None,
            }
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<Pressing>();
        let mut style = (self.style)(theme, state.now);
        if let Some(since) = state.since {
            style = styles_between((self.style)(theme, state.before), style, ease(passed(since, HOVER)));
        }
        let seen = !matches!(style.background, None | Some(Background::Color(Color { a: 0.0, .. })));
        if seen || style.border.width > 0.0 {
            let quad = renderer::Quad { bounds: layout.bounds(), border: style.border, shadow: style.shadow, snap: style.snap };
            renderer.fill_quad(quad, style.background.unwrap_or(Background::Color(Color::TRANSPARENT)));
        }
        let inside = layout.children().next().unwrap();
        let style = renderer::Style { text_color: style.text_color };
        self.content.as_widget().draw(&tree.children[0], renderer, theme, &style, inside, cursor, viewport);
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        match self.on_press.is_some() && cursor.is_over(layout.bounds()) {
            true => mouse::Interaction::Pointer,
            false => mouse::Interaction::default(),
        }
    }
}

impl<'a> From<Button<'a>> for El<'a> {
    fn from(b: Button<'a>) -> Self {
        Element::new(b)
    }
}

// ---------- things that appear ----------

/// Fades its content in, coming from `from` on its way. A new `key` means new
/// content and starts again.
pub fn appear<'a>(key: impl std::hash::Hash, from: (f32, f32), ms: u64, content: impl Into<El<'a>>) -> Appear<'a> {
    use std::hash::Hasher;
    let mut h = std::hash::DefaultHasher::new();
    key.hash(&mut h);
    Appear { content: content.into(), key: h.finish(), from: Vector::new(from.0, from.1), time: Duration::from_millis(ms), tell: None }
}

pub struct Appear<'a> {
    content: El<'a>,
    key: u64,
    from: Vector,
    time: Duration,
    tell: Option<fn(Rectangle) -> Message>,
}

impl Appear<'_> {
    /// Unfolds from its upper edge, and says how much of it there is each time
    /// that changes: the page's window has to make room.
    pub fn unfold(mut self, tell: fn(Rectangle) -> Message) -> Self {
        self.tell = Some(tell);
        self
    }

    fn visible(&self, bounds: Rectangle, t: f32) -> Rectangle {
        Rectangle { height: (bounds.height * (0.35 + 0.65 * t)).round(), ..bounds }
    }
}

struct Appearing {
    key: u64,
    since: Option<Instant>,
    told: Rectangle,
}

impl Appearing {
    fn at(&self, time: Duration) -> f32 {
        self.since.map_or(0.0, |s| ease(passed(s, time)))
    }
}

impl Widget<Message, Theme, Renderer> for Appear<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Appearing>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Appearing { key: self.key, since: None, told: Rectangle::default() })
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
        if !matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            return;
        }
        let state = tree.state.downcast_mut::<Appearing>();
        if state.key != self.key {
            *state = Appearing { key: self.key, since: None, told: Rectangle::default() };
        }
        state.since.get_or_insert_with(Instant::now);
        let t = state.at(self.time);
        if t < 1.0 {
            next_frame(shell);
        }
        if let Some(tell) = self.tell {
            let now = self.visible(layout.bounds(), t);
            if now != state.told {
                state.told = now;
                shell.publish(tell(now));
            }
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
        let state = tree.state.downcast_ref::<Appearing>();
        let t = if state.key == self.key { state.at(self.time) } else { 0.0 };
        let draw = |r: &mut Renderer| self.content.as_widget().draw(&tree.children[0], r, theme, style, layout, cursor, viewport);
        if t >= 1.0 {
            return draw(renderer);
        }
        let before = renderer.fade(t);
        let moved = |r: &mut Renderer| r.with_translation(self.from * (1.0 - t), draw);
        match self.tell {
            Some(_) => renderer.with_layer(self.visible(layout.bounds(), t), moved),
            None => moved(renderer),
        }
        renderer.set_opacity(before);
    }
}

impl<'a> From<Appear<'a>> for El<'a> {
    fn from(a: Appear<'a>) -> Self {
        Element::new(a)
    }
}

// ---------- tabs ----------

/// Where each tab is and was. Kept by the app: iced knows widgets only by their
/// place in a row, and the place is what changes.
#[derive(Clone, Default)]
pub struct Tracks(Rc<RefCell<HashMap<u64, Track>>>);

struct Track {
    bounds: Rectangle,
    from: Vector,
    moved: Option<Instant>,
    /// Fades in since then.
    born: Option<Instant>,
    bg: Color,
    bg_before: Color,
    bg_since: Option<Instant>,
}

impl Tracks {
    pub fn place(&self, id: u64) -> Option<Rectangle> {
        self.0.borrow().get(&id).map(|t| t.bounds)
    }

    pub fn forget(&self, id: u64) {
        self.0.borrow_mut().remove(&id);
    }
}

/// A tab: slides to its place when that changes, and its background passes from
/// one colour to the next.
pub fn glide<'a>(id: u64, tracks: &Tracks, colors: [Color; 2], radius: f32, content: impl Into<El<'a>>) -> El<'a> {
    Element::new(Glide { content: content.into(), id, tracks: tracks.clone(), colors, radius })
}

struct Glide<'a> {
    content: El<'a>,
    id: u64,
    tracks: Tracks,
    /// Background, and the same with the mouse on it.
    colors: [Color; 2],
    radius: f32,
}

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
        let bg = self.colors[cursor.is_over(bounds) as usize];
        let now = Instant::now();
        let mut all = self.tracks.0.borrow_mut();
        // The tabs of the start are simply there.
        let first = all.values().all(|t| t.born.is_none() && t.moved.is_none()) && all.len() < 2;
        let t = all.entry(self.id).or_insert_with(|| Track {
            bounds,
            from: Vector::new(-26.0, 0.0),
            moved: (!first).then_some(now),
            born: (!first).then_some(now),
            bg,
            bg_before: bg,
            bg_since: None,
        });
        if t.bg != bg {
            t.bg_before = mix(t.bg_before, t.bg, t.bg_since.map_or(1.0, |s| ease(passed(s, HOVER))));
            t.bg = bg;
            t.bg_since = Some(now);
            shell.request_redraw();
        }
        if !drawing {
            return;
        }
        if t.bounds != bounds {
            if t.bounds.size() == bounds.size() {
                let left = t.moved.map_or(0.0, |s| 1.0 - ease(passed(s, GLIDE)));
                t.from = t.from * left + (t.bounds.position() - bounds.position());
                t.moved = Some(now);
            } else {
                // All tabs change together, or the window does.
                t.moved = None;
            }
            t.bounds = bounds;
        }
        let ended = |s: &mut Option<Instant>, time| {
            if s.is_some_and(|s| passed(s, time) >= 1.0) {
                *s = None;
            }
            s.is_none()
        };
        let still = [ended(&mut t.moved, GLIDE), ended(&mut t.born, GLIDE), ended(&mut t.bg_since, HOVER)];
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
        let (offset, seen, bg) = match self.tracks.0.borrow().get(&self.id) {
            Some(t) => (
                t.from * t.moved.map_or(0.0, |s| 1.0 - ease(passed(s, GLIDE))),
                t.born.map_or(1.0, |s| ease(passed(s, GLIDE))),
                t.bg_since.map_or(t.bg, |s| mix(t.bg_before, t.bg, ease(passed(s, HOVER)))),
            ),
            None => (Vector::ZERO, 0.0, Color::TRANSPARENT),
        };
        let draw = |r: &mut Renderer| {
            if bg.a > 0.0 {
                let border = Border { radius: self.radius.into(), ..Border::default() };
                r.fill_quad(renderer::Quad { bounds: layout.bounds(), border, ..Default::default() }, bg);
            }
            self.content.as_widget().draw(&tree.children[0], r, theme, style, layout, cursor, viewport);
        };
        let before = renderer.fade(seen);
        if offset == Vector::ZERO { draw(renderer) } else { renderer.with_translation(offset, draw) }
        renderer.set_opacity(before);
    }
}

/// Tells Windows where a part of the window is that it takes care of.
pub fn part<'a>(part: Part, content: impl Into<El<'a>>) -> El<'a> {
    Element::new(Marked { content: content.into(), part })
}

struct Marked<'a> {
    content: El<'a>,
    part: Part,
}

impl Widget<Message, Theme, Renderer> for Marked<'_> {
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
        frame::set_part(self.part, layout.bounds());
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }
}

// ---------- scrolling ----------

/// Turns the steps of the mouse wheel into a movement of the scrollable inside.
pub fn smooth<'a>(content: impl Into<El<'a>>) -> El<'a> {
    Element::new(Smooth { content: content.into() })
}

struct Smooth<'a> {
    content: El<'a>,
}

#[derive(Default)]
struct Rolling {
    /// Pixels still to go.
    left: f32,
    last: Option<Instant>,
}

/// One step of the wheel, as in Chromium.
const STEP: f32 = 100.0;
/// After this long, about a third of the way is left.
const COAST: f32 = 0.055;

impl Widget<Message, Theme, Renderer> for Smooth<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Rolling>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Rolling::default())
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
        let state = tree.state.downcast_mut::<Rolling>();
        match event {
            Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x: 0.0, y } })
                if cursor.is_over(layout.bounds()) =>
            {
                // Turning the wheel back stops at once.
                if state.left * y < 0.0 {
                    state.left = 0.0;
                }
                state.left += y * STEP;
                shell.capture_event();
                shell.request_redraw();
                return;
            }
            Event::Window(window::Event::RedrawRequested(_)) if state.left != 0.0 => {
                let now = Instant::now();
                let dt = state.last.map_or(FRAME, |l| now - l).min(Duration::from_millis(40));
                let mut part = state.left * (1.0 - (-dt.as_secs_f32() / COAST).exp());
                if state.left.abs() < 0.8 {
                    part = state.left;
                }
                state.left -= part;
                state.last = (state.left != 0.0).then_some(now);
                if state.left != 0.0 {
                    next_frame(shell);
                }
                let roll = Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Pixels { x: 0.0, y: part } });
                self.content.as_widget_mut().update(&mut tree.children[0], &roll, layout, cursor, renderer, clipboard, shell, viewport);
            }
            _ => {}
        }
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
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
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }
}

// ---------- loading ----------

/// How far a page has loaded, as a line along the bottom of what it is put on.
/// `key` is the tab. Runs to the end and fades once the page is there.
pub struct Loading {
    pub key: u64,
    pub on: bool,
    pub done: f32,
    pub height: f32,
    pub inset: f32,
    pub color: Color,
}

struct Running {
    key: u64,
    shown: f32,
    seen: f32,
    last: Option<Instant>,
}

impl Widget<Message, Theme, Renderer> for Loading {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Running>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Running { key: self.key, shown: 0.0, seen: 0.0, last: None })
    }

    fn size(&self) -> Size<Length> {
        Size { width: Length::Fill, height: Length::Fill }
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        if !matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            return;
        }
        let s = tree.state.downcast_mut::<Running>();
        if s.key != self.key {
            let (shown, seen) = if self.on { (self.done, 1.0) } else { (0.0, 0.0) };
            *s = Running { key: self.key, shown, seen, last: None };
        }
        let now = Instant::now();
        let dt = s.last.map_or(FRAME, |l| now - l).min(Duration::from_millis(40)).as_secs_f32();
        let toward = |from: f32, to: f32, time: f32| to + (from - to) * (-dt / time).exp();
        if self.on {
            if s.seen < 1.0 && s.shown > self.done {
                s.shown = 0.0;
            }
            s.seen = (s.seen + dt / 0.1).min(1.0);
            s.shown = toward(s.shown, self.done.clamp(0.08, 1.0).max(s.shown), 0.16);
        } else if s.seen > 0.0 {
            s.shown = toward(s.shown, 1.0, 0.05);
            s.seen = (s.seen - dt / 0.3).max(0.0);
            if s.seen == 0.0 {
                s.shown = 0.0;
            }
        }
        let moving = if self.on { self.done.max(0.08) - s.shown > 0.002 || s.seen < 1.0 } else { s.seen > 0.0 };
        s.last = moving.then_some(now);
        if moving {
            next_frame(shell);
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let s = tree.state.downcast_ref::<Running>();
        if s.key != self.key || s.seen <= 0.0 {
            return;
        }
        let b = layout.bounds();
        let bounds = Rectangle {
            x: b.x + self.inset,
            y: b.y + b.height - self.height,
            width: (b.width - 2.0 * self.inset) * s.shown,
            height: self.height,
        };
        let border = Border { radius: (self.height / 2.0).into(), ..Border::default() };
        renderer.fill_quad(renderer::Quad { bounds, border, ..Default::default() }, Color { a: self.color.a * s.seen, ..self.color });
    }
}

impl<'a> From<Loading> for El<'a> {
    fn from(l: Loading) -> Self {
        Element::new(l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_pass_without_a_detour() {
        let red = Color::from_rgb(1.0, 0.0, 0.0);
        assert_eq!(mix(red, Color::WHITE, 0.0), red);
        assert_eq!(mix(red, Color::WHITE, 1.0), Color::WHITE);
        // From nothing: the new colour getting stronger, not a dark one.
        assert_eq!(mix(Color::TRANSPARENT, red, 0.5), Color { a: 0.5, ..red });
        assert_eq!(mix(red, Color::TRANSPARENT, 0.5), Color { a: 0.5, ..red });
        // A faint white on its way to a dark grey gets no lighter than what it
        // would be on black.
        let (faint, grey) = (Color { a: 0.05, ..Color::WHITE }, Color::from_rgb(0.2, 0.2, 0.2));
        let half = mix(faint, grey, 0.5);
        assert!(half.r * half.a < 0.2, "{half:?}");
        assert_eq!((ease(0.0), ease(1.0), ease(2.0)), (0.0, 1.0, 1.0));
    }
}
