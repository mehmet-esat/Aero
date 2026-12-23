//! Movement. Everything here draws itself frame by frame and asks for the next
//! frame only while something moves; the app does not hear of it.
//!
//! What moves from place to place is on a spring, so a change on the way bends
//! the movement and does not restart it. What comes and goes follows a curve
//! that is quick at first and takes its time to settle.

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

/// Used where the screen's own rate is not known.
const FRAME: Duration = Duration::from_millis(8);
/// A frame that took long (a picture had to be read) is not made up for with a jump.
const LONGEST: Duration = Duration::from_millis(34);
/// A look comes quickly and goes slowly.
const LOOK_IN: Duration = Duration::from_millis(130);
const LOOK_OUT: Duration = Duration::from_millis(260);
const PRESS: Duration = Duration::from_millis(70);

/// CSS's cubic-bezier: from (0, 0) to (1, 1) with these two handles.
fn bezier(t: f32, [x1, y1, x2, y2]: [f32; 4]) -> f32 {
    if t <= 0.0 || t >= 1.0 {
        return t.clamp(0.0, 1.0);
    }
    let at = |a: f32, b: f32, s: f32| 3.0 * (1.0 - s) * (1.0 - s) * s * a + 3.0 * (1.0 - s) * s * s * b + s * s * s;
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..16 {
        let mid = (low + high) / 2.0;
        if at(x1, x2, mid) < t { low = mid } else { high = mid }
    }
    at(y1, y2, (low + high) / 2.0)
}

/// For things that come in: nearly there at once, then a long, soft end.
fn arrive(t: f32) -> f32 {
    bezier(t, [0.16, 1.0, 0.3, 1.0])
}

/// For looks that change in place.
fn ease(t: f32) -> f32 {
    bezier(t, [0.3, 0.0, 0.2, 1.0])
}

fn passed(since: Instant, time: Duration) -> f32 {
    (since.elapsed().as_secs_f32() / time.as_secs_f32()).min(1.0)
}

/// Asks for a frame right after the screen has shown the one before: one frame
/// for each picture of the screen, at even distances. Where a frame takes longer
/// than a picture stays, every second or third gets one.
fn next_frame(shell: &mut Shell<'_, Message>) {
    shell.request_redraw_at(Instant::now() + until_refresh().unwrap_or(FRAME));
}

fn until_refresh() -> Option<Duration> {
    use windows_sys::Win32::Graphics::Dwm::{DWM_TIMING_INFO, DwmGetCompositionTimingInfo};
    use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    let (mut now, mut second) = (0i64, 0i64);
    // SAFETY: plain data out; the size field says how much there is room for.
    let info = unsafe {
        let mut info: DWM_TIMING_INFO = std::mem::zeroed();
        info.cbSize = size_of::<DWM_TIMING_INFO>() as u32;
        if DwmGetCompositionTimingInfo(std::ptr::null_mut(), &mut info) != 0 {
            return None;
        }
        QueryPerformanceCounter(&mut now);
        QueryPerformanceFrequency(&mut second);
        info
    };
    let took = (iced_tiny_skia::window::compositor::frame_time().as_secs_f64() * second as f64) as i64;
    let wait = wait_for_refresh(now, info.qpcVBlank as i64, info.qpcRefreshPeriod as i64, second, took)?;
    Some(Duration::from_secs_f64(wait as f64 / second as f64))
}

/// Ticks until just after the next refresh that a frame begun now, which takes
/// `took`, is ready for.
fn wait_for_refresh(now: i64, refresh: i64, period: i64, second: i64, took: i64) -> Option<i64> {
    // Between 20 and 1000 pictures a second, or it is not to be believed.
    if second <= 0 || period < second / 1000 || period > second / 20 {
        return None;
    }
    let wait = period - (now - refresh - second / 2000).rem_euclid(period);
    // Woken a little early, this refresh is still the one just drawn for.
    let least = (took + took / 8).max(period / 4);
    Some(wait + ((least - wait).max(0) + period - 1) / period * period)
}

