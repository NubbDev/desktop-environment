use std::time::{Duration, Instant, SystemTime};

use de_core::{
    ImageAction, ImageCache, ImageCacheConfig, ImageState, ShellApp, disk_path_for, url_hash_hex,
};
use iced_core::image::Handle;
use iced_core::{Rectangle, Transformation};

#[derive(Default)]
struct DummyRenderer;

impl iced_core::Renderer for DummyRenderer {
    fn start_layer(&mut self, _bounds: Rectangle) {}
    fn end_layer(&mut self) {}
    fn start_transformation(&mut self, _transformation: Transformation) {}
    fn end_transformation(&mut self) {}
    fn fill_quad(&mut self, _quad: iced_core::renderer::Quad, _bg: impl Into<iced_core::Background>) {}
    fn reset(&mut self, _new_bounds: Rectangle) {}
    fn allocate_image(
        &mut self,
        _handle: &Handle,
        _callback: impl FnOnce(Result<iced_core::image::Allocation, iced_core::image::Error>)
        + Send
        + 'static,
    ) {
    }
}

#[test]
fn deduplicates_in_flight_ready_and_failure_cooldown() {
    let mut cfg = ImageCacheConfig::memory_only();
    cfg.failure_cooldown = Duration::from_secs(30);
    let mut cache = ImageCache::new(cfg);

    let url = "https://cdn.example.com/cover.jpg";
    let t0 = Instant::now();

    // First request starts loading; duplicate request while loading is deduplicated.
    assert!(cache.begin_fetch_at(url, t0));
    assert!(!cache.begin_fetch_at(url, t0));
    assert!(matches!(cache.state(url), Some(ImageState::Loading)));

    // Once ready, subsequent fetch requests are deduplicated.
    let handle = cache.insert_bytes_at(url, vec![1, 2, 3, 4], t0);
    assert!(!cache.begin_fetch_at(url, t0));
    assert_eq!(cache.get(url), Some(handle));

    // Failed fetches back off for `failure_cooldown`, then allow retry.
    let broken = "https://cdn.example.com/missing.jpg";
    assert!(cache.begin_fetch_at(broken, t0));
    cache.mark_failed_at(broken, "404", t0);
    assert!(!cache.begin_fetch_at(broken, t0 + Duration::from_secs(10)));
    assert!(cache.begin_fetch_at(broken, t0 + Duration::from_secs(31)));
}

#[test]
fn placeholder_fallback_for_missing_loading_and_failed() {
    let mut cache = ImageCache::new(ImageCacheConfig::memory_only());
    let default_placeholder = cache.placeholder();

    assert_eq!(cache.get_or_placeholder("unknown"), default_placeholder);

    cache.begin_fetch("loading");
    assert_eq!(cache.get_or_placeholder("loading"), default_placeholder);

    cache.mark_failed("offline", "no internet");
    assert_eq!(cache.get_or_placeholder("offline"), default_placeholder);

    let custom = Handle::from_rgba(1, 1, vec![255, 0, 0, 255]);
    cache.set_placeholder(custom.clone());
    assert_eq!(cache.get_or_placeholder("offline"), custom);

    let real = cache.insert_bytes("ready", vec![9, 8, 7]);
    assert_eq!(cache.get_or_placeholder("ready"), real);
}

#[test]
fn prunes_by_ttl_and_enforces_lru_caps() {
    let mut cfg = ImageCacheConfig::memory_only();
    cfg.memory_ttl = Duration::from_secs(60);
    cfg.max_entries = 2;
    cfg.max_bytes = 100;
    let mut cache = ImageCache::new(cfg);

    let t0 = Instant::now();
    cache.insert_bytes_at("a", vec![1; 10], t0);
    cache.insert_bytes_at("b", vec![2; 10], t0 + Duration::from_secs(5));

    // Inserting a 3rd entry exceeds max_entries=2 -> evicts oldest ("a").
    cache.insert_bytes_at("c", vec![3; 10], t0 + Duration::from_secs(10));
    assert!(cache.state("a").is_none());
    assert!(cache.state("b").is_some());
    assert!(cache.state("c").is_some());

    // Prune after memory_ttl evicts stale entries ("b" and "c").
    let (mem_evicted, disk_evicted) =
        cache.prune_at(t0 + Duration::from_secs(120), SystemTime::now());
    assert_eq!(mem_evicted, 2);
    assert_eq!(disk_evicted, 0);
    assert!(cache.is_empty());
}

#[test]
fn disk_hash_is_deterministic_and_disk_prune_removes_stale_files() {
    let url = "https://i.scdn.co/image/ab67616d0000b273";
    assert_eq!(url_hash_hex(url), url_hash_hex(url));
    assert_eq!(url_hash_hex(url).len(), 16);
    assert_ne!(url_hash_hex(url), url_hash_hex("https://other.example/img"));

    let temp_dir = std::env::temp_dir().join(format!("de-core-img-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::fs::create_dir_all(&temp_dir).unwrap();

    let path = disk_path_for(&temp_dir, url);
    std::fs::write(&path, b"fake-png-bytes").unwrap();
    assert!(path.exists());

    let mut cfg = ImageCacheConfig::memory_only();
    cfg.disk_dir = Some(temp_dir.clone());
    cfg.disk_ttl = Duration::from_secs(60);
    let mut cache = ImageCache::new(cfg);

    // Pruning with current time keeps the fresh file.
    let (_, removed_now) = cache.prune_at(Instant::now(), SystemTime::now());
    assert_eq!(removed_now, 0);
    assert!(path.exists());

    // Pruning with wall_now 2 minutes in the future deletes the stale file.
    let (_, removed_later) =
        cache.prune_at(Instant::now(), SystemTime::now() + Duration::from_secs(120));
    assert_eq!(removed_later, 1);
    assert!(!path.exists());

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn shell_app_updates_image_cache_and_deduplicates_fetch_cmds() {
    let (mut app, _) = ShellApp::<(), DummyRenderer>::boot(|store, ctx| {
        store
            .get_mut::<ImageCache>()
            .unwrap()
            .set_config(ImageCacheConfig::memory_only());
        // Two places requesting the same URL during boot only enqueue one fetch.
        ctx.fetch_image("https://example.com/shared.png");
        ctx.fetch_image("https://example.com/shared.png");
    });

    assert!(matches!(
        app.images().state("https://example.com/shared.png"),
        Some(ImageState::Loading)
    ));

    let _ = app.update(
        ImageAction::Loaded {
            url: "https://example.com/shared.png".into(),
            bytes: vec![0x89, b'P', b'N', b'G'],
        }
        .into(),
    );

    assert!(app.images().get("https://example.com/shared.png").is_some());
}
