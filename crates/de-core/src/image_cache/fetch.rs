use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Deterministic 64-bit FNV-1a hash of `url` formatted as a 16-char lowercase hex string.
pub fn url_hash_hex(url: &str) -> String {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;

    let mut hash = OFFSET_BASIS;
    for byte in url.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(PRIME);
    }
    format!("{hash:016x}")
}

/// Returns the hashed on-disk cache path for `url` inside `dir`.
pub fn disk_path_for(dir: &Path, url: &str) -> PathBuf {
    dir.join(format!("{}.img", url_hash_hex(url)))
}

/// Loads image bytes with lookup order: local `file://` path -> hashed disk cache -> HTTP(S).
pub async fn load_image_bytes(
    url: String,
    disk_dir: Option<PathBuf>,
    disk_ttl: Duration,
) -> Result<Vec<u8>, String> {
    // 1. Direct local file (`file://...` or absolute path).
    if let Some(local_path) = local_file_path(&url) {
        return tokio::fs::read(&local_path)
            .await
            .map_err(|e| format!("failed to read local image {}: {e}", local_path.display()));
    }

    // 2. Check hashed on-disk cache before touching the network.
    if let Some(dir) = &disk_dir {
        let cached_path = disk_path_for(dir, &url);
        if let Some(bytes) = read_fresh_disk_cache(&cached_path, disk_ttl).await {
            return Ok(bytes);
        }
    }

    // 3. Fetch over HTTP(S).
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("failed to build HTTP client: {e}"))?;

    let response = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("HTTP request failed: {e}"))?;

    if !response.status().is_success() {
        return Err(format!("HTTP status {}", response.status()));
    }

    let bytes = response
        .bytes()
        .await
        .map_err(|e| format!("failed to read HTTP body: {e}"))?
        .to_vec();

    if bytes.is_empty() {
        return Err("empty image response".into());
    }

    // 4. Persist atomically to hashed disk cache (best-effort).
    if let Some(dir) = &disk_dir {
        let target = disk_path_for(dir, &url);
        if let Err(err) = write_disk_cache_atomic(dir, &target, &bytes).await {
            tracing::warn!(url = %url, error = %err, "failed to persist image to disk cache");
        }
    }

    Ok(bytes)
}

/// Removes stale `.img` files from `dir` whose modification time is older than `disk_ttl`.
pub fn prune_disk_dir(dir: &Path, disk_ttl: Duration, now: SystemTime) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };

    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("img") {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let Ok(modified) = meta.modified() else {
            continue;
        };
        let age = now.duration_since(modified).unwrap_or(Duration::ZERO);
        if age > disk_ttl && std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

fn local_file_path(url: &str) -> Option<PathBuf> {
    if let Some(stripped) = url.strip_prefix("file://") {
        return Some(PathBuf::from(stripped));
    }
    if url.starts_with('/') {
        return Some(PathBuf::from(url));
    }
    None
}

async fn read_fresh_disk_cache(path: &Path, disk_ttl: Duration) -> Option<Vec<u8>> {
    let meta = tokio::fs::metadata(path).await.ok()?;
    let modified = meta.modified().ok()?;
    let age = SystemTime::now()
        .duration_since(modified)
        .unwrap_or(Duration::ZERO);
    if age > disk_ttl {
        let _ = tokio::fs::remove_file(path).await;
        return None;
    }

    let bytes = tokio::fs::read(path).await.ok()?;
    if bytes.is_empty() {
        return None;
    }
    Some(bytes)
}

async fn write_disk_cache_atomic(dir: &Path, target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    tokio::fs::create_dir_all(dir).await?;
    let tmp = target.with_extension("img.tmp");
    tokio::fs::write(&tmp, bytes).await?;
    tokio::fs::rename(&tmp, target).await?;
    Ok(())
}
