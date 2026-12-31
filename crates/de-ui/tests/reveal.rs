mod common;

use std::time::{Duration, Instant};

use de_ui::{CollapseAxis, reveal, snappy};
use iced_core::layout::{self, Layout};
use iced_core::mouse;
use iced_core::renderer::{self, Renderer};
use iced_core::widget::{Tree, Widget};
use iced_core::{
    Background, Clipboard, Color, Element, Event, Length, Point, Rectangle, Shell, Size, Vector,
    window,
};
use iced_runtime::user_interface::{Cache, State};

use common::{Harness, RecordingRenderer};

const VIEWPORT: Size = Size::new(400.0, 300.0);
const STEP: Duration = Duration::from_millis(16);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Msg {
    Clicked,
    Hidden,
}

struct ClickBox {
    size: Size,
}

impl Widget<Msg, (), RecordingRenderer> for ClickBox {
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

    fn update(
        &mut self,
        _tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &RecordingRenderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        _viewport: &Rectangle,
    ) {
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event
            && cursor.is_over(layout.bounds())
        {
            shell.publish(Msg::Clicked);
            shell.capture_event();
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut RecordingRenderer,
        _theme: &(),
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        renderer.fill_quad(
            renderer::Quad {
                bounds: layout.bounds(),
                ..renderer::Quad::default()
            },
            Background::Color(Color::WHITE),
        );
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &RecordingRenderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }
}

fn build_reveal(
    visible: bool,
    collapse: CollapseAxis,
    animate_on_mount: bool,
) -> Element<'static, Msg, (), RecordingRenderer> {
    reveal(
        visible,
        Element::new(ClickBox {
            size: Size::new(120.0, 80.0),
        }),
    )
    .mode(snappy())
    .slide(Vector::new(0.0, -12.0))
    .collapse(collapse)
    .animate_on_mount(animate_on_mount)
    .on_hidden(Msg::Hidden)
    .into()
}

#[test]
fn hidden_reveal_is_idle_draws_nothing_and_blocks_input() {
    let cursor = mouse::Cursor::Available(Point::new(20.0, 20.0));
    let mut h = Harness::build(
        build_reveal(false, CollapseAxis::None, true),
        VIEWPORT,
        Cache::new(),
        cursor,
    );

    let (state, _, messages) = h.update(&[Event::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Left,
    ))]);
    assert!(messages.is_empty());
    assert!(matches!(
        state,
        State::Updated {
            redraw_request: window::RedrawRequest::Wait,
            mouse_interaction: mouse::Interaction::None,
            ..
        }
    ));

    h.draw();
    assert!(h.quads().is_empty());
}

#[test]
fn mount_animation_is_paint_only_and_settles_with_zero_messages() {
    let cursor = mouse::Cursor::Available(Point::new(20.0, 20.0));
    let mut h = Harness::build(
        build_reveal(true, CollapseAxis::None, true),
        VIEWPORT,
        Cache::new(),
        cursor,
    );

    let now = Instant::now();
    let (_, _, init_msgs) = h.update(&[Event::Window(window::Event::Focused)]);
    assert!(init_msgs.is_empty());

    let run = h.step_until_idle(now, STEP, 200);
    assert!(run.frames > 1, "expected multi-frame mount animation");
    assert!(run.messages.is_empty());
    assert!(
        !run.any_layout_changed,
        "CollapseAxis::None must never invalidate layout"
    );

    // Once visible, child draws and receives clicks.
    h.draw();
    assert_eq!(h.quads().len(), 1);
    let (click_state, _, click_msgs) = h.update(&[Event::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Left,
    ))]);
    assert_eq!(click_msgs, vec![Msg::Clicked]);
    assert!(matches!(
        click_state,
        State::Updated {
            mouse_interaction: mouse::Interaction::Pointer,
            ..
        }
    ));
}

#[test]
fn exit_fires_on_hidden_once_after_settling_and_cancels_if_reshown() {
    let cursor = mouse::Cursor::Unavailable;
    let h = Harness::build(
        build_reveal(true, CollapseAxis::None, false),
        VIEWPORT,
        Cache::new(),
        cursor,
    );
    let mut now = Instant::now();

    // Begin exit transition.
    let cache = h.into_cache();
    let mut h = Harness::build(
        build_reveal(false, CollapseAxis::None, false),
        VIEWPORT,
        cache,
        cursor,
    );
    let (_, _, first_msgs) = h.update(&[Event::Window(window::Event::Focused)]);
    assert!(
        first_msgs.is_empty(),
        "on_hidden must not fire before spring settles"
    );

    // Step 2 frames, then cancel by flipping back to visible = true.
    for _ in 0..2 {
        now += STEP;
        let (_, _, msgs) = h.update(&[Event::Window(window::Event::RedrawRequested(now))]);
        assert!(msgs.is_empty());
    }

    let cache = h.into_cache();
    let mut h = Harness::build(
        build_reveal(true, CollapseAxis::None, false),
        VIEWPORT,
        cache,
        cursor,
    );
    let (_, _, _) = h.update(&[Event::Window(window::Event::Focused)]);
    let cancel_run = h.step_until_idle(now, STEP, 200);
    now += STEP * (cancel_run.frames as u32);
    assert!(
        cancel_run.messages.is_empty(),
        "cancelling exit must not fire on_hidden"
    );

    // Now exit all the way to settled hidden.
    let cache = h.into_cache();
    let mut h = Harness::build(
        build_reveal(false, CollapseAxis::None, false),
        VIEWPORT,
        cache,
        cursor,
    );
    let (_, _, _) = h.update(&[Event::Window(window::Event::Focused)]);
    let exit_run = h.step_until_idle(now, STEP, 200);
    now += STEP * (exit_run.frames as u32);
    assert!(exit_run.frames > 1);
    assert_eq!(exit_run.messages, vec![Msg::Hidden]);

    // Further idle ticks must not re-fire on_hidden.
    now += STEP;
    let (_, _, after_msgs) = h.update(&[Event::Window(window::Event::RedrawRequested(now))]);
    assert!(after_msgs.is_empty());
}

#[test]
fn vertical_collapse_invalidates_layout_while_animating() {
    let mut h = Harness::build(
        build_reveal(true, CollapseAxis::Vertical, true),
        VIEWPORT,
        Cache::new(),
        mouse::Cursor::Unavailable,
    );
    let now = Instant::now();
    let (_, _, _) = h.update(&[Event::Window(window::Event::Focused)]);
    let run = h.step_until_idle(now, STEP, 200);

    assert!(run.frames > 1);
    assert!(run.messages.is_empty());
    assert!(
        run.any_layout_changed,
        "CollapseAxis::Vertical should invalidate layout during collapse animation"
    );
}
