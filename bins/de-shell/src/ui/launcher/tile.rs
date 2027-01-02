use de_core::{ImageCache, SharedStore};
use de_services::{AppCategory, AppEntry, AppFolder};
use de_ui::{interactive, snappy};
use iced::alignment::{Horizontal, Vertical};
use iced::font::Weight;
use iced::widget::image::Handle;
use iced::widget::text::{self, Alignment, Wrapping};
use iced::widget::{Column, Image, MouseArea, Svg, container};
use iced::{Border, Color, Element, Length, Padding, Theme};

use crate::ui::style::{PILL_RADIUS, font_with_weight, tokens};

const APP_ICON_SIZE: u32 = 42;
pub(super) const TILE_WIDTH: f32 = 138.0;
pub(super) const TILE_HEIGHT: f32 = 92.0;

pub(super) fn category_tab<'a, M: Clone + 'a>(
    cat: AppCategory,
    is_active: bool,
    on_select: M,
) -> Element<'a, M, Theme, iced::Renderer> {
    let t = tokens();
    let text_color = if is_active {
        t.palette.surface_overlay
    } else {
        t.palette.text_secondary
    };

    let label = text::Text::new(cat.label())
        .font(font_with_weight(Weight::Bold))
        .size(12)
        .wrapping(Wrapping::None)
        .style(move |_: &Theme| text::Style {
            color: Some(text_color),
        });

    if is_active {
        return container(label)
            .padding(Padding::from([5, 10]))
            .style(move |_: &Theme| container::Style {
                background: Some(t.palette.accent.into()),
                border: Border {
                    color: t.palette.accent,
                    width: 1.0,
                    radius: PILL_RADIUS.into(),
                },
                ..Default::default()
            })
            .into();
    }

    interactive(label)
        .padding(Padding::from([5.0, 10.0]))
        .hover_mode(snappy())
        .press_mode(snappy())
        .on_press(on_select)
        .style(move |_theme, state| {
            t.palette
                .ghost_surface(state, Some(t.palette.accent), PILL_RADIUS)
        })
        .into()
}

pub(super) fn app_tile<'a, M: Clone + 'a>(
    entry: &'a AppEntry,
    store: &'a SharedStore,
    is_selected: bool,
    on_launch: M,
    on_context: M,
) -> Element<'a, M, Theme, iced::Renderer> {
    let t = tokens();
    let icon = render_app_icon(entry, store);

    let name = text::Text::new(truncate_name(&entry.name, 16))
        .size(12)
        .wrapping(Wrapping::None)
        .align_x(Alignment::Center)
        .style(move |_: &Theme| text::Style {
            color: Some(t.palette.text_primary),
        });

    let inner = Column::new()
        .spacing(6)
        .align_x(Horizontal::Center)
        .push(icon)
        .push(name);

    let tile_box = container(inner)
        .width(Length::Fixed(TILE_WIDTH))
        .height(Length::Fixed(TILE_HEIGHT))
        .center_x(TILE_WIDTH)
        .center_y(TILE_HEIGHT)
        .padding(Padding::from([8, 6]));

    let accent = if is_selected {
        t.palette.warning
    } else {
        t.palette.accent
    };

    let tile = interactive(tile_box)
        .padding(Padding::ZERO)
        .hover_mode(snappy())
        .press_mode(snappy())
        .style(move |_theme, state| {
            let mut style = t.palette.ghost_surface(state, Some(accent), PILL_RADIUS);
            if is_selected {
                style.border = Border {
                    color: t.palette.warning,
                    width: 1.5,
                    radius: PILL_RADIUS.into(),
                };
            }
            style
        });

    MouseArea::new(tile)
        .on_press(on_launch)
        .on_right_press(on_context)
        .into()
}

pub(super) fn folder_tile<'a, M: Clone + 'a>(
    folder: &'a AppFolder,
    on_open: M,
    on_delete: M,
) -> Element<'a, M, Theme, iced::Renderer> {
    let t = tokens();

    let badge = container(
        text::Text::new(format!("{}", folder.apps.len()))
            .font(font_with_weight(Weight::Bold))
            .size(16)
            .align_x(Alignment::Center)
            .align_y(Vertical::Center)
            .style(move |_: &Theme| text::Style {
                color: Some(t.palette.warning),
            }),
    )
    .width(APP_ICON_SIZE)
    .height(APP_ICON_SIZE)
    .center_x(APP_ICON_SIZE)
    .center_y(APP_ICON_SIZE)
    .style(move |_: &Theme| container::Style {
        background: Some(Color::from_rgba(0.898, 0.753, 0.482, 0.14).into()),
        border: Border {
            color: t.palette.warning,
            width: 1.5,
            radius: PILL_RADIUS.into(),
        },
        ..Default::default()
    });

    let title = text::Text::new(truncate_name(&folder.name, 16))
        .font(font_with_weight(Weight::Bold))
        .size(12)
        .wrapping(Wrapping::None)
        .align_x(Alignment::Center)
        .style(move |_: &Theme| text::Style {
            color: Some(t.palette.warning),
        });

    let inner = Column::new()
        .spacing(6)
        .align_x(Horizontal::Center)
        .push(badge)
        .push(title);

    let tile = interactive(
        container(inner)
            .width(Length::Fixed(TILE_WIDTH))
            .height(Length::Fixed(TILE_HEIGHT))
            .center_x(TILE_WIDTH)
            .center_y(TILE_HEIGHT)
            .padding(Padding::from([8, 6])),
    )
    .padding(Padding::ZERO)
    .hover_mode(snappy())
    .press_mode(snappy())
    .style(move |_theme, state| {
        t.palette
            .ghost_surface(state, Some(t.palette.warning), PILL_RADIUS)
    });

    MouseArea::new(tile)
        .on_press(on_open)
        .on_right_press(on_delete)
        .into()
}

fn render_app_icon<'a, M: 'a>(
    entry: &'a AppEntry,
    store: &'a SharedStore,
) -> Element<'a, M, Theme, iced::Renderer> {
    if let Some(path) = entry.icon_path.as_deref() {
        if path.extension().and_then(|e| e.to_str()) == Some("svg") {
            return Svg::from_path(path.to_path_buf())
                .width(APP_ICON_SIZE)
                .height(APP_ICON_SIZE)
                .into();
        }
        let url = format!("file://{}", path.display());
        let handle = store
            .get::<ImageCache>()
            .and_then(|cache| cache.get_sized(&url, APP_ICON_SIZE * 2))
            .unwrap_or_else(|| Handle::from_path(path.to_path_buf()));
        return Image::new(handle)
            .width(APP_ICON_SIZE)
            .height(APP_ICON_SIZE)
            .into();
    }

    let t = tokens();
    let initial = entry
        .name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();

    container(
        text::Text::new(initial)
            .font(font_with_weight(Weight::Bold))
            .size(18)
            .align_x(Alignment::Center)
            .align_y(Vertical::Center)
            .style(move |_: &Theme| text::Style {
                color: Some(t.palette.accent),
            }),
    )
    .width(APP_ICON_SIZE)
    .height(APP_ICON_SIZE)
    .center_x(APP_ICON_SIZE)
    .center_y(APP_ICON_SIZE)
    .style(move |_: &Theme| container::Style {
        background: Some(t.palette.surface_interactive.into()),
        border: Border {
            color: t.palette.border_subtle,
            width: 1.0,
            radius: PILL_RADIUS.into(),
        },
        ..Default::default()
    })
    .into()
}

fn truncate_name(name: &str, max_chars: usize) -> String {
    let mut chars = name.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}
