//! Dynamic multi-window Wayland layer-shell runtime built on `iced` 0.14 and
//! `iced_exwlshell` 0.21.4.
//!
//! # Key Concepts
//! - **Per-window isolation:** Each surface defines its own private `State` and `Message` type
//!   via [`build_window()`] / [`WindowBuilder`] and is type-erased into [`ErasedWindow`].
//! - **Cross-window state:** [`SharedStore`] holds shared singletons (including [`Monitors`]
//!   and [`ImageCache`], both seeded automatically). Mutate a store entry and call
//!   [`ShellCtx::mark_store_changed`] to refresh all windows.
//! - **Wayland-first surfaces:** Configure layer surfaces (`open_layer`, `open_layer_on`,
//!   `open_on_all_monitors`, `open_on_monitors`), anchored `xdg_popup`s (`open_popup`,
//!   `open_popup_anchored`), and per-pill click-through / `ext-background-effect-v1` blur
//!   regions ([`pill_region()`], [`hit_region()`]).
//! - **Headless testability:** [`ShellApp`] is generic over `Renderer: iced_core::Renderer`
//!   and runs without a Wayland compositor or GPU.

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
