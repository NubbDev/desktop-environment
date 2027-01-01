use tokio::fs;

use super::format_bytes;

const MEMORY_PATH: &str = "/proc/meminfo";

/// System RAM totals (in bytes) and utilization (`0.0..=1.0`).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct MemoryInfo {
    pub total: u64,
    pub used: u64,
    pub usage: f32,
}

impl MemoryInfo {
    pub fn used_formatted(&self) -> String {
        format_bytes(self.used)
    }

    pub fn total_formatted(&self) -> String {
        format_bytes(self.total)
    }
}

pub(super) async fn poll() -> MemoryInfo {
    let Ok(text) = fs::read_to_string(MEMORY_PATH).await else {
        return MemoryInfo::default();
    };
    parse_meminfo(&text).unwrap_or_default()
}

pub(super) fn parse_meminfo(meminfo: &str) -> Option<MemoryInfo> {
    let mut total_kb = None;
    let mut avail_kb = None;

    for line in meminfo.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kb = rest.split_whitespace().next()?.parse::<u64>().ok();
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail_kb = rest.split_whitespace().next()?.parse::<u64>().ok();
        }

        if total_kb.is_some() && avail_kb.is_some() {
            break;
        }
    }

    let total_kb = total_kb.filter(|&v| v > 0)?;
    let avail_kb = avail_kb.unwrap_or(0).min(total_kb);

    let total = total_kb.saturating_mul(1024);
    let used = total_kb.saturating_sub(avail_kb).saturating_mul(1024);
    let usage = (used as f32 / total as f32).clamp(0.0, 1.0);

    Some(MemoryInfo { total, used, usage })
}
