use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iced_core::image::Handle;
use image::DynamicImage;
use image::imageops::FilterType;

/// Lifecycle state of a cached image URL.
#[derive(Debug, Clone)]
pub enum ImageState {
    Loading,
    Ready(Handle),
    Failed(String),
}

/// Internal entry stored inside [`super::ImageCache`].
pub(crate) struct ImageEntry {
    pub(crate) state: ImageState,
    pub(crate) byte_len: usize,
    decoded: Option<Arc<DynamicImage>>,
    variants: Mutex<HashMap<u32, Handle>>,
    /// Milliseconds since `ImageCache`'s epoch, updated atomically on `&self` reads.
    last_used_ms: AtomicU64,
}

impl fmt::Debug for ImageEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImageEntry")
            .field("state", &self.state)
            .field("byte_len", &self.byte_len)
            .field("has_decoded", &self.decoded.is_some())
            .finish()
    }
}

impl ImageEntry {
    pub(crate) fn loading(now_ms: u64) -> Self {
        Self {
            state: ImageState::Loading,
            byte_len: 0,
            decoded: None,
            variants: Mutex::new(HashMap::new()),
            last_used_ms: AtomicU64::new(now_ms),
        }
    }

    pub(crate) fn ready(
        handle: Handle,
        decoded: Option<Arc<DynamicImage>>,
        byte_len: usize,
        now_ms: u64,
    ) -> Self {
        Self {
            state: ImageState::Ready(handle),
            byte_len,
            decoded,
            variants: Mutex::new(HashMap::new()),
            last_used_ms: AtomicU64::new(now_ms),
        }
    }

    pub(crate) fn failed(error: String, now_ms: u64) -> Self {
        Self {
            state: ImageState::Failed(error),
            byte_len: 0,
            decoded: None,
            variants: Mutex::new(HashMap::new()),
            last_used_ms: AtomicU64::new(now_ms),
        }
    }

    /// Returns a crisp Lanczos3-downscaled RGBA [`Handle`] cached for `max_px`,
    /// or the full-resolution [`Handle`] if the image is already smaller or un-decoded.
    pub(crate) fn handle_for_size(&self, max_px: u32) -> Option<Handle> {
        let ImageState::Ready(full_handle) = &self.state else {
            return None;
        };

        let Some(decoded) = self.decoded.as_ref() else {
            return Some(full_handle.clone());
        };

        let target = max_px.max(1);
        if decoded.width().max(decoded.height()) <= target {
            return Some(full_handle.clone());
        }

        let mut variants = self.variants.lock().expect("image variants lock poisoned");
        if let Some(cached) = variants.get(&target) {
            return Some(cached.clone());
        }

        let resized = decoded.resize(target, target, FilterType::Lanczos3).to_rgba8();
        let handle = Handle::from_rgba(resized.width(), resized.height(), resized.into_raw());
        variants.insert(target, handle.clone());
        Some(handle)
    }

    pub(crate) fn touch(&self, now_ms: u64) {
        self.last_used_ms.store(now_ms, Ordering::Relaxed);
    }

    pub(crate) fn last_used_ms(&self) -> u64 {
        self.last_used_ms.load(Ordering::Relaxed)
    }

    pub(crate) fn elapsed_since_use(&self, epoch: Instant, now: Instant) -> Duration {
        let now_ms = now.saturating_duration_since(epoch).as_millis() as u64;
        Duration::from_millis(now_ms.saturating_sub(self.last_used_ms()))
    }
}
