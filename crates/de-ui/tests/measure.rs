mod common;

use std::any::Any;

use common::Harness;
use de_ui::{FindBounds, measure};
use iced_core::layout::{self, Layout};
use iced_core::mouse;
use iced_core::renderer;
use iced_core::widget::operation::{self, Operation};
use iced_core::widget::tree::Tree;
use iced_core::widget::{self, Widget};
use iced_core::window;
use iced_core::{Element, Event, Length, Point, Rectangle, Size};
use iced_runtime::user_interface::Cache;

struct FixedChild {
    size: Size,
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for FixedChild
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
        limits: &layout::Limits,
    ) -> layout::Node {
        let max = limits.max();
        layout::Node::new(Size::new(
            self.size.width.min(max.width),
            self.size.height.min(max.height),
        ))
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
}

struct FillChild;

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for FillChild
where
    Renderer: iced_core::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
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
}

/// Bridges `Operation<Rectangle>` (`FindBounds`) into `UserInterface::operate`'s `Operation<()>`.
struct OpAdapter<'a, O>(&'a mut O);

impl<O: Operation<Rectangle>> Operation<()> for OpAdapter<'_, O> {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<()>)) {
        operate(self);
    }

    fn custom(&mut self, id: Option<&widget::Id>, bounds: Rectangle, state: &mut dyn Any) {
        self.0.custom(id, bounds, state);
    }
}

fn fixed_element<'a>(
    size: Size,
    id: Option<widget::Id>,
) -> Element<'a, Size<u32>, (), common::RecordingRenderer> {
    let mut widget = measure(Element::new(FixedChild { size })).on_resize(|s| s);
    if let Some(id) = id {
        widget = widget.id(id);
    }
    widget.into()
}

fn non_redraw_event() -> Event {
    Event::Window(window::Event::Focused)
}

#[test]
fn initial_resize_fires_on_first_update_without_redraw() {
    let mut h = Harness::build(
        fixed_element(Size::new(100.1, 40.2), None),
        Size::new(800.0, 600.0),
        Cache::new(),
        mouse::Cursor::Unavailable,
    );

    let (_, _, messages) = h.update(&[non_redraw_event()]);
    assert_eq!(messages, vec![Size::new(101, 41)]);
}

#[test]
fn resize_deduplicates_within_same_ceiling_and_emits_on_boundary_cross() {
    let viewport = Size::new(800.0, 600.0);

    let mut h = Harness::build(
        fixed_element(Size::new(100.1, 40.2), None),
        viewport,
        Cache::new(),
        mouse::Cursor::Unavailable,
    );
    let (_, _, first) = h.update(&[non_redraw_event()]);
    assert_eq!(first, vec![Size::new(101, 41)]);

    // Repeated update at identical size emits nothing.
    let (_, _, repeat) = h.update(&[non_redraw_event()]);
    assert!(repeat.is_empty());

    // Drifting inside the same integer ceiling emits nothing.
    let cache = h.into_cache();
    let mut h = Harness::build(
        fixed_element(Size::new(100.9, 40.9), None),
        viewport,
        cache,
        mouse::Cursor::Unavailable,
    );
    let (_, _, drifted) = h.update(&[non_redraw_event()]);
    assert!(drifted.is_empty());

    // Crossing the ceiling boundary emits the new integer size.
    let cache = h.into_cache();
    let mut h = Harness::build(
        fixed_element(Size::new(101.1, 40.9), None),
        viewport,
        cache,
        mouse::Cursor::Unavailable,
    );
    let (_, _, crossed) = h.update(&[non_redraw_event()]);
    assert_eq!(crossed, vec![Size::new(102, 41)]);
}

#[test]
fn zero_size_child_does_not_emit_resize() {
    let mut h = Harness::build(
        fixed_element(Size::ZERO, None),
        Size::new(800.0, 600.0),
        Cache::new(),
        mouse::Cursor::Unavailable,
    );

    let (_, _, messages) = h.update(&[non_redraw_event()]);
    assert!(messages.is_empty());
}

#[test]
fn max_size_caps_fill_child() {
    let id = widget::Id::new("capped");
    let element: Element<'_, Size<u32>, (), common::RecordingRenderer> =
        measure(Element::new(FillChild))
            .id(id.clone())
            .max_size(Size::new(320.0, 240.0))
            .on_resize(|s| s)
            .into();

    let mut h = Harness::build(
        element,
        Size::new(1000.0, 800.0),
        Cache::new(),
        mouse::Cursor::Unavailable,
    );

    let (_, _, messages) = h.update(&[non_redraw_event()]);
    assert_eq!(messages, vec![Size::new(320, 240)]);

    let mut find = FindBounds::new(id);
    h.operate(&mut OpAdapter(&mut find));
    assert!(matches!(
        find.finish(),
        operation::Outcome::Some(bounds)
            if bounds == Rectangle::new(Point::ORIGIN, Size::new(320.0, 240.0))
    ));
}

#[test]
fn without_max_size_measures_intrinsic_size_beyond_parent_viewport() {
    let id = widget::Id::new("unbounded");
    let mut h = Harness::build(
        fixed_element(Size::new(420.0, 240.0), Some(id.clone())),
        Size::new(200.0, 100.0),
        Cache::new(),
        mouse::Cursor::Unavailable,
    );

    let (_, _, messages) = h.update(&[non_redraw_event()]);
    assert_eq!(messages, vec![Size::new(420, 240)]);

    let mut find = FindBounds::new(id);
    h.operate(&mut OpAdapter(&mut find));
    assert!(matches!(
        find.finish(),
        operation::Outcome::Some(bounds)
            if bounds == Rectangle::new(Point::ORIGIN, Size::new(420.0, 240.0))
    ));
}

#[test]
fn without_max_size_ignores_infinite_fill_child() {
    let element: Element<'_, Size<u32>, (), common::RecordingRenderer> =
        measure(Element::new(FillChild)).on_resize(|s| s).into();

    let mut h = Harness::build(
        element,
        Size::new(500.0, 400.0),
        Cache::new(),
        mouse::Cursor::Unavailable,
    );

    let (_, _, messages) = h.update(&[non_redraw_event()]);
    assert!(messages.is_empty());
}

#[test]
fn find_bounds_returns_none_for_missing_or_unset_id() {
    let target = widget::Id::new("target");
    let other = widget::Id::new("other");

    let mut h = Harness::build(
        fixed_element(Size::new(120.0, 60.0), Some(target)),
        Size::new(800.0, 600.0),
        Cache::new(),
        mouse::Cursor::Unavailable,
    );
    let mut mismatch = FindBounds::new(other.clone());
    h.operate(&mut OpAdapter(&mut mismatch));
    assert!(matches!(mismatch.finish(), operation::Outcome::None));

    let mut h = Harness::build(
        fixed_element(Size::new(120.0, 60.0), None),
        Size::new(800.0, 600.0),
        Cache::new(),
        mouse::Cursor::Unavailable,
    );
    let mut unset = FindBounds::new(other);
    h.operate(&mut OpAdapter(&mut unset));
    assert!(matches!(unset.finish(), operation::Outcome::None));
}
