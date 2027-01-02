use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use de_core::{ErasedWindow, MonitorInfo, Monitors, SharedStore, build_window};
use de_ipc::WallpaperCommand;
use iced::widget::{container, shader};
use iced::{Color, Length, Subscription, Task, Theme};

use crate::config::{FitMode, ResolvedAssignment, WallpaperConfig, WallpaperSource};
use crate::gpu::WallpaperShader;
use crate::ipc::{self, IpcEnvelope};
use crate::layout::{MonitorCrop, SpanCanvas};
use crate::media::{self, FrameBatch, FrameData, PlaybackSpec};
use crate::span_group::SpanGroup;

/// Per-monitor frame slot holding current frame, previous frame for GPU transitions,
/// and transition start timestamp.
#[derive(Debug, Default)]
pub(crate) struct MonitorFrameSlot {
    pub source_key: String,
    pub curr: Option<(u64, Arc<FrameData>)>,
    pub prev: Option<(u64, Arc<FrameData>)>,
    pub transition_started: Option<Instant>,
}

/// Shared per-monitor rendered frames stored in `SharedStore` so a single spanned
/// decoder updates every monitor's persistent `wgpu::Texture` in lockstep.
#[derive(Debug, Default)]
pub(crate) struct WallpaperFrames {
    pub seq: u64,
    pub by_monitor: HashMap<String, MonitorFrameSlot>,
}

#[derive(Debug, Clone)]
enum SurfaceMsg {
    Ipc { envelope: IpcEnvelope },
    Frames { batch: FrameBatch },
}

/// Builds a `Layer::Background` wallpaper surface for `monitor`.
pub(crate) fn build_wallpaper_surface(
    monitor: &MonitorInfo,
) -> Box<dyn ErasedWindow<Theme, iced::Renderer>> {
    let monitor_name = monitor.name.clone();
    let monitor_size = (monitor.width().max(1), monitor.height().max(1));

    build_window((monitor_name, monitor_size))
        .view(|(monitor_name, _), store| {
            let config = store.get::<WallpaperConfig>();
            let filter = config
                .and_then(|c| c.assignment_for(monitor_name))
                .map(|a| a.source().filter)
                .unwrap_or_default();
            let transition = config.map(|c| c.transition).unwrap_or_default();

            if let Some(slot) = store
                .get::<WallpaperFrames>()
                .and_then(|frames| frames.by_monitor.get(monitor_name))
                && let Some((seq, frame)) = slot.curr.as_ref()
            {
                shader(WallpaperShader::new(
                    monitor_name.clone(),
                    *seq,
                    frame.clone(),
                    slot.prev.clone(),
                    filter,
                    transition,
                    slot.transition_started,
                ))
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
            } else {
                container("")
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(|_: &Theme| container::Style {
                        background: Some(Color::from_rgb(0.157, 0.173, 0.204).into()),
                        ..Default::default()
                    })
                    .into()
            }
        })
        .on_update(|_state, msg, store, ctx| match msg {
            SurfaceMsg::Frames { batch } => {
                let frames = store.get_or_default::<WallpaperFrames>();
                frames.seq = frames.seq.wrapping_add(1).max(1);
                let seq = frames.seq;
                let now = Instant::now();

                for (monitor_name, data) in batch.frames {
                    let slot = frames.by_monitor.entry(monitor_name).or_default();
                    let next_frame = (seq, Arc::new(data));

                    if !slot.source_key.is_empty() && slot.source_key != batch.source_key {
                        slot.prev = slot.curr.take();
                        slot.transition_started = Some(now);
                    }
                    slot.source_key = batch.source_key.clone();
                    slot.curr = Some(next_frame);
                }
                Task::none()
            }
            SurfaceMsg::Ipc { envelope } => {
                if !ipc::claim_event(envelope.seq) {
                    return Task::none();
                }

                apply_command(store.get_or_default::<WallpaperConfig>(), envelope.command);
                if let Err(err) = store.get_or_default::<WallpaperConfig>().save() {
                    tracing::warn!(error = %err, "failed to save wallpaper config");
                }
                ctx.mark_store_changed();
                Task::none()
            }
        })
        .subscription(|(monitor_name, monitor_size), store| {
            let ipc_sub = ipc::subscription().map(|envelope| SurfaceMsg::Ipc { envelope });

            let Some(spec) = resolve_playback_spec(monitor_name, *monitor_size, store) else {
                return ipc_sub;
            };

            let media_sub = media::subscription(spec).map(|batch| SurfaceMsg::Frames { batch });
            Subscription::batch([ipc_sub, media_sub])
        })
        .build()
}

