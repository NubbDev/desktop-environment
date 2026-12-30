mod builder;
mod context;
mod layer;
mod message;
mod runtime;
mod store;
mod window;

pub use builder::*;
pub use context::*;
pub use layer::*;
pub use message::*;
pub use runtime::*;
pub use store::*;
pub use window::*;

/// Re-exported Wayland / `iced_exwlshell` types for configuring layer surfaces.
pub mod wayland {
    pub use iced_exwlshell::actions::{
        ExWlShellCustomAction, ExWlShellCustomActionWithId, RegionActionCB,
    };
    pub use iced_exwlshell::redraw::Scope;
    pub use iced_exwlshell::reexport::{
        Anchor, BlurOption, Extent, KeyboardInteractivity, Layer, LayerSize, Margin,
        NewLayerShellSettings, OutputOption,
    };
    pub use iced_exwlshell::{Error, InputRegion};
}
