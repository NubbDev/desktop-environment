mod config;
mod gpu;
mod ipc;
mod layout;
mod media;
mod span_group;
mod surface;

use std::path::PathBuf;

use de_core::wayland::{
    Anchor, Extent, KeyboardInteractivity, Layer, LayerSize, NewLayerShellSettings,
};
use de_core::{ShellRunner, SizingMode};
use de_ipc::{
    IpcClient, TransitionKind, TransitionSpec, WallpaperCommand, WallpaperFilter, WallpaperReply,
};
use iced::{Color, Theme};

use config::WallpaperConfig;

fn main() -> Result<(), de_core::wayland::Error> {
    if let Some(cmd) = parse_cli_command() {
        send_ipc_command(cmd);
        return Ok(());
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn,de_wallpaper=debug,de_core=info")),
        )
        .init();

    ShellRunner::<Theme, iced::Renderer>::new("de-wallpaper", |store, ctx| {
        store.insert(WallpaperConfig::load());
        store.insert(surface::WallpaperFrames::default());

        ctx.open_on_all_monitors(|monitor, _store| {
            let name = monitor.name.clone();
            (
                NewLayerShellSettings {
                    size: LayerSize {
                        width: Extent::Fill,
                        height: Extent::Fill,
                    },
                    layer: Layer::Background,
                    anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
                    exclusive_zone: Some(-1),
                    keyboard_interactivity: KeyboardInteractivity::None,
                    namespace: Some(format!("de-wallpaper-{name}")),
                    ..Default::default()
                },
                SizingMode::Fixed,
                surface::build_wallpaper_surface(monitor),
            )
        });
    })
    .theme(|_, _| Some(Theme::Dark))
    .style(|_, _| iced::theme::Style {
        background_color: Color::BLACK,
        text_color: Color::WHITE,
    })
    .run()
}

fn parse_cli_command() -> Option<WallpaperCommand> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let sub = args.first()?.as_str();

    match sub {
        "ping" | "--ping" => Some(WallpaperCommand::Ping),
        "config" => Some(WallpaperCommand::GetConfig),
        "pause" => Some(WallpaperCommand::SetPaused { paused: true }),
        "resume" => Some(WallpaperCommand::SetPaused { paused: false }),
        "reload" => Some(WallpaperCommand::Reload),
        "ungroup" => {
            let name = args.get(1)?.clone();
            Some(WallpaperCommand::RemoveSpanGroup { name })
        }
        "set" => {
            let path = canonical_or_raw(args.get(1)?);
            let f = parse_flags(&args[2..]);
            Some(WallpaperCommand::SetMonitor {
                monitor: f.monitor,
                path,
                fit: f.fit,
                fps: f.fps,
                speed: f.speed,
                filter: f.filter,
                transition: f.transition,
            })
        }
        "span" => {
            let path = canonical_or_raw(args.get(1)?);
            let f = parse_flags(&args[2..]);
            Some(WallpaperCommand::SetSpanGroup {
                name: f.group_name.unwrap_or_else(|| "default".to_string()),
                monitors: f.monitors,
                path,
                fit: f.fit,
                fps: f.fps,
                speed: f.speed,
                filter: f.filter,
                transition: f.transition,
            })
        }
        "filter" => {
            let f = parse_flags(&args[1..]);
            Some(WallpaperCommand::SetFilter {
                target: f.target.or(f.monitor),
                filter: f.filter.unwrap_or_default(),
            })
        }
        "speed" => {
            let speed = args.get(1)?.parse::<f32>().ok()?;
            let f = parse_flags(&args[2..]);
            Some(WallpaperCommand::SetSpeed {
                target: f.target.or(f.monitor),
                speed,
            })
        }
        "transition" => {
            let kind = parse_transition_kind(args.get(1)?)?;
            let f = parse_flags(&args[2..]);
            Some(WallpaperCommand::SetTransition {
                transition: TransitionSpec {
                    kind,
                    duration_ms: f.duration_ms.unwrap_or(500),
                },
            })
        }
        _ => {
            eprintln!(
                "Usage:\n  \
                 de-wallpaper                                                                (start daemon)\n  \
                 de-wallpaper set <path> [--monitor NAME] [--fit cover|contain|stretch] [--fps N] [--speed S] [--transition KIND] [--duration MS]\n  \
                 de-wallpaper span <path> [--name GROUP] [--monitors M1,M2] [--fit ...] [--fps N] [--speed S] [--transition KIND] [--duration MS]\n  \
                 de-wallpaper ungroup <GROUP>\n  \
                 de-wallpaper filter [--target NAME] [--brightness F] [--contrast F] [--saturation F] [--dim F]\n  \
                 de-wallpaper speed <FACTOR> [--target NAME]\n  \
                 de-wallpaper transition <none|fade|slide_left|slide_right|slide_up|slide_down|wipe_left|wipe_right|wipe_up|wipe_down|zoom_in|zoom_out|circle_reveal> [--duration MS]\n  \
                 de-wallpaper pause | resume | reload | config | ping"
            );
            std::process::exit(2);
        }
    }
}

