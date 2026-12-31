use de_core::{build_window, pill_region};
use de_ui::{Tokens, interactive, snappy};
use iced::widget::{container, row, space, text};
use iced::{
    Alignment, Border, Color, Element, Length, Padding, Shadow, Task, Theme, Vector, border,
};

use crate::{MODES, SharedState};

struct BarState {
    monitor_label: String,
    bar_clicks: u32,
}

#[derive(Debug, Clone)]
enum BarMsg {
    ActionClicked,
}

pub fn build_bar(monitor_label: String) -> Box<dyn de_core::ErasedWindow<Theme, iced::Renderer>> {
    build_window(BarState {
        monitor_label,
        bar_clicks: 0,
    })
    .view(|state, store| {
        let t = Tokens::one_dark_pro();
        let shared = store.get::<SharedState>();
        let shared_clicks = shared.map_or(0, |s| s.shared_clicks);
        let mode = shared.map_or(MODES[0], |s| s.mode);

        let left_pill = pill_region(bar_pill(
            t,
            text(format!("DE Shell · {}", state.monitor_label)).size(t.typography.body),
        ))
        .blur_radius(0.0);

        let center_pill = pill_region(bar_pill(
            t,
            text(format!("Shared: {shared_clicks}  ·  Mode: {mode}")).size(t.typography.body),
        ))
        .blur_radius(0.0);

        let right_pill = pill_region(bar_pill(
            t,
            interactive(text(format!("Bar Action ({})", state.bar_clicks)).size(t.typography.body))
                .padding(Padding::from([2.0, t.spacing.sm]))
                .hover_mode(snappy())
                .press_mode(snappy())
                .on_press(BarMsg::ActionClicked)
                .style(move |_theme, interaction| {
                    t.palette
                        .ghost_surface(interaction, Some(t.palette.accent), 0.0)
                }),
        ))
        .blur_radius(0.0);

        container(
            row![
                left_pill,
                space::horizontal(),
                center_pill,
                space::horizontal(),
                right_pill,
            ]
            .align_y(Alignment::Center)
            .width(Length::Fill),
        )
        .padding(Padding {
            top: 3.0,
            right: 12.0,
            bottom: 14.0,
            left: 12.0,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    })
    .on_update(|state, msg, _store, _ctx| {
        match msg {
            BarMsg::ActionClicked => {
                state.bar_clicks += 1;
            }
        }
        Task::none()
    })
    .build()
}

fn bar_pill<'a, M: 'a>(
    t: Tokens,
    content: impl Into<Element<'a, M, Theme, iced::Renderer>>,
) -> Element<'a, M, Theme, iced::Renderer> {
    container(content)
        .padding(Padding::from([6.0, 14.0]))
        .style(move |_theme| container::Style {
            background: Some(t.palette.surface_base.scale_alpha(0.8).into()),
            border: Border {
                color: t.palette.border_subtle,
                width: 1.0,
                radius: border::Radius::from(1.0),
            },
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
                offset: Vector::new(0.0, 3.0),
                blur_radius: 0.0,
            },
            ..Default::default()
        })
        .into()
}
