mod common;

use std::time::{Duration, Instant};

use common::{Harness, RecordingRenderer};
use de_ui::{InteractionState, SurfaceStyle, interactive};
use iced_core::event;
use iced_core::layout::{self, Layout};
use iced_core::mouse;
use iced_core::renderer;
use iced_core::widget::Widget;
use iced_core::widget::tree::Tree;
use iced_core::window;
use iced_core::{Clipboard, Color, Element, Event, Length, Point, Rectangle, Shell, Size};
use iced_runtime::user_interface::{Cache, State};

const VIEWPORT: Size = Size::new(300.0, 200.0);
const BOX_SIZE: Size = Size::new(100.0, 40.0);
const INSIDE: Point = Point::new(20.0, 20.0);
const OUTSIDE: Point = Point::new(200.0, 150.0);
const FRAME: Duration = Duration::from_millis(16);
const MAX_FRAMES: usize = 120;

const IDLE_ALPHA: f32 = 0.2;
const HOVER_ALPHA: f32 = 0.6;
const PRESS_ALPHA: f32 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Msg {
    Pressed,
}

fn alpha_style(_theme: &(), state: InteractionState) -> SurfaceStyle {
    let alpha = match state {
        InteractionState::Idle => IDLE_ALPHA,
        InteractionState::Hovered => HOVER_ALPHA,
        InteractionState::Pressed => PRESS_ALPHA,
    };
    SurfaceStyle {
        background: Color::from_rgba(1.0, 1.0, 1.0, alpha),
        ..SurfaceStyle::default()
    }
}

struct StubChild {
    size: Size,
    capture_press: bool,
    interaction: mouse::Interaction,
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for StubChild
where
    Renderer: iced_core::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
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
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        if self.capture_press
            && matches!(
                event,
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            )
            && cursor.is_over(layout.bounds())
        {
            shell.capture_event();
        }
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

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            self.interaction
        } else {
            mouse::Interaction::None
        }
    }
}

fn make_widget(
    clickable: bool,
    capture_child: bool,
    child_interaction: mouse::Interaction,
    explicit_interaction: Option<mouse::Interaction>,
) -> Element<'static, Msg, (), RecordingRenderer> {
    let mut widget = interactive(Element::new(StubChild {
        size: BOX_SIZE,
        capture_press: capture_child,
        interaction: child_interaction,
    }))
    .style(alpha_style);

    if clickable {
        widget = widget.on_press(Msg::Pressed);
    }
    if let Some(interaction) = explicit_interaction {
        widget = widget.interaction(interaction);
    }
    widget.into()
}

fn default_widget() -> Element<'static, Msg, (), RecordingRenderer> {
    make_widget(true, false, mouse::Interaction::None, None)
}

fn assert_idle(state: State) {
    match state {
        State::Updated { redraw_request, .. } => {
            assert_ne!(redraw_request, window::RedrawRequest::NextFrame);
        }
        State::Outdated => panic!("expected State::Updated, got Outdated"),
    }
}

fn assert_next_frame(state: State) {
    match state {
        State::Updated { redraw_request, .. } => {
            assert_eq!(redraw_request, window::RedrawRequest::NextFrame);
        }
        State::Outdated => panic!("expected State::Updated, got Outdated"),
    }
}

fn move_cursor(h: &mut Harness<'_, Msg>, pos: Point) -> (State, Vec<Msg>) {
    h.cursor = mouse::Cursor::Available(pos);
    let (state, _, messages) =
        h.update(&[Event::Mouse(mouse::Event::CursorMoved { position: pos })]);
    (state, messages)
}

#[test]
fn idle_does_not_request_redraw_or_emit_messages() {
    let mut h = Harness::build(
        default_widget(),
        VIEWPORT,
        Cache::new(),
        mouse::Cursor::Available(OUTSIDE),
    );

    let (state, messages) = move_cursor(&mut h, OUTSIDE);
    assert!(messages.is_empty());
    assert_idle(state);

    let (state, _, messages) = h.update(&[Event::Window(window::Event::RedrawRequested(
        Instant::now(),
    ))]);
    assert!(messages.is_empty());
    assert_idle(state);
}

#[test]
fn hover_enter_and_leave_emit_zero_messages_and_settle_idle() {
    let mut h = Harness::build(
        default_widget(),
        VIEWPORT,
        Cache::new(),
        mouse::Cursor::Available(OUTSIDE),
    );

    let (state, messages) = move_cursor(&mut h, INSIDE);
    assert!(messages.is_empty());
    assert_next_frame(state);

    let run = h.step_until_idle(Instant::now(), FRAME, MAX_FRAMES);
    assert!(run.messages.is_empty());
    assert!(run.frames < MAX_FRAMES, "hover animation failed to settle");
    assert_idle(run.last_state);

    h.cursor = mouse::Cursor::Unavailable;
    let (state, _, messages) = h.update(&[Event::Mouse(mouse::Event::CursorLeft)]);
    assert!(messages.is_empty());
    assert_next_frame(state);

    let run = h.step_until_idle(Instant::now(), FRAME, MAX_FRAMES);
    assert!(run.messages.is_empty());
    assert!(
        run.frames < MAX_FRAMES,
        "unhover animation failed to settle"
    );
    assert_idle(run.last_state);
    assert!((run.colors.last().unwrap().a - IDLE_ALPHA).abs() < 0.01);
}

