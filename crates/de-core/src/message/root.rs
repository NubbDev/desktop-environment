use iced_core::window;

use super::{ErasedMsg, ImageAction, MonitorAction, ShellAction, WindowAction};

#[derive(Debug)]
pub enum RootMsg {
    /// Per-window messages, auto-resize notifications, and close events.
    Window(WindowAction),
    /// Monitor connection, update, disconnect, and window-output tracking events.
    Monitor(MonitorAction),
    /// Async image fetch completions and cache pruning events.
    Image(ImageAction),
    /// Signals a cross-window `SharedStore` change (redraw `Scope::All`).
    StoreChanged,
    /// Explicit Wayland / `iced_exwlshell` action converted via `TryInto<ExWlShellCustomActionWithId>`.
    Shell(ShellAction),
}

impl RootMsg {
    pub fn window_event<M: Send + 'static>(window_id: window::Id, msg: M) -> Self {
        Self::Window(WindowAction::Message {
            window_id,
            msg: ErasedMsg::new(msg),
        })
    }
}
