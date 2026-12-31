mod state;

use iced_anim::Event as AnimEvent;
use iced_anim::animated::Mode;
use iced_core::layout::{self, Layout};
use iced_core::mouse;
use iced_core::overlay;
use iced_core::renderer;
use iced_core::widget::operation::Operation;
use iced_core::widget::tree::{self, Tree};
use iced_core::widget::Widget;
use iced_core::window;
use iced_core::{
    Clipboard, Element, Event, Length, Rectangle, Shell, Size, Transformation, Vector,
};

use crate::motion;

use state::State;

/// Optional layout collapse axis during a [`Reveal`] transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CollapseAxis {
    /// Paint-only clip/slide transition; never calls `shell.invalidate_layout()`.
    #[default]
    None,
    /// Smoothly scales layout height from `0` to full child height.
    Vertical,
    /// Smoothly scales layout width from `0` to full child width.
    Horizontal,
}

/// `Widget::Tree`-driven mount/exit transition wrapper for popups, OSDs, notifications,
/// and collapsible drawers.
///
/// - [`CollapseAxis::None`] is strictly paint-only (clips and slides via `start_layer` /
///   `start_transformation` without ever calling `shell.invalidate_layout()`).
/// - [`CollapseAxis::Vertical`] / [`CollapseAxis::Horizontal`] smoothly animate layout size
///   inside a pre-allocated surface (e.g. `SizingMode::MaxBoundsInputRegion`).
/// - Pointer input is blocked while hidden or exiting, and [`Reveal::on_hidden`] fires once
///   after an exit transition settles (cancelling automatically if re-shown mid-exit).
///
/// # Example
/// ```rust,ignore
/// use de_ui::{CollapseAxis, reveal, smooth};
/// use iced::Vector;
///
/// let drawer = reveal(state.open, drawer_content)
///     .mode(smooth())
///     .slide(Vector::new(0.0, -12.0))
///     .collapse(CollapseAxis::None)
///     .on_hidden(MyMsg::Closed);
/// ```
pub struct Reveal<'a, Message, Theme, Renderer> {
    visible: bool,
    content: Element<'a, Message, Theme, Renderer>,
    mode: Mode,
    slide: Vector,
    collapse: CollapseAxis,
    animate_on_mount: bool,
    on_hidden: Option<Box<dyn Fn() -> Message + 'a>>,
}

pub fn reveal<'a, Message, Theme, Renderer>(
    visible: bool,
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
) -> Reveal<'a, Message, Theme, Renderer> {
    Reveal::new(visible, content)
}

impl<'a, Message, Theme, Renderer> Reveal<'a, Message, Theme, Renderer> {
    pub fn new(
        visible: bool,
        content: impl Into<Element<'a, Message, Theme, Renderer>>,
    ) -> Self {
        Self {
            visible,
            content: content.into(),
            mode: motion::smooth(),
            slide: Vector::ZERO,
            collapse: CollapseAxis::None,
            animate_on_mount: true,
            on_hidden: None,
        }
    }

    pub fn mode(mut self, mode: impl Into<Mode>) -> Self {
        self.mode = mode.into();
        self
    }

    /// Offset applied when hidden (`progress == 0.0`), interpolating to `Vector::ZERO` when shown.
    pub fn slide(mut self, offset: Vector) -> Self {
        self.slide = offset;
        self
    }

    pub fn collapse(mut self, axis: CollapseAxis) -> Self {
        self.collapse = axis;
        self
    }

    /// Whether mounting with `visible == true` should animate in from `0.0` (default `true`).
    pub fn animate_on_mount(mut self, animate: bool) -> Self {
        self.animate_on_mount = animate;
        self
    }

    /// Fires once when a `visible: true -> false` exit animation finishes settling.
    pub fn on_hidden(mut self, message: Message) -> Self
    where
        Message: Clone + 'a,
    {
        self.on_hidden = Some(Box::new(move || message.clone()));
        self
    }

