use de_ui::{lerp_color, smooth, snappy};
use iced::advanced::layout::{Limits, Node};
use iced::advanced::widget::tree::{self, Tag};
use iced::advanced::widget::{Tree, Widget};
use iced::advanced::{Clipboard, Layout, Shell, mouse, renderer};
use iced::{Border, Color, Element, Event, Length, Rectangle, Size, Theme, window};
use iced_anim::Animated;

const INDICATOR_WIDTH: f32 = 21.0;
const INDICATOR_ACTIVE_HEIGHT: f32 = INDICATOR_WIDTH * 2.0;
const INDICATOR_RADIUS: f32 = 1.0;

struct IndicatorState {
    active: Animated<f32>,
    hover: Animated<f32>,
    is_pressed: bool,
    was_hovered: bool,
    pending_redraw: bool,
}

impl IndicatorState {
    fn new(is_active: bool) -> Self {
        let initial = if is_active { 1.0 } else { 0.0 };
        Self {
            active: Animated::new(initial, smooth()),
            hover: Animated::new(0.0, snappy()),
            is_pressed: false,
            was_hovered: false,
            pending_redraw: false,
        }
    }

    fn set_active(&mut self, is_active: bool) {
        let target = if is_active { 1.0 } else { 0.0 };
        if (*self.active.target() - target).abs() > f32::EPSILON {
            self.active.set_target(target);
            self.pending_redraw = true;
        }
    }
}

/// Tree-local animated workspace pill that smoothly springs its height (`21px` <-> `42px`)
/// and color (`accent` <-> `warning`) on workspace switches without emitting frame messages.
pub(super) struct WorkspaceIndicator<Message> {
    is_active: bool,
    inactive_color: Color,
    active_color: Color,
    on_press: Message,
}

impl<Message: Clone> WorkspaceIndicator<Message> {
    pub(super) fn new(
        is_active: bool,
        inactive_color: Color,
        active_color: Color,
        on_press: Message,
    ) -> Self {
        Self {
            is_active,
            inactive_color,
            active_color,
            on_press,
        }
    }
}

impl<Message: Clone> Widget<Message, Theme, iced::Renderer> for WorkspaceIndicator<Message> {
    fn tag(&self) -> Tag {
        Tag::of::<IndicatorState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(IndicatorState::new(self.is_active))
    }

    fn diff(&self, tree: &mut Tree) {
        let state = tree.state.downcast_mut::<IndicatorState>();
        state.set_active(self.is_active);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(INDICATOR_WIDTH), Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &iced::Renderer, limits: &Limits) -> Node {
        let state = tree.state.downcast_ref::<IndicatorState>();
        let t = (*state.active.value()).clamp(0.0, 1.0);
        let height = INDICATOR_WIDTH + (INDICATOR_ACTIVE_HEIGHT - INDICATOR_WIDTH) * t;
        let size = limits.resolve(
            Length::Fixed(INDICATOR_WIDTH),
            Length::Fixed(height),
            Size::new(INDICATOR_WIDTH, height),
        );
        Node::new(size)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<IndicatorState>();
        let bounds = layout.bounds();
        let is_hovered = cursor.is_over(bounds);

        if state.pending_redraw {
            state.pending_redraw = false;
            shell.request_redraw();
        }

        if is_hovered != state.was_hovered {
            state.was_hovered = is_hovered;
            state.hover.set_target(if is_hovered { 1.0 } else { 0.0 });
            shell.request_redraw();
        }

        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if is_hovered => {
                state.is_pressed = true;
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.is_pressed {
                    state.is_pressed = false;
                    if is_hovered {
                        shell.publish(self.on_press.clone());
                    }
                    shell.capture_event();
                    shell.request_redraw();
                }
            }
            Event::Window(window::Event::RedrawRequested(now)) => {
                let was_active_anim = state.active.is_animating();
                if was_active_anim {
                    state.active.update(iced_anim::Event::Tick(*now));
                    shell.invalidate_layout();
                }
                if state.hover.is_animating() {
                    state.hover.update(iced_anim::Event::Tick(*now));
                }
                if state.active.is_animating() || state.hover.is_animating() {
                    shell.request_redraw();
                }
            }
            _ => {}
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

        let state = tree.state.downcast_ref::<IndicatorState>();
        let active_t = *state.active.value();
        let hover_t = (*state.hover.value()).clamp(0.0, 1.0);

        let mut color = lerp_color(self.inactive_color, self.active_color, active_t);
        let boost = if state.is_pressed {
            0.22
        } else {
            0.14 * hover_t
        };
        if boost > 0.0 {
            color = Color {
                r: (color.r + boost).min(1.0),
                g: (color.g + boost).min(1.0),
                b: (color.b + boost).min(1.0),
                a: color.a,
            };
        }

        renderer.fill_quad(
            renderer::Quad {
                bounds: layout.bounds(),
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

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }
}

impl<'a, Message: Clone + 'a> From<WorkspaceIndicator<Message>>
    for Element<'a, Message, Theme, iced::Renderer>
{
    fn from(widget: WorkspaceIndicator<Message>) -> Self {
        Self::new(widget)
    }
}
