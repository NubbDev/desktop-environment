mod config;
mod entry;
pub(crate) mod fetch;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Instant, SystemTime};

use iced_core::image::Handle;

pub use config::ImageCacheConfig;
pub use entry::ImageState;
pub use fetch::{disk_path_for, url_hash_hex};

use entry::ImageEntry;

/// Shared deduplicating image cache stored automatically in [`crate::SharedStore`].
///
/// - Deduplicates concurrent and repeated requests for the same URL across all windows.
/// - Checks local `file://` paths and hashed on-disk cache (`$XDG_CACHE_HOME/de-shell/images`)
///   before fetching over HTTP(S).
/// - Evicts stale in-memory entries by TTL + LRU cap, and stale disk files by disk TTL.
/// - Provides a built-in blank fallback [`Handle`] via [`ImageCache::get_or_placeholder`]
///   for loading, missing, or offline states.
///
/// # Example
/// ```rust
/// use de_core::{ImageCache, ImageCacheConfig};
///
/// let mut cache = ImageCache::new(ImageCacheConfig::memory_only());
/// let placeholder = cache.get_or_placeholder("https://example.com/cover.png");
/// assert_eq!(placeholder, cache.placeholder());
///
/// let ready = cache.insert_bytes("https://example.com/cover.png", vec![1, 2, 3]);
/// assert_eq!(cache.get_or_placeholder("https://example.com/cover.png"), ready);
/// ```
#[derive(Debug)]
pub struct ImageCache {
    config: ImageCacheConfig,
    epoch: Instant,
    placeholder: Handle,
    entries: HashMap<String, ImageEntry>,
}

impl Default for ImageCache {
    fn default() -> Self {
        Self::new(ImageCacheConfig::default())
    }
}

impl ImageCache {
    pub fn new(config: ImageCacheConfig) -> Self {
        Self {
            config,
            epoch: Instant::now(),
            placeholder: blank_handle(),
            entries: HashMap::new(),
        }
    }

    pub fn config(&self) -> &ImageCacheConfig {
        &self.config
    }

    pub fn set_config(&mut self, config: ImageCacheConfig) {
        self.config = config;
    }

    /// Returns the fallback [`Handle`] used when an image is loading, missing, or failed.
    pub fn placeholder(&self) -> Handle {
        self.placeholder.clone()
    }

