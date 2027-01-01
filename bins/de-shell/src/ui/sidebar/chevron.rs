use std::f32::consts::FRAC_PI_2;
use std::sync::OnceLock;

use de_ui::snappy;
use iced::advanced::layout::{Limits, Node};
use iced::advanced::svg::{Handle, Renderer as _, Svg};
use iced::advanced::widget::tree::{self, Tag};
use iced::advanced::widget::{Tree, Widget};
use iced::advanced::{Clipboard, Layout, Shell, mouse, renderer};
use iced::{Color, Element, Event, Length, Radians, Rectangle, Size, Theme, window};
use iced_anim::{Animated, Event as AnimEvent};

const CHEVRON_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><polyline points="9 6 15 12 9 18"/></svg>"#;

fn chevron_handle() -> Handle {
    static HANDLE: OnceLock<Handle> = OnceLock::new();
    HANDLE
        .get_or_init(|| Handle::from_memory(CHEVRON_SVG.to_vec()))
        .clone()
}

struct ChevronState {
    progress: Animated<f32>,
    pending_redraw: bool,
}

impl ChevronState {
    fn new(expanded: bool) -> Self {
        Self {
            progress: Animated::new(if expanded { 1.0 } else { 0.0 }, snappy()),
            pending_redraw: false,
        }
    }

    fn set_expanded(&mut self, expanded: bool) {
        let target = if expanded { 1.0 } else { 0.0 };
        if (*self.progress.target() - target).abs() > f32::EPSILON {
            self.progress.set_target(target);
            self.pending_redraw = true;
        }
    }
}

/// Vector chevron that smoothly rotates 90° (`›` ↔ `^`) inside `Widget::Tree` at 60–144 Hz
/// with zero `RootMsg`s and zero layout invalidations.
pub(super) struct RotatingChevron {
    expanded: bool,
    color: Color,
    size: f32,
}

impl RotatingChevron {
    pub(super) fn new(expanded: bool, color: Color, size: f32) -> Self {
        Self {
            expanded,
            color,
            size,
        }
    }
}

impl<Message> Widget<Message, Theme, iced::Renderer> for RotatingChevron {
    fn tag(&self) -> Tag {
        Tag::of::<ChevronState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(ChevronState::new(self.expanded))
    }

    fn diff(&self, tree: &mut Tree) {
        let state = tree.state.downcast_mut::<ChevronState>();
        state.set_expanded(self.expanded);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.size), Length::Fixed(self.size))
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &iced::Renderer, limits: &Limits) -> Node {
        let s = Size::new(self.size, self.size);
        Node::new(limits.resolve(Length::Fixed(self.size), Length::Fixed(self.size), s))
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
        let state = tree.state.downcast_mut::<ChevronState>();

        if state.pending_redraw {
            state.pending_redraw = false;
            shell.request_redraw();
        }

        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            if state.progress.is_animating() {
                state.progress.update(AnimEvent::Tick(*now));
            }
            if state.progress.is_animating() {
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
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<ChevronState>();
        let t = (*state.progress.value()).clamp(0.0, 1.0);
        // Rotates smoothly 90 degrees counter-clockwise: › (0) -> ^ (-pi/2)
        let angle = Radians(-FRAC_PI_2 * t);

        renderer.draw_svg(
            Svg {
                handle: chevron_handle(),
                color: Some(self.color),
                rotation: angle,
                opacity: 1.0,
            },
            layout.bounds(),
            *viewport,
        );
    }
}

impl<'a, Message: 'a> From<RotatingChevron> for Element<'a, Message, Theme, iced::Renderer> {
    fn from(widget: RotatingChevron) -> Self {
        Self::new(widget)
    }
}