thread_local! {
    static SCALE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

pub fn set_scale(scale: f32) {
    SCALE.set(scale);
}

/// To whole pixels of the screen: text and icons that move together would else
/// step at different moments.
fn whole(v: Vector) -> Vector {
    let s = SCALE.get();
    Vector::new((v.x * s).round() / s, (v.y * s).round() / s)
}

/// How far something is from where it belongs, on a spring that does not swing.
#[derive(Clone, Copy, Default)]
struct Spring {
    off: f32,
    speed: f32,
}

impl Spring {
    /// Nine tenths of the way take about a quarter of a second.
    const PULL: f32 = 16.0;

    fn step(&mut self, dt: f32) {
        let push = self.speed + Self::PULL * self.off;
        let left = (-Self::PULL * dt).exp();
        self.off = (self.off + push * dt) * left;
        self.speed = (self.speed - Self::PULL * push * dt) * left;
        if self.off.abs() < 0.2 && self.speed.abs() < 4.0 {
            *self = Spring::default();
        }
    }

    fn rests(&self) -> bool {
        self.off == 0.0 && self.speed == 0.0
    }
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
        as_content!(but mouse);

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
    };
    (but mouse) => {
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
        lift: 0.0,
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
    lift: f32,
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
    /// Rises this far while the mouse is on it.
    pub fn lift(mut self, by: f32) -> Self {
        self.lift = by;
        self
    }

    fn look(&self, status: button::Status) -> Look {
        let up = matches!(status, button::Status::Hovered | button::Status::Pressed);
        // None of the styles here asks for the theme.
        Look { style: (self.style)(&Theme::Dark, status), up: if up { self.lift } else { 0.0 } }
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

#[derive(Clone, Copy, PartialEq)]
struct Look {
    style: button::Style,
    up: f32,
}

impl Look {
    fn toward(self, to: Look, t: f32) -> Look {
        Look { style: styles_between(self.style, to.style, t), up: self.up + (to.up - self.up) * t }
    }
}

struct Pressing {
    held: bool,
    /// What it is to look like; `None` before it was ever shown.
    look: Option<Look>,
    /// On the way there: from where, since when, for how long.
    way: Option<(Look, Instant, Duration)>,
}

impl Pressing {
    fn shown(&self) -> Option<Look> {
        let to = self.look?;
        Some(self.way.map_or(to, |(from, since, time)| from.toward(to, ease(passed(since, time)))))
    }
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
        tree::State::new(Pressing { held: false, look: None, way: None })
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
        // Also when it is not the mouse that changes it: a choice made, a theme.
        let look = self.look(status);
        if state.look != Some(look) {
            let time = match status {
                button::Status::Hovered => LOOK_IN,
                button::Status::Pressed => PRESS,
                _ => LOOK_OUT,
            };
            state.way = state.shown().map(|from| (from, Instant::now(), time));
            state.look = Some(look);
            shell.request_redraw();
        }
        if matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            match state.way {
                Some((_, since, time)) if passed(since, time) < 1.0 => next_frame(shell),
                _ => state.way = None,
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
        let look = tree.state.downcast_ref::<Pressing>().shown();
        let Look { style, up } = look.unwrap_or_else(|| self.look(button::Status::Active));
        let up = whole(Vector::new(0.0, -up));
        let seen = !matches!(style.background, None | Some(Background::Color(Color { a: 0.0, .. })));
        if seen || style.border.width > 0.0 {
            let quad = renderer::Quad { bounds: layout.bounds() + up, border: style.border, shadow: style.shadow, snap: style.snap };
            renderer.fill_quad(quad, style.background.unwrap_or(Background::Color(Color::TRANSPARENT)));
        }
        let inside = layout.children().next().unwrap();
        let style = renderer::Style { text_color: style.text_color };
        let draw = |r: &mut Renderer| self.content.as_widget().draw(&tree.children[0], r, theme, &style, inside, cursor, viewport);
        if up == Vector::ZERO { draw(renderer) } else { renderer.with_translation(up, draw) }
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
    Appear {
        content: content.into(),
        key: h.finish(),
        from: Vector::new(from.0, from.1),
        time: Duration::from_millis(ms),
        after: Duration::ZERO,
        leaves: false,
        ended: None,
        unfolds: None,
    }
}

/// Whom to tell of the size, and the surface it is on.
type Unfold = (fn(Rectangle) -> Message, Color, Border);

pub struct Appear<'a> {
    content: El<'a>,
    key: u64,
    from: Vector,
    time: Duration,
    after: Duration,
    leaves: bool,
    ended: Option<Message>,
    unfolds: Option<Unfold>,
}

impl Appear<'_> {
    /// Waits this long before it comes.
    pub fn after(mut self, ms: u64) -> Self {
        self.after = Duration::from_millis(ms);
        self
    }

    /// Goes the way it came, and takes no more clicks.
    pub fn leaves(mut self, leaves: bool) -> Self {
        self.leaves = leaves;
        self
    }

    /// Says when it is there, or gone.
    pub fn ended(mut self, m: Option<Message>) -> Self {
        self.ended = m;
        self
    }

    /// Unfolds from its upper edge, on a surface with this look, and says how
    /// much of it there is each time that changes: the page's window has to make
    /// room.
    pub fn unfold(mut self, tell: fn(Rectangle) -> Message, surface: Color, border: Border) -> Self {
        self.unfolds = Some((tell, surface, border));
        self
    }

    fn visible(&self, bounds: Rectangle, t: f32) -> Rectangle {
        let s = SCALE.get();
        Rectangle { height: (bounds.height * t * s).round() / s, ..bounds }
    }

    fn at(&self, state: &Appearing) -> f32 {
        if state.key == self.key { arrive(state.done) } else { 0.0 }
    }
}

struct Appearing {
    key: u64,
    /// From 0, away, to 1, there; the curve is not in it yet.
    done: f32,
    waited: Duration,
    last: Option<Instant>,
    told: Rectangle,
    said: bool,
}

impl Appearing {
    fn new(key: u64) -> Appearing {
        Appearing { key, done: 0.0, waited: Duration::ZERO, last: None, told: Rectangle::default(), said: false }
    }
}

impl Widget<Message, Theme, Renderer> for Appear<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Appearing>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Appearing::new(self.key))
    }

    as_content!(but mouse);

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if self.leaves {
            return mouse::Interaction::None;
        }
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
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
        if !(self.leaves && matches!(event, Event::Mouse(_) | Event::Keyboard(_))) {
            self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
        }
        if !matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            return;
        }
        let state = tree.state.downcast_mut::<Appearing>();
        if state.key != self.key {
            *state = Appearing::new(self.key);
        }
        let end = if self.leaves { 0.0 } else { 1.0 };
        if state.done != end {
            state.said = false;
            let now = Instant::now();
            let dt = state.last.map_or(Duration::ZERO, |l| (now - l).min(LONGEST));
            state.last = Some(now);
            if !self.leaves && state.waited < self.after {
                state.waited += dt;
            } else {
                let part = dt.as_secs_f32() / self.time.as_secs_f32();
                // Going is quicker than coming: it is over what the user wants to see next.
                state.done = (state.done + if self.leaves { -1.8 * part } else { part }).clamp(0.0, 1.0);
            }
            next_frame(shell);
        }
        if state.done == end {
            state.last = None;
            if !std::mem::replace(&mut state.said, true)
                && let Some(m) = &self.ended
            {
                shell.publish(m.clone());
            }
        }
        if let Some((tell, ..)) = self.unfolds {
            let now = self.visible(layout.bounds(), arrive(state.done));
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
        let t = self.at(tree.state.downcast_ref::<Appearing>());
        if t <= 0.0 {
            return;
        }
        let draw = |r: &mut Renderer| self.content.as_widget().draw(&tree.children[0], r, theme, style, layout, cursor, viewport);
        let shown = self.visible(layout.bounds(), t);
        if let Some((_, surface, border)) = self.unfolds {
            // There from the start: behind it is a gap in the page.
            renderer.fill_quad(renderer::Quad { bounds: shown, border, ..Default::default() }, surface);
        }
        if t >= 1.0 {
            return draw(renderer);
        }
        let before = renderer.fade(t);
        let moved = |r: &mut Renderer| r.with_translation(whole(self.from * (1.0 - t)), draw);
        match self.unfolds {
            Some(_) => renderer.with_layer(shown, moved),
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

/// Fades in while the mouse is over its place, and out again.
pub fn on_hover<'a>(content: impl Into<El<'a>>) -> El<'a> {
    Element::new(OnHover { content: content.into() })
}