#[derive(Default)]
struct CliFlags {
    monitor: Option<String>,
    target: Option<String>,
    group_name: Option<String>,
    monitors: Vec<String>,
    fit: Option<String>,
    fps: Option<u32>,
    speed: Option<f32>,
    filter: Option<WallpaperFilter>,
    transition: Option<TransitionSpec>,
    duration_ms: Option<u32>,
}

fn parse_flags(args: &[String]) -> CliFlags {
    let mut flags = CliFlags::default();
    let mut filter = WallpaperFilter::default();
    let mut has_filter = false;
    let mut transition_kind: Option<TransitionKind> = None;

    let mut i = 0;
    while i < args.len() {
        let next = args.get(i + 1).map(String::as_str);
        match args[i].as_str() {
            "--monitor" | "-m" => {
                flags.monitor = next.map(str::to_string);
                i += 2;
            }
            "--target" | "-t" => {
                flags.target = next.map(str::to_string);
                i += 2;
            }
            "--name" | "-n" => {
                flags.group_name = next.map(str::to_string);
                i += 2;
            }
            "--monitors" => {
                if let Some(list) = next {
                    flags.monitors = list
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect();
                }
                i += 2;
            }
            "--fit" => {
                flags.fit = next.map(str::to_string);
                i += 2;
            }
            "--fps" => {
                flags.fps = next.and_then(|s| s.parse().ok());
                i += 2;
            }
            "--speed" => {
                flags.speed = next.and_then(|s| s.parse().ok());
                i += 2;
            }
            "--brightness" => {
                if let Some(v) = next.and_then(|s| s.parse().ok()) {
                    filter.brightness = v;
                    has_filter = true;
                }
                i += 2;
            }
            "--contrast" => {
                if let Some(v) = next.and_then(|s| s.parse().ok()) {
                    filter.contrast = v;
                    has_filter = true;
                }
                i += 2;
            }
            "--saturation" => {
                if let Some(v) = next.and_then(|s| s.parse().ok()) {
                    filter.saturation = v;
                    has_filter = true;
                }
                i += 2;
            }
            "--dim" => {
                if let Some(v) = next.and_then(|s| s.parse().ok()) {
                    filter.dim = v;
                    has_filter = true;
                }
                i += 2;
            }
            "--transition" => {
                transition_kind = next.and_then(parse_transition_kind);
                i += 2;
            }
            "--duration" => {
                flags.duration_ms = next.and_then(|s| s.parse().ok());
                i += 2;
            }
            _ => i += 1,
        }
    }

    if has_filter {
        flags.filter = Some(filter);
    }
    if let Some(kind) = transition_kind {
        flags.transition = Some(TransitionSpec {
            kind,
            duration_ms: flags.duration_ms.unwrap_or(500),
        });
    }
    flags
}

fn parse_transition_kind(s: &str) -> Option<TransitionKind> {
    match s.trim().to_lowercase().as_str() {
        "none" | "cut" => Some(TransitionKind::None),
        "fade" => Some(TransitionKind::Fade),
        "slide_left" => Some(TransitionKind::SlideLeft),
        "slide_right" => Some(TransitionKind::SlideRight),
        "slide_up" => Some(TransitionKind::SlideUp),
        "slide_down" => Some(TransitionKind::SlideDown),
        "wipe_left" => Some(TransitionKind::WipeLeft),
        "wipe_right" => Some(TransitionKind::WipeRight),
        "wipe_up" => Some(TransitionKind::WipeUp),
        "wipe_down" => Some(TransitionKind::WipeDown),
        "zoom_in" => Some(TransitionKind::ZoomIn),
        "zoom_out" => Some(TransitionKind::ZoomOut),
        "circle_reveal" | "circle" => Some(TransitionKind::CircleReveal),
        _ => None,
    }
}

fn canonical_or_raw(raw: &str) -> String {
    let p = PathBuf::from(raw);
    std::fs::canonicalize(&p)
        .unwrap_or(p)
        .to_string_lossy()
        .to_string()
}

fn send_ipc_command(cmd: WallpaperCommand) {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        eprintln!("failed to create tokio runtime");
        return;
    };

    rt.block_on(async move {
        match IpcClient::connect_service("wallpaper").await {
            Ok(mut client) => match client.request::<_, WallpaperReply>(&cmd).await {
                Ok(WallpaperReply::Ok | WallpaperReply::Pong) => {}
                Ok(WallpaperReply::Config { json }) => println!("{json}"),
                Ok(WallpaperReply::Error { message }) => eprintln!("de-wallpaper error: {message}"),
                Err(err) => eprintln!("de-wallpaper IPC error: {err}"),
            },
            Err(err) => eprintln!("could not connect to running de-wallpaper: {err}"),
        }
    });
}
