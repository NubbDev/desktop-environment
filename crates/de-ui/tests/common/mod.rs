#![allow(dead_code)]

use std::time::{Duration, Instant};

use iced_core::clipboard;
use iced_core::event;
use iced_core::image;
use iced_core::mouse;
use iced_core::renderer::{self, Renderer};
use iced_core::widget::Operation;
use iced_core::window;
use iced_core::{Background, Color, Element, Event, Rectangle, Size, Transformation};
use iced_runtime::user_interface::{Cache, State, UserInterface};

#[derive(Debug, Clone)]
pub struct QuadCall {
    pub quad: renderer::Quad,
    pub background: Background,
}

#[derive(Debug, Default)]
pub struct RecordingRenderer {
    pub quads: Vec<QuadCall>,
    pub layers: Vec<Rectangle>,
}

impl RecordingRenderer {
    pub fn clear(&mut self) {
        self.quads.clear();
        self.layers.clear();
    }
}

impl Renderer for RecordingRenderer {
    fn start_layer(&mut self, bounds: Rectangle) {
        self.layers.push(bounds);
    }

    fn end_layer(&mut self) {}

    fn start_transformation(&mut self, _transformation: Transformation) {}

    fn end_transformation(&mut self) {}

    fn reset(&mut self, _new_bounds: Rectangle) {
        self.clear();
    }

    fn fill_quad(&mut self, quad: renderer::Quad, background: impl Into<Background>) {
        self.quads.push(QuadCall {
            quad,
            background: background.into(),
        });
    }

    fn allocate_image(
        &mut self,
        handle: &image::Handle,
        callback: impl FnOnce(Result<image::Allocation, image::Error>) + Send + 'static,
    ) {
        ().allocate_image(handle, callback);
    }
}

pub struct IdleRun<Message> {
    pub frames: usize,
    pub colors: Vec<Color>,
    pub messages: Vec<Message>,
    pub any_layout_changed: bool,
    pub last_state: State,
}

pub struct Harness<'a, Message> {
    ui: UserInterface<'a, Message, (), RecordingRenderer>,
    renderer: RecordingRenderer,
    clipboard: clipboard::Null,
    pub cursor: mouse::Cursor,
}

impl<'a, Message> Harness<'a, Message> {
    pub fn build(
        element: Element<'a, Message, (), RecordingRenderer>,
        viewport: Size,
        cache: Cache,
        cursor: mouse::Cursor,
    ) -> Self {
        let mut renderer = RecordingRenderer::default();
        let ui = UserInterface::build(element, viewport, cache, &mut renderer);

        Self {
            ui,
            renderer,
            clipboard: clipboard::Null,
            cursor,
        }
    }

    pub fn update(&mut self, events: &[Event]) -> (State, Vec<event::Status>, Vec<Message>) {
        let mut messages = Vec::new();
        let (state, statuses) = self.ui.update(
            events,
            self.cursor,
            &mut self.renderer,
            &mut self.clipboard,
            &mut messages,
        );
        (state, statuses, messages)
    }

    pub fn draw(&mut self) {
        self.renderer.clear();
        self.ui.draw(
            &mut self.renderer,
            &(),
            &renderer::Style::default(),
            self.cursor,
        );
    }

    pub fn operate(&mut self, operation: &mut dyn Operation) {
        self.ui.operate(&self.renderer, operation);
    }

    pub fn into_cache(self) -> Cache {
        self.ui.into_cache()
    }

    pub fn quads(&self) -> &[QuadCall] {
        &self.renderer.quads
    }

    pub fn last_quad_color(&self) -> Option<Color> {
        self.renderer.quads.last().and_then(|q| match q.background {
            Background::Color(color) => Some(color),
            Background::Gradient(_) => None,
        })
    }

    /// Steps `RedrawRequested` in `step` increments (keep `step` <= 33ms for `iced_anim` springs).
    pub fn step_until_idle(
        &mut self,
        start: Instant,
        step: Duration,
        max_frames: usize,
    ) -> IdleRun<Message> {
        let mut colors = Vec::new();
        let mut messages = Vec::new();
        let mut any_layout_changed = false;
        let mut last_state = State::Outdated;
        let mut frames = 0;

        for frame in 1..=max_frames {
            frames = frame;
            let now = start + step * (frame as u32);
            let (state, _, frame_messages) =
                self.update(&[Event::Window(window::Event::RedrawRequested(now))]);
            self.draw();

            if let Some(color) = self.last_quad_color() {
                colors.push(color);
            }
            messages.extend(frame_messages);

            let done = match state {
                State::Updated {
                    redraw_request,
                    has_layout_changed,
                    ..
                } => {
                    any_layout_changed |= has_layout_changed;
                    redraw_request != window::RedrawRequest::NextFrame
                }
                State::Outdated => false,
            };

            last_state = state;
            if done {
                break;
            }
        }

        IdleRun {
            frames,
            colors,
            messages,
            any_layout_changed,
            last_state,
        }
    }
}
