use de_core::pill_region;
use de_ui::Tokens;
use iced::font::Weight;
use iced::widget::container;
use iced::{Border, Color, Element, Font, Padding, Shadow, Theme, Vector};

pub(crate) const PILL_RADIUS: f32 = 2.0;

/// Default UI & Nerd Font family for `de-shell` (later configurable via `de-settings`).
pub(crate) const DEFAULT_FONT: Font = Font::with_name("FiraMono Nerd Font Propo");

/// One Dark Pro purple (`#c678dd`) used for `SystemPill` and hardware metrics.
pub(crate) const PURPLE: Color =
    Color::from_rgb(0xc6 as f32 / 255.0, 0x78 as f32 / 255.0, 0xdd as f32 / 255.0);

/// Active design tokens for `de-shell` (One Dark Pro @ 80% surface opacity).
pub(crate) fn tokens() -> Tokens {
    Tokens::one_dark_pro().surface_alpha(0.80)
}

/// Returns [`DEFAULT_FONT`] with the requested weight.
pub(crate) fn font_with_weight(weight: Weight) -> Font {
    Font {
        weight,
        ..DEFAULT_FONT
    }
}

/// Wraps `content` in the standard `de-shell` floating pill with a `2px` colored border,
/// subtle `wgpu` drop shadow, and Wayland click-through / blur region registration.
pub(crate) fn pill_box<'a, M: 'a>(
    border_color: Color,
    content: impl Into<Element<'a, M, Theme, iced::Renderer>>,
) -> Element<'a, M, Theme, iced::Renderer> {
    let t = tokens();

    let box_el = container(content)
        .padding(Padding::from([4, 5]))
        .style(move |_theme: &Theme| container::Style {
            background: Some(t.palette.surface_base.into()),
            border: Border {
                color: border_color,
                width: 2.0,
                radius: PILL_RADIUS.into(),
            },
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
                offset: Vector::new(0.0, 2.0),
                blur_radius: 6.0,
            },
            ..Default::default()
        });

    pill_region(box_el).blur_radius(PILL_RADIUS).into()
}

/// Wraps `content` in the standard `de-shell` popup panel container with a `2px` colored
/// border, drop shadow, and Wayland `ext-background-effect-v1` blur + input region.
pub(crate) fn panel_box<'a, M: 'a>(
    border_color: Color,
    content: impl Into<Element<'a, M, Theme, iced::Renderer>>,
) -> Element<'a, M, Theme, iced::Renderer> {
    let t = tokens();

    let box_el = container(content)
        .padding(Padding::from([12, 14]))
        .width(iced::Length::Fill)
        .height(iced::Length::Fill)
        .style(move |_theme: &Theme| container::Style {
            background: Some(t.palette.surface_overlay.into()),
            border: Border {
                color: border_color,
                width: 2.0,
                radius: PILL_RADIUS.into(),
            },
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.55),
                offset: Vector::new(0.0, 4.0),
                blur_radius: 12.0,
            },
            ..Default::default()
        });

    pill_region(box_el).blur_radius(PILL_RADIUS).into()
}
