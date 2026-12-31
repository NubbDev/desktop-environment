use iced_core::window;

use super::RootMsg;
use crate::monitor::MonitorInfo;

/// Monitor hot-plug, geometry update, and window-output events routed under [`RootMsg::Monitor`].
#[derive(Debug)]
pub enum MonitorAction {
    Added {
        monitor: MonitorInfo,
    },
    Updated {
        monitor: MonitorInfo,
    },
    Removed {
        monitor_id: u32,
    },
    WindowOutputChanged {
        window: window::Id,
        output_id: Option<u32>,
    },
}

impl From<MonitorAction> for RootMsg {
    fn from(action: MonitorAction) -> Self {
        RootMsg::Monitor(action)
    }
}
