use std::collections::HashMap;
use std::time::Duration;

use de_core::{ErasedWindow, build_window};
use de_services::{WindowInfo, WindowThumbnail};
use de_ui::{interactive, snappy};
use iced::alignment::Vertical;
use iced::font::Weight;
use iced::widget::image::Handle;
use iced::widget::text::{self, Wrapping};
use iced::widget::{Column, Image, MouseArea, Row, container, scrollable, space};
use iced::{Border, Color, ContentFit, Element, Length, Padding, Task, Theme};

use super::item::DockSlot;
use super::state::DockHoverState;
use crate::ui::style::{PILL_RADIUS, font_with_weight, panel_box, tokens};

const FALLBACK_THUMB_WIDTH: f32 = 200.0;
const MIN_THUMB_WIDTH: f32 = 110.0;
const MAX_THUMB_WIDTH: f32 = 320.0;
const CARD_INNER_PAD: f32 = 12.0; // 6px left + 6px right
const CARD_SPACING: f32 = 8.0;
const PANEL_H_PADDING: u32 = 28; // matches panel_box horizontal padding (14 * 2)
const THUMB_HEIGHT: f32 = 126.0;
const EXIT_GRACE: Duration = Duration::from_millis(320);

pub(super) const PREVIEW_HEIGHT: u32 = 196;

fn thumb_display_width(thumb: Option<&WindowThumbnail>) -> f32 {
    let Some(t) = thumb else {
        return FALLBACK_THUMB_WIDTH;
    };
    if t.height == 0 {
        return FALLBACK_THUMB_WIDTH;
    }
    let aspect = t.width as f32 / t.height as f32;
    (THUMB_HEIGHT * aspect).clamp(MIN_THUMB_WIDTH, MAX_THUMB_WIDTH)
}

/// Computes the exact horizontal strip width from each window's captured thumbnail aspect ratio.
pub(super) fn preview_width(
    slot: &DockSlot,
    preloaded: &HashMap<String, WindowThumbnail>,
) -> u32 {
    let count = slot.windows.len().max(1);
    let cards_w: f32 = slot
        .windows
        .iter()
        .take(4)
        .map(|w| thumb_display_width(preloaded.get(&w.address)) + CARD_INNER_PAD)
        .sum();
    let gaps = (count.min(4).saturating_sub(1) as f32) * CARD_SPACING;
    (cards_w + gaps).ceil() as u32 + PANEL_H_PADDING
}

struct PreviewPopupState {
    slot: DockSlot,
    thumbnails: HashMap<String, (Handle, f32)>,
}

#[derive(Debug, Clone)]
enum PreviewPopupMsg {
    ThumbnailsLoaded {
        thumbs: HashMap<String, WindowThumbnail>,
    },
    PointerEntered,
    PointerExited,
    CheckDismiss,
    FocusWindow {
        address: String,
        is_minimized: bool,
    },
    MinimizeWindow {
        address: String,
    },
    CloseWindow {
        address: String,
    },
    Done,
}

