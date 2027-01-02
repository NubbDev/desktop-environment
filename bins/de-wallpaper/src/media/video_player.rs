use std::path::Path;
use std::process::Stdio;

use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::sync::mpsc;

use crate::config::FitMode;
use crate::layout::MonitorCrop;

use super::{FrameBatch, FrameData};

/// Spawns a single `ffmpeg` process with hardware-accelerated decoding (`-hwaccel auto`),
/// scales to `(canvas_w, canvas_h)`, and slices every decoded frame into all target
/// monitor crops in lockstep so multi-monitor spanned videos never flicker or desync.
pub(crate) async fn stream_video(
    path: &Path,
    fit: FitMode,
    fps: u32,
    speed: f32,
    targets: &[(String, MonitorCrop)],
    tx: mpsc::Sender<FrameBatch>,
) {
    let Some((_, first_crop)) = targets.first() else {
        return;
    };

    let single_exact = targets.len() == 1;
    let (out_w, out_h, filter) = if single_exact {
        (
            first_crop.width.max(1),
            first_crop.height.max(1),
            build_single_filter(fit, fps, speed, *first_crop),
        )
    } else {
        (
            first_crop.canvas_w.max(1),
            first_crop.canvas_h.max(1),
            build_canvas_filter(fit, fps, speed, first_crop.canvas_w, first_crop.canvas_h),
        )
    };

    let frame_bytes = (out_w as usize)
        .saturating_mul(out_h as usize)
        .saturating_mul(4);
    if frame_bytes == 0 {
        return;
    }

    let mut child = match Command::new("ffmpeg")
        .args([
            "-loglevel",
            "error",
            "-hwaccel",
            "auto",
            "-stream_loop",
            "-1",
            "-re",
            "-i",
        ])
        .arg(path)
        .args([
            "-an",
            "-sn",
            "-dn",
            "-sws_flags",
            "fast_bilinear",
            "-vf",
            &filter,
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "pipe:1",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
    {
        Ok(child) => child,
        Err(err) => {
            tracing::warn!(path = %path.display(), error = %err, "failed to spawn ffmpeg for video wallpaper");
            return;
        }
    };

    let Some(mut stdout) = child.stdout.take() else {
        return;
    };

    let mut canvas_buf = vec![0u8; frame_bytes];
    loop {
        if stdout.read_exact(&mut canvas_buf).await.is_err() {
            break;
        }

        let batch = if single_exact {
            FrameBatch {
                source_key: String::new(),
                frames: vec![(
                    targets[0].0.clone(),
                    FrameData {
                        width: out_w,
                        height: out_h,
                        pixels: canvas_buf.clone(),
                    },
                )],
            }
        } else {
            let frames = targets
                .iter()
                .map(|(name, crop)| {
                    let pixels = slice_rgba(&canvas_buf, out_w, out_h, *crop);
                    (
                        name.clone(),
                        FrameData {
                            width: crop.width,
                            height: crop.height,
                            pixels,
                        },
                    )
                })
                .collect();
            FrameBatch {
                source_key: String::new(),
                frames,
            }
        };

        if tx.send(batch).await.is_err() {
            break;
        }
    }
}

/// Extracts `(crop.x, crop.y, crop.width, crop.height)` from a tightly packed RGBA canvas.
pub(crate) fn slice_rgba(canvas: &[u8], canvas_w: u32, canvas_h: u32, crop: MonitorCrop) -> Vec<u8> {
    let w = crop.width.max(1);
    let h = crop.height.max(1);
    let mut out = vec![0u8; (w as usize) * (h as usize) * 4];

    let src_stride = (canvas_w as usize) * 4;
    let dst_stride = (w as usize) * 4;
    let copy_cols = w.min(canvas_w.saturating_sub(crop.x)) as usize * 4;
    let copy_rows = h.min(canvas_h.saturating_sub(crop.y)) as usize;

    for row in 0..copy_rows {
        let src_start = ((crop.y as usize) + row) * src_stride + (crop.x as usize) * 4;
        let dst_start = row * dst_stride;
        if src_start + copy_cols <= canvas.len() && dst_start + copy_cols <= out.len() {
            out[dst_start..dst_start + copy_cols]
                .copy_from_slice(&canvas[src_start..src_start + copy_cols]);
        }
    }

    out
}

fn build_canvas_filter(fit: FitMode, fps: u32, speed: f32, cw: u32, ch: u32) -> String {
    let cw = cw.max(1);
    let ch = ch.max(1);
    let fps = fps.clamp(1, 144);
    let speed = speed.clamp(0.1, 4.0);

    let pts = if (speed - 1.0).abs() > 0.01 {
        format!("setpts=PTS/{speed:.3},")
    } else {
        String::new()
    };

    let base = match fit {
        FitMode::Cover => format!(
            "scale={cw}:{ch}:force_original_aspect_ratio=increase,crop={cw}:{ch}"
        ),
        FitMode::Contain => format!(
            "scale={cw}:{ch}:force_original_aspect_ratio=decrease,pad={cw}:{ch}:(ow-iw)/2:(oh-ih)/2:black"
        ),
        FitMode::Stretch => format!("scale={cw}:{ch}"),
    };

    format!("{pts}{base},fps={fps}")
}

fn build_single_filter(fit: FitMode, fps: u32, speed: f32, crop: MonitorCrop) -> String {
    let base = build_canvas_filter(fit, fps, speed, crop.canvas_w, crop.canvas_h);
    let w = crop.width.max(1);
    let h = crop.height.max(1);
    if crop.x == 0 && crop.y == 0 && w == crop.canvas_w && h == crop.canvas_h {
        base
    } else {
        format!("{base},crop={w}:{h}:{}:{}", crop.x, crop.y)
    }
}
