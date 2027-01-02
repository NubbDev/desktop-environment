use de_core::{ErasedWindow, build_window};
use de_services::{AppCatalog, DesktopAction};
use de_ui::{interactive, snappy};
use iced::alignment::Vertical;
use iced::font::Weight;
use iced::widget::text::{self, Wrapping};
use iced::widget::{Column, Row, container, rule, scrollable, space};
use iced::{Color, Element, Length, Padding, Task, Theme};

use super::item::DockSlot;
use crate::ui::style::{PILL_RADIUS, font_with_weight, panel_box, tokens};

pub(super) const MENU_WIDTH: u32 = 250;

struct DockMenuState {
    slot: DockSlot,
}

#[derive(Debug, Clone)]
enum DockMenuMsg {
    LaunchNew,
    RunAction { action: DesktopAction },
    TogglePin,
    MinimizeAll,
    CloseAll,
    ForceKillAll,
    Done,
}

pub(super) fn menu_height(slot: &DockSlot) -> u32 {
    let mut h = 76u32;
    if let Some(entry) = slot.entry.as_ref() {
        h += 58 + (entry.actions.len() as u32) * 28;
    }
    if slot.is_running() {
        h += 92; // Minimize + Close + Force Quit
    }
    h.clamp(104, 380)
}

/// Builds the right-click context menu for a dock app (`.desktop` actions, Pin/Unpin,
/// Minimize All, Close, and Force Quit).
pub(super) fn build_dock_menu(slot: DockSlot) -> Box<dyn ErasedWindow<Theme, iced::Renderer>> {
    build_window(DockMenuState { slot })
        .view(|state, store| {
            let t = tokens();
            let is_pinned = state
                .slot
                .entry
                .as_ref()
                .and_then(|e| store.get::<AppCatalog>().map(|c| c.config.is_dock_pinned(&e.id)))
                .unwrap_or(state.slot.is_pinned);

            let mut col = Column::new().spacing(3).width(Length::Fill);

            col = col.push(
                Row::new()
                    .align_y(Vertical::Center)
                    .push(
                        text::Text::new(state.slot.display_name.as_str())
                            .font(font_with_weight(Weight::Bold))
                            .size(14)
                            .wrapping(Wrapping::None)
                            .style(move |_: &Theme| text::Style {
                                color: Some(t.palette.accent),
                            }),
                    )
                    .push(space::horizontal())
                    .push(
                        text::Text::new(format!("{} open", state.slot.windows.len()))
                            .size(11)
                            .style(move |_: &Theme| text::Style {
                                color: Some(t.palette.text_muted),
                            }),
                    ),
            );

            if let Some(entry) = state.slot.entry.as_ref() {
                col = col.push(rule::horizontal(1));
                col = col.push(menu_row(
                    "Launch New Window".to_string(),
                    t.palette.text_primary,
                    t.palette.accent,
                    DockMenuMsg::LaunchNew,
                ));

                for action in &entry.actions {
                    col = col.push(menu_row(
                        action.name.clone(),
                        t.palette.text_primary,
                        t.palette.success,
                        DockMenuMsg::RunAction {
                            action: action.clone(),
                        },
                    ));
                }

                col = col.push(rule::horizontal(1));
                col = col.push(menu_row(
                    if is_pinned {
                        "Unpin from Dock"
                    } else {
                        "Pin to Dock"
                    }
                    .to_string(),
                    t.palette.warning,
                    t.palette.warning,
                    DockMenuMsg::TogglePin,
                ));
            }

            if state.slot.is_running() {
                col = col.push(rule::horizontal(1));
                col = col.push(menu_row(
                    if state.slot.windows.len() > 1 {
                        "Minimize All Windows"
                    } else {
                        "Minimize"
                    }
                    .to_string(),
                    t.palette.text_primary,
                    t.palette.accent,
                    DockMenuMsg::MinimizeAll,
                ));
                col = col.push(menu_row(
                    if state.slot.windows.len() > 1 {
                        "Close All Windows"
                    } else {
                        "Close"
                    }
                    .to_string(),
                    t.palette.warning,
                    t.palette.warning,
                    DockMenuMsg::CloseAll,
                ));
                col = col.push(menu_row(
                    "Force Quit".to_string(),
                    t.palette.danger,
                    t.palette.danger,
                    DockMenuMsg::ForceKillAll,
                ));
            }

            panel_box(
                t.palette.accent,
                scrollable(col).width(Length::Fill).height(Length::Fill),
            )
        })
        .on_update(|state, msg, store, ctx| match msg {
            DockMenuMsg::LaunchNew => {
                if let Some(entry) = state.slot.entry.as_ref()
                    && let Err(err) = entry.launch()
                {
                    tracing::warn!(app = %entry.id, error = %err, "failed to launch app");
                }
                ctx.close_self();
                Task::none()
            }
            DockMenuMsg::RunAction { action } => {
                if let Err(err) = action.launch() {
                    tracing::warn!(action = %action.id, error = %err, "failed to run desktop action");
                }
                ctx.close_self();
                Task::none()
            }
            DockMenuMsg::TogglePin => {
                if let Some(entry) = state.slot.entry.as_ref()
                    && let Some(catalog) = store.get_mut::<AppCatalog>()
                {
                    catalog.config.toggle_dock_pin(&entry.id);
                    if let Err(err) = catalog.config.save() {
                        tracing::warn!(error = %err, "failed to save dock pin config");
                    }
                    ctx.mark_store_changed();
                }
                ctx.close_self();
                Task::none()
            }
            DockMenuMsg::MinimizeAll => {
                let addrs: Vec<String> = state
                    .slot
                    .windows
                    .iter()
                    .filter(|w| !w.is_minimized)
                    .map(|w| w.address.clone())
                    .collect();
                ctx.close_self();
                Task::perform(
                    async move {
                        for addr in addrs {
                            let _ = de_services::hyprland::minimize_window(&addr).await;
                        }
                    },
                    |()| DockMenuMsg::Done,
                )
            }
            DockMenuMsg::CloseAll => {
                let addrs: Vec<String> = state
                    .slot
                    .windows
                    .iter()
                    .map(|w| w.address.clone())
                    .collect();
                ctx.close_self();
                Task::perform(
                    async move {
                        for addr in addrs {
                            let _ = de_services::hyprland::close_window(&addr).await;
                        }
                    },
                    |()| DockMenuMsg::Done,
                )
            }
            DockMenuMsg::ForceKillAll => {
                let pids: Vec<i32> = state.slot.windows.iter().map(|w| w.pid).collect();
                ctx.close_self();
                Task::perform(
                    async move {
                        for pid in pids {
                            let _ = de_services::hyprland::force_kill_window(pid).await;
                        }
                    },
                    |()| DockMenuMsg::Done,
                )
            }
            DockMenuMsg::Done => Task::none(),
        })
        .build()
}

fn menu_row<'a>(
    label: String,
    color: Color,
    hover_accent: Color,
    msg: DockMenuMsg,
) -> Element<'a, DockMenuMsg, Theme, iced::Renderer> {
    let t = tokens();
    let content = container(
        text::Text::new(label)
            .size(12)
            .wrapping(Wrapping::None)
            .style(move |_: &Theme| text::Style { color: Some(color) }),
    )
    .width(Length::Fill)
    .padding(Padding::from([4, 6]));

    interactive(content)
        .width(Length::Fill)
        .padding(Padding::ZERO)
        .hover_mode(snappy())
        .press_mode(snappy())
        .on_press(msg)
        .style(move |_theme, state| {
            t.palette
                .ghost_surface(state, Some(hover_accent), PILL_RADIUS)
        })
        .into()
}