/// Builds the Windows-style horizontal window preview strip anchored above the dock.
///
/// Accepts pre-captured thumbnails from the hover delay so previews appear immediately
/// on frame 1, and only dismisses when the pointer leaves both the dock and this popup.
pub(super) fn build_preview_popup(
    slot: DockSlot,
    preloaded: HashMap<String, WindowThumbnail>,
) -> Box<dyn ErasedWindow<Theme, iced::Renderer>> {
    let initial_thumbs: HashMap<String, (Handle, f32)> = preloaded
        .into_iter()
        .map(|(addr, thumb)| {
            let disp_w = thumb_display_width(Some(&thumb));
            (
                addr,
                (
                    Handle::from_rgba(thumb.width, thumb.height, thumb.pixels),
                    disp_w,
                ),
            )
        })
        .collect();
    let needs_capture = initial_thumbs.len() < slot.windows.len();

    build_window(PreviewPopupState {
        slot,
        thumbnails: initial_thumbs,
    })
    .on_boot(move |state, _store, _ctx| {
        if !needs_capture || state.slot.windows.is_empty() {
            return Task::none();
        }
        let windows = state.slot.windows.clone();
        Task::perform(
            de_services::window::capture_thumbnails(windows, 380, 220),
            |thumbs| PreviewPopupMsg::ThumbnailsLoaded { thumbs },
        )
    })
    .view(|state, _store| {
        let t = tokens();
        let mut strip = Row::new().spacing(CARD_SPACING).align_y(Vertical::Top);
        for win in &state.slot.windows {
            let thumb = state.thumbnails.get(&win.address);
            strip = strip.push(preview_card(win, thumb));
        }

        let content: Element<'_, PreviewPopupMsg, Theme, iced::Renderer> =
            if state.slot.windows.len() <= 4 {
                strip.into()
            } else {
                scrollable(strip)
                    .direction(scrollable::Direction::Horizontal(
                        scrollable::Scrollbar::default(),
                    ))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            };

        MouseArea::new(panel_box(t.palette.accent, content))
            .on_enter(PreviewPopupMsg::PointerEntered)
            .on_exit(PreviewPopupMsg::PointerExited)
            .into()
    })
    .on_update(|state, msg, store, ctx| match msg {
        PreviewPopupMsg::ThumbnailsLoaded { thumbs } => {
            for (addr, thumb) in thumbs {
                let disp_w = thumb_display_width(Some(&thumb));
                state.thumbnails.insert(
                    addr,
                    (
                        Handle::from_rgba(thumb.width, thumb.height, thumb.pixels),
                        disp_w,
                    ),
                );
            }
            Task::none()
        }
        PreviewPopupMsg::PointerEntered => {
            store.get_or_default::<DockHoverState>().hovered_popup = true;
            Task::none()
        }
        PreviewPopupMsg::PointerExited => {
            store.get_or_default::<DockHoverState>().hovered_popup = false;
            Task::perform(tokio::time::sleep(EXIT_GRACE), |()| {
                PreviewPopupMsg::CheckDismiss
            })
        }
        PreviewPopupMsg::CheckDismiss => {
            let hover = store.get_or_default::<DockHoverState>();
            if !hover.is_pointer_anywhere() {
                if hover.preview_popup_id == Some(ctx.id()) {
                    hover.preview_popup_id = None;
                    hover.preview_key = None;
                }
                ctx.close_self();
            }
            Task::none()
        }
        PreviewPopupMsg::FocusWindow {
            address,
            is_minimized,
        } => {
            clear_hover(store, ctx.id());
            ctx.close_self();
            Task::perform(
                async move {
                    if let Err(err) =
                        de_services::hyprland::focus_window(&address, is_minimized).await
                    {
                        tracing::warn!(address = %address, error = %err, "failed to focus window");
                    }
                },
                |()| PreviewPopupMsg::Done,
            )
        }
        PreviewPopupMsg::MinimizeWindow { address } => {
            clear_hover(store, ctx.id());
            ctx.close_self();
            Task::perform(
                async move {
                    if let Err(err) = de_services::hyprland::minimize_window(&address).await {
                        tracing::warn!(address = %address, error = %err, "failed to minimize window");
                    }
                },
                |()| PreviewPopupMsg::Done,
            )
        }
        PreviewPopupMsg::CloseWindow { address } => {
            clear_hover(store, ctx.id());
            ctx.close_self();
            Task::perform(
                async move {
                    if let Err(err) = de_services::hyprland::close_window(&address).await {
                        tracing::warn!(address = %address, error = %err, "failed to close window");
                    }
                },
                |()| PreviewPopupMsg::Done,
            )
        }
        PreviewPopupMsg::Done => Task::none(),
    })
    .build()
}

fn clear_hover(store: &mut de_core::SharedStore, self_id: iced::window::Id) {
    let hover = store.get_or_default::<DockHoverState>();
    hover.hovered_popup = false;
    if hover.preview_popup_id == Some(self_id) {
        hover.preview_popup_id = None;
        hover.preview_key = None;
    }
}

