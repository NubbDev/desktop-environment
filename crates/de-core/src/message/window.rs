use iced_core::{Size, window};

use super::{ErasedMsg, RootMsg};

/// Per-window runtime events routed under [`RootMsg::Window`].
#[derive(Debug)]
pub enum WindowAction {
    /// Routed to a single window's `ErasedWindow::update` (redraw `Scope::Window(id)`).
    Message(window::Id, ErasedMsg),
    /// Emitted by `de_ui::measure` for `SizingMode::AutoResize` surfaces (`Scope::None`).
    Resized(window::Id, Size<u32>),
    /// Emitted by `iced_runtime::window::close_events()` when a surface closes (`Scope::None`).
    Closed(window::Id),
}

impl From<WindowAction> for RootMsg {
    fn from(action: WindowAction) -> Self {
        RootMsg::Window(action)
    }
}
