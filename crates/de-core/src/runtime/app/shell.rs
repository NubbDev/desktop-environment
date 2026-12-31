use iced_exwlshell::shell::ShellEvent;

use crate::{MonitorAction, MonitorInfo, RootMsg};

/// Non-capturing function item mapping `iced_exwlshell::shell::ShellEvent` into [`RootMsg`].
pub fn map_event(event: ShellEvent) -> Option<RootMsg> {
    match event {
        ShellEvent::OutputAdded(info) => {
            let monitor = MonitorInfo::from_wayland(info);
            Some(MonitorAction::Added { monitor }.into())
        }
        ShellEvent::OutputUpdated(info) => {
            let monitor = MonitorInfo::from_wayland(info);
            Some(MonitorAction::Updated { monitor }.into())
        }
        ShellEvent::OutputRemoved(info) => {
            let monitor_id = info.id;
            Some(MonitorAction::Removed { monitor_id }.into())
        }
        ShellEvent::WindowOutputChanged { window, output } => {
            let output_id = output.map(|o| o.id);
            Some(MonitorAction::WindowOutputChanged { window, output_id }.into())
        }
        _ => None,
    }
}
