//! Two pages side by side: the bar between them, and what makes the one that is
//! clicked the active one.

use crate::anim::{as_content, frame_for_mouse, mix};
use crate::app::Message;
use crate::theme;
use crate::view::El;
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, overlay, renderer};
use iced::{Border, Color, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, window};
use std::time::{Duration, Instant};

/// Between the two frames.
pub const GAP: f32 = 8.0;

/// The left frame's width and where the right one starts, of `w` in all.
pub fn widths(w: f32, share: f32) -> (f32, f32) {
    let left = ((w - GAP) * share).round();
    (left, left + GAP)
}

fn share_at(x: f32, from: f32, w: f32) -> f32 {
    (x - from - GAP / 2.0) / (w - GAP)
}

/// The bar between the pages, which start at `from` and are `w` wide together.
pub fn divider<'a>(from: f32, w: f32) -> El<'a> {
    Element::new(Divider { from, w })
}

struct Divider {
    from: f32,
    w: f32,
}

#[derive(Default)]
struct Pull {
    /// From the bar's middle to where it was taken.
    held: Option<f32>,
    /// Where the mouse is, until the next frame.
    to: Option<f32>,
    pressed: Option<Instant>,
}

impl Widget<Message, Theme, Renderer> for Divider {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Pull>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Pull::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(GAP), Length::Fill)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, GAP, Length::Fill)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) {
        let pull = tree.state.downcast_mut::<Pull>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(p) = cursor.position_over(layout.bounds()) else { return };
                if pull.pressed.replace(Instant::now()).is_some_and(|t| t.elapsed() < Duration::from_millis(400)) {
                    // A double click: both the same.
                    shell.publish(Message::Share(0.5));
                }
                pull.held = Some(p.x - layout.bounds().center_x());
                shell.capture_event();
                shell.request_redraw();
            }
            // Drawing the pages anew takes longer than the mouse needs for its next
            // step, so once for each frame has to do.
            Event::Mouse(mouse::Event::CursorMoved { .. }) if pull.held.is_some() => {
                pull.to = cursor.land().position().map(|p| p.x);
                frame_for_mouse(shell);
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => shell.request_redraw(),
            Event::Window(window::Event::RedrawRequested(_)) => {
                if let (Some(held), Some(x)) = (pull.held, pull.to.take()) {
                    shell.publish(Message::Share(share_at(x - held, self.from, self.w)));
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) | Event::Window(window::Event::Unfocused)
                if pull.held.take().is_some() =>
            {
                shell.publish(Message::ShareChosen);
            }
            _ => {}
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _: &Rectangle, _: &Renderer) -> mouse::Interaction {
        let held = tree.state.downcast_ref::<Pull>().held.is_some();
        if held || cursor.is_over(layout.bounds()) { mouse::Interaction::ResizingHorizontally } else { mouse::Interaction::default() }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
    ) {
        let all = layout.bounds();
        let lit = tree.state.downcast_ref::<Pull>().held.is_some() || cursor.is_over(all);
        let color = if lit { theme::accent() } else { mix(theme::window_bg(), Color::WHITE, 0.22) };
        let (w, h) = (3.0, if lit { 64.0 } else { 40.0 });
        let bounds = Rectangle { x: (all.center_x() - w / 2.0).round(), y: (all.center_y() - h / 2.0).round(), width: w, height: h };
        renderer.fill_quad(renderer::Quad { bounds, border: Border { radius: 1.5.into(), ..Border::default() }, ..Default::default() }, color);
    }
}

/// Tells of a press on `content` before that gets it, so that what it does already
/// counts for this page.
pub fn pane<'a>(pressed: Option<Message>, content: impl Into<El<'a>>) -> El<'a> {
    Element::new(Pane { pressed, content: content.into() })
}

struct Pane<'a> {
    pressed: Option<Message>,
    content: El<'a>,
}

impl Widget<Message, Theme, Renderer> for Pane<'_> {
    fn tag(&self) -> tree::Tag {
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
        if matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_)))
            && cursor.is_over(layout.bounds())
            && let Some(m) = &self.pressed
        {
            shell.publish(m.clone());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_stays_under_the_mouse() {
        for share in [0.2, 0.35, 0.5, 0.8] {
            let (left, right) = widths(1400.0, share);
            assert_eq!(right - left, GAP);
            assert!((share_at(30.0 + left + GAP / 2.0, 30.0, 1400.0) - share).abs() < 0.001);
        }
    }
}