#[test]
fn hover_interpolates_smoothly_and_never_changes_layout() {
    let mut h = Harness::build(
        default_widget(),
        VIEWPORT,
        Cache::new(),
        mouse::Cursor::Available(OUTSIDE),
    );
    h.draw();
    assert!((h.last_quad_color().unwrap().a - IDLE_ALPHA).abs() < 1e-5);

    let (state, _) = move_cursor(&mut h, INSIDE);
    assert!(matches!(
        state,
        State::Updated {
            has_layout_changed: false,
            ..
        }
    ));

    let run = h.step_until_idle(Instant::now(), FRAME, MAX_FRAMES);
    assert!(run.frames < MAX_FRAMES);
    assert!(!run.any_layout_changed);
    assert!(run.messages.is_empty());
    assert!(
        run.colors
            .iter()
            .any(|c| c.a > IDLE_ALPHA + 0.01 && c.a < HOVER_ALPHA - 0.01),
        "expected intermediate color between idle and hovered, got {:?}",
        run.colors
    );
    assert!((run.colors.last().unwrap().a - HOVER_ALPHA).abs() < 0.01);
}

#[test]
fn press_and_release_inside_publishes_once_and_interpolates_press() {
    let mut h = Harness::build(
        default_widget(),
        VIEWPORT,
        Cache::new(),
        mouse::Cursor::Available(OUTSIDE),
    );

    move_cursor(&mut h, INSIDE);
    h.step_until_idle(Instant::now(), FRAME, MAX_FRAMES);

    let (state, statuses, messages) = h.update(&[Event::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Left,
    ))]);
    assert_eq!(statuses, vec![event::Status::Captured]);
    assert!(messages.is_empty());
    assert_next_frame(state);

    let start = Instant::now();
    for frame in 1..=3 {
        let (state, _, msgs) = h.update(&[Event::Window(window::Event::RedrawRequested(
            start + FRAME * frame,
        ))]);
        assert!(msgs.is_empty());
        assert!(matches!(
            state,
            State::Updated {
                has_layout_changed: false,
                ..
            }
        ));
    }
    h.draw();
    let mid_alpha = h.last_quad_color().unwrap().a;
    assert!(
        mid_alpha > HOVER_ALPHA + 0.01 && mid_alpha < PRESS_ALPHA,
        "expected press interpolation between {HOVER_ALPHA} and {PRESS_ALPHA}, got {mid_alpha}"
    );

    let (state, _, messages) = h.update(&[Event::Mouse(mouse::Event::ButtonReleased(
        mouse::Button::Left,
    ))]);
    assert_eq!(messages, vec![Msg::Pressed]);
    assert_next_frame(state);

    let run = h.step_until_idle(Instant::now(), FRAME, MAX_FRAMES);
    assert!(run.messages.is_empty());
    assert!(!run.any_layout_changed);
    assert!(run.frames < MAX_FRAMES);
    assert!((run.colors.last().unwrap().a - HOVER_ALPHA).abs() < 0.01);
}

#[test]
fn press_inside_move_out_release_outside_cancels() {
    let mut h = Harness::build(
        default_widget(),
        VIEWPORT,
        Cache::new(),
        mouse::Cursor::Available(OUTSIDE),
    );

    move_cursor(&mut h, INSIDE);
    h.step_until_idle(Instant::now(), FRAME, MAX_FRAMES);

    h.update(&[Event::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Left,
    ))]);
    let start = Instant::now();
    for frame in 1..=2 {
        h.update(&[Event::Window(window::Event::RedrawRequested(
            start + FRAME * frame,
        ))]);
    }

    move_cursor(&mut h, OUTSIDE);
    let (state, _, messages) = h.update(&[Event::Mouse(mouse::Event::ButtonReleased(
        mouse::Button::Left,
    ))]);
    assert!(messages.is_empty());
    assert_next_frame(state);

    let run = h.step_until_idle(Instant::now(), FRAME, MAX_FRAMES);
    assert!(run.messages.is_empty());
    assert!(run.frames < MAX_FRAMES);
    assert_idle(run.last_state);
    assert!((run.colors.last().unwrap().a - IDLE_ALPHA).abs() < 0.01);
}

#[test]
fn press_outside_move_in_release_inside_does_not_publish() {
    let mut h = Harness::build(
        default_widget(),
        VIEWPORT,
        Cache::new(),
        mouse::Cursor::Available(OUTSIDE),
    );

    h.update(&[Event::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Left,
    ))]);
    move_cursor(&mut h, INSIDE);
    let (_, _, messages) = h.update(&[Event::Mouse(mouse::Event::ButtonReleased(
        mouse::Button::Left,
    ))]);
    assert!(messages.is_empty());
}

