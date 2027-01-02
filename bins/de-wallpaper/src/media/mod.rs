mod gif_player;
mod image_loader;
mod video_player;

use std::path::PathBuf;
use std::time::Duration;

use futures_util::stream::{self, Stream};
use iced::Subscription;
use tokio::sync::mpsc;

use crate::config::{FitMode, MediaKind};
use crate::layout::MonitorCrop;

/// Single decoded RGBA8 wallpaper frame ready for GPU upload.
#[derive(Debug, Clone)]
pub(crate) struct FrameData {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Synchronized batch of per-monitor frames delivered together in one update.
#[derive(Debug, Clone)]
pub(crate) struct FrameBatch {
    pub source_key: String,
    pub frames: Vec<(String, FrameData)>,
}

/// Hashable playback specification keying a `Subscription::run_with`.
///
/// Intentionally excludes `WallpaperFilter` so live filter changes update GPU uniforms
/// immediately without restarting `ffmpeg` or re-decoding images.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct PlaybackSpec {
    pub path: PathBuf,
    pub fit: FitMode,
    pub fps: u32,
    pub speed_millis: u32,
    pub targets: Vec<(String, MonitorCrop)>,
    pub paused: bool,
}

impl PlaybackSpec {
    pub(crate) fn speed(&self) -> f32 {
        (self.speed_millis as f32 / 1000.0).clamp(0.1, 4.0)
    }

    pub(crate) fn kind(&self) -> MediaKind {
        MediaKind::from_path(&self.path)
    }

    pub(crate) fn source_key(&self) -> String {
        format!("{}|{:?}", self.path.display(), self.fit)
    }
}

/// Creates a synchronized playback subscription for `spec`.
pub(crate) fn subscription(spec: PlaybackSpec) -> Subscription<FrameBatch> {
    if spec.targets.is_empty() || (spec.paused && spec.kind() != MediaKind::Image) {
        return Subscription::none();
    }
    Subscription::run_with(spec, build_stream)
}

fn build_stream(spec: &PlaybackSpec) -> impl Stream<Item = FrameBatch> + use<> {
    let spec = spec.clone();
    let source_key = spec.source_key();
    let (tx, rx) = mpsc::channel::<FrameBatch>(2);

    tokio::spawn(async move {
        match spec.kind() {
            MediaKind::Image => {
                let path = spec.path.clone();
                let fit = spec.fit;
                let targets = spec.targets.clone();
                let key = source_key.clone();
                let res = tokio::task::spawn_blocking(move || {
                    let mut out = Vec::with_capacity(targets.len());
                    for (name, crop) in targets {
                        let (width, height, pixels) =
                            image_loader::load_static_image(&path, fit, crop)?;
                        out.push((
                            name,
                            FrameData {
                                width,
                                height,
                                pixels,
                            },
                        ));
                    }
                    Ok::<_, String>(FrameBatch {
                        source_key: key,
                        frames: out,
                    })
                })
                .await;

                match res {
                    Ok(Ok(batch)) => {
                        let _ = tx.send(batch).await;
                        std::future::pending::<()>().await;
                    }
                    Ok(Err(err)) => tracing::warn!(error = %err, "failed to load image wallpaper"),
                    Err(err) => tracing::warn!(error = %err, "image loader task panicked"),
                }
            }
            MediaKind::Gif => {
                let path = spec.path.clone();
                let fit = spec.fit;
                let targets = spec.targets.clone();
                let speed = spec.speed();
                let res = tokio::task::spawn_blocking(move || {
                    let mut per_monitor = Vec::with_capacity(targets.len());
                    for (name, crop) in targets {
                        let frames = gif_player::decode_gif(&path, fit, crop)?;
                        per_monitor.push((name, frames));
                    }
                    Ok::<_, String>(per_monitor)
                })
                .await;

                let Ok(Ok(per_monitor)) = res else {
                    tracing::warn!(path = %spec.path.display(), "failed to decode GIF wallpaper");
                    return;
                };
                let frame_count = per_monitor.first().map(|(_, f)| f.len()).unwrap_or(0);
                if frame_count == 0 {
                    return;
                }

                let mut idx = 0usize;
                loop {
                    let raw_delay = per_monitor[0].1[idx].delay;
                    let scaled_ms = ((raw_delay.as_millis() as f32) / speed).round() as u64;
                    let delay = Duration::from_millis(scaled_ms.max(16));

                    let frames = per_monitor
                        .iter()
                        .filter_map(|(name, list)| {
                            let f = list.get(idx)?;
                            Some((
                                name.clone(),
                                FrameData {
                                    width: f.width,
                                    height: f.height,
                                    pixels: f.pixels.clone(),
                                },
                            ))
                        })
                        .collect();

                    if tx
                        .send(FrameBatch {
                            source_key: source_key.clone(),
                            frames,
                        })
                        .await
                        .is_err()
                    {
                        break;
                    }
                    if frame_count == 1 {
                        std::future::pending::<()>().await;
                        break;
                    }
                    tokio::time::sleep(delay).await;
                    idx = (idx + 1) % frame_count;
                }
            }
            MediaKind::Video => {
                let (vtx, mut vrx) = mpsc::channel::<FrameBatch>(2);
                let path = spec.path.clone();
                let fit = spec.fit;
                let fps = spec.fps;
                let speed = spec.speed();
                let targets = spec.targets.clone();
                tokio::spawn(async move {
                    video_player::stream_video(&path, fit, fps, speed, &targets, vtx).await;
                });

                while let Some(mut batch) = vrx.recv().await {
                    batch.source_key = source_key.clone();
                    if tx.send(batch).await.is_err() {
                        break;
                    }
                }
            }
        }
    });

    stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|batch| (batch, rx))
    })
}
