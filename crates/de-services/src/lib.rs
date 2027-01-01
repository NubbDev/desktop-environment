//! Shared background service adapters and state snapshots reusable across `de-shell`,
//! `de-wallpaper`, `de-audio`, and `de-settings`.
//!
//! Keeps compositor-specific IPC (such as [`hyprland`]) and D-Bus services (such as
//! [`spotify`]) cleanly separated from `de-ui` and `de-core`.

pub mod clock;
pub mod hyprland;
pub mod spotify;
pub mod system;
pub mod tray;
pub mod workspace;

pub use clock::ClockState;
pub use spotify::{SpotifyCommand, SpotifyEvent, SpotifyState};
pub use system::{CpuInfo, GpuInfo, MemoryInfo, NetworkInfo, SystemState};
pub use tray::{TrayEvent, TrayIconData, TrayItem, TrayMenuItem, TrayState};
pub use workspace::{WorkspaceEvent, WorkspaceInfo, Workspaces};
