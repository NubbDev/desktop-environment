use de_core::build_window;
use de_ui::{CollapseAxis, Tokens, interactive, reveal, snappy};
use iced::widget::{column, container, row, text};
use iced::{Border, Length, Padding, Task, Theme, Vector, border};

use crate::{MODES, SharedState};

struct PopupState {
    visible: bool,
}

impl Default for PopupState {
    fn default() -> Self {
        Self { visible: true }
    }
}

#[derive(Debug, Clone)]
enum PopupMsg {
    IncrementShared,
    RequestClose,
    Hidden,
}

pub fn build_popup() -> Box<dyn de_core::ErasedWindow<Theme, iced::Renderer>> {
    build_window(PopupState::default())
        .view(|state, store| {
            let t = Tokens::one_dark_pro();
            let shared = store.get::<SharedState>();
            let clicks = shared.map_or(0, |s| s.shared_clicks);
            let mode = shared.map_or(MODES[0], |s| s.mode);

            let sync_btn = interactive(text("Sync Shared (+1)").size(t.typography.body))
                .padding(Padding::from([t.spacing.xs, t.spacing.md]))
                .hover_mode(snappy())
                .press_mode(snappy())
                .on_press(PopupMsg::IncrementShared)
                .style(move |_theme, interaction| {
                    t.palette
                        .interactive_surface(interaction, Some(t.palette.accent), t.radii.control)
                });

            let close_btn = interactive(text("Close").size(t.typography.body))
                .padding(Padding::from([t.spacing.xs, t.spacing.md]))
                .hover_mode(snappy())
                .press_mode(snappy())
                .on_press(PopupMsg::RequestClose)
                .style(move |_theme, interaction| {
                    t.palette
                        .interactive_surface(interaction, Some(t.palette.danger), t.radii.control)
                });

            let card = container(
                column![
                    text("Anchored xdg_popup").size(t.typography.subtitle),
                    text(format!("Shared: {clicks}  ·  Mode: {mode}")).size(t.typography.body),
                    text("Click outside to dismiss via Wayland, or Close to animate out.")
                        .size(t.typography.caption),
                    row![sync_btn, close_btn].spacing(t.spacing.sm),
                ]
                .spacing(t.spacing.sm)
                .width(Length::Fill),
            )
            .padding(t.spacing.md)
            .width(Length::Fill)
            .style(move |_theme| container::Style {
                background: Some(t.palette.surface_overlay.into()),
                border: Border {
                    color: t.palette.border_strong,
                    width: 1.0,
                    radius: border::Radius::from(t.radii.card),
                },
                ..Default::default()
            });

            reveal(state.visible, card)
                .mode(snappy())
                .slide(Vector::new(0.0, -8.0))
                .collapse(CollapseAxis::None)
                .animate_on_mount(true)
                .on_hidden(PopupMsg::Hidden)
                .into()
        })
        .on_update(|state, msg, store, ctx| {
            match msg {
                PopupMsg::IncrementShared => {
                    if let Some(shared) = store.get_mut::<SharedState>() {
                        shared.shared_clicks += 1;
                        ctx.mark_store_changed();
                    }
                }
                PopupMsg::RequestClose => {
                    state.visible = false;
                }
                PopupMsg::Hidden => {
                    ctx.close_self();
                }
            }
            Task::none()
        })
        .build()
}
