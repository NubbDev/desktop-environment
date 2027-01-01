//! Pure, Wayland-free UI primitives, spring motion presets, design tokens, and layout helpers
//! for the desktop environment framework.
//!
//! # Crate Boundaries
//! - Completely independent of `iced_exwlshell`, Wayland, and IPC.
//! - Every widget is generic over `Renderer: iced_core::Renderer` so it can be tested headlessly
//!   via `iced_runtime::UserInterface`.
//! - High-frequency 60–144 Hz micro-interactions ([`Interactive`], [`Reveal`]) store their spring
//!   state inside `Widget::Tree` and emit zero messages per animation frame.
//!
//! # Quick Overview
//! - **Tokens & Styling:** [`Tokens`], [`Palette`], [`Spacing`], [`Radii`], [`Typography`],
//!   [`SurfaceStyle`], [`InteractionState`].
//! - **Motion:** [`snappy()`], [`smooth()`], [`slow()`].
//! - **Widgets:** [`interactive()`], [`reveal()`], [`measure()`], and [`FindBounds`].

pub mod icons;
mod interactive;
mod marquee;
mod measure;
mod motion;
mod progress_bar;
mod reveal;
mod split_text;
mod style;
pub mod tokens;

pub use iced_anim::animated::Mode;
pub use icons::Icon;
pub use interactive::*;
pub use marquee::*;
pub use measure::*;
pub use motion::*;
pub use progress_bar::*;
pub use reveal::*;
pub use split_text::*;
pub use style::*;
pub use tokens::{Palette, Radii, Spacing, Tokens, Typography};
