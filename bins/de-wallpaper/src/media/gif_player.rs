use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::time::Duration;

use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder, DynamicImage};

use crate::config::FitMode;
use crate::layout::MonitorCrop;

use super::image_loader::fit_and_crop;

/// A single decoded & pre-cropped GIF animation frame with its display duration.
#[derive(Debug, Clone)]
pub(crate) struct GifFrame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub delay: Duration,
}

/// Decodes all frames of an animated GIF, fitting & cropping each frame to `crop`.
pub(crate) fn decode_gif(
    path: &Path,
    fit: FitMode,
    crop: MonitorCrop,
) -> Result<Vec<GifFrame>, String> {
    let file = File::open(path).map_err(|err| format!("failed to open {}: {err}", path.display()))?;
    let decoder = GifDecoder::new(BufReader::new(file))
        .map_err(|err| format!("failed to decode GIF {}: {err}", path.display()))?;

    let raw_frames = decoder
        .into_frames()
        .collect_frames()
        .map_err(|err| format!("failed to collect GIF frames {}: {err}", path.display()))?;

    let mut out = Vec::with_capacity(raw_frames.len());
    for frame in raw_frames {
        let (numer, denom) = frame.delay().numer_denom_ms();
        let ms = if denom > 0 { numer / denom } else { 100 };
        let delay = Duration::from_millis(u64::from(ms.max(20)));

        let img = DynamicImage::ImageRgba8(frame.into_buffer());
        let fitted = fit_and_crop(&img, fit, crop);
        out.push(GifFrame {
            width: fitted.width(),
            height: fitted.height(),
            pixels: fitted.into_raw(),
            delay,
        });
    }

    Ok(out)
}
