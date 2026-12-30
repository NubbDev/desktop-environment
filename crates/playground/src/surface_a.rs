use de_core::build_window;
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
            let shared = store.get::<SharedState>();
            let shared_clicks = shared.map_or(0, |s| s.shared_clicks);
            let selected_mode = shared.map_or(MODES[0], |s| s.mode);

            let mut body = column![
                text("Surface A — AutoResize & Overlays").size(16),
                text(format!(
                    "Shared: {}  |  Local: {}",
                    shared_clicks, state.local_clicks
                ))
                .size(13),
                row![
                    text("Mode:").size(13),
                    pick_list(MODES, Some(selected_mode), SurfaceAMsg::ModeSelected).text_size(13),
                ]
                .align_y(Alignment::Center)
                .spacing(8),
                row![
                    button(text(if state.expanded { "Collapse" } else { "Expand" }).size(13))
                        .on_press(SurfaceAMsg::ToggleExpand),
                    button(text("Sync Shared (+1)").size(13))
                        .on_press(SurfaceAMsg::IncrementShared),
                    button(text("Local Only (+1)").size(13)).on_press(SurfaceAMsg::IncrementLocal),
                ]
                .spacing(8),
            ]
            .spacing(10)
            .max_width(420);

            if state.expanded {
                body = body.push(
                    text(
                        "This paragraph tests de_ui::Measure auto-resizing and text \
                     wrapping. Expanding or collapsing should emit a single deduplicated \
                     LayoutChange for Surface A without repainting Surface B.",
                    )
                    .size(13)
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
