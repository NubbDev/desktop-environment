mod state;

use iced_anim::animated::Mode;
use iced_anim::{Animated, Event as AnimEvent};
use iced_core::layout::{self, Layout};
use iced_core::mouse;
use iced_core::overlay;
use iced_core::renderer;
use iced_core::widget::tree::{self, Tree};
use iced_core::widget::{Operation, Widget};
use iced_core::window;
use iced_core::{
    Background, Clipboard, Element, Event, Length, Point, Rectangle, Shell, Size, Vector,
};
use iced_core::{Padding, event};

use crate::motion;
use crate::style::{InteractionState, SurfaceStyle, lerp_surface_style};

use state::State;

pub type StyleFn<'a, Theme> = Box<dyn Fn(&Theme, InteractionState) -> SurfaceStyle + 'a>;

/// Wraps any element with `Widget::Tree`-isolated hover and press spring animations.
///
/// Animations run purely inside private widget state via `RedrawRequested` and
/// `shell.request_redraw()`—emitting **zero** messages per frame, never invalidating layout,
/// and dropping to 0% idle CPU once springs settle.
///
/// # Example
/// ```rust,ignore
/// use de_ui::{Tokens, interactive, snappy};
/// use iced::widget::text;
/// use iced::Padding;
///
/// let t = Tokens::one_dark_pro();
/// let pill = interactive(text("Click me").size(t.typography.body))
///     .padding(Padding::from([t.spacing.sm, t.spacing.md]))
///     .hover_mode(snappy())
///     .press_mode(snappy())
///     .on_press(MyMsg::Clicked)
///     .style(move |_theme, state| {
///         t.palette.interactive_surface(state, Some(t.palette.accent), t.radii.pill)
///     });
/// ```
pub struct Interactive<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    width: Length,
    height: Length,
    padding: Padding,
    hover_mode: Mode,
    press_mode: Mode,
    style: StyleFn<'a, Theme>,
    on_press: Option<Box<dyn Fn() -> Message + 'a>>,
    interaction: Option<mouse::Interaction>,
}

pub fn interactive<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
) -> Interactive<'a, Message, Theme, Renderer> {
    Interactive::new(content)
}

