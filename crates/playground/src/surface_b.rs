use std::sync::atomic::{AtomicUsize, Ordering};

use de_core::build_window;
use de_ui::{Interactive, Mode, Tokens, interactive, slow, smooth, snappy};
use iced::advanced;
use iced::widget::text::Catalog;
use iced::widget::{column, row, text};
use iced::{Color, Padding, Task, Theme};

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
            let t = Tokens::dark();
            let views = state.view_calls.fetch_add(1, Ordering::Relaxed) + 1;
            let shared = store.get::<SharedState>();
            let shared_clicks = shared.map_or(0, |s| s.shared_clicks);
            let mode = shared.map_or(MODES[0], |s| s.mode);

            let body = column![
                text("Surface B — Tree-Local Springs").size(t.typography.title),
                text(format!(
                    "view() calls: {views}  |  Pill clicks: {}",
                    state.pill_clicks
                ))
                .size(t.typography.body),
                text(format!("Store -> clicks: {shared_clicks}, mode: {mode}"))
                    .size(t.typography.body),
                row![
                    pill("Snappy", t.palette.accent, snappy(), t),
                    pill("Smooth", t.palette.success, smooth(), t),
                    pill("Slow", t.palette.warning, slow(), t),
                ]
                .spacing(t.spacing.sm),
            ]
            .spacing(t.spacing.sm);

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
    tokens: Tokens,
) -> Interactive<'a, SurfaceBMsg, T, R>
where
    T: Catalog + 'static,
    R: advanced::text::Renderer + 'static,
{
    interactive(text(label).size(tokens.typography.body))
        .padding(Padding::from([tokens.spacing.sm, tokens.spacing.md]))
        .hover_mode(preset)
        .press_mode(snappy())
        .on_press(SurfaceBMsg::PillPressed(label))
        .style(move |_theme, interaction| {
            tokens
                .palette
                .interactive_surface(interaction, Some(accent), tokens.radii.control)
        })
}
