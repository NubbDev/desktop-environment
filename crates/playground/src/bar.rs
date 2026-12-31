use de_core::wayland::{IcedNewPopupSettings, PixelSize, PopupAnchor, PopupGravity, Position};
use de_core::{SizingMode, build_window, pill_region};
use de_ui::{FindBounds, Tokens, interactive, measure, snappy};
use iced::advanced::widget::operate;
use iced::widget::{self, container, row, space, text};
use iced::{
    Alignment, Border, Color, Element, Length, Padding, Rectangle, Shadow, Task, Theme, Vector,
    border,
};

use crate::{MODES, SharedState, popup};

struct BarState {
    monitor_label: String,
    menu_pill_id: widget::Id,
}

#[derive(Debug, Clone)]
enum BarMsg {
    TogglePopup,
    AnchorFound(Rectangle),
}

pub fn build_bar(monitor_label: String) -> Box<dyn de_core::ErasedWindow<Theme, iced::Renderer>> {
    let menu_pill_id = widget::Id::unique();
    build_window(BarState {
        monitor_label,
        menu_pill_id,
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

        let right_pill = pill_region(
            measure(bar_pill(
                t,
                interactive(text("Quick Menu").size(t.typography.body))
                    .padding(Padding::from([2.0, t.spacing.sm]))
                    .hover_mode(snappy())
                    .press_mode(snappy())
                    .on_press(BarMsg::TogglePopup)
                    .style(move |_theme, interaction| {
                        t.palette.interactive_surface(
                            interaction,
                            Some(t.palette.accent),
                            t.radii.pill,
                        )
                    }),
            ))
            .id(state.menu_pill_id.clone()),
        )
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
            top: 6.0,
            right: 12.0,
            bottom: 14.0,
            left: 12.0,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    })
    .on_update(|state, msg, _store, ctx| match msg {
        BarMsg::TogglePopup => {
            operate(FindBounds::new(state.menu_pill_id.clone())).map(BarMsg::AnchorFound)
        }
        BarMsg::AnchorFound(rect) => {
            let anchor_pos = Position::new(rect.x.floor() as i32, rect.y.floor() as i32 + 4);
            let anchor_size = PixelSize::px(
                rect.width.ceil().max(1.0) as u32,
                rect.height.ceil().max(1.0) as u32,
            );
            let settings = IcedNewPopupSettings::new(
                ctx.id(),
                PixelSize::px(250, 150),
                anchor_pos,
                anchor_size,
            )
            .anchor(PopupAnchor::BottomRight)
            .gravity(PopupGravity::BottomLeft);

            ctx.open_popup(settings, SizingMode::Fixed, popup::build_popup());
            Task::none()
        }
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
            background: Some(t.palette.surface_base.into()),
            border: Border {
                color: t.palette.border_subtle,
                width: 1.0,
                radius: border::Radius::from(t.radii.pill),
            },
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
                offset: Vector::new(0.0, 3.0),
                blur_radius: 10.0,
            },
            ..Default::default()
        })
        .into()
}
