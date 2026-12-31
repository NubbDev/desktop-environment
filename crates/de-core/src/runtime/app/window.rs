use iced_runtime::Task;

use crate::{RootMsg, ShellAction, ShellApp, ShellCtx, WindowAction};

pub fn update<Theme, Renderer>(
    shell: &mut ShellApp<Theme, Renderer>,
    event: WindowAction,
) -> Task<RootMsg>
where
    Theme: 'static,
    Renderer: iced_core::Renderer + 'static,
{
    match event {
        WindowAction::Message { window_id, msg } => {
            let mut ctx = ShellCtx::new(window_id);
            let Some(entry) = shell.windows.get_mut(&window_id) else {
                tracing::debug!(id = ?window_id, "dropped message for unknown window");
                return Task::none();
            };

            let window_task = entry
                .window
                .update(window_id, msg, &mut shell.store, &mut ctx);
            let cmd_task = shell.apply_cmds(ctx.take_cmds());
            Task::batch([window_task, cmd_task])
        }
        WindowAction::Resized { window_id, size } => {
            let Some(entry) = shell.windows.get_mut(&window_id) else {
                return Task::none();
            };

            if entry.meta.is_popup() {
                let Some(settings) = entry.meta.record_popup_resize(size) else {
                    return Task::none();
                };
                return Task::done(
                    ShellAction::PopupReposition {
                        id: window_id,
                        settings,
                    }
                    .into(),
                );
            }

            let Some(layer_size) = entry.meta.record_resize(size) else {
                return Task::none();
            };

            Task::done(
                ShellAction::LayoutChange {
                    id: window_id,
                    anchor: entry.meta.anchor,
                    size: layer_size,
                }
                .into(),
            )
        }
        WindowAction::Closed { window_id } => {
            shell.windows.remove(&window_id);
            shell.forget_window_tracking(window_id);
            Task::none()
        }
    }
}
