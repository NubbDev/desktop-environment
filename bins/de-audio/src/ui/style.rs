use de_ui::Tokens;
use iced::font::Weight;
use iced::widget::{button, container, pick_list, slider, text_input};
use iced::{Background, Border, Color, Font, Shadow, Theme, Vector};

pub(crate) const DEFAULT_FONT: Font = Font::with_name("FiraMono Nerd Font Propo");

pub(crate) fn tokens() -> Tokens {
    Tokens::one_dark_pro()
}

pub(crate) fn bold_font() -> Font {
    Font {
        weight: Weight::Bold,
        ..DEFAULT_FONT
    }
}

pub(crate) fn app_bg(_theme: &Theme) -> container::Style {
    let p = tokens().palette;
    container::Style {
        background: Some(Background::Color(p.surface_base)),
        text_color: Some(p.text_primary),
        ..Default::default()
    }
}

pub(crate) fn header_bar(_theme: &Theme) -> container::Style {
    let p = tokens().palette;
    container::Style {
        background: Some(Background::Color(p.surface_overlay)),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

pub(crate) fn strip_card(accent: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme: &Theme| {
        let p = tokens().palette;
        container::Style {
            background: Some(Background::Color(p.surface_overlay)),
            border: Border {
                color: accent,
                width: 1.5,
                radius: 6.0.into(),
            },
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.35),
                offset: Vector::new(0.0, 3.0),
                blur_radius: 10.0,
            },
            ..Default::default()
        }
    }
}

pub(crate) fn subtle_card(_theme: &Theme) -> container::Style {
    let p = tokens().palette;
    container::Style {
        background: Some(Background::Color(p.surface_base)),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: 4.0.into(),
        },
        ..Default::default()
    }
}

pub(crate) fn badge_box(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme: &Theme| container::Style {
        background: Some(Background::Color(Color { a: 0.16, ..color })),
        border: Border {
            color: Color { a: 0.65, ..color },
            width: 1.0,
            radius: 4.0.into(),
        },
        text_color: Some(color),
        ..Default::default()
    }
}

pub(crate) fn chip_button(
    active: bool,
    accent: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme: &Theme, status: button::Status| {
        let p = tokens().palette;
        let bg = match (active, status) {
            (true, button::Status::Hovered) => Color { a: 0.32, ..accent },
            (true, _) => Color { a: 0.22, ..accent },
            (false, button::Status::Hovered) => p.surface_overlay,
            (false, _) => p.surface_base,
        };
        let border_color = if active { accent } else { p.border_subtle };
        let text_color = if active { accent } else { p.text_primary };

        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        }
    }
}

pub(crate) fn danger_button(_theme: &Theme, status: button::Status) -> button::Style {
    let p = tokens().palette;
    let bg = match status {
        button::Status::Hovered => Color { a: 0.28, ..p.danger },
        _ => Color { a: 0.14, ..p.danger },
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: p.danger,
        border: Border {
            color: Color { a: 0.6, ..p.danger },
            width: 1.0,
            radius: 4.0.into(),
        },
        ..Default::default()
    }
}

pub(crate) fn volume_slider(accent: Color) -> impl Fn(&Theme, slider::Status) -> slider::Style {
    move |_theme: &Theme, status: slider::Status| {
        let p = tokens().palette;
        let handle_bg = match status {
            slider::Status::Hovered | slider::Status::Dragged => p.text_primary,
            _ => accent,
        };
        slider::Style {
            rail: slider::Rail {
                backgrounds: (
                    Background::Color(accent),
                    Background::Color(p.border_subtle),
                ),
                width: 5.0,
                border: Border {
                    radius: 3.0.into(),
                    ..Default::default()
                },
            },
            handle: slider::Handle {
                shape: slider::HandleShape::Circle { radius: 7.5 },
                background: Background::Color(handle_bg),
                border_width: 1.5,
                border_color: p.surface_base,
            },
        }
    }
}

pub(crate) fn endpoint_pick_list(
    _theme: &Theme,
    status: pick_list::Status,
) -> pick_list::Style {
    let p = tokens().palette;
    let border_color = match status {
        pick_list::Status::Hovered | pick_list::Status::Opened { .. } => p.accent,
        pick_list::Status::Active => p.border_subtle,
    };
    pick_list::Style {
        text_color: p.text_primary,
        placeholder_color: p.text_muted,
        handle_color: p.text_secondary,
        background: Background::Color(p.surface_base),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 4.0.into(),
        },
    }
}

pub(crate) fn dark_input(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let p = tokens().palette;
    let border_color = match status {
        text_input::Status::Focused { .. } => p.accent,
        text_input::Status::Hovered => p.border_strong,
        _ => p.border_subtle,
    };
    text_input::Style {
        background: Background::Color(p.surface_base),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 4.0.into(),
        },
        icon: p.text_muted,
        placeholder: p.text_muted,
        value: p.text_primary,
        selection: Color { a: 0.35, ..p.accent },
    }
}
