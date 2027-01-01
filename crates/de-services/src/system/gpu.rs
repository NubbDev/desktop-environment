use std::path::{Path, PathBuf};

use tokio::fs;
use tokio::process::Command;

use super::format_bytes;

const DRM_ROOT: &str = "/sys/class/drm";

/// GPU model, VRAM totals (in bytes), and busy utilization (`0..=100`).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct GpuInfo {
    pub name: String,
    pub vram_total: u64,
    pub vram_used: u64,
    pub usage: u8,
}

impl GpuInfo {
    pub fn vram_used_formatted(&self) -> String {
        format_bytes(self.vram_used)
    }

    pub fn vram_total_formatted(&self) -> String {
        format_bytes(self.vram_total)
    }

    pub fn vram_ratio(&self) -> f32 {
        if self.vram_total == 0 {
            return 0.0;
        }
        (self.vram_used as f32 / self.vram_total as f32).clamp(0.0, 1.0)
    }
}

/// Auto-detected DRM sysfs device paths cached once at startup.
#[derive(Debug, Clone)]
pub(super) struct GpuProbe {
    name: String,
    device_dir: Option<PathBuf>,
}

impl GpuProbe {
    pub(super) async fn detect() -> Self {
        let (name, device_dir) = tokio::join!(read_name(), find_drm_device());
        Self { name, device_dir }
    }

    pub(super) async fn poll(&self) -> GpuInfo {
        let Some(dir) = self.device_dir.as_deref() else {
            return GpuInfo {
                name: self.name.clone(),
                ..Default::default()
            };
        };

        let (vram_used, vram_total, usage) = tokio::join!(
            read_u64(dir.join("mem_info_vram_used")),
            read_u64(dir.join("mem_info_vram_total")),
            read_u8(dir.join("gpu_busy_percent")),
        );

        GpuInfo {
            name: self.name.clone(),
            vram_total,
            vram_used,
            usage: usage.min(100),
        }
    }
}

async fn find_drm_device() -> Option<PathBuf> {
    let mut entries = fs::read_dir(DRM_ROOT).await.ok()?;
    let mut candidates = Vec::new();

    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if let Some(rest) = name_str.strip_prefix("card")
            && !rest.is_empty()
            && rest.bytes().all(|b| b.is_ascii_digit())
        {
            candidates.push((rest.parse::<u32>().unwrap_or(u32::MAX), entry.path().join("device")));
        }
    }

    // Prefer dedicated/higher-metric cards with gpu_busy_percent exposed.
    candidates.sort_by_key(|(idx, _)| *idx);
    for (_, device_dir) in candidates {
        if fs::try_exists(device_dir.join("gpu_busy_percent"))
            .await
            .unwrap_or(false)
        {
            return Some(device_dir);
        }
    }
    None
}

async fn read_name() -> String {
    let Ok(output) = Command::new("lspci").arg("-vmm").output().await else {
        return "Unknown GPU".to_string();
    };
    let text = String::from_utf8_lossy(&output.stdout);
    parse_lspci_gpu_name(&text).unwrap_or_else(|| "Unknown GPU".to_string())
}

pub(super) fn parse_lspci_gpu_name(lspci_vmm: &str) -> Option<String> {
    for block in lspci_vmm.split("\n\n") {
        let is_gpu = block.lines().any(|line| {
            line.starts_with("Class:")
                && (line.contains("VGA compatible controller") || line.contains("3D controller"))
        });
        if !is_gpu {
            continue;
        }
        if let Some(device_line) = block.lines().find(|line| line.starts_with("Device:")) {
            let value = device_line.split_once(':')?.1.trim();
            if let Some(bracketed) = extract_last_brackets(value) {
                return Some(bracketed.to_string());
            }
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn extract_last_brackets(s: &str) -> Option<&str> {
    let end = s.rfind(']')?;
    let start = s[..end].rfind('[')?;
    let inner = s[start + 1..end].trim();
    (!inner.is_empty()).then_some(inner)
}

async fn read_u64(path: impl AsRef<Path>) -> u64 {
    fs::read_to_string(path)
        .await
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0)
}

async fn read_u8(path: impl AsRef<Path>) -> u8 {
    fs::read_to_string(path)
        .await
        .ok()
        .and_then(|s| s.trim().parse::<u8>().ok())
        .unwrap_or(0)
}