    /// Overrides the default 1×1 transparent placeholder [`Handle`].
    pub fn set_placeholder(&mut self, handle: Handle) {
        self.placeholder = handle;
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns the current [`ImageState`] for `url` without mutating usage timestamps.
    pub fn state(&self, url: &str) -> Option<&ImageState> {
        self.entries.get(url).map(|e| &e.state)
    }

    /// Returns the cached [`Handle`] if ready, bumping `last_used` atomically so actively
    /// rendered images are not evicted by TTL/LRU pruning.
    pub fn get(&self, url: &str) -> Option<Handle> {
        let entry = self.entries.get(url)?;
        if let ImageState::Ready(handle) = &entry.state {
            entry.touch(self.now_ms(Instant::now()));
            Some(handle.clone())
        } else {
            None
        }
    }

    /// Always returns a valid [`Handle`]: the cached image if ready, otherwise the blank
    /// (or custom) placeholder handle.
    pub fn get_or_placeholder(&self, url: &str) -> Handle {
        self.get(url).unwrap_or_else(|| self.placeholder.clone())
    }

    /// Returns a crisp Lanczos3-downscaled RGBA [`Handle`] fitted within `max_px × max_px`
    /// (cached in memory per `(url, max_px)`), avoiding `wgpu` bilinear minification aliasing.
    pub fn get_sized(&self, url: &str, max_px: u32) -> Option<Handle> {
        let entry = self.entries.get(url)?;
        let handle = entry.handle_for_size(max_px)?;
        entry.touch(self.now_ms(Instant::now()));
        Some(handle)
    }

    /// Like [`ImageCache::get_sized`], returning the placeholder handle when not yet ready.
    pub fn get_sized_or_placeholder(&self, url: &str, max_px: u32) -> Handle {
        self.get_sized(url, max_px)
            .unwrap_or_else(|| self.placeholder.clone())
    }

    /// Marks `url` as `Loading` if it is not already `Ready`, `Loading`, or inside its
    /// failure cooldown. Returns `true` if the caller should spawn a fetch task.
    pub fn begin_fetch(&mut self, url: impl Into<String>) -> bool {
        self.begin_fetch_at(url, Instant::now())
    }

    pub fn begin_fetch_at(&mut self, url: impl Into<String>, now: Instant) -> bool {
        let url = url.into();
        let now_ms = self.now_ms(now);

        if let Some(existing) = self.entries.get(&url) {
            match &existing.state {
                ImageState::Ready(_) => {
                    existing.touch(now_ms);
                    return false;
                }
                ImageState::Loading => return false,
                ImageState::Failed(_) => {
                    if existing.elapsed_since_use(self.epoch, now) < self.config.failure_cooldown {
                        return false;
                    }
                }
            }
        }

        self.entries.insert(url, ImageEntry::loading(now_ms));
        true
    }

    /// Stores decoded/encoded image bytes into the cache as `Ready` and enforces LRU caps.
    pub fn insert_bytes(&mut self, url: impl Into<String>, bytes: Vec<u8>) -> Handle {
        self.insert_bytes_at(url, bytes, Instant::now())
    }

    pub fn insert_bytes_at(
        &mut self,
        url: impl Into<String>,
        bytes: Vec<u8>,
        now: Instant,
    ) -> Handle {
        let (handle, decoded, byte_len) = match image::load_from_memory(&bytes) {
            Ok(img) => {
                let rgba = img.to_rgba8();
                let len = rgba.as_raw().len();
                let handle = Handle::from_rgba(rgba.width(), rgba.height(), rgba.into_raw());
                (handle, Some(Arc::new(img)), len)
            }
            Err(_) => {
                let len = bytes.len();
                (Handle::from_bytes(bytes), None, len)
            }
        };

        let now_ms = self.now_ms(now);
        self.entries.insert(
            url.into(),
            ImageEntry::ready(handle.clone(), decoded, byte_len, now_ms),
        );
        self.enforce_lru_caps();
        handle
    }

    /// Records a failed fetch so repeated calls back off for `failure_cooldown`.
    pub fn mark_failed(&mut self, url: impl Into<String>, error: impl Into<String>) {
        self.mark_failed_at(url, error, Instant::now());
    }

    pub fn mark_failed_at(
        &mut self,
        url: impl Into<String>,
        error: impl Into<String>,
        now: Instant,
    ) {
        let now_ms = self.now_ms(now);
        self.entries
            .insert(url.into(), ImageEntry::failed(error.into(), now_ms));
    }

    /// Evicts stale in-memory entries (`> memory_ttl`), enforces LRU caps, and deletes
    /// stale on-disk files (`> disk_ttl`). Returns `(memory_evicted, disk_evicted)`.
    pub fn prune(&mut self) -> (usize, usize) {
        self.prune_at(Instant::now(), SystemTime::now())
    }

    pub fn prune_at(&mut self, now: Instant, wall_now: SystemTime) -> (usize, usize) {
        let before = self.entries.len();
        let ttl = self.config.memory_ttl;
        let cooldown = self.config.failure_cooldown;
        let epoch = self.epoch;

        self.entries.retain(|_, entry| match &entry.state {
            ImageState::Loading => true,
            ImageState::Ready(_) => entry.elapsed_since_use(epoch, now) <= ttl,
            ImageState::Failed(_) => entry.elapsed_since_use(epoch, now) <= cooldown,
        });

        self.enforce_lru_caps();
        let mem_evicted = before.saturating_sub(self.entries.len());

        let disk_evicted = self
            .config
            .disk_dir
            .as_deref()
            .map(|dir| fetch::prune_disk_dir(dir, self.config.disk_ttl, wall_now))
            .unwrap_or(0);

        (mem_evicted, disk_evicted)
    }

    fn enforce_lru_caps(&mut self) {
        let mut ready: Vec<(String, u64, usize)> = self
            .entries
            .iter()
            .filter_map(|(url, entry)| match &entry.state {
                ImageState::Ready(_) => Some((url.clone(), entry.last_used_ms(), entry.byte_len)),
                _ => None,
            })
            .collect();

        let mut total_bytes: usize = ready.iter().map(|(_, _, b)| *b).sum();
        if ready.len() <= self.config.max_entries && total_bytes <= self.config.max_bytes {
            return;
        }

        // Oldest last_used first.
        ready.sort_by_key(|(_, last_used, _)| *last_used);

        let mut remaining = ready.len();
        for (url, _, bytes) in ready {
            if remaining <= self.config.max_entries && total_bytes <= self.config.max_bytes {
                break;
            }
            self.entries.remove(&url);
            remaining -= 1;
            total_bytes = total_bytes.saturating_sub(bytes);
        }
    }

    fn now_ms(&self, now: Instant) -> u64 {
        now.saturating_duration_since(self.epoch).as_millis() as u64
    }
}

fn blank_handle() -> Handle {
    Handle::from_rgba(1, 1, vec![0, 0, 0, 0])
}
