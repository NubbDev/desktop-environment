use iced_core::layout::{self, Layout};
use iced_core::mouse;
use iced_core::overlay;
use iced_core::renderer;
use iced_core::widget::operation::Operation;
use iced_core::widget::tree::{self, Tree};
use iced_core::widget::Widget;
use iced_core::{Clipboard, Element, Event, Length, Rectangle, Shell, Size, Vector};
use iced_exwlshell::reexport::BlurRegion;
use iced_exwlshell::{BlurRegions, InputRegionActions, IntoRegionAction};

/// Wraps a widget inside a transparent Wayland surface so `iced_exwlshell`'s
/// `SurfaceRegionsCollector` automatically registers its `layout.bounds()` as a clickable
/// `wl_region` (`InputRegionActions`) and/or `ext-background-effect-v1` blur rect (`BlurRegions`).
///
/// Any area of the surface *not* covered by a `SurfaceRegion` stays click-through.
///
/// # Example
/// ```rust,ignore
/// use de_core::{hit_region, pill_region};
/// use de_ui::Tokens;
///
/// let t = Tokens::one_dark_pro();
/// // Clickable + rounded compositor blur region:
/// let bar_pill = pill_region(content).blur_radius(t.radii.pill);
/// // Clickable-only region (e.g. inside a MaxBoundsInputRegion card):
/// let card = hit_region(card_content);
/// ```
pub struct SurfaceRegion<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    input: bool,
    blur: bool,
    blur_radius: f32,
}

/// Wraps `content` as a clickable input region (`input = true`, `blur = false`).
pub fn surface_region<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
) -> SurfaceRegion<'a, Message, Theme, Renderer> {
    SurfaceRegion::new(content)
}

/// Shorthand for a clickable-only surface region (`input = true`, `blur = false`).
pub fn hit_region<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
) -> SurfaceRegion<'a, Message, Theme, Renderer> {
    SurfaceRegion::new(content).input(true).blur(false)
}

/// Shorthand for a floating pill region (`input = true`, `blur = true`).
pub fn pill_region<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
) -> SurfaceRegion<'a, Message, Theme, Renderer> {
    SurfaceRegion::new(content).input(true).blur(true)
}

impl<'a, Message, Theme, Renderer> SurfaceRegion<'a, Message, Theme, Renderer> {
    pub fn new(content: impl Into<Element<'a, Message, Theme, Renderer>>) -> Self {
        Self {
            content: content.into(),
            input: true,
            blur: false,
            blur_radius: 0.0,
        }
    }

    pub fn input(mut self, enabled: bool) -> Self {
        self.input = enabled;
        self
    }

    pub fn blur(mut self, enabled: bool) -> Self {
        self.blur = enabled;
        self
    }

    /// Approximates a rounded blur region using inset 1 px horizontal `wl_region` strips
    /// so compositor blur stays inside rounded pills/cards (clamped to `min(w, h) / 2`).
    pub fn blur_radius(mut self, radius: f32) -> Self {
        self.blur = true;
        self.blur_radius = radius.max(0.0);
        self
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for SurfaceRegion<'_, Message, Theme, Renderer>
where
    Renderer: iced_core::Renderer,
{
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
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
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let bounds = layout.bounds();

        if self.input
            && bounds.width > 0.0
            && bounds.height > 0.0
            && let Ok(action) = bounds.to_add()
        {
            let mut actions = InputRegionActions(vec![action]);
            operation.custom(None, bounds, &mut actions);
        }

        if self.blur && bounds.width > 0.0 && bounds.height > 0.0 {
            let mut regions = BlurRegions(rounded_blur_regions(bounds, self.blur_radius));
            if !regions.0.is_empty() {
                operation.custom(None, bounds, &mut regions);
            }
        }

        self.content
            .as_widget_mut()
            .operate(tree, layout, renderer, operation);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}

impl<'a, Message, Theme, Renderer> From<SurfaceRegion<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced_core::Renderer + 'a,
{
    fn from(region: SurfaceRegion<'a, Message, Theme, Renderer>) -> Self {
        Element::new(region)
    }
}

/// Builds a `wl_region`-compatible list of `BlurRegion` rectangles approximating a
/// rounded rectangle, inset so blur never bleeds outside the rounded silhouette.
fn rounded_blur_regions(bounds: Rectangle, radius: f32) -> Vec<BlurRegion> {
    let x0 = bounds.x.floor() as i32;
    let y0 = bounds.y.floor() as i32;
    let w = bounds.width.ceil() as i32;
    let h = bounds.height.ceil() as i32;
    if w <= 0 || h <= 0 {
        return Vec::new();
    }

    let r = radius.min(w as f32 / 2.0).min(h as f32 / 2.0);
    if r <= 0.5 {
        return vec![BlurRegion {
            x: x0,
            y: y0,
            width: w,
            height: h,
        }];
    }

    let cap = (r.floor() as i32).min(h / 2);
    let mut regions = Vec::with_capacity((cap as usize) * 2 + 1);

    // Top rounded cap (1 px scanlines).
    for row in 0..cap {
        let dy = r - (row as f32 + 0.5);
        let inset = (r - (r * r - dy * dy).max(0.0).sqrt()).ceil() as i32;
        let strip_w = w - inset * 2;
        if strip_w > 0 {
            regions.push(BlurRegion {
                x: x0 + inset,
                y: y0 + row,
                width: strip_w,
                height: 1,
            });
        }
    }

    // Flat middle body.
    let mid_h = h - cap * 2;
    if mid_h > 0 {
        regions.push(BlurRegion {
            x: x0,
            y: y0 + cap,
            width: w,
            height: mid_h,
        });
    }

    // Bottom rounded cap (1 px scanlines, symmetric with top).
    for row in 0..cap {
        let dy = row as f32 + 0.5;
        let inset = (r - (r * r - dy * dy).max(0.0).sqrt()).ceil() as i32;
        let strip_w = w - inset * 2;
        if strip_w > 0 {
            regions.push(BlurRegion {
                x: x0 + inset,
                y: y0 + h - cap + row,
                width: strip_w,
                height: 1,
            });
        }
    }

    regions
}
