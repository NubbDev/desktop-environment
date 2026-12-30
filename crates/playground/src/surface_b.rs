use std::sync::atomic::{AtomicUsize, Ordering};

use de_core::build_window;
use de_ui::{InteractionState, Interactive, Mode, SurfaceStyle, interactive, slow, smooth, snappy};
use iced::advanced;
use iced::widget::text::Catalog;
use iced::widget::{column, row, text};
use iced::{Border, Color, Padding, Task, Theme, border};

use crate::{MODES, SharedState, card};

struct SurfaceBState {
    view_calls: AtomicUsize,
    pill_clicks: u32,
}

impl Default for SurfaceBState {
    fn default() -> Self {
        Self {
            view_calls: AtomicUsize::new(0),
            pill_clicks: 0,
        }
    }
}

#[derive(Debug, Clone)]
enum SurfaceBMsg {
    PillPressed(&'static str),
}

pub fn build_surface_b() -> Box<dyn de_core::ErasedWindow<Theme, iced::Renderer>> {
    build_window(SurfaceBState::default())
        .view(|state, store| {
            let views = state.view_calls.fetch_add(1, Ordering::Relaxed) + 1;
            let shared = store.get::<SharedState>();
            let shared_clicks = shared.map_or(0, |s| s.shared_clicks);
            let mode = shared.map_or(MODES[0], |s| s.mode);

            let body = column![
                text("Surface B — Tree-Local Springs").size(16),
                text(format!(
                    "view() calls: {views}  |  Pill clicks: {}",
                    state.pill_clicks
                ))
                .size(13),
                text(format!("Store -> clicks: {shared_clicks}, mode: {mode}")).size(13),
                row![
                    pill("Snappy", Color::from_rgb(0.42, 0.72, 1.0), snappy()),
                    pill("Smooth", Color::from_rgb(0.45, 0.88, 0.66), smooth()),
                    pill("Slow", Color::from_rgb(0.96, 0.65, 0.42), slow()),
                ]
                .spacing(8),
            ]
            .spacing(10);

            card(body)
        })
        .on_update(|state, msg, _store, _ctx| {
            match msg {
                SurfaceBMsg::PillPressed(_label) => {
                    state.pill_clicks += 1;
                }
            }
            Task::none()
        })
        .build()
}

fn pill<'a, T, R>(
    label: &'static str,
    accent: Color,
    preset: Mode,
) -> Interactive<'a, SurfaceBMsg, T, R>
where
    T: Catalog + 'static,
    R: advanced::text::Renderer + 'static,
{
    interactive(text(label).size(13))
        .padding(Padding::from([8, 14]))
        .hover_mode(preset)
        .press_mode(snappy())
        .on_press(SurfaceBMsg::PillPressed(label))
        .style(move |_theme, interaction| match interaction {
            InteractionState::Idle => SurfaceStyle {
                background: Color::from_rgba(0.18, 0.20, 0.27, 0.9),
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.12),
                    width: 1.0,
                    radius: border::Radius::from(10.0),
                },
            },
            InteractionState::Hovered => SurfaceStyle {
                background: Color { a: 0.35, ..accent },
                border: Border {
                    color: accent,
                    width: 1.5,
                    radius: border::Radius::from(10.0),
                },
            },
            InteractionState::Pressed => SurfaceStyle {
                background: Color { a: 0.65, ..accent },
                border: Border {
                    color: Color::WHITE,
                    width: 1.5,
                    radius: border::Radius::from(10.0),
                },
            },
        })
}
