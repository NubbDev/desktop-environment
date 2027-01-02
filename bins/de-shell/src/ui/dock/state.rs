use iced::window;

/// Shared hover & popup coordination between the bottom Dock and its anchored PreviewPopup
/// so moving the cursor from a dock icon into the preview popup never dismisses it.
#[derive(Debug, Default)]
pub(crate) struct DockHoverState {
    pub(crate) hovered_dock_key: Option<String>,
    pub(crate) hovered_popup: bool,
    pub(crate) preview_popup_id: Option<window::Id>,
    pub(crate) preview_key: Option<String>,
}

impl DockHoverState {
    pub(crate) fn is_pointer_anywhere(&self) -> bool {
        self.hovered_dock_key.is_some() || self.hovered_popup
    }
}