struct OnHover<'a> {
    content: El<'a>,
}

#[derive(Default)]
struct Shown {
    seen: f32,
    last: Option<Instant>,
}

impl Widget<Message, Theme, Renderer> for OnHover<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Shown>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Shown::default())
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
        let state = tree.state.downcast_mut::<Shown>();
        let end = if cursor.is_over(layout.bounds()) { 1.0 } else { 0.0 };
        if state.seen == end {
            state.last = None;
            return;
        }
        if !matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            return shell.request_redraw();
        }
        let now = Instant::now();
        let dt = state.last.map_or(Duration::ZERO, |l| (now - l).min(LONGEST)).as_secs_f32();
        state.last = Some(now);
        let step = if end > 0.0 { dt / LOOK_IN.as_secs_f32() } else { -dt / LOOK_OUT.as_secs_f32() };
        state.seen = (state.seen + step).clamp(0.0, 1.0);
        next_frame(shell);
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
        let seen = ease(tree.state.downcast_ref::<Shown>().seen);
        if seen > 0.0 {
            let before = renderer.fade(seen);
            self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
            renderer.set_opacity(before);
        }
    }
}

// ---------- tabs ----------

/// Where each tab is and was. Kept by the app: iced knows widgets only by their
/// place in a row, and the place is what changes.
#[derive(Clone, Default)]
pub struct Tracks(Rc<RefCell<All>>);