    pub fn on_hidden_with(mut self, on_hidden: impl Fn() -> Message + 'a) -> Self {
        self.on_hidden = Some(Box::new(on_hidden));
        self
    }

    fn sync_visibility(&self, state: &mut State, shell: &mut Shell<'_, Message>) {
        if self.visible != state.last_visible {
            state.last_visible = self.visible;
            state.progress.set_target(if self.visible { 1.0 } else { 0.0 });
            state.pending_hidden = !self.visible;
            shell.request_redraw();
            if self.collapse != CollapseAxis::None {
                shell.invalidate_layout();
            }
        }
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for Reveal<'_, Message, Theme, Renderer>
where
    Renderer: iced_core::Renderer,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::new(self.visible, self.animate_on_mount, self.mode))
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(self.content.as_widget())]
    }

    fn diff(&self, tree: &mut Tree) {
        let child = self.content.as_widget();
        tree.diff_children(std::slice::from_ref(&child));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let state = tree.state.downcast_ref::<State>();
        let t = (*state.progress.value()).clamp(0.0, 1.0);
        let child =
            self.content
                .as_widget_mut()
                .layout(&mut tree.children[0], renderer, limits);
        let child_size = child.size();

        let size = match self.collapse {
            CollapseAxis::None => child_size,
            CollapseAxis::Vertical => Size::new(child_size.width, child_size.height * t),
            CollapseAxis::Horizontal => Size::new(child_size.width * t, child_size.height),
        };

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
        let state = tree.state.downcast_mut::<State>();
        self.sync_visibility(state, shell);

        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            if state.progress.is_animating() {
                state.progress.update(AnimEvent::Tick(*now));
                if self.collapse != CollapseAxis::None {
                    shell.invalidate_layout();
                }
                if state.progress.is_animating() {
                    shell.request_redraw();
                }
            }

            if state.pending_hidden && !state.progress.is_animating() && !self.visible {
                state.pending_hidden = false;
                if let Some(on_hidden) = &self.on_hidden {
                    shell.publish(on_hidden());
                }
            }
        } else if state.progress.is_animating() {
            // Ensure a freshly mounted `animate_on_mount` reveal kicks off its first frame.
            shell.request_redraw();
        }

        // Gate interactive input when hidden or exiting.
        let interactive = self.visible && *state.progress.value() > 0.001;
        if interactive && let Some(child_layout) = layout.children().next() {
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
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let t = (*state.progress.value()).clamp(0.0, 1.0);
        if t <= 0.001 {
            return;
        }

        let Some(child_layout) = layout.children().next() else {
            return;
        };

        let bounds = layout.bounds();
        let clip_bounds = match self.collapse {
            CollapseAxis::None => Rectangle {
                width: bounds.width,
                height: bounds.height * t,
                ..bounds
            },
            CollapseAxis::Vertical | CollapseAxis::Horizontal => bounds,
        };

        let offset = self.slide * (1.0 - t);
        let needs_transform = offset.x.abs() > f32::EPSILON || offset.y.abs() > f32::EPSILON;

        renderer.start_layer(clip_bounds);
        if needs_transform {
            renderer.start_transformation(Transformation::translate(offset.x, offset.y));
        }

        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            child_layout,
            cursor,
            &clip_bounds,
        );

        if needs_transform {
            renderer.end_transformation();
        }
        renderer.end_layer();
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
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
        let state = tree.state.downcast_ref::<State>();
        if !self.visible || *state.progress.value() <= 0.001 {
            return mouse::Interaction::None;
        }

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
        let state = tree.state.downcast_ref::<State>();
        if !self.visible || *state.progress.value() <= 0.001 {
            return None;
        }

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

impl<'a, Message, Theme, Renderer> From<Reveal<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced_core::Renderer + 'a,
{
    fn from(widget: Reveal<'a, Message, Theme, Renderer>) -> Self {
        Element::new(widget)
    }
}