fn preview_card<'a>(
    win: &'a WindowInfo,
    thumbnail: Option<&'a (Handle, f32)>,
) -> Element<'a, PreviewPopupMsg, Theme, iced::Renderer> {
    let t = tokens();
    let thumb_w = thumbnail.map_or(FALLBACK_THUMB_WIDTH, |(_, w)| *w);
    let card_w = thumb_w + CARD_INNER_PAD;
    let max_title_chars = ((thumb_w - 44.0).max(40.0) / 7.5) as usize;
    let border_color = if win.is_active {
        t.palette.warning
    } else {
        t.palette.border_subtle
    };

    let header = Row::new()
        .spacing(4)
        .align_y(Vertical::Center)
        .push(
            text::Text::new(truncate(&win.title, max_title_chars))
                .font(font_with_weight(Weight::Bold))
                .size(11)
                .wrapping(Wrapping::None)
                .style(move |_: &Theme| text::Style {
                    color: Some(t.palette.text_primary),
                }),
        )
        .push(space::horizontal())
        .push(icon_btn(
            "−",
            t.palette.text_secondary,
            PreviewPopupMsg::MinimizeWindow {
                address: win.address.clone(),
            },
        ))
        .push(icon_btn(
            "✕",
            t.palette.danger,
            PreviewPopupMsg::CloseWindow {
                address: win.address.clone(),
            },
        ));

    let thumb_box: Element<'a, PreviewPopupMsg, Theme, iced::Renderer> =
        if let Some((handle, _)) = thumbnail {
            Image::new(handle.clone())
                .width(Length::Fixed(thumb_w))
                .height(Length::Fixed(THUMB_HEIGHT))
                .content_fit(ContentFit::Contain)
                .into()
        } else {
            container(
                text::Text::new("Loading…")
                    .size(11)
                    .style(move |_: &Theme| text::Style {
                        color: Some(t.palette.text_muted),
                    }),
            )
            .width(Length::Fixed(thumb_w))
            .height(Length::Fixed(THUMB_HEIGHT))
            .center_x(Length::Fixed(thumb_w))
            .center_y(Length::Fixed(THUMB_HEIGHT))
            .into()
        };

    let clickable_thumb = interactive(
        container(thumb_box)
            .width(Length::Fixed(thumb_w))
            .style(move |_: &Theme| container::Style {
                background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.35).into()),
                border: Border {
                    color: t.palette.border_subtle,
                    width: 1.0,
                    radius: PILL_RADIUS.into(),
                },
                ..Default::default()
            }),
    )
    .width(Length::Fixed(thumb_w))
    .padding(Padding::ZERO)
    .hover_mode(snappy())
    .press_mode(snappy())
    .on_press(PreviewPopupMsg::FocusWindow {
        address: win.address.clone(),
        is_minimized: win.is_minimized,
    })
    .style(move |_theme, state| {
        t.palette
            .ghost_surface(state, Some(t.palette.accent), PILL_RADIUS)
    });

    container(
        Column::new()
            .spacing(5)
            .width(Length::Fill)
            .push(header)
            .push(clickable_thumb),
    )
    .width(Length::Fixed(card_w))
    .padding(Padding::from([6, 6]))
    .style(move |_: &Theme| container::Style {
        background: Some(t.palette.surface_interactive.into()),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: PILL_RADIUS.into(),
        },
        ..Default::default()
    })
    .into()
}

fn icon_btn<'a>(
    label: &'static str,
    color: Color,
    msg: PreviewPopupMsg,
) -> Element<'a, PreviewPopupMsg, Theme, iced::Renderer> {
    let t = tokens();
    interactive(
        text::Text::new(label)
            .font(font_with_weight(Weight::Bold))
            .size(11)
            .style(move |_: &Theme| text::Style { color: Some(color) }),
    )
    .padding(Padding::from([1.0, 4.0]))
    .hover_mode(snappy())
    .press_mode(snappy())
    .on_press(msg)
    .style(move |_theme, state| {
        t.palette
            .ghost_surface(state, Some(color), PILL_RADIUS)
    })
    .into()
}

fn truncate(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}
