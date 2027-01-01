use de_core::{ImageCache, SharedStore};
use de_services::{TrayIconData, TrayItem, TrayState};
use de_ui::{CollapseAxis, interactive, measure, reveal, snappy};
use iced::alignment::Vertical;
use iced::font::Weight;
use iced::widget::image::Handle;
use iced::widget::text::{self, Alignment, Wrapping};
use iced::widget::{self, Column, Image, MouseArea, Svg, container};
use iced::{Element, Padding, Theme};

use super::chevron::RotatingChevron;
use crate::ui::style::{PILL_RADIUS, font_with_weight, pill_box, tokens};

const ICON_SIZE: u32 = 20;

/// Renders the collapsible bottom-left tray column:
/// - Smoothly expanding vertical stack of tray app icons (`Reveal` + `CollapseAxis::Vertical`)
/// - Compact chevron pill underneath that smoothly rotates 90° when toggled
pub(super) fn tray_column<'a, M: Clone + 'a>(
    expanded: bool,
    store: &'a SharedStore,
    stack_id: widget::Id,
    on_toggle: M,
    on_left_click: impl Fn(String) -> M + Copy,
    on_right_click: impl Fn(String) -> M + Copy,
) -> Option<Element<'a, M, Theme, iced::Renderer>> {
    let items = &store.get::<TrayState>()?.items;
    if items.is_empty() {
        return None;
    }

    let t = tokens();

    let mut icons = Column::new().spacing(4);
    for item in items {
        icons = icons.push(tray_icon_button(
            item,
            store,
            on_left_click(item.key.clone()),
            on_right_click(item.key.clone()),
        ));
    }

    let icons_pill = measure(pill_box(t.palette.accent, icons)).id(stack_id);
    let animated_icons = reveal(expanded, icons_pill)
        .collapse(CollapseAxis::Vertical)
        .mode(snappy());

    let chevron_btn = interactive(
        container(RotatingChevron::new(expanded, t.palette.accent, 16.0))
            .width(21.0)
            .height(21.0)
            .center_x(21.0)
            .center_y(21.0),
    )
    .padding(Padding::ZERO)
    .hover_mode(snappy())
    .press_mode(snappy())
    .on_press(on_toggle)
    .style(move |_theme, interaction| {
        t.palette
            .ghost_surface(interaction, Some(t.palette.accent), PILL_RADIUS)
    });

    let toggle_pill = pill_box(t.palette.accent, chevron_btn);

    let col = Column::new()
        .spacing(4)
        .push(animated_icons)
        .push(toggle_pill);

    Some(col.into())
}

fn tray_icon_button<'a, M: Clone + 'a>(
    item: &'a TrayItem,
    store: &'a SharedStore,
    left_msg: M,
    right_msg: M,
) -> Element<'a, M, Theme, iced::Renderer> {
    let t = tokens();
    let icon = render_icon(item, store);

    let hover_box = interactive(
        container(icon)
            .width(21.0)
            .height(21.0)
            .center_x(21.0)
            .center_y(21.0),
    )
    .padding(Padding::ZERO)
    .hover_mode(snappy())
    .press_mode(snappy())
    .style(move |_theme, interaction| {
        t.palette
            .ghost_surface(interaction, Some(t.palette.accent), PILL_RADIUS)
    });

    MouseArea::new(hover_box)
        .on_press(left_msg)
        .on_right_press(right_msg)
        .into()
}

fn render_icon<'a, M: 'a>(
    item: &'a TrayItem,
    store: &'a SharedStore,
) -> Element<'a, M, Theme, iced::Renderer> {
    match &item.icon {
        TrayIconData::Rgba {
            width,
            height,
            pixels,
        } => Image::new(Handle::from_rgba(*width, *height, pixels.clone()))
            .width(ICON_SIZE)
            .height(ICON_SIZE)
            .into(),
        TrayIconData::FilePath { path } => {
            if path.extension().and_then(|e| e.to_str()) == Some("svg") {
                Svg::from_path(path.clone())
                    .width(ICON_SIZE)
                    .height(ICON_SIZE)
                    .into()
            } else {
                let url = format!("file://{}", path.display());
                let handle = store
                    .get::<ImageCache>()
                    .and_then(|cache| cache.get_sized(&url, ICON_SIZE * 2))
                    .unwrap_or_else(|| Handle::from_path(path.clone()));
                Image::new(handle)
                    .width(ICON_SIZE)
                    .height(ICON_SIZE)
                    .into()
            }
        }
        TrayIconData::None => {
            let t = tokens();
            let initial = item
                .title
                .chars()
                .next()
                .unwrap_or('?')
                .to_uppercase()
                .to_string();
            container(
                text::Text::new(initial)
                    .font(font_with_weight(Weight::Bold))
                    .size(12)
                    .wrapping(Wrapping::None)
                    .align_x(Alignment::Center)
                    .align_y(Vertical::Center)
                    .style(move |_: &Theme| text::Style {
                        color: Some(t.palette.accent),
                    }),
            )
            .width(ICON_SIZE)
            .height(ICON_SIZE)
            .center_x(ICON_SIZE)
            .center_y(ICON_SIZE)
            .into()
        }
    }
}
