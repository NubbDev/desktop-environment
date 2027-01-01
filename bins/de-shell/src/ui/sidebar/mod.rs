mod indicator;
mod workspace;

use de_core::{ErasedWindow, build_window};
use de_services::{WorkspaceEvent, Workspaces};
use iced::widget::container;
use iced::{Length, Padding, Task, Theme};

struct SidebarState {
    monitor_name: String,
}

#[derive(Debug, Clone)]
enum SidebarMsg {
    SwitchWorkspace { id: i32 },
    WorkspaceSwitched { id: i32 },
    DispatchFailed,
}

/// Builds the left vertical sidebar surface for a single monitor.
pub(crate) fn build_sidebar(monitor_name: String) -> Box<dyn ErasedWindow<Theme, iced::Renderer>> {
    build_window(SidebarState { monitor_name })
        .view(|state, store| {
            let content = workspace::workspace_pill(&state.monitor_name, store, |id| {
                SidebarMsg::SwitchWorkspace { id }
            });

            let centered = match content {
                Some(pill) => container(pill).center_y(Length::Fill),
                None => container("").center_y(Length::Fill),
            };

            centered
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
                        SidebarMsg::DispatchFailed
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
            SidebarMsg::DispatchFailed => Task::none(),
        })
        .build()
}
