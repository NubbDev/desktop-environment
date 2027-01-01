mod chevron;
mod indicator;
mod tray;
mod tray_menu;
mod workspace;

use std::time::{Duration, Instant};

use de_core::wayland::{IcedNewPopupSettings, PixelSize, PopupAnchor, PopupGravity, Position};
use de_core::{ErasedWindow, SizingMode, build_window};
use de_services::{TrayItem, TrayMenuItem, TrayState, WorkspaceEvent, Workspaces};
use de_ui::FindBounds;
use iced::advanced::widget::operate;
use iced::alignment::Vertical;
use iced::widget::{self, container, stack};
use iced::{Length, Padding, Rectangle, Task, Theme};

const DOUBLE_CLICK_WINDOW: Duration = Duration::from_millis(400);

struct SidebarState {
    monitor_name: String,
    tray_expanded: bool,
    tray_stack_id: widget::Id,
    last_tray_click: Option<(String, Instant)>,
    pending_tray_menu: Option<(TrayItem, Vec<TrayMenuItem>)>,
}

#[derive(Debug, Clone)]
enum SidebarMsg {
    SwitchWorkspace { id: i32 },
    WorkspaceSwitched { id: i32 },
    ToggleTray,
    TrayLeftClick { key: String },
    TrayRightClick { key: String },
    TrayMenuLoaded { item: TrayItem, entries: Vec<TrayMenuItem> },
    TrayAnchorFound { bounds: Rectangle },
    Done,
}

/// Builds the left vertical sidebar surface for a single monitor.
pub(crate) fn build_sidebar(monitor_name: String) -> Box<dyn ErasedWindow<Theme, iced::Renderer>> {
    build_window(SidebarState {
        monitor_name,
        tray_expanded: false,
        tray_stack_id: widget::Id::unique(),
        last_tray_click: None,
        pending_tray_menu: None,
    })
    .view(|state, store| {
        let center_el = match workspace::workspace_pill(&state.monitor_name, store, |id| {
            SidebarMsg::SwitchWorkspace { id }
        }) {
            Some(pill) => container(pill).center_y(Length::Fill),
            None => container("").center_y(Length::Fill),
        };

        let bottom_el = match tray::tray_column(
            state.tray_expanded,
            store,
            state.tray_stack_id.clone(),
            SidebarMsg::ToggleTray,
            |key| SidebarMsg::TrayLeftClick { key },
            |key| SidebarMsg::TrayRightClick { key },
        ) {
            Some(col) => container(col)
                .height(Length::Fill)
                .align_y(Vertical::Bottom),
            None => container("").height(Length::Fill).align_y(Vertical::Bottom),
        };

        container(stack![bottom_el, center_el])
            .padding(Padding {
                top: 6.0,
                right: 8.0,
                bottom: 6.0,
                left: 4.0,
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    })
    .on_update(|state, msg, store, ctx| match msg {
        SidebarMsg::SwitchWorkspace { id } => Task::perform(
            async move {
                tracing::info!("Switching to workspace {id}");
                de_services::hyprland::dispatch_workspace(id).await
            },
            move |res| match res {
                Ok(()) => SidebarMsg::WorkspaceSwitched { id },
                Err(err) => {
                    tracing::warn!(workspace = id, error = %err, "failed to switch workspace");
                    SidebarMsg::Done
                }
            },
        ),
        SidebarMsg::WorkspaceSwitched { id } => {
            store
                .get_or_default::<Workspaces>()
                .apply(WorkspaceEvent::Switched {
                    id,
                    monitor: state.monitor_name.clone(),
                });
            ctx.mark_store_changed();
            Task::none()
        }
        SidebarMsg::ToggleTray => {
            state.tray_expanded = !state.tray_expanded;
            Task::none()
        }
        SidebarMsg::TrayLeftClick { key } => {
            let now = Instant::now();
            let is_double = state
                .last_tray_click
                .as_ref()
                .is_some_and(|(prev, at)| {
                    prev == &key && now.duration_since(*at) <= DOUBLE_CLICK_WINDOW
                });

            if !is_double {
                state.last_tray_click = Some((key, now));
                return Task::none();
            }

            state.last_tray_click = None;
            let Some(item) = store
                .get::<TrayState>()
                .and_then(|tray| tray.items.iter().find(|i| i.key == key))
                .cloned()
            else {
                return Task::none();
            };

            state.tray_expanded = false;
            Task::perform(
                async move {
                    if let Err(err) =
                        de_services::tray::activate_item(&item.service, &item.object_path, 0, 0)
                            .await
                    {
                        tracing::warn!(service = %item.service, error = %err, "failed to activate tray item");
                    }
                },
                |()| SidebarMsg::Done,
            )
        }
        SidebarMsg::TrayRightClick { key } => {
            let Some(item) = store
                .get::<TrayState>()
                .and_then(|tray| tray.items.iter().find(|i| i.key == key))
                .cloned()
            else {
                return Task::none();
            };

            Task::perform(
                async move {
                    let entries = if let Some(menu_path) = item.menu_path.as_deref() {
                        de_services::tray::fetch_menu(&item.service, menu_path)
                            .await
                            .unwrap_or_default()
                    } else {
                        Vec::new()
                    };
                    (item, entries)
                },
                |(item, entries)| SidebarMsg::TrayMenuLoaded { item, entries },
            )
        }
        SidebarMsg::TrayMenuLoaded { item, entries } => {
            state.pending_tray_menu = Some((item, entries));
            operate(FindBounds::new(state.tray_stack_id.clone()))
                .map(|bounds| SidebarMsg::TrayAnchorFound { bounds })
        }
        SidebarMsg::TrayAnchorFound { bounds } => {
            let Some((item, entries)) = state.pending_tray_menu.take() else {
                return Task::none();
            };
            let height = tray_menu::menu_height(&entries, item.pid.is_some());
            let anchor_pos = Position::new(bounds.x.floor() as i32 + 6, bounds.y.floor() as i32);
            let anchor_size = PixelSize::px(
                bounds.width.ceil().max(1.0) as u32,
                bounds.height.ceil().max(1.0) as u32,
            );
            let settings = IcedNewPopupSettings::new(
                ctx.id(),
                PixelSize::px(tray_menu::MENU_WIDTH, height),
                anchor_pos,
                anchor_size,
            )
            .anchor(PopupAnchor::BottomRight)
            .gravity(PopupGravity::TopRight);

            ctx.open_popup(
                settings,
                SizingMode::Fixed,
                tray_menu::build_tray_menu(item, entries),
            );
            Task::none()
        }
        SidebarMsg::Done => Task::none(),
    })
    .build()
}
