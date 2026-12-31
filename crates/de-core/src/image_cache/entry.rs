use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use iced_core::image::Handle;

/// Lifecycle state of a cached image URL.
#[derive(Debug, Clone)]
pub enum ImageState {
    Loading,
    Ready(Handle),
    Failed(String),
}

/// Internal entry stored inside [`super::ImageCache`].
#[derive(Debug)]
pub(crate) struct ImageEntry {
    pub(crate) state: ImageState,
    pub(crate) byte_len: usize,
    /// Milliseconds since `ImageCache`'s epoch, updated atomically on `&self` reads.
    last_used_ms: AtomicU64,
}

impl ImageEntry {
    pub(crate) fn loading(now_ms: u64) -> Self {
        Self {
            state: ImageState::Loading,
            byte_len: 0,
            last_used_ms: AtomicU64::new(now_ms),
        }
    }

    pub(crate) fn ready(handle: Handle, byte_len: usize, now_ms: u64) -> Self {
        Self {
            state: ImageState::Ready(handle),
            byte_len,
            last_used_ms: AtomicU64::new(now_ms),
        }
    }

    pub(crate) fn failed(error: String, now_ms: u64) -> Self {
        Self {
            state: ImageState::Failed(error),
            byte_len: 0,
            last_used_ms: AtomicU64::new(now_ms),
        }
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