#[derive(Default)]
struct All {
    tracks: HashMap<u64, Track>,
    /// When the first one was drawn.
    began: Option<Instant>,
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
        self.0.borrow_mut().tracks.remove(&id);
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
        let before = renderer.fade(seen);
        renderer.with_translation(offset, |r| {
            if bg.a > 0.0 {
                let border = Border { radius: self.radius.into(), ..Border::default() };
                r.fill_quad(renderer::Quad { bounds: shown, border, ..Default::default() }, bg);
            }
            let draw = |r: &mut Renderer| self.content.as_widget().draw(&tree.children[0], r, theme, style, layout, cursor, viewport);
            if width < bounds.width { r.with_layer(shown, draw) } else { draw(r) }
        });
        renderer.set_opacity(before);
    }
}

/// How far one is in a row of steps: a dot for each, and a longer mark that
/// slides to the one that is shown.
pub struct Steps {
    pub count: usize,
    pub at: usize,
    pub color: Color,
}

struct Sliding {
    at: usize,
    way: Spring,
    last: Option<Instant>,
}

const DOT: f32 = 7.0;
const DOT_STEP: f32 = 17.0;
const MARK: f32 = 24.0;

impl Widget<Message, Theme, Renderer> for Steps {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Sliding>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Sliding { at: self.at, way: Spring::default(), last: None })
    }

    fn size(&self) -> Size<Length> {
        Size { width: Length::Shrink, height: Length::Shrink }
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, _limits: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::new((self.count.max(1) - 1) as f32 * DOT_STEP + MARK, DOT))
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
        let s = tree.state.downcast_mut::<Sliding>();
        let now = Instant::now();
        if s.at != self.at {
            s.way.off += s.at as f32 * DOT_STEP - self.at as f32 * DOT_STEP;
            s.at = self.at;
            s.last.get_or_insert(now);
        }
        if let Some(last) = s.last {
            s.way.step((now - last).min(LONGEST).as_secs_f32());
            s.last = (!s.way.rests()).then_some(now);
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
        let s = tree.state.downcast_ref::<Sliding>();
        let b = layout.bounds();
        let border = Border { radius: (DOT / 2.0).into(), ..Border::default() };
        let mark = s.at as f32 * DOT_STEP + s.way.off;
        let mut dot = |x: f32, width: f32, color: Color| {
            let bounds = Rectangle { x: b.x + x, y: b.y, width, height: DOT };
            renderer.fill_quad(renderer::Quad { bounds, border, ..Default::default() }, color);
        };
        // The dots make room for the mark where it is.
        for i in 0..self.count {
            let x = i as f32 * DOT_STEP;
            let right = ((x - mark) / DOT_STEP).clamp(0.0, 1.0) * (MARK - DOT);
            dot(x + right, DOT, Color { a: 0.28, ..Color::WHITE });
        }
        dot(mark, MARK, self.color);
    }
}

impl<'a> From<Steps> for El<'a> {
    fn from(s: Steps) -> Self {
        Element::new(s)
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
const COAST: f32 = 0.075;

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

    #[test]
    fn curves_only_go_forward() {
        for curve in [ease, arrive] {
            let all: Vec<f32> = (0..=100).map(|i| curve(i as f32 / 100.0)).collect();
            assert!(all.windows(2).all(|w| w[1] >= w[0]) && all[100] == 1.0);
        }
        assert!(arrive(0.25) > 0.7, "most of the way at once: {}", arrive(0.25));
    }

    #[test]
    fn a_spring_settles_without_swinging_at_any_frame_rate() {
        for rate in [30.0, 60.0, 144.0] {
            let mut s = Spring { off: 200.0, speed: 0.0 };
            let mut frames = 0;
            while !s.rests() {
                let before = s.off;
                s.step(1.0 / rate);
                assert!(s.off <= before && s.off >= 0.0, "{}", s.off);
                frames += 1;
            }
            let time = frames as f32 / rate;
            assert!((0.3..0.9).contains(&time), "{rate}: {time}");
        }
    }

    #[test]
    fn frames_come_right_after_the_screen_is_refreshed() {
        let second = 10_000_000;
        // 60 a second: from any moment to half a millisecond after the next one.
        let p = second / 60;
        for now in [0, 5_000, 20_000, 100_000, 5 * p + 40_000] {
            let at = now + wait_for_refresh(now, 0, p, second, 10_000).unwrap();
            assert_eq!((at - second / 2000).rem_euclid(p), 0, "{now}");
            assert!(at - now >= p / 4 && at - now <= p + p / 4, "{now}");
        }
        // 180 a second: as many as can be drawn in time.
        let p = second / 180;
        let wait = |took| wait_for_refresh(second / 2000, 0, p, second, took).unwrap();
        assert_eq!((wait(p / 2), wait(p), wait(2 * p)), (p, 2 * p, 3 * p));
        assert_eq!(wait_for_refresh(0, 0, 0, second, 0), None);
    }
}
