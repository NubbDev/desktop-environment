use de_core::{build_window, hit_region};
use de_ui::{CollapseAxis, Tokens, reveal, smooth};
use iced::alignment::Horizontal;
use iced::widget::{button, column, container, pick_list, row, text};
use iced::{Alignment, Length, Padding, Task, Theme, Vector};

use crate::{MODES, SharedState, card};

#[derive(Default)]
struct SurfaceAState {
    expanded: bool,
    local_clicks: u32,
}

#[derive(Debug, Clone)]
enum SurfaceAMsg {
    ToggleExpand,
    ModeSelected(&'static str),
    IncrementShared,
    IncrementLocal,
}

pub fn build_surface_a() -> Box<dyn de_core::ErasedWindow<Theme, iced::Renderer>> {
    build_window(SurfaceAState::default())
        .view(|state, store| {
            let t = Tokens::one_dark_pro();
            let shared = store.get::<SharedState>();
            let shared_clicks = shared.map_or(0, |s| s.shared_clicks);
            let selected_mode = shared.map_or(MODES[0], |s| s.mode);

            let top_section = column![
                text("Surface A — Smooth Reveal & Overlays").size(t.typography.title),
                text(format!(
                    "Shared: {}  |  Local: {}",
                    shared_clicks, state.local_clicks
                ))
                .size(t.typography.body),
                row![
                    text("Mode:").size(t.typography.body),
                    pick_list(MODES, Some(selected_mode), SurfaceAMsg::ModeSelected)
                        .text_size(t.typography.body),
                ]
                .align_y(Alignment::Center)
                .spacing(t.spacing.sm),
                row![
                    button(
                        text(if state.expanded { "Collapse" } else { "Expand" })
                            .size(t.typography.body)
                    )
                    .on_press(SurfaceAMsg::ToggleExpand),
                    button(text("Sync Shared (+1)").size(t.typography.body))
                        .on_press(SurfaceAMsg::IncrementShared),
                    button(text("Local Only (+1)").size(t.typography.body))
                        .on_press(SurfaceAMsg::IncrementLocal),
                ]
                .spacing(t.spacing.sm),
            ]
            .spacing(t.spacing.sm);

            let paragraph = container(
                text(
                    "This paragraph expands smoothly via de_ui::Reveal (CollapseAxis::Vertical) \
                     inside a MaxBoundsInputRegion surface—zero Wayland swapchain reallocations \
                     and automatic click-through below the card via hit_region.",
                )
                .size(t.typography.body)
                .width(Length::Fill),
            )
            .padding(Padding {
                top: t.spacing.sm,
                ..Padding::ZERO
            })
            .width(Length::Fill);

            let animated_paragraph = reveal(state.expanded, paragraph)
                .mode(smooth())
                .slide(Vector::new(0.0, -6.0))
                .collapse(CollapseAxis::Vertical)
                .animate_on_mount(false);

            let body = column![top_section, animated_paragraph].width(Length::Shrink);

            container(hit_region(card(body)))
                .width(Length::Fill)
                .align_x(Horizontal::Right)
                .into()
        })
        .on_update(|state, msg, store, ctx| {
            match msg {
                SurfaceAMsg::ToggleExpand => {
                    state.expanded = !state.expanded;
                }
                SurfaceAMsg::ModeSelected(mode) => {
                    if let Some(shared) = store.get_mut::<SharedState>() {
                        shared.mode = mode;
                        ctx.mark_store_changed();
                    }
                }
                SurfaceAMsg::IncrementShared => {
                    if let Some(shared) = store.get_mut::<SharedState>() {
                        shared.shared_clicks += 1;
                        ctx.mark_store_changed();
                    }
                }
                SurfaceAMsg::IncrementLocal => {
                    state.local_clicks += 1;
                }
            }
            Task::none()
        })
        .build()
}
