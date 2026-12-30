use iced_core::layout::{self, Layout};
use iced_core::mouse;
use iced_core::renderer;
use iced_core::widget::{Tree, Widget};
use iced_core::{Element, Length, Rectangle, Size};

/// Minimal zero-sized fallback widget for missing or just-closed window IDs.
pub(crate) struct Empty;

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for Empty
where
    Renderer: iced_core::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(0.0), Length::Fixed(0.0))
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        _limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(Size::ZERO)
    }

    fn draw(
        &self,
        _tree: &Tree,
        _renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
    }
}

impl<'a, Message, Theme, Renderer> From<Empty> for Element<'a, Message, Theme, Renderer>
where
    Renderer: iced_core::Renderer + 'a,
{
    fn from(empty: Empty) -> Self {
        Element::new(empty)
    }
}
