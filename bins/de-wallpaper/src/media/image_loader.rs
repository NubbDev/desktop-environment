use std::path::Path;

use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, Rgba, RgbaImage};

use crate::config::FitMode;
use crate::layout::MonitorCrop;

/// Loads a static image from disk and renders it to the exact `(crop.width, crop.height)` RGBA buffer.
pub(crate) fn load_static_image(
    path: &Path,
    fit: FitMode,
    crop: MonitorCrop,
) -> Result<(u32, u32, Vec<u8>), String> {
    let img = image::open(path).map_err(|err| format!("failed to open {}: {err}", path.display()))?;
    let fitted = fit_and_crop(&img, fit, crop);
    Ok((fitted.width(), fitted.height(), fitted.into_raw()))
}

/// Scales `img` into `(crop.canvas_w, crop.canvas_h)` using `fit` and extracts `(crop.x, crop.y, crop.width, crop.height)`.
pub(crate) fn fit_and_crop(img: &DynamicImage, fit: FitMode, crop: MonitorCrop) -> RgbaImage {
    let canvas_w = crop.canvas_w.max(1);
    let canvas_h = crop.canvas_h.max(1);

    let canvas = match fit {
        FitMode::Cover => img.resize_to_fill(canvas_w, canvas_h, FilterType::Lanczos3).to_rgba8(),
        FitMode::Stretch => img.resize_exact(canvas_w, canvas_h, FilterType::Lanczos3).to_rgba8(),
        FitMode::Contain => {
            let scaled = img.resize(canvas_w, canvas_h, FilterType::Lanczos3).to_rgba8();
            let mut bg = RgbaImage::from_pixel(canvas_w, canvas_h, Rgba([0, 0, 0, 255]));
            let ox = (canvas_w.saturating_sub(scaled.width())) / 2;
            let oy = (canvas_h.saturating_sub(scaled.height())) / 2;
            image::imageops::overlay(&mut bg, &scaled, i64::from(ox), i64::from(oy));
            bg
        }
    };

    if crop.x == 0 && crop.y == 0 && crop.width == canvas_w && crop.height == canvas_h {
        return canvas;
    }

    let x = crop.x.min(canvas.width().saturating_sub(1));
    let y = crop.y.min(canvas.height().saturating_sub(1));
    let w = crop.width.min(canvas.width().saturating_sub(x)).max(1);
    let h = crop.height.min(canvas.height().saturating_sub(y)).max(1);
    canvas.view(x, y, w, h).to_image()
}
