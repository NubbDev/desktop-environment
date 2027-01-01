use de_core::{ErasedWindow, build_window};
use de_services::{TrayItem, TrayMenuItem};
use de_ui::{interactive, snappy};
use iced::alignment::Vertical;
use iced::font::Weight;
use iced::widget::text::{self, Wrapping};
use iced::widget::{Column, container, rule, scrollable};
use iced::{Color, Element, Length, Padding, Task, Theme};

use crate::ui::style::{PILL_RADIUS, font_with_weight, panel_box, tokens};

pub(super) const MENU_WIDTH: u32 = 240;

struct TrayMenuState {
    item: TrayItem,
    entries: Vec<TrayMenuItem>,
}

#[derive(Debug, Clone)]
enum TrayMenuMsg {
    OpenApp,
    ClickEntry { id: i32 },
    ForceKill { pid: u32 },
    Done,
}

/// Computes an appropriate popup height for the tray context menu.
pub(super) fn menu_height(entries: &[TrayMenuItem], has_pid: bool) -> u32 {
    let mut h = 76u32;
    for entry in entries {
        h += if entry.is_separator { 9 } else { 28 };
    }
    if has_pid {
        h += 38;
    }
    h.clamp(96, 400)
}

/// Builds the anchored `xdg_popup` context menu that opens to the right of the tray icon stack.
pub(super) fn build_tray_menu(
    item: TrayItem,
    entries: Vec<TrayMenuItem>,
) -> Box<dyn ErasedWindow<Theme, iced::Renderer>> {
    build_window(TrayMenuState { item, entries })
        .view(|state, _store| {
            let t = tokens();
            let mut col = Column::new().spacing(3).width(Length::Fill);

            col = col.push(
                text::Text::new(state.item.title.as_str())
                    .font(font_with_weight(Weight::Bold))
                    .size(14)
                    .wrapping(Wrapping::None)
                    .style(move |_: &Theme| text::Style {
                        color: Some(t.palette.accent),
                    }),
            );

            col = col.push(menu_button(
                "Open / Focus".to_string(),
                t.palette.text_primary,
                t.palette.accent,
                true,
                0,
                TrayMenuMsg::OpenApp,
            ));

            if !state.entries.is_empty() {
                col = col.push(rule::horizontal(1));
            }

            for entry in &state.entries {
                if entry.is_separator {
                    col = col.push(rule::horizontal(1));
                    continue;
                }

                let prefix = match entry.checked {
                    Some(true) => "✓ ",
                    Some(false) => "  ",
                    None => "",
                };
                let label = format!("{prefix}{}", entry.label);
                let text_color = if entry.enabled {
                    t.palette.text_primary
                } else {
                    t.palette.text_muted
                };

                col = col.push(menu_button(
                    label,
                    text_color,
                    t.palette.accent,
                    entry.enabled,
                    entry.depth,
                    TrayMenuMsg::ClickEntry { id: entry.id },
                ));
            }

            if let Some(pid) = state.item.pid {
                col = col.push(rule::horizontal(1));
                col = col.push(menu_button(
                    format!("Force End Process (PID {pid})"),
                    t.palette.danger,
                    t.palette.danger,
                    true,
                    0,
                    TrayMenuMsg::ForceKill { pid },
                ));
            }

            panel_box(
                t.palette.accent,
                scrollable(col).width(Length::Fill).height(Length::Fill),
            )
        })
        .on_update(|state, msg, _store, ctx| match msg {
            TrayMenuMsg::OpenApp => {
                let service = state.item.service.clone();
                let path = state.item.object_path.clone();
                ctx.close_self();
                Task::perform(
                    async move {
                        if let Err(err) =
                            de_services::tray::activate_item(&service, &path, 0, 0).await
                        {
                            tracing::warn!(service = %service, error = %err, "failed to activate tray item");
                        }
                    },
                    |()| TrayMenuMsg::Done,
                )
            }
            TrayMenuMsg::ClickEntry { id } => {
                let service = state.item.service.clone();
                let Some(menu_path) = state.item.menu_path.clone() else {
                    ctx.close_self();
                    return Task::none();
                };
                ctx.close_self();
                Task::perform(
                    async move {
                        if let Err(err) =
                            de_services::tray::click_menu_item(&service, &menu_path, id).await
                        {
                            tracing::warn!(service = %service, id, error = %err, "failed to click tray menu item");
                        }
                    },
                    |()| TrayMenuMsg::Done,
                )
            }
            TrayMenuMsg::ForceKill { pid } => {
                ctx.close_self();
                Task::perform(
                    async move {
                        if let Err(err) = de_services::tray::force_kill_pid(pid).await {
                            tracing::warn!(pid, error = %err, "failed to force kill tray process");
                        }
                    },
                    |()| TrayMenuMsg::Done,
                )
            }
            TrayMenuMsg::Done => Task::none(),
        })
        .build()
}

fn menu_button<'a>(
    label: String,
    text_color: Color,
    hover_accent: Color,
    enabled: bool,
    depth: u8,
    msg: TrayMenuMsg,
) -> Element<'a, TrayMenuMsg, Theme, iced::Renderer> {
    let t = tokens();
    let indent = f32::from(depth) * 10.0;
    let label_el = container(
        text::Text::new(label)
            .size(13)
            .wrapping(Wrapping::None)
            .align_y(Vertical::Center)
            .style(move |_: &Theme| text::Style {
                color: Some(text_color),
            }),
    )
    .width(Length::Fill)
    .padding(Padding {
        top: 3.0,
        right: 6.0,
        bottom: 3.0,
        left: 6.0 + indent,
    });

    if !enabled {
        return label_el.into();
    }

    interactive(label_el)
        .width(Length::Fill)
        .padding(Padding::ZERO)
        .hover_mode(snappy())
        .press_mode(snappy())
        .on_press(msg)
        .style(move |_theme, interaction| {
            t.palette
                .ghost_surface(interaction, Some(hover_accent), PILL_RADIUS)
        })
        .into()
}
