mod shell;

use iced_core::window::Id as WindowId;
use iced_exwlshell::actions::{IcedNewPopupSettings, RegionActionCB};
use iced_exwlshell::reexport::{
    Anchor, KeyboardInteractivity, Layer, LayerSize, Margin, NewLayerShellSettings,
};

use crate::layer::SizingMode;
use crate::message::ShellAction;
use crate::monitor::PerMonitorSpec;
use crate::window::ErasedWindow;

pub use shell::ShellCtx;

/// Commands buffered in [`ShellCtx`] during `boot` or `update` and applied by the runtime.
pub enum WindowCmd<Theme, Renderer> {
    OpenLayer {
        id: WindowId,
        window: Box<dyn ErasedWindow<Theme, Renderer>>,
        settings: NewLayerShellSettings,
        sizing: SizingMode,
    },
    /// Opens an `xdg_popup` anchored to a parent surface.
    OpenPopup {
        id: WindowId,
        window: Box<dyn ErasedWindow<Theme, Renderer>>,
        settings: IcedNewPopupSettings,
        sizing: SizingMode,
    },
    /// Repositions or resizes an already-mapped `xdg_popup`.
    RepositionPopup {
        id: WindowId,
        settings: IcedNewPopupSettings,
    },
    /// Registers a surface factory that spawns on every connected and hot-plugged monitor.
    RegisterPerMonitor(PerMonitorSpec<Theme, Renderer>),
    /// Removes the window entry and emits `ShellAction::RemoveWindow`.
    Close(WindowId),
    /// Emits `ShellAction::RedrawWindow`.
    Redraw(WindowId),
    /// Updates cached `LayerMeta` and emits `ShellAction::LayoutChange`.
    LayoutChange {
        id: WindowId,
        anchor: Anchor,
        size: LayerSize,
    },
    /// Emits `ShellAction::MarginChange`.
    MarginChange {
        id: WindowId,
        margin: Margin,
    },
    /// Emits `ShellAction::LayerChange`.
    LayerChange {
        id: WindowId,
        layer: Layer,
    },
    /// Emits `ShellAction::ExclusiveZoneChange`.
    ExclusiveZoneChange {
        id: WindowId,
        zone_size: i32,
    },
    /// Emits `ShellAction::KeyboardInteractivityChange`.
    KeyboardInteractivityChange {
        id: WindowId,
        interactivity: KeyboardInteractivity,
    },
    /// Emits `ShellAction::SetInputRegion`.
    SetInputRegion {
        id: WindowId,
        callback: RegionActionCB,
    },
    /// Emits any explicit [`ShellAction`] directly.
    Shell(ShellAction),
    /// Requests a deduplicated fetch into [`crate::ImageCache`] (RAM -> disk -> HTTP).
    FetchImage {
        url: String,
    },
    /// Triggers immediate TTL + LRU eviction on [`crate::ImageCache`].
    PruneImages,
    /// Emits `RootMsg::StoreChanged` under `Scope::All`.
    NotifyStoreChanged,
}
