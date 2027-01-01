mod common;

use std::time::{Duration, Instant};

use de_ui::marquee;
use iced_core::layout::{self, Layout};
use iced_core::mouse;
use iced_core::renderer;
use iced_core::widget::{Tree, Widget};
use iced_core::{Element, Event, Length, Rectangle, Size, window};
use iced_runtime::user_interface::{Cache, State};

use common::{Harness, RecordingRenderer};

const VIEWPORT: Size = Size::new(400.0, 100.0);

struct FixedBox {
    size: Size,
}

impl Widget<(), (), RecordingRenderer> for FixedBox {
    fn size(&self) -> Size<Length> {
        Size::new(
            Length::Fixed(self.size.width),
            Length::Fixed(self.size.height),
        )
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &RecordingRenderer,
        _limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(self.size)
    }

    fn draw(
        &self,
        _tree: &Tree,
        _renderer: &mut RecordingRenderer,
        _theme: &(),
        _style: &renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
    }
}

fn fixed_box(width: f32, height: f32) -> Element<'static, (), (), RecordingRenderer> {
    Element::new(FixedBox {
        size: Size::new(width, height),
    })
}

#[test]
fn non_overflowing_marquee_is_completely_idle() {
    let mut harness = Harness::build(
        marquee(fixed_box(80.0, 20.0)).max_width(160.0).into(),
        VIEWPORT,
        Cache::new(),
        mouse::Cursor::Unavailable,
    );

    let (state, _, messages) =
        harness.update(&[Event::Window(window::Event::RedrawRequested(Instant::now()))]);

    assert!(messages.is_empty());
    assert!(matches!(
        state,
        State::Updated {
            redraw_request: window::RedrawRequest::Wait,
            has_layout_changed: false,
            ..
        }
    ));
}

#[test]
fn overflowing_marquee_requests_redraws_without_messages_or_layout_changes() {
    let mut harness = Harness::build(
        marquee(fixed_box(260.0, 20.0))
            .max_width(120.0)
            .pause(Duration::from_millis(32))
            .speed(60.0)
            .into(),
        VIEWPORT,
        Cache::new(),
        mouse::Cursor::Unavailable,
    );
    let mut now = Instant::now();

    for _ in 0..10 {
        let (state, _, messages) =
            harness.update(&[Event::Window(window::Event::RedrawRequested(now))]);

        assert!(messages.is_empty());
        assert!(matches!(
            state,
            State::Updated {
                redraw_request: window::RedrawRequest::NextFrame,
                has_layout_changed: false,
                ..
            }
        ));

        now += Duration::from_millis(16);
    }
}
