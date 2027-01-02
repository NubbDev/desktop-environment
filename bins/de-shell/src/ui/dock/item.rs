use de_core::{ImageCache, SharedStore};
use de_services::{AppCatalog, AppEntry, WindowInfo, Windows};
use de_ui::{interactive, snappy};
use iced::alignment::{Horizontal, Vertical};
use iced::font::Weight;
use iced::widget::image::Handle;
use iced::widget::text::{self, Alignment, Wrapping};
use iced::widget::{Column, Image, MouseArea, Row, Svg, container};
use iced::{Border, Element, Padding, Theme};

use crate::ui::style::{PILL_RADIUS, font_with_weight, tokens};

const DOCK_ICON_SIZE: u32 = 32;

/// A single resolved slot on the App Dock (either pinned, running, or both).
#[derive(Debug, Clone)]
pub(super) struct DockSlot {
    /// Stable slot key (`.desktop` `AppEntry::id` when known, otherwise window `class`).
    pub key: String,
    pub display_name: String,
    pub entry: Option<AppEntry>,
    pub windows: Vec<WindowInfo>,
    pub is_pinned: bool,
}

impl DockSlot {
    pub(super) fn is_active(&self) -> bool {
        self.windows.iter().any(|w| w.is_active)
    }

    pub(super) fn is_running(&self) -> bool {
        !self.windows.is_empty()
    }
}

/// Builds the ordered list of dock slots: pinned apps first, followed by running unpinned apps.
pub(super) fn collect_slots(store: &SharedStore) -> Vec<DockSlot> {
    let Some(catalog) = store.get::<AppCatalog>() else {
        return Vec::new();
    };
    let windows = store
        .get::<Windows>()
        .map(|w| w.list.as_slice())
        .unwrap_or(&[]);

    let mut slots: Vec<DockSlot> = Vec::new();
    let mut claimed: Vec<bool> = vec![false; windows.len()];

    // 1. Pinned apps in user-defined order.
    for app_id in &catalog.config.dock_pinned {
        let Some(entry) = catalog.get(app_id) else {
            continue;
        };

        let mut app_windows = Vec::new();
        for (idx, win) in windows.iter().enumerate() {
            if !claimed[idx] && window_matches_entry(win, entry) {
                claimed[idx] = true;
                app_windows.push(win.clone());
            }
        }

        slots.push(DockSlot {
            key: entry.id.clone(),
            display_name: entry.name.clone(),
            entry: Some(entry.clone()),
            windows: app_windows,
            is_pinned: true,
        });
    }

    // 2. Running unpinned windows grouped by matched AppEntry (or raw WM class).
    for (idx, win) in windows.iter().enumerate() {
        if claimed[idx] {
            continue;
        }
        claimed[idx] = true;

        let matched = catalog.find_by_wm_class(&win.class);
        let key = matched
            .map(|e| e.id.clone())
            .unwrap_or_else(|| win.class.clone());

        if let Some(existing) = slots.iter_mut().find(|s| s.key == key) {
            existing.windows.push(win.clone());
        } else {
            slots.push(DockSlot {
                key,
                display_name: matched
                    .map(|e| e.name.clone())
                    .unwrap_or_else(|| win.class.clone()),
                entry: matched.cloned(),
                windows: vec![win.clone()],
                is_pinned: false,
            });
        }
    }

    slots
}

pub(super) fn dock_button<'a, M: Clone + 'a>(
    slot: &DockSlot,
    store: &'a SharedStore,
    on_left: M,
    on_right: M,
    on_enter: M,
    on_exit: M,
) -> Element<'a, M, Theme, iced::Renderer> {
    let t = tokens();
    let icon = render_slot_icon(slot, store);
    let indicator = running_indicator(slot);

    let col = Column::new()
        .spacing(3)
        .align_x(Horizontal::Center)
        .push(icon)
        .push(indicator);

    let accent = if slot.is_active() {
        t.palette.warning
    } else {
        t.palette.accent
    };

    let hover_box = interactive(container(col).padding(Padding::from([3, 5])))
        .padding(Padding::ZERO)
        .hover_mode(snappy())
        .press_mode(snappy())
        .style(move |_theme, state| {
            t.palette
                .ghost_surface(state, Some(accent), PILL_RADIUS)
        });

    MouseArea::new(hover_box)
        .on_press(on_left)
        .on_right_press(on_right)
        .on_enter(on_enter)
        .on_exit(on_exit)
        .into()
}

