use iced_core::window::Id as WindowId;
use iced_exwlshell::actions::{
    ExWlShellCustomAction, ExWlShellCustomActionWithId, IcedNewMenuSettings, IcedNewPopupSettings,
    IcedXdgWindowSettings, RegionActionCB,
};
use iced_exwlshell::reexport::{
    ActivationTokenSink, Anchor, BlurOption, ForeignHandleSink, ForeignToplevelHandle,
    KeyboardInteractivity, Layer, LayerSize, Margin, NewInputPanelSettings, NewLayerShellSettings,
};

use super::RootMsg;

/// Explicit Wayland / `iced_exwlshell` actions routed under [`RootMsg::Shell`].
#[derive(Debug, Clone)]
pub enum ShellAction {
    LayoutChange {
        id: WindowId,
        anchor: Anchor,
        size: LayerSize,
    },
    SetInputRegion {
        id: WindowId,
        callback: RegionActionCB,
    },
    RequestActivationToken {
        id: WindowId,
        sink: ActivationTokenSink,
    },
    LayerChange {
        id: WindowId,
        layer: Layer,
    },
    MarginChange {
        id: WindowId,
        margin: Margin,
    },
    BlurOptionChange {
        id: WindowId,
        option: BlurOption,
    },
    ExclusiveZoneChange {
        id: WindowId,
        zone_size: i32,
    },
    KeyboardInteractivityChange {
        id: WindowId,
        interactivity: KeyboardInteractivity,
    },
    VirtualKeyboardPressed {
        key: u32,
    },
    NewLayer {
        id: WindowId,
        settings: NewLayerShellSettings,
    },
    NewWindow {
        id: WindowId,
        settings: IcedXdgWindowSettings,
    },
    SetForeignParent {
        id: WindowId,
        parent: Option<ForeignToplevelHandle>,
    },
    ExportToplevel {
        id: WindowId,
        sink: ForeignHandleSink,
    },
    UnexportToplevel {
        id: WindowId,
    },
    NewPopup {
        id: WindowId,
        settings: IcedNewPopupSettings,
    },
    PopupReposition {
        id: WindowId,
        settings: IcedNewPopupSettings,
    },
    NewMenu {
        id: WindowId,
        settings: IcedNewMenuSettings,
    },
    NewInputPanel {
        id: WindowId,
        settings: NewInputPanelSettings,
    },
    RemoveWindow {
        id: WindowId,
    },
    RedrawWindow {
        id: WindowId,
    },
    ForgetLastOutput,
    Lock,
    UnLock,
}

impl From<ShellAction> for RootMsg {
    fn from(action: ShellAction) -> Self {
        RootMsg::Shell(action)
    }
}

impl TryInto<ExWlShellCustomActionWithId> for RootMsg {
    type Error = Self;

    fn try_into(self) -> Result<ExWlShellCustomActionWithId, Self::Error> {
        let Self::Shell(action) = self else {
            return Err(self);
        };

        let (id, custom_action) = match action {
            ShellAction::LayoutChange { id, anchor, size } => (
                Some(id),
                ExWlShellCustomAction::LayoutChange { anchor, size },
            ),
            ShellAction::SetInputRegion { id, callback } => {
                (Some(id), ExWlShellCustomAction::SetInputRegion(callback))
            }
            ShellAction::RequestActivationToken { id, sink } => {
                (Some(id), ExWlShellCustomAction::RequestActivationToken(sink))
            }
            ShellAction::LayerChange { id, layer } => {
                (Some(id), ExWlShellCustomAction::LayerChange(layer))
            }
            ShellAction::MarginChange { id, margin } => {
                (Some(id), ExWlShellCustomAction::MarginChange(margin))
            }
            ShellAction::BlurOptionChange { id, option } => {
                (Some(id), ExWlShellCustomAction::BlurOptionChange(option))
            }
            ShellAction::ExclusiveZoneChange { id, zone_size } => (
                Some(id),
                ExWlShellCustomAction::ExclusiveZoneChange(zone_size),
            ),
            ShellAction::KeyboardInteractivityChange { id, interactivity } => (
                Some(id),
                ExWlShellCustomAction::KeyboardInteractivityChange(interactivity),
            ),
            ShellAction::VirtualKeyboardPressed { key } => {
                (None, ExWlShellCustomAction::VirtualKeyboardPressed { key })
            }
            ShellAction::NewLayer { id, settings } => {
                (None, ExWlShellCustomAction::NewLayerShell { settings, id })
            }
            ShellAction::NewWindow { id, settings } => {
                (None, ExWlShellCustomAction::NewBaseWindow { settings, id })
            }
            ShellAction::SetForeignParent { id, parent } => {
                (Some(id), ExWlShellCustomAction::SetForeignParent(parent))
            }
            ShellAction::ExportToplevel { id, sink } => {
                (Some(id), ExWlShellCustomAction::ExportToplevel(sink))
            }
            ShellAction::UnexportToplevel { id } => {
                (Some(id), ExWlShellCustomAction::UnexportToplevel)
            }
            ShellAction::NewPopup { id, settings } => {
                (None, ExWlShellCustomAction::NewPopUp { settings, id })
            }
            ShellAction::PopupReposition { id, settings } => (
                Some(id),
                ExWlShellCustomAction::PopUpReposition { settings },
            ),
            ShellAction::NewMenu { id, settings } => {
                (None, ExWlShellCustomAction::NewMenu { settings, id })
            }
            ShellAction::NewInputPanel { id, settings } => {
                (None, ExWlShellCustomAction::NewInputPanel { settings, id })
            }
            ShellAction::RemoveWindow { id } => (Some(id), ExWlShellCustomAction::RemoveWindow),
            ShellAction::RedrawWindow { id } => (Some(id), ExWlShellCustomAction::RedrawWindow),
            ShellAction::ForgetLastOutput => (None, ExWlShellCustomAction::ForgetLastOutput),
            ShellAction::Lock => (None, ExWlShellCustomAction::Lock),
            ShellAction::UnLock => (None, ExWlShellCustomAction::UnLock),
        };

        Ok(ExWlShellCustomActionWithId::new(id, custom_action))
    }
}
