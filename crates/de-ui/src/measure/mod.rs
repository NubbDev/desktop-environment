mod bound;
mod state;

use iced_core::layout::{self, Layout};
use iced_core::mouse;
use iced_core::overlay;
use iced_core::renderer;
use iced_core::widget::operation::Operation;
use iced_core::widget::tree::{self, Tree};
use iced_core::widget::{self, Widget};
use iced_core::{Clipboard, Element, Event, Length, Rectangle, Shell, Size, Vector};

pub use bound::FindBounds;
pub use state::State;

/// Wraps floating shell content to measure its natural bounds without breaking
/// event forwarding, overlays, or cursor interactions.
///
/// - When [`Measure::max_size`] is omitted, layout runs under `Limits::NONE` so floating
///   surfaces can grow freely to fit their intrinsic content.
/// - When [`Measure::max_size`] is set, layout is capped to `Limits::new(Size::ZERO, max)`
///   so wrapping text and `Length::Fill` children stay bounded.
/// - [`Measure::on_resize`] rounds with `ceil()`, rejects zero/non-finite dimensions, and
///   deduplicates so it only publishes when the integer logical size actually changes.
///
/// # Example
/// ```rust,ignore
/// use de_ui::measure;
/// use iced::Size;
///
/// let measured = measure(content)
///     .max_size(Size::new(400.0, 500.0))
///     .on_resize(|size| MyMsg::Resized(size));
/// ```
pub struct Measure<'a, Message, Theme, Renderer> {
    id: Option<widget::Id>,
    content: Element<'a, Message, Theme, Renderer>,
    max_size: Option<Size>,
    on_resize: Option<Box<dyn Fn(Size<u32>) -> Message + 'a>>,
}

pub fn measure<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
) -> Measure<'a, Message, Theme, Renderer> {
    Measure::new(content)
}

impl<'a, Message, Theme, Renderer> Measure<'a, Message, Theme, Renderer> {
    pub fn new(content: impl Into<Element<'a, Message, Theme, Renderer>>) -> Self {
        Self {
            id: None,
            content: content.into(),
            max_size: None,
            on_resize: None,
        }
    }

    pub fn id(mut self, id: widget::Id) -> Self {
        self.id = Some(id);
        self
    }

    /// Caps child layout limits instead of passing unbounded `Limits::NONE`.
    pub fn max_size(mut self, max_size: Size) -> Self {
        self.max_size = Some(max_size);
        self
    }

    /// Publishes only when the finite, ceil-rounded logical size actually changes.
    pub fn on_resize(mut self, on_resize: impl Fn(Size<u32>) -> Message + 'a) -> Self {
        self.on_resize = Some(Box::new(on_resize));
        self
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for Measure<'_, Message, Theme, Renderer>
where
    Renderer: iced_core::Renderer,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(self.content.as_widget())]
    }

    fn diff(&self, tree: &mut Tree) {
        let child = self.content.as_widget();
        tree.diff_children(std::slice::from_ref(&child));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        _limits: &layout::Limits,
    ) -> layout::Node {
        let child_limits = match self.max_size {
            Some(max) => layout::Limits::new(Size::ZERO, max),
            None => layout::Limits::NONE,
        };
        let child =
            self.content
                .as_widget_mut()
                .layout(&mut tree.children[0], renderer, &child_limits);
        let size = child.size();
        tree.state.downcast_mut::<State>().measured = size;

        layout::Node::with_children(size, vec![child])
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
        if let Some(child_layout) = layout.children().next() {
            self.content.as_widget_mut().update(
                &mut tree.children[0],
                event,
                child_layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }

        if let Some(on_resize) = &self.on_resize {
            let state = tree.state.downcast_mut::<State>();
            if let Some(rounded) = round_size(state.measured)
                && state.last_reported != Some(rounded)
            {
                state.last_reported = Some(rounded);
                shell.publish(on_resize(rounded));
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
        if let Some(child_layout) = layout.children().next() {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                child_layout,
                cursor,
                viewport,
            );
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.custom(self.id.as_ref(), layout.bounds(), &mut ());
        if let Some(child_layout) = layout.children().next() {
            operation.traverse(&mut |op| {
                self.content.as_widget_mut().operate(
                    &mut tree.children[0],
                    child_layout,
                    renderer,
                    op,
                );
            });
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
        let Some(child_layout) = layout.children().next() else {
            return mouse::Interaction::None;
        };
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            child_layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let child_layout = layout.children().next()?;
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            child_layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message, Theme, Renderer> From<Measure<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced_core::Renderer + 'a,
{
    fn from(widget: Measure<'a, Message, Theme, Renderer>) -> Self {
        Element::new(widget)
    }
}

fn round_size(size: Size) -> Option<Size<u32>> {
    if !size.width.is_finite() || !size.height.is_finite() {
        return None;
    }
    let width = size.width.ceil().max(0.0) as u32;
    let height = size.height.ceil().max(0.0) as u32;
    (width > 0 && height > 0).then_some(Size::new(width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_size_ceils_fractional_positive_values() {
        assert_eq!(round_size(Size::new(100.1, 40.2)), Some(Size::new(101, 41)));
        assert_eq!(round_size(Size::new(100.0, 40.0)), Some(Size::new(100, 40)));
        assert_eq!(round_size(Size::new(0.1, 0.1)), Some(Size::new(1, 1)));
    }

    #[test]
    fn round_size_rejects_zero_negative_and_non_finite() {
        assert_eq!(round_size(Size::new(0.0, 40.0)), None);
        assert_eq!(round_size(Size::new(100.0, 0.0)), None);
        assert_eq!(round_size(Size::new(-1.0, 40.0)), None);
        assert_eq!(round_size(Size::new(100.0, -0.5)), None);
        assert_eq!(round_size(Size::new(f32::NAN, 40.0)), None);
        assert_eq!(round_size(Size::new(100.0, f32::INFINITY)), None);
        assert_eq!(round_size(Size::new(f32::NEG_INFINITY, 40.0)), None);
    }
}
