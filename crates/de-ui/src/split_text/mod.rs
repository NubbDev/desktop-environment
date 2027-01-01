use std::marker::PhantomData;

use iced_core::alignment::Vertical;
use iced_core::layout::{self, Limits, Node};
use iced_core::text::paragraph::{self, Paragraph as _};
use iced_core::text::{self, Alignment, LineHeight, Shaping, Wrapping};
use iced_core::widget::tree::{self, Tag};
use iced_core::widget::{Tree, Widget};
use iced_core::{Color, Element, Length, Pixels, Rectangle, Size, mouse, renderer};

/// Controls where [`SplitText`] transitions from `color_before` to `color_after`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SplitAt {
    /// Fractional progress in `0.0..=1.0` multiplied by the widget's laid-out width.
    Ratio(f32),
    /// Fixed horizontal offset in logical pixels from the widget's left edge.
    Pixels(f32),
}

/// Text widget that renders a single paragraph split vertically at an X boundary so text
/// overlaid on top of a progress bar switches contrast cleanly at the fill edge.
///
/// Uses `renderer.with_layer` clipping to draw the left portion in `color_before` and the
/// right portion in `color_after`, without allocating duplicate paragraphs.
pub struct SplitText<'a, Theme, Renderer>
where
    Renderer: text::Renderer,
{
    content: String,
    split: SplitAt,
    width: Length,
    height: Length,
    size: Option<Pixels>,
    line_height: LineHeight,
    color_before: Color,
    color_after: Color,
    font: Option<Renderer::Font>,
    align_y: Vertical,
    align_x: Alignment,
    shaping: Shaping,
    wrapping: Wrapping,
    _phantom: PhantomData<(&'a (), Theme, Renderer)>,
}

impl<'a, Theme, Renderer> SplitText<'a, Theme, Renderer>
where
    Renderer: text::Renderer + 'a,
{
    /// Creates a [`SplitText`] whose split boundary tracks `ratio` (`0.0..=1.0`) of its width.
    pub fn new(content: impl Into<String>, ratio: f32) -> Self {
        Self {
            content: content.into(),
            split: SplitAt::Ratio(ratio),
            width: Length::Shrink,
            height: Length::Shrink,
            size: None,
            line_height: LineHeight::default(),
            color_before: Color::BLACK,
            color_after: Color::WHITE,
            font: None,
            align_y: Vertical::Center,
            align_x: Alignment::Center,
            shaping: Shaping::Basic,
            wrapping: Wrapping::None,
            _phantom: PhantomData,
        }
    }

    /// Sets the split boundary as a `0.0..=1.0` fraction of the laid-out width.
    pub fn split_ratio(mut self, ratio: f32) -> Self {
        self.split = SplitAt::Ratio(ratio);
        self
    }

    /// Sets the split boundary at an explicit logical pixel offset from the left edge.
    pub fn split_px(mut self, px: f32) -> Self {
        self.split = SplitAt::Pixels(px);
        self
    }

    pub fn color_before(mut self, color: Color) -> Self {
        self.color_before = color;
        self
    }

    pub fn color_after(mut self, color: Color) -> Self {
        self.color_after = color;
        self
    }

    pub fn font(mut self, font: Renderer::Font) -> Self {
        self.font = Some(font);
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

    pub fn size(mut self, size: impl Into<Pixels>) -> Self {
        self.size = Some(size.into());
        self
    }

    pub fn line_height(mut self, line_height: impl Into<LineHeight>) -> Self {
        self.line_height = line_height.into();
        self
    }

    pub fn align_x(mut self, alignment: Alignment) -> Self {
        self.align_x = alignment;
        self
    }

    pub fn align_y(mut self, alignment: Vertical) -> Self {
        self.align_y = alignment;
        self
    }

    pub fn shaping(mut self, shaping: Shaping) -> Self {
        self.shaping = shaping;
        self
    }

    pub fn wrapping(mut self, wrapping: Wrapping) -> Self {
        self.wrapping = wrapping;
        self
    }
}

impl<'a, Message, Theme, R> Widget<Message, Theme, R> for SplitText<'a, Theme, R>
where
    R: text::Renderer + 'a,
{
    fn size(&self) -> Size<Length> {
        Size {
            width: self.width,
            height: self.height,
        }
    }

    fn tag(&self) -> Tag {
        Tag::of::<paragraph::Plain<R::Paragraph>>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(paragraph::Plain::<R::Paragraph>::default())
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &R, limits: &Limits) -> Node {
        let paragraph = tree.state.downcast_mut::<paragraph::Plain<R::Paragraph>>();

        layout::sized(limits, self.width, self.height, |l| {
            let _ = paragraph.update(text::Text {
                content: self.content.as_str(),
                bounds: l.max(),
                size: self.size.unwrap_or_else(|| renderer.default_size()),
                line_height: self.line_height,
                font: self.font.unwrap_or_else(|| renderer.default_font()),
                align_x: self.align_x,
                align_y: self.align_y,
                shaping: self.shaping,
                wrapping: self.wrapping,
            });

            paragraph.min_bounds()
        })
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
        let paragraph = tree
            .state
            .downcast_ref::<paragraph::Plain<R::Paragraph>>()
            .raw();
        let bounds = layout.bounds();

        let anchor = bounds.anchor(
            paragraph.min_bounds(),
            paragraph.align_x(),
            paragraph.align_y(),
        );

        let split_x = match self.split {
            SplitAt::Ratio(ratio) => bounds.width * ratio.clamp(0.0, 1.0),
            SplitAt::Pixels(px) => px.clamp(0.0, bounds.width),
        };

        if split_x > 0.0 {
            let left_clip = Rectangle {
                x: bounds.x,
                y: bounds.y,
                width: split_x,
                height: bounds.height,
            };
            renderer.with_layer(left_clip, |r| {
                r.fill_paragraph(paragraph, anchor, self.color_before, *viewport);
            });
        }

        if split_x < bounds.width {
            let right_clip = Rectangle {
                x: bounds.x + split_x,
                y: bounds.y,
                width: bounds.width - split_x,
                height: bounds.height,
            };
            renderer.with_layer(right_clip, |r| {
                r.fill_paragraph(paragraph, anchor, self.color_after, *viewport);
            });
        }
    }
}

impl<'a, Message: 'a, Theme: 'a, R: text::Renderer + 'a> From<SplitText<'a, Theme, R>>
    for Element<'a, Message, Theme, R>
{
    fn from(widget: SplitText<'a, Theme, R>) -> Self {
        Self::new(widget)
    }
}

/// Convenience constructor for [`SplitText`] using a `0.0..=1.0` progress ratio.
pub fn split_text<'a, Theme, R>(content: impl Into<String>, ratio: f32) -> SplitText<'a, Theme, R>
where
    R: text::Renderer + 'a,
{
    SplitText::new(content, ratio)
}
