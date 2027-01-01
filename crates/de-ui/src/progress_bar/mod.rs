mod state;

use std::marker::PhantomData;

use iced_anim::animated::Mode;
use iced_core::alignment::Vertical;
use iced_core::layout::{self, Limits, Node};
use iced_core::text::paragraph::Paragraph as _;
use iced_core::text::{self, Alignment, LineHeight, Shaping, Wrapping};
use iced_core::widget::tree::{self, Tag};
use iced_core::widget::{Tree, Widget};
use iced_core::{
    Border, Clipboard, Color, Element, Event, Length, Pixels, Rectangle, Shell, Size, mouse,
    renderer, window,
};

use crate::motion::smooth;
use state::ProgressState;

/// Spring-animated progress bar with optional contrast-inverting overlay label.
///
/// Both the filled bar and the overlay text split edge animate together inside
/// `Widget::Tree` at display refresh rate, emitting zero messages and zero layout
/// invalidations, and dropping to 0% CPU once settled.
pub struct AnimatedProgressBar<'a, Theme, Renderer>
where
    Renderer: text::Renderer,
{
    ratio: f32,
    mode: Mode,
    width: Length,
    height: Length,
    background: Color,
    fill: Color,
    border: Border,
    label: Option<String>,
    text_before: Color,
    text_after: Color,
    text_size: Option<Pixels>,
    font: Option<Renderer::Font>,
    _phantom: PhantomData<(&'a (), Theme, Renderer)>,
}

impl<'a, Theme, Renderer> AnimatedProgressBar<'a, Theme, Renderer>
where
    Renderer: text::Renderer + 'a,
{
    pub fn new(ratio: f32) -> Self {
        Self {
            ratio: ratio.clamp(0.0, 1.0),
            mode: smooth(),
            width: Length::Fill,
            height: Length::Fixed(20.0),
            background: Color::TRANSPARENT,
            fill: Color::WHITE,
            border: Border::default(),
            label: None,
            text_before: Color::BLACK,
            text_after: Color::WHITE,
            text_size: None,
            font: None,
            _phantom: PhantomData,
        }
    }

    pub fn mode(mut self, mode: Mode) -> Self {
        self.mode = mode;
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    pub fn background(mut self, color: Color) -> Self {
        self.background = color;
        self
    }

    pub fn fill(mut self, color: Color) -> Self {
        self.fill = color;
        self
    }

    pub fn border(mut self, border: Border) -> Self {
        self.border = border;
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn text_before(mut self, color: Color) -> Self {
        self.text_before = color;
        self
    }

    pub fn text_after(mut self, color: Color) -> Self {
        self.text_after = color;
        self
    }

    pub fn text_size(mut self, size: impl Into<Pixels>) -> Self {
        self.text_size = Some(size.into());
        self
    }

    pub fn font(mut self, font: Renderer::Font) -> Self {
        self.font = Some(font);
        self
    }
}

impl<'a, Message, Theme, R> Widget<Message, Theme, R> for AnimatedProgressBar<'a, Theme, R>
where
    R: text::Renderer + 'a,
{
    fn tag(&self) -> Tag {
        Tag::of::<ProgressState<R::Paragraph>>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(ProgressState::<R::Paragraph>::new(self.ratio, self.mode))
    }

    fn diff(&self, tree: &mut Tree) {
        let state = tree.state.downcast_mut::<ProgressState<R::Paragraph>>();
        state.set_target(self.ratio);
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.width, self.height)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &R, limits: &Limits) -> Node {
        let state = tree.state.downcast_mut::<ProgressState<R::Paragraph>>();

        layout::sized(limits, self.width, self.height, |l| {
            if let Some(label) = self.label.as_deref() {
                let _ = state.paragraph.update(text::Text {
                    content: label,
                    bounds: l.max(),
                    size: self.text_size.unwrap_or_else(|| renderer.default_size()),
                    line_height: LineHeight::default(),
                    font: self.font.unwrap_or_else(|| renderer.default_font()),
                    align_x: Alignment::Center,
                    align_y: Vertical::Center,
                    shaping: Shaping::Basic,
                    wrapping: Wrapping::None,
                });
                state.paragraph.min_bounds()
            } else {
                Size::ZERO
            }
        })
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _layout: layout::Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &R,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<ProgressState<R::Paragraph>>();

        if state.pending_redraw {
            state.pending_redraw = false;
            shell.request_redraw();
        }

        if let Event::Window(window::Event::RedrawRequested(now)) = event
            && state.tick(*now)
        {
            shell.request_redraw();
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut R,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: layout::Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<ProgressState<R::Paragraph>>();
        let bounds = layout.bounds();
        let current = (*state.progress.value()).clamp(0.0, 1.0);
        let fill_w = (bounds.width * current).clamp(0.0, bounds.width);

        // 1. Track background & border
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: self.border,
                ..renderer::Quad::default()
            },
            self.background,
        );

        // 2. Animated fill bar
        if fill_w > 0.0 {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: bounds.x,
                        y: bounds.y,
                        width: fill_w,
                        height: bounds.height,
                    },
                    border: Border {
                        color: Color::TRANSPARENT,
                        width: 0.0,
                        radius: self.border.radius,
                    },
                    ..renderer::Quad::default()
                },
                self.fill,
            );
        }

        // 3. Optional contrast-inverting overlay label synced with `fill_w`
        if self.label.is_some() {
            let paragraph = state.paragraph.raw();
            let anchor = bounds.anchor(
                paragraph.min_bounds(),
                paragraph.align_x(),
                paragraph.align_y(),
            );

            if fill_w > 0.0 {
                let left_clip = Rectangle {
                    x: bounds.x,
                    y: bounds.y,
                    width: fill_w,
                    height: bounds.height,
                };
                renderer.with_layer(left_clip, |r| {
                    r.fill_paragraph(paragraph, anchor, self.text_before, *viewport);
                });
            }

            if fill_w < bounds.width {
                let right_clip = Rectangle {
                    x: bounds.x + fill_w,
                    y: bounds.y,
                    width: bounds.width - fill_w,
                    height: bounds.height,
                };
                renderer.with_layer(right_clip, |r| {
                    r.fill_paragraph(paragraph, anchor, self.text_after, *viewport);
                });
            }
        }
    }
}

impl<'a, Message: 'a, Theme: 'a, R: text::Renderer + 'a> From<AnimatedProgressBar<'a, Theme, R>>
    for Element<'a, Message, Theme, R>
{
    fn from(widget: AnimatedProgressBar<'a, Theme, R>) -> Self {
        Self::new(widget)
    }
}

/// Convenience constructor for [`AnimatedProgressBar`] with `ratio` in `0.0..=1.0`.
pub fn animated_progress_bar<'a, Theme, R>(ratio: f32) -> AnimatedProgressBar<'a, Theme, R>
where
    R: text::Renderer + 'a,
{
    AnimatedProgressBar::new(ratio)
}