#[test]
fn non_clickable_ignores_clicks_and_child_capture_blocks_press() {
    // Without on_press, pointer events pass through uncaptured.
    let mut h = Harness::build(
        make_widget(false, false, mouse::Interaction::None, None),
        VIEWPORT,
        Cache::new(),
        mouse::Cursor::Available(INSIDE),
    );

    let (_, press_status, press_msgs) = h.update(&[Event::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Left,
    ))]);
    assert_eq!(press_status, vec![event::Status::Ignored]);
    assert!(press_msgs.is_empty());

    let (_, release_status, release_msgs) = h.update(&[Event::Mouse(
        mouse::Event::ButtonReleased(mouse::Button::Left),
    )]);
    assert_eq!(release_status, vec![event::Status::Ignored]);
    assert!(release_msgs.is_empty());

    // When a child captures press, Interactive does not start press animation or publish on release.
    let mut h = Harness::build(
        make_widget(true, true, mouse::Interaction::None, None),
        VIEWPORT,
        Cache::new(),
        mouse::Cursor::Available(OUTSIDE),
    );
    move_cursor(&mut h, INSIDE);
    h.step_until_idle(Instant::now(), FRAME, MAX_FRAMES);

    let (state, statuses, messages) = h.update(&[Event::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Left,
    ))]);
    assert_eq!(statuses, vec![event::Status::Captured]);
    assert!(messages.is_empty());
    assert_idle(state);

    let (_, _, release_msgs) = h.update(&[Event::Mouse(mouse::Event::ButtonReleased(
        mouse::Button::Left,
    ))]);
    assert!(release_msgs.is_empty());
}

#[test]
fn cache_preserves_mid_animation_state() {
    let mut h = Harness::build(
        default_widget(),
        VIEWPORT,
        Cache::new(),
        mouse::Cursor::Available(OUTSIDE),
    );

    move_cursor(&mut h, INSIDE);
    let start = Instant::now();
    h.update(&[Event::Window(window::Event::RedrawRequested(start + FRAME))]);
    h.update(&[Event::Window(window::Event::RedrawRequested(
        start + FRAME * 2,
    ))]);
    h.draw();
    let mid_alpha = h.last_quad_color().unwrap().a;
    assert!(mid_alpha > IDLE_ALPHA + 0.01 && mid_alpha < HOVER_ALPHA - 0.01);

    let cache = h.into_cache();
    let mut h = Harness::build(
        default_widget(),
        VIEWPORT,
        cache,
        mouse::Cursor::Available(INSIDE),
    );
    h.draw();
    assert!((h.last_quad_color().unwrap().a - mid_alpha).abs() < 1e-5);

    h.update(&[Event::Window(window::Event::RedrawRequested(
        start + FRAME * 3,
    ))]);
    h.draw();
    let next_alpha = h.last_quad_color().unwrap().a;
    assert!(next_alpha > mid_alpha && next_alpha <= HOVER_ALPHA + 0.01);
}

#[test]
fn mouse_interaction_precedence() {
    let check = |element: Element<'static, Msg, (), RecordingRenderer>, pos: Point| {
        let mut h = Harness::build(
            element,
            VIEWPORT,
            Cache::new(),
            mouse::Cursor::Available(pos),
        );
        let (state, _) = move_cursor(&mut h, pos);
        match state {
            State::Updated {
                mouse_interaction, ..
            } => mouse_interaction,
            State::Outdated => panic!("expected State::Updated"),
        }
    };

    // Child non-None interaction wins over explicit interaction and on_press default.
    assert_eq!(
        check(
            make_widget(
                true,
                false,
                mouse::Interaction::Text,
                Some(mouse::Interaction::Grab),
            ),
            INSIDE,
        ),
        mouse::Interaction::Text
    );

    // Explicit interaction beats default Pointer when child returns None.
    assert_eq!(
        check(
            make_widget(
                true,
                false,
                mouse::Interaction::None,
                Some(mouse::Interaction::Grab),
            ),
            INSIDE,
        ),
        mouse::Interaction::Grab
    );
    assert_eq!(
        check(
            make_widget(
                true,
                false,
                mouse::Interaction::None,
                Some(mouse::Interaction::Grab),
            ),
            OUTSIDE,
        ),
        mouse::Interaction::None
    );

    // Clickable defaults to Pointer when hovered, None when outside.
    assert_eq!(check(default_widget(), INSIDE), mouse::Interaction::Pointer);
    assert_eq!(check(default_widget(), OUTSIDE), mouse::Interaction::None);

    // Non-clickable without explicit interaction returns None.
    assert_eq!(
        check(
            make_widget(false, false, mouse::Interaction::None, None),
            INSIDE,
        ),
        mouse::Interaction::None
    );
}
