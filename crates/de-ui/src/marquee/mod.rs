mod state;

use std::time::Duration;

use iced_core::layout::{Limits, Node};
use iced_core::widget::tree::{self, Tag};
use iced_core::widget::{Operation, Tree, Widget};
use iced_core::{
    Clipboard, Element, Event, Layout, Length, Point, Rectangle, Shell, Size, Vector, mouse,
    overlay, renderer, window,
};

use state::MarqueeState;

const DEFAULT_SPEED_PX_PER_SEC: f32 = 28.0;
const DEFAULT_PAUSE: Duration = Duration::from_millis(1500);

/// Horizontal ping-pong marquee container driven purely inside `Widget::Tree`.
///
/// - When the child fits inside `max_width`, `Marquee` stays completely idle (zero redraws).
/// - When the child overflows `max_width`, `Marquee` smoothly scrolls back and forth with
///   a configurable pause at each end, emitting zero messages and zero layout invalidations.
pub struct Marquee<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    max_width: f32,
    speed_px_per_sec: f32,
    pause: Duration,
}

impl<'a, Message, Theme, Renderer> Marquee<'a, Message, Theme, Renderer> {
    pub fn new(content: impl Into<Element<'a, Message, Theme, Renderer>>) -> Self {
        Self {
            content: content.into(),
            max_width: 160.0,
            speed_px_per_sec: DEFAULT_SPEED_PX_PER_SEC,
            pause: DEFAULT_PAUSE,
        }
    }

    pub fn max_width(mut self, max_width: f32) -> Self {
        self.max_width = max_width.max(1.0);
        self
    }

    pub fn speed(mut self, px_per_sec: f32) -> Self {
        self.speed_px_per_sec = px_per_sec.max(1.0);
        self
    }

    pub fn pause(mut self, pause: Duration) -> Self {
        self.pause = pause;
        self
    }
}

impl<'a, Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for Marquee<'a, Message, Theme, Renderer>
where
    Renderer: iced_core::Renderer,
{
    fn tag(&self) -> Tag {
        Tag::of::<MarqueeState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(MarqueeState::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size {
            width: Length::Shrink,
            height: self.content.as_widget().size().height,
        }
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &Limits) -> Node {
        let max_visible_w = self.max_width.min(limits.max().width);
        let child_limits = Limits::new(Size::ZERO, Size::new(f32::INFINITY, limits.max().height));
        let child_node =
            self.content
                .as_widget_mut()
                .layout(&mut tree.children[0], renderer, &child_limits);

        let content_size = child_node.size();
        let visible_size = Size::new(
            content_size.width.min(max_visible_w),
            content_size.height.min(limits.max().height),
        );

        let state = tree.state.downcast_mut::<MarqueeState>();
        state.set_overflow(content_size.width - visible_size.width);

        Node::with_children(visible_size, vec![child_node])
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
        let state = tree.state.downcast_mut::<MarqueeState>();

        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            if state.tick(*now, self.speed_px_per_sec, self.pause) {
                shell.request_redraw();
            }
        } else if state.is_overflowing() {
            // Kick off the animation loop on the first event if overflowing.
            shell.request_redraw();
        }

        let offset = state.offset;
        let child_cursor = shift_cursor(cursor, offset);

        if let Some(child_layout) = layout.children().next() {
            self.content.as_widget_mut().update(
                &mut tree.children[0],
                event,
                child_layout,
                child_cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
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
        let Some(child_layout) = layout.children().next() else {
            return;
        };
        let bounds = layout.bounds();
        let state = tree.state.downcast_ref::<MarqueeState>();
        let offset = state.offset;
        let child_cursor = shift_cursor(cursor, offset);

        renderer.with_layer(bounds, |renderer| {
            renderer.with_translation(Vector::new(-offset, 0.0), |renderer| {
                self.content.as_widget().draw(
                    &tree.children[0],
                    renderer,
                    theme,
                    style,
                    child_layout,
                    child_cursor,
                    viewport,
                );
            });
        });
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
        let offset = tree.state.downcast_ref::<MarqueeState>().offset;
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            child_layout,
            shift_cursor(cursor, offset),
            viewport,
            renderer,
        )
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(child_layout) = layout.children().next() {
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                child_layout,
                renderer,
                operation,
            );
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
        let child_layout = layout.children().next()?;
        let offset = tree.state.downcast_ref::<MarqueeState>().offset;
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            child_layout,
            renderer,
            viewport,
            translation + Vector::new(-offset, 0.0),
        )
    }
}

impl<'a, Message: 'a, Theme: 'a, Renderer: iced_core::Renderer + 'a>
    From<Marquee<'a, Message, Theme, Renderer>> for Element<'a, Message, Theme, Renderer>
{
    fn from(widget: Marquee<'a, Message, Theme, Renderer>) -> Self {
        Self::new(widget)
    }
}

/// Convenience constructor for [`Marquee`].
pub fn marquee<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
) -> Marquee<'a, Message, Theme, Renderer> {
    Marquee::new(content)
}

fn shift_cursor(cursor: mouse::Cursor, offset: f32) -> mouse::Cursor {
    match cursor {
        mouse::Cursor::Available(Point { x, y }) => mouse::Cursor::Available(Point::new(x + offset, y)),
        other => other,
    }
}
