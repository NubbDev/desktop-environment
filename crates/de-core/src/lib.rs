mod builder;
mod context;
mod image_cache;
mod layer;
mod message;
mod monitor;
mod region;
mod runtime;
mod store;
mod window;

pub use builder::*;
pub use context::*;
pub use image_cache::*;
pub use layer::*;
pub use message::*;
pub use monitor::*;
pub use region::*;
pub use runtime::*;
pub use store::*;
pub use window::*;

/// Re-exported Wayland / `iced_exwlshell` types for configuring layer surfaces and popups.
pub mod wayland {
    pub use iced_exwlshell::actions::{
        ExWlShellCustomAction, ExWlShellCustomActionWithId, IcedNewPopupSettings, RegionActionCB,
    };
    pub use iced_exwlshell::redraw::Scope;
    pub use iced_exwlshell::reexport::{
        Anchor, BlurOption, BlurRegion, Extent, KeyboardInteractivity, Layer, LayerSize, Margin,
        NewLayerShellSettings, OutputOption, PixelSize, PopupAnchor, PopupConstraintAdjustment,
        PopupGravity, PopupPlacement, Position,
    };
    pub use iced_exwlshell::{BlurRegions, Error, InputRegion, InputRegionActions};
}