fn running_indicator<'a, M: 'a>(slot: &DockSlot) -> Element<'a, M, Theme, iced::Renderer> {
    let t = tokens();
    if !slot.is_running() {
        return container("").width(16.0).height(3.0).into();
    }

    let is_active = slot.is_active();
    let all_minimized = slot.windows.iter().all(|w| w.is_minimized);

    let color = if is_active {
        t.palette.warning
    } else if all_minimized {
        t.palette.text_muted
    } else {
        t.palette.accent
    };

    if slot.windows.len() == 1 {
        let width = if is_active { 18.0 } else { 8.0 };
        return container("")
            .width(width)
            .height(3.0)
            .style(move |_: &Theme| container::Style {
                background: Some(color.into()),
                border: Border {
                    radius: 1.5.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into();
    }

    let mut dots = Row::new().spacing(2).align_y(Vertical::Center);
    for win in slot.windows.iter().take(4) {
        let dot_color = if win.is_active {
            t.palette.warning
        } else if win.is_minimized {
            t.palette.text_muted
        } else {
            t.palette.accent
        };
        let dot_w = if win.is_active { 10.0 } else { 5.0 };
        dots = dots.push(
            container("")
                .width(dot_w)
                .height(3.0)
                .style(move |_: &Theme| container::Style {
                    background: Some(dot_color.into()),
                    border: Border {
                        radius: 1.5.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
        );
    }

    dots.into()
}

fn render_slot_icon<'a, M: 'a>(
    slot: &DockSlot,
    store: &'a SharedStore,
) -> Element<'a, M, Theme, iced::Renderer> {
    if let Some(entry) = slot.entry.as_ref()
        && let Some(path) = entry.icon_path.as_deref()
    {
        if path.extension().and_then(|e| e.to_str()) == Some("svg") {
            return Svg::from_path(path.to_path_buf())
                .width(DOCK_ICON_SIZE)
                .height(DOCK_ICON_SIZE)
                .into();
        }
        let url = format!("file://{}", path.display());
        let handle = store
            .get::<ImageCache>()
            .and_then(|cache| cache.get_sized(&url, DOCK_ICON_SIZE * 2))
            .unwrap_or_else(|| Handle::from_path(path.to_path_buf()));
        return Image::new(handle)
            .width(DOCK_ICON_SIZE)
            .height(DOCK_ICON_SIZE)
            .into();
    }

    let t = tokens();
    let initial = slot
        .display_name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();

    container(
        text::Text::new(initial)
            .font(font_with_weight(Weight::Bold))
            .size(16)
            .wrapping(Wrapping::None)
            .align_x(Alignment::Center)
            .align_y(Vertical::Center)
            .style(move |_: &Theme| text::Style {
                color: Some(t.palette.accent),
            }),
    )
    .width(DOCK_ICON_SIZE)
    .height(DOCK_ICON_SIZE)
    .center_x(DOCK_ICON_SIZE)
    .center_y(DOCK_ICON_SIZE)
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

fn window_matches_entry(win: &WindowInfo, entry: &AppEntry) -> bool {
    let class = &win.class;
    entry
        .startup_wm_class
        .as_deref()
        .is_some_and(|wm| wm.eq_ignore_ascii_case(class))
        || entry.id.eq_ignore_ascii_case(class)
        || entry
            .id
            .to_lowercase()
            .ends_with(&format!(".{}", class.to_lowercase()))
        || entry.name.eq_ignore_ascii_case(class)
}
