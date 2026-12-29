//! Scrolls a page of the shell to one of its parts.

use iced::advanced::widget::operation::scrollable::{AbsoluteOffset, scroll_to};
use iced::advanced::widget::operation::{Outcome, Scrollable};
use iced::advanced::widget::{Id, Operation, operate};
use iced::{Rectangle, Task, Vector};

struct Find {
    list: Id,
    part: Id,
    /// Tops of what the list holds and of the part, neither of them scrolled.
    top: Option<f32>,
    at: Option<f32>,
}

impl Operation<f32> for Find {
    fn traverse(&mut self, go: &mut dyn FnMut(&mut dyn Operation<f32>)) {
        go(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.part) {
            self.at = Some(bounds.y);
        }
    }

    fn scrollable(&mut self, id: Option<&Id>, _: Rectangle, content: Rectangle, _: Vector, _: &mut dyn Scrollable) {
        if id == Some(&self.list) {
            self.top = Some(content.y);
        }
    }

    fn finish(&self) -> Outcome<f32> {
        match (self.at, self.top) {
            (Some(at), Some(top)) => Outcome::Some((at - top - 16.0).max(0.0)),
            _ => Outcome::None,
        }
    }
}

pub fn reveal<M: Send + 'static>(list: Id, part: Id) -> Task<M> {
    let find = Find { list: list.clone(), part, top: None, at: None };
    operate(find).then(move |y| operate(scroll_to(list.clone(), AbsoluteOffset { x: None, y: Some(y) })))
}
