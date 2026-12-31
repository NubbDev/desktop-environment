use std::time::Duration;

use iced_futures::Subscription;
use iced_futures::futures::stream;
use iced_runtime::Task;

use crate::image_cache::fetch::load_image_bytes;
use crate::{ImageAction, ImageCache, ImageCacheConfig, RootMsg, ShellApp};

pub fn update<Theme, Renderer>(
    shell: &mut ShellApp<Theme, Renderer>,
    event: ImageAction,
) -> Task<RootMsg> {
    let cache = shell.store.get_or_default::<ImageCache>();
    match event {
        ImageAction::Loaded { url, bytes } => {
            cache.insert_bytes(url, bytes);
        }
        ImageAction::Failed { url, error } => {
            tracing::warn!(url = %url, error = %error, "image fetch failed");
            cache.mark_failed(url, error);
        }
        ImageAction::Prune => {
            let (mem, disk) = cache.prune();
            if mem > 0 || disk > 0 {
                tracing::debug!(mem_evicted = mem, disk_evicted = disk, "pruned image cache");
            }
        }
    }
    Task::none()
}

pub fn spawn_fetch(url: String, config: &ImageCacheConfig) -> Task<RootMsg> {
    let disk_dir = config.disk_dir.clone();
    let disk_ttl = config.disk_ttl;
    let url_for_task = url.clone();

    Task::perform(
        async move { load_image_bytes(url_for_task, disk_dir, disk_ttl).await },
        move |result| match result {
            Ok(bytes) => ImageAction::Loaded { url, bytes }.into(),
            Err(error) => ImageAction::Failed { url, error }.into(),
        },
    )
}

pub fn prune_subscription(interval: Duration) -> Subscription<RootMsg> {
    if interval.is_zero() {
        return Subscription::none();
    }
    Subscription::run_with(interval, build_prune_stream)
}

fn build_prune_stream(
    interval: &Duration,
) -> impl iced_futures::futures::Stream<Item = RootMsg> + use<> {
    let period = *interval;
    stream::unfold(None, move |mut ticker: Option<tokio::time::Interval>| async move {
        let interval = ticker.get_or_insert_with(|| {
            let mut t = tokio::time::interval(period);
            t.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            t
        });
        // First tick fires immediately (handy for pruning stale disk files on startup),
        // subsequent ticks fire every `period`.
        interval.tick().await;
        Some((ImageAction::Prune.into(), ticker))
    })
}
