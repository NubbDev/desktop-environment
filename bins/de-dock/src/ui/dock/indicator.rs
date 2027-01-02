use de_ui::{lerp_color, smooth};
use iced::advanced::layout::{Limits, Node};
use iced::advanced::widget::tree::{self, Tag};
use iced::advanced::widget::{Tree, Widget};
use iced::advanced::{Clipboard, Layout, Shell, mouse, renderer};
use iced::{Border, Color, Element, Event, Length, Rectangle, Size, Theme, window};
use iced_anim::{Animated, Event as AnimEvent};

const INDICATOR_HEIGHT: f32 = 3.0;
const INDICATOR_RADIUS: f32 = 1.5;

struct DockIndicatorState {
    width: Animated<f32>,
    active: Animated<f32>,
    pending_redraw: bool,
}

impl DockIndicatorState {
    fn new(target_width: f32, is_active: bool) -> Self {
        Self {
            width: Animated::new(target_width, smooth()),
            active: Animated::new(if is_active { 1.0 } else { 0.0 }, smooth()),
            pending_redraw: false,
        }
    }

    fn set_targets(&mut self, target_width: f32, is_active: bool) {
        let active_target = if is_active { 1.0 } else { 0.0 };
        if (*self.width.target() - target_width).abs() > 0.05 {
            self.width.set_target(target_width);
            self.pending_redraw = true;
        }
        if (*self.active.target() - active_target).abs() > f32::EPSILON {
            self.active.set_target(active_target);
            self.pending_redraw = true;
        }
    }
}

/// Tree-local spring-animated dock running/active indicator pill that smoothly grows/shrinks
/// horizontally and blends color (`inactive_color` <-> `active_color`) with zero layout
/// invalidations and zero frame messages.
pub(super) struct DockIndicator {
    fixed_width: Option<f32>,
    target_width: f32,
    is_active: bool,
    inactive_color: Color,
    active_color: Color,
}

impl DockIndicator {
    /// Fixed-footprint indicator (always occupies `max_width` centered, zero layout invalidation).
    pub(super) fn centered(
        max_width: f32,
        target_width: f32,
        is_active: bool,
        inactive_color: Color,
        active_color: Color,
    ) -> Self {
        Self {
            fixed_width: Some(max_width),
            target_width,
            is_active,
            inactive_color,
            active_color,
        }
    }

    /// Intrinsic-width indicator (layout width follows the animated width, ideal for multi-dot rows).
    pub(super) fn fluid(
        target_width: f32,
        is_active: bool,
        inactive_color: Color,
        active_color: Color,
    ) -> Self {
        Self {
            fixed_width: None,
            target_width,
            is_active,
            inactive_color,
            active_color,
        }
    }
}

impl<Message> Widget<Message, Theme, iced::Renderer> for DockIndicator {
    fn tag(&self) -> Tag {
        Tag::of::<DockIndicatorState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(DockIndicatorState::new(self.target_width, self.is_active))
    }

    fn diff(&self, tree: &mut Tree) {
        let state = tree.state.downcast_mut::<DockIndicatorState>();
        state.set_targets(self.target_width, self.is_active);
    }

    fn size(&self) -> Size<Length> {
        let w = match self.fixed_width {
            Some(max_w) => Length::Fixed(max_w),
            None => Length::Shrink,
        };
        Size::new(w, Length::Fixed(INDICATOR_HEIGHT))
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &iced::Renderer, limits: &Limits) -> Node {
        let width = match self.fixed_width {
            Some(max_w) => max_w,
            None => (*tree.state.downcast_ref::<DockIndicatorState>().width.value()).max(0.0),
        };
        let size = Size::new(width, INDICATOR_HEIGHT);
        Node::new(limits.resolve(
            Length::Fixed(width),
            Length::Fixed(INDICATOR_HEIGHT),
            size,
        ))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<DockIndicatorState>();

        if state.pending_redraw {
            state.pending_redraw = false;
            shell.request_redraw();
        }

        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let was_width_anim = state.width.is_animating();
            if was_width_anim {
                state.width.update(AnimEvent::Tick(*now));
                if self.fixed_width.is_none() {
                    shell.invalidate_layout();
                }
            }
            if state.active.is_animating() {
                state.active.update(AnimEvent::Tick(*now));
            }
            if state.width.is_animating() || state.active.is_animating() {
                shell.request_redraw();
            }
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;

        let state = tree.state.downcast_ref::<DockIndicatorState>();
        let bounds = layout.bounds();
        let current_w = (*state.width.value()).clamp(0.0, bounds.width);
        if current_w < 0.5 {
            return;
        }

        let active_t = *state.active.value();
        let color = lerp_color(self.inactive_color, self.active_color, active_t);
        let x = bounds.x + (bounds.width - current_w) * 0.5;

        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle {
                    x,
                    y: bounds.y,
                    width: current_w,
                    height: bounds.height,
                },
                border: Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: INDICATOR_RADIUS.into(),
                },
                ..renderer::Quad::default()
            },
            color,
        );
    }
}

impl<'a, Message: 'a> From<DockIndicator> for Element<'a, Message, Theme, iced::Renderer> {
    fn from(widget: DockIndicator) -> Self {
        Self::new(widget)
    }
}
