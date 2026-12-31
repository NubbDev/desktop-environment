use iced_core::window::Id as WindowId;
use iced_runtime::Task;

use crate::{MonitorAction, Monitors, RootMsg, ShellApp, WindowCmd};

pub fn update<Theme, Renderer>(
    shell: &mut ShellApp<Theme, Renderer>,
    event: MonitorAction,
) -> Task<RootMsg>
where
    Theme: 'static,
    Renderer: iced_core::Renderer + 'static,
{
    match event {
        MonitorAction::Added { monitor } => {
            let output_id = monitor.id;
            let is_new = shell
                .store
                .get_or_default::<Monitors>()
                .upsert(monitor.clone());
            if !is_new || shell.per_monitor.is_empty() {
                return Task::none();
            }

            let mut cmds = Vec::with_capacity(shell.per_monitor.len());
            for spec in &shell.per_monitor {
                if !spec.matches(&monitor) {
                    continue;
                }
                let id = WindowId::unique();
                let (settings, sizing, window) = spec.instantiate(&monitor, &shell.store);
                shell.monitor_windows.entry(output_id).or_default().push(id);

                cmds.push(WindowCmd::OpenLayer {
                    id,
                    window,
                    settings,
                    sizing,
                });
            }
            shell.apply_cmds(cmds)
        }
        MonitorAction::Updated { monitor } => {
            shell.store.get_or_default::<Monitors>().upsert(monitor);
            Task::none()
        }
        MonitorAction::Removed { monitor_id } => {
            if let Some(monitors) = shell.store.get_mut::<Monitors>() {
                monitors.remove(monitor_id);
            }

            let Some(ids) = shell.monitor_windows.remove(&monitor_id) else {
                return Task::none();
            };

            let mut cmds = Vec::new();
            for id in ids {
                if shell.windows.contains_key(&id) {
                    cmds.push(WindowCmd::Close(id));
                }
            }
            shell.apply_cmds(cmds)
        }
        MonitorAction::WindowOutputChanged { window, output_id } => {
            shell
                .store
                .get_or_default::<Monitors>()
                .set_window_output(window, output_id);
            Task::none()
        }
    }
}