fn resolve_playback_spec(
    monitor_name: &str,
    fallback_size: (u32, u32),
    store: &SharedStore,
) -> Option<PlaybackSpec> {
    let config = store.get::<WallpaperConfig>()?;
    let assignment = config.assignment_for(monitor_name)?;

    match assignment {
        ResolvedAssignment::SpanGroup {
            group_name: _,
            members,
            source,
        } => {
            let monitors = store.get::<Monitors>()?;
            let mut group_monitors: Vec<&MonitorInfo> = monitors
                .iter()
                .filter(|m| members.is_empty() || members.iter().any(|name| name == &m.name))
                .collect();
            group_monitors.sort_by(|a, b| a.name.cmp(&b.name));

            // Only the lexicographically first monitor in this span group runs the single
            // shared decoder / ffmpeg process for the entire group.
            let owner = group_monitors.first()?;
            if owner.name != monitor_name {
                return None;
            }

            let canvas = SpanCanvas::from_monitors(group_monitors.iter().copied())?;
            let targets: Vec<(String, MonitorCrop)> = group_monitors
                .iter()
                .map(|m| {
                    let crop = canvas.crop_for(
                        m.position.0,
                        m.position.1,
                        m.width().max(1),
                        m.height().max(1),
                    );
                    (m.name.clone(), crop)
                })
                .collect();

            Some(PlaybackSpec {
                path: source.path.clone(),
                fit: source.fit,
                fps: source.fps,
                speed_millis: source.speed_millis(),
                targets,
                paused: config.paused,
            })
        }
        ResolvedAssignment::Single { source } => {
            let (w, h) = store
                .get::<Monitors>()
                .and_then(|m| m.by_name(monitor_name))
                .map(|info| (info.width().max(1), info.height().max(1)))
                .unwrap_or(fallback_size);

            let crop = MonitorCrop {
                canvas_w: w,
                canvas_h: h,
                x: 0,
                y: 0,
                width: w,
                height: h,
            };

            Some(PlaybackSpec {
                path: source.path.clone(),
                fit: source.fit,
                fps: source.fps,
                speed_millis: source.speed_millis(),
                targets: vec![(monitor_name.to_string(), crop)],
                paused: config.paused,
            })
        }
    }
}

fn apply_command(config: &mut WallpaperConfig, cmd: WallpaperCommand) {
    match cmd {
        WallpaperCommand::Ping | WallpaperCommand::GetConfig => {}
        WallpaperCommand::SetMonitor {
            monitor,
            path,
            fit,
            fps,
            speed,
            filter,
            transition,
        } => {
            if let Some(t) = transition {
                config.transition = t;
            }
            let fit_mode = fit
                .as_deref()
                .and_then(|s| s.parse::<FitMode>().ok())
                .unwrap_or_default();
            let source = WallpaperSource::new(
                PathBuf::from(path),
                fit_mode,
                fps.unwrap_or(30),
                speed.unwrap_or(1.0),
                filter.unwrap_or_default(),
            );
            config.set_monitor(monitor, source);
        }
        WallpaperCommand::SetSpanGroup {
            name,
            monitors,
            path,
            fit,
            fps,
            speed,
            filter,
            transition,
        } => {
            if let Some(t) = transition {
                config.transition = t;
            }
            let fit_mode = fit
                .as_deref()
                .and_then(|s| s.parse::<FitMode>().ok())
                .unwrap_or_default();
            let source = WallpaperSource::new(
                PathBuf::from(path),
                fit_mode,
                fps.unwrap_or(30),
                speed.unwrap_or(1.0),
                filter.unwrap_or_default(),
            );
            config.set_span_group(SpanGroup {
                name,
                monitors,
                source,
            });
        }
        WallpaperCommand::RemoveSpanGroup { name } => {
            config.remove_span_group(&name);
        }
        WallpaperCommand::SetFilter { target, filter } => {
            config.set_filter(target.as_deref(), filter);
        }
        WallpaperCommand::SetSpeed { target, speed } => {
            config.set_speed(target.as_deref(), speed);
        }
        WallpaperCommand::SetTransition { transition } => {
            config.transition = transition;
        }
        WallpaperCommand::SetPaused { paused } => {
            config.paused = paused;
        }
        WallpaperCommand::Reload => {
            *config = WallpaperConfig::load();
        }
    }
}
