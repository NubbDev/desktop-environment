use std::path::PathBuf;
use std::time::Duration;

/// Configuration for [`super::ImageCache`] in-memory and on-disk caching.
#[derive(Debug, Clone)]
pub struct ImageCacheConfig {
    /// Directory for persisted hashed image files (`None` disables disk caching).
    pub disk_dir: Option<PathBuf>,
    /// Evict in-memory images unused for longer than this duration (default: 30 min).
    pub memory_ttl: Duration,
    /// Evict on-disk cached files untouched for longer than this duration (default: 7 days).
    pub disk_ttl: Duration,
    /// Maximum number of ready images kept in RAM/GPU (LRU eviction beyond this cap).
    pub max_entries: usize,
    /// Maximum total encoded byte size kept in RAM (LRU eviction beyond this cap).
    pub max_bytes: usize,
    /// Cooldown before retrying a failed URL fetch (default: 30 s).
    pub failure_cooldown: Duration,
    /// Interval for background periodic cache pruning (default: 5 min).
    pub prune_interval: Duration,
}

impl Default for ImageCacheConfig {
    fn default() -> Self {
        Self {
            disk_dir: default_cache_dir(),
            memory_ttl: Duration::from_secs(30 * 60),
            disk_ttl: Duration::from_secs(7 * 24 * 60 * 60),
            max_entries: 128,
            max_bytes: 64 * 1024 * 1024,
            failure_cooldown: Duration::from_secs(30),
            prune_interval: Duration::from_secs(5 * 60),
        }
    }
}

impl ImageCacheConfig {
    /// In-memory-only configuration (disables disk persistence; handy for tests).
    pub fn memory_only() -> Self {
        Self {
            disk_dir: None,
            ..Self::default()
        }
    }
}

fn default_cache_dir() -> Option<PathBuf> {
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME")
        && !xdg.is_empty()
    {
        return Some(PathBuf::from(xdg).join("de-shell").join("images"));
    }
    let home = std::env::var("HOME").ok()?;
    if home.is_empty() {
        return None;
    }
    Some(
        PathBuf::from(home)
            .join(".cache")
            .join("de-shell")
            .join("images"),
    )
}
