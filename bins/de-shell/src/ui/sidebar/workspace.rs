use de_core::SharedStore;
use de_services::Workspaces;
use iced::widget::Column;
use iced::{Element, Theme};

use super::indicator::WorkspaceIndicator;
use crate::ui::style::{pill_box, tokens};

/// Renders the vertical workspace pill for `monitor_name`, or `None` if no workspaces are known yet.
pub(crate) fn workspace_pill<'a, M: Clone + 'a>(
    monitor_name: &str,
    store: &'a SharedStore,
    on_switch: impl Fn(i32) -> M + Copy,
) -> Option<Element<'a, M, Theme, iced::Renderer>> {
    let workspaces = store.get::<Workspaces>()?.for_monitor(monitor_name);
    if workspaces.is_empty() {
        return None;
    }

    let t = tokens();
    let mut col = Column::new().spacing(2);
    for ws in workspaces {
        col = col.push(WorkspaceIndicator::new(
            ws.is_active,
            t.palette.surface_elevated,
            t.palette.warning,
            on_switch(ws.id),
        ));
    }

    Some(pill_box(t.palette.warning, col))
}