impl<'a, Message, Theme, Renderer> Interactive<'a, Message, Theme, Renderer> {
    pub fn new(content: impl Into<Element<'a, Message, Theme, Renderer>>) -> Self {
        Self {
            content: content.into(),
            width: Length::Shrink,
            height: Length::Shrink,
            padding: Padding::ZERO,
            hover_mode: motion::snappy(),
            press_mode: motion::snappy(),
            style: Box::new(|_, _| SurfaceStyle::default()),
            on_press: None,
            interaction: None,
        }
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    pub fn padding(mut self, padding: impl Into<Padding>) -> Self {
        self.padding = padding.into();
        self
    }

    pub fn hover_mode(mut self, mode: impl Into<Mode>) -> Self {
        self.hover_mode = mode.into();
        self
    }

    pub fn press_mode(mut self, mode: impl Into<Mode>) -> Self {
        self.press_mode = mode.into();
        self
    }

    pub fn style(mut self, style: impl Fn(&Theme, InteractionState) -> SurfaceStyle + 'a) -> Self {
        self.style = Box::new(style);
        self
    }

    pub fn on_press(mut self, message: Message) -> Self
    where
        Message: Clone + 'a,
    {
        self.on_press = Some(Box::new(move || message.clone()));
        self
    }

    pub fn on_press_with(mut self, on_press: impl Fn() -> Message + 'a) -> Self {
        self.on_press = Some(Box::new(on_press));
        self
    }

    pub fn interaction(mut self, interaction: mouse::Interaction) -> Self {
        self.interaction = Some(interaction);
        self
    }

    fn sync_hover(&self, state: &mut State, hovered: bool, shell: &mut Shell<'_, Message>) {
        if hovered != state.is_hovered {
            state.is_hovered = hovered;
            state.hover.set_target(if hovered { 1.0 } else { 0.0 });
            shell.request_redraw();
        }
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for Interactive<'_, Message, Theme, Renderer>
where
    Renderer: iced_core::Renderer,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            is_hovered: false,
            is_pressed: false,
            hover: Animated::new(0.0, self.hover_mode),
            press: Animated::new(0.0, self.press_mode),
        })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(self.content.as_widget())]
    }

    fn diff(&self, tree: &mut Tree) {
        let child = self.content.as_widget();
        tree.diff_children(std::slice::from_ref(&child));
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.width, self.height)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let limits = limits.width(self.width).height(self.height);
        let content_limits = limits.shrink(self.padding);
        let child =
            self.content
                .as_widget_mut()
                .layout(&mut tree.children[0], renderer, &content_limits);
        let size = limits.resolve(self.width, self.height, child.size().expand(self.padding));

        layout::Node::with_children(
            size,
            vec![child.move_to(Point::new(self.padding.left, self.padding.top))],
        )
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
        if let Some(child_layout) = layout.children().next() {
            self.content.as_widget_mut().update(
                &mut tree.children[0],
                event,
                child_layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }

        let state = tree.state.downcast_mut::<State>();
        let is_over = cursor.is_over(layout.bounds());

        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorEntered) => {
                self.sync_hover(state, is_over, shell);
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                self.sync_hover(state, false, shell);
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if is_over && shell.event_status() != event::Status::Captured {
                    state.is_pressed = true;
                    state.press.set_target(1.0);
                    shell.request_redraw();
                    if self.on_press.is_some() {
                        shell.capture_event();
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.is_pressed {
                    state.is_pressed = false;
                    state.press.set_target(0.0);
                    shell.request_redraw();
                    if is_over && let Some(on_press) = &self.on_press {
                        shell.publish(on_press());
                        shell.capture_event();
                    }
                }
            }
            Event::Window(window::Event::RedrawRequested(now)) => {
                self.sync_hover(state, is_over, shell);

                if state.hover.is_animating() {
                    state.hover.update(AnimEvent::Tick(*now));
                }
                if state.press.is_animating() {
                    state.press.update(AnimEvent::Tick(*now));
                }
                if state.hover.is_animating() || state.press.is_animating() {
                    shell.request_redraw();
                }
            }
            _ => {}
        }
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
        let state = tree.state.downcast_ref::<State>();
        let idle = (self.style)(theme, InteractionState::Idle);
        let hovered = (self.style)(theme, InteractionState::Hovered);
        let pressed = (self.style)(theme, InteractionState::Pressed);

        let current = lerp_surface_style(
            lerp_surface_style(idle, hovered, *state.hover.value()),
            pressed,
            *state.press.value(),
        );

        if current.background.a > 0.0 || current.border.width > 0.0 {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: layout.bounds(),
                    border: current.border,
                    ..renderer::Quad::default()
                },
                Background::Color(current.background),
            );
        }

        if let Some(child_layout) = layout.children().next() {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                child_layout,
                cursor,
                viewport,
            );
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(child_layout) = layout.children().next() {
            operation.traverse(&mut |op| {
                self.content.as_widget_mut().operate(
                    &mut tree.children[0],
                    child_layout,
                    renderer,
                    op,
                );
            });
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if let Some(child_layout) = layout.children().next() {
            let child = self.content.as_widget().mouse_interaction(
                &tree.children[0],
                child_layout,
                cursor,
                viewport,
                renderer,
            );
            if child != mouse::Interaction::None {
                return child;
            }
        }

        if cursor.is_over(layout.bounds()) {
            if let Some(interaction) = self.interaction {
                return interaction;
            }
            if self.on_press.is_some() {
                return mouse::Interaction::Pointer;
            }
        }

        mouse::Interaction::None
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let child_layout = layout.children().next()?;
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            child_layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message, Theme, Renderer> From<Interactive<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced_core::Renderer + 'a,
{
    fn from(widget: Interactive<'a, Message, Theme, Renderer>) -> Self {
        Element::new(widget)
    }
}
