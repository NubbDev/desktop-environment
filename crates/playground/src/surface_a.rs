use de_core::build_window;
use de_ui::Tokens;
use iced::widget::{button, column, pick_list, row, text};
use iced::{Alignment, Length, Task, Theme};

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
            let t = Tokens::dark();
            let shared = store.get::<SharedState>();
            let shared_clicks = shared.map_or(0, |s| s.shared_clicks);
            let selected_mode = shared.map_or(MODES[0], |s| s.mode);

            let mut body = column![
                text("Surface A — AutoResize & Overlays").size(t.typography.title),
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

            if state.expanded {
                body = body.push(
                    text(
                        "This paragraph tests de_ui::Measure auto-resizing and two-pass \
                         sibling-width wrapping. Expanding or collapsing emits a single \
                         deduplicated LayoutChange for Surface A without repainting Surface B.",
                    )
                    .size(t.typography.body)
                    .width(Length::Fill),
                );
            }

            card(body.width(Length::Shrink))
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
