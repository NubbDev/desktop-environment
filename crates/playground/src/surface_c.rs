use de_core::build_window;
use de_core::wayland::RegionActionCB;
use de_ui::{CollapseAxis, Tokens, interactive, reveal, smooth, snappy};
use iced::widget::{column, container, row, text};
use iced::{Alignment, Border, Length, Padding, Task, Theme, Vector, border};

use crate::card;

const SURFACE_WIDTH: i32 = 360;
const COLLAPSED_HEIGHT: i32 = 58;
const EXPANDED_HEIGHT: i32 = 220;

#[derive(Default)]
struct SurfaceCState {
    open: bool,
    drawer_clicks: u32,
}

#[derive(Debug, Clone)]
enum SurfaceCMsg {
    ToggleDrawer,
    DrawerAction,
}

fn input_region(height: i32) -> RegionActionCB {
    RegionActionCB::new(move |region| {
        let _ = region.add(0, 0, SURFACE_WIDTH, height);
    })
}

pub fn build_surface_c() -> Box<dyn de_core::ErasedWindow<Theme, iced::Renderer>> {
    build_window(SurfaceCState::default())
        .on_boot(|_state, _store, ctx| {
            ctx.set_input_region(ctx.id(), input_region(COLLAPSED_HEIGHT));
            Task::none()
        })
        .view(|state, _store| {
            let t = Tokens::dark();

            let toggle_pill = interactive(
                text(if state.open { "Hide Drawer" } else { "Show Drawer" }).size(t.typography.body),
            )
            .padding(Padding::from([t.spacing.xs, t.spacing.md]))
            .hover_mode(snappy())
            .press_mode(snappy())
            .on_press(SurfaceCMsg::ToggleDrawer)
            .style(move |_theme, interaction| {
                t.palette
                    .interactive_surface(interaction, Some(t.palette.accent), t.radii.control)
            });

            let header = card(
                row![
                    text("Surface C — MaxBounds + Reveal").size(t.typography.subtitle),
                    toggle_pill,
                ]
                .spacing(t.spacing.sm)
                .align_y(Alignment::Center)
                .width(Length::Fill),
            );

            let drawer_btn = interactive(
                text(format!("Drawer Action ({})", state.drawer_clicks)).size(t.typography.body),
            )
            .padding(Padding::from([t.spacing.sm, t.spacing.md]))
            .hover_mode(smooth())
            .press_mode(snappy())
            .on_press(SurfaceCMsg::DrawerAction)
            .style(move |_theme, interaction| {
                t.palette
                    .interactive_surface(interaction, Some(t.palette.success), t.radii.control)
            });

            let drawer_body = container(
                column![
                    text("Pre-allocated 360x220 Wayland surface.").size(t.typography.body),
                    text(
                        "Animates via Widget::Tree Reveal with zero LayoutChange calls; \
                         when collapsed, the area below the header is click-through.",
                    )
                    .size(t.typography.caption),
                    drawer_btn,
                ]
                .spacing(t.spacing.sm)
                .width(Length::Fill),
            )
            .padding(t.spacing.md)
            .width(Length::Fill)
            .style(move |_theme| container::Style {
                background: Some(t.palette.surface_elevated.into()),
                border: Border {
                    color: t.palette.border_subtle,
                    width: 1.0,
                    radius: border::Radius::from(t.radii.card),
                },
                ..Default::default()
            });

            let animated_drawer = reveal(state.open, drawer_body)
                .mode(smooth())
                .slide(Vector::new(0.0, -14.0))
                .collapse(CollapseAxis::None)
                .animate_on_mount(false);

            column![header, animated_drawer]
                .spacing(t.spacing.sm)
                .width(Length::Fill)
                .into()
        })
        .on_update(|state, msg, _store, ctx| {
            match msg {
                SurfaceCMsg::ToggleDrawer => {
                    state.open = !state.open;
                    let height = if state.open {
                        EXPANDED_HEIGHT
                    } else {
                        COLLAPSED_HEIGHT
                    };
                    ctx.set_input_region(ctx.id(), input_region(height));
                }
                SurfaceCMsg::DrawerAction => {
                    state.drawer_clicks += 1;
                }
            }
            Task::none()
        })
        .build()
}
