mod services;
mod ui;

use de_core::wayland::{Anchor, KeyboardInteractivity, Layer, LayerSize, NewLayerShellSettings};
use de_core::{MonitorFilter, ShellRunner, SizingMode};
use de_ipc::{IpcClient, ShellCommand, ShellReply};
use de_services::{
    AppCatalog, ClockState, SpotifyState, SystemState, TrayState, Windows, Workspaces,
};
use iced::{Color, Theme};

use ui::launcher::LauncherWindowSlot;

const BAR_EXCLUSIVE_ZONE: i32 = 36;
const BAR_SURFACE_THICKNESS: u32 = 48;
const DOCK_EXCLUSIVE_ZONE: i32 = 54;
const DOCK_SURFACE_HEIGHT: u32 = 66;

fn main() -> Result<(), de_core::wayland::Error> {
    if let Some(cmd) = parse_cli_command() {
        send_ipc_command(cmd);
        return Ok(());
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                tracing_subscriber::EnvFilter::new(
                    "warn,de_shell=debug,de_core=info,de_services=debug",
                )
            }),
        )
        .init();

    let tokens = ui::style::tokens();

    ShellRunner::<Theme, iced::Renderer>::new("de-shell", |store, ctx| {
        store.insert(ClockState::now());
        store.insert(Workspaces::new());
        store.insert(Option::<SpotifyState>::None);
        store.insert(SystemState::default());
        store.insert(TrayState::default());
        store.insert(AppCatalog::load());
        store.insert(Windows::default());
        store.insert(LauncherWindowSlot::default());

        // Top status bar on every connected and hot-plugged monitor.
        ctx.open_on_all_monitors(|monitor, _store| {
            let name = monitor.name.clone();
            (
                NewLayerShellSettings {
                    size: LayerSize::fill_width(BAR_SURFACE_THICKNESS),
                    layer: Layer::Top,
                    anchor: Anchor::Top | Anchor::Left | Anchor::Right,
                    exclusive_zone: Some(BAR_EXCLUSIVE_ZONE),
                    keyboard_interactivity: KeyboardInteractivity::None,
                    namespace: Some(format!("de-shell-bar-{name}")),
                    ..Default::default()
                },
                SizingMode::Fixed,
                ui::bar::build_bar(name),
            )
        });

        // Left workspace & tray sidebar on every connected and hot-plugged monitor.
        ctx.open_on_all_monitors(|monitor, _store| {
            let name = monitor.name.clone();
            (
                NewLayerShellSettings {
                    size: LayerSize::fill_height(BAR_SURFACE_THICKNESS),
                    layer: Layer::Top,
                    anchor: Anchor::Top | Anchor::Left | Anchor::Bottom,
                    exclusive_zone: Some(BAR_EXCLUSIVE_ZONE),
                    keyboard_interactivity: KeyboardInteractivity::None,
                    namespace: Some(format!("de-shell-sidebar-{name}")),
                    ..Default::default()
                },
                SizingMode::Fixed,
                ui::sidebar::build_sidebar(name),
            )
        });

        // Bottom centered Windows-style App Dock on every connected and hot-plugged monitor.
        ctx.open_on_monitors(MonitorFilter::only(["DP-1"]), |monitor, _store| {
            let name = monitor.name.clone();
            (
                NewLayerShellSettings {
                    size: LayerSize::fill_width(DOCK_SURFACE_HEIGHT),
                    layer: Layer::Top,
                    anchor: Anchor::Bottom | Anchor::Left | Anchor::Right,
                    exclusive_zone: Some(DOCK_EXCLUSIVE_ZONE),
                    keyboard_interactivity: KeyboardInteractivity::None,
                    namespace: Some(format!("de-shell-dock-{name}")),
                    ..Default::default()
                },
                SizingMode::Fixed,
                ui::dock::build_dock(),
            )
        });
    })
    .theme(|_, _| Some(Theme::Dark))
    .default_font(ui::style::DEFAULT_FONT)
    .style(move |_, _| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: tokens.palette.text_primary,
    })
    .antialiasing(true)
    .run()
}

fn parse_cli_command() -> Option<ShellCommand> {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("--toggle-launcher") => Some(ShellCommand::ToggleSurface {
            name: "launcher".to_string(),
        }),
        Some("--ping") => Some(ShellCommand::Ping),
        _ => None,
    }
}

fn send_ipc_command(cmd: ShellCommand) {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        eprintln!("failed to create tokio runtime");
        return;
    };

    rt.block_on(async move {
        match IpcClient::connect_service("shell").await {
            Ok(mut client) => match client.request::<_, ShellReply>(&cmd).await {
                Ok(ShellReply::Ok | ShellReply::Pong) => {}
                Ok(ShellReply::Error { message }) => eprintln!("de-shell error: {message}"),
                Err(err) => eprintln!("de-shell IPC error: {err}"),
            },
            Err(err) => eprintln!("could not connect to running de-shell: {err}"),
        }
    });
}
