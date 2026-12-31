use std::any::Any;

use iced_core::{
    Rectangle,
    widget::{self, Operation, operation},
};

/// Optional `Operation` query to pull a [`super::Measure`] widget's bounds on demand.
pub struct FindBounds {
    target: widget::Id,
    found: Option<Rectangle>,
}

impl FindBounds {
    pub fn new(target: widget::Id) -> Self {
        Self {
            target,
            found: None,
        }
    }
}

impl Operation<Rectangle> for FindBounds {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Rectangle>)) {
        operate(self);
    }

    fn custom(&mut self, id: Option<&widget::Id>, bounds: Rectangle, _state: &mut dyn Any) {
        if self.found.is_none() && id == Some(&self.target) {
            self.found = Some(bounds);
        }
    }

    fn finish(&self) -> operation::Outcome<Rectangle> {
        match self.found {
            Some(bounds) => operation::Outcome::Some(bounds),
            None => operation::Outcome::None,
        }
    }
}
