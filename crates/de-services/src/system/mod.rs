mod cpu;
mod gpu;
mod memory;
mod network;

use std::time::Duration;

use tokio::sync::mpsc;

pub use cpu::CpuInfo;
pub use gpu::GpuInfo;
pub use memory::MemoryInfo;
pub use network::NetworkInfo;

use cpu::CpuTracker;
use gpu::GpuProbe;
use network::NetTracker;

const DEFAULT_POLL_INTERVAL: Duration = Duration::from_secs(1);

/// Batched CPU, memory, GPU, and network snapshot suitable for `de_core::SharedStore`.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct SystemState {
    pub cpu: CpuInfo,
    pub memory: MemoryInfo,
    pub gpu: GpuInfo,
    pub network: NetworkInfo,
}

/// Polls Linux `/proc` and `/sys` hardware metrics on a 1-second cadence and emits
/// a single batched [`SystemState`] snapshot per tick.
pub async fn watch(tx: mpsc::UnboundedSender<SystemState>) {
    let (cpu_name, gpu_probe) = tokio::join!(cpu::read_name(), GpuProbe::detect());
    let mut cpu_tracker = CpuTracker::default();
    let mut net_tracker = NetTracker::default();

    let mut ticker = tokio::time::interval(DEFAULT_POLL_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        ticker.tick().await;

        let (cpu_info, mem_info, gpu_info, net_info) = tokio::join!(
            cpu_tracker.poll(&cpu_name),
            memory::poll(),
            gpu_probe.poll(),
            net_tracker.poll(),
        );

        let snapshot = SystemState {
            cpu: cpu_info,
            memory: mem_info,
            gpu: gpu_info,
            network: net_info,
        };

        if tx.send(snapshot).is_err() {
            break;
        }
    }
}

/// Formats a byte count using binary units (`B`, `KB`, `MB`, `GB`, `TB`).
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;

    let value = bytes as f64;
    if value >= TB {
        format!("{:.2} TB", value / TB)
    } else if value >= GB {
        format!("{:.2} GB", value / GB)
    } else if value >= MB {
        format!("{:.2} MB", value / MB)
    } else if value >= KB {
        format!("{:.1} KB", value / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Formats a byte-per-second transfer rate (`B/s`, `KB/s`, `MB/s`, `GB/s`).
pub fn format_rate(bytes_per_sec: u64) -> String {
    format!("{}/s", format_bytes(bytes_per_sec))
}

#[cfg(test)]
mod tests {
    use super::cpu::{parse_cpu_name, parse_proc_stat};
    use super::gpu::parse_lspci_gpu_name;
    use super::memory::parse_meminfo;
    use super::network::parse_net_dev;
    use super::{format_bytes, format_rate};

    #[test]
    fn parses_proc_stat_and_cpuinfo() {
        let stat = "cpu  100 20 30 800 50 0 0 0 0 0\ncpu0 50 10 15 400 25 0 0 0 0 0\n";
        assert_eq!(parse_proc_stat(stat), Some((850, 1000)));

        let info = "processor\t: 0\nmodel name\t: AMD Ryzen 9 7950X 16-Core Processor\n";
        assert_eq!(
            parse_cpu_name(info).as_deref(),
            Some("AMD Ryzen 9 7950X 16-Core Processor")
        );
    }

    #[test]
    fn parses_meminfo() {
        let meminfo = "MemTotal:       32768000 kB\nMemFree:         4000000 kB\nMemAvailable:   16384000 kB\n";
        let parsed = parse_meminfo(meminfo).expect("valid meminfo");
        assert_eq!(parsed.total, 32_768_000 * 1024);
        assert_eq!(parsed.used, 16_384_000 * 1024);
        assert!((parsed.usage - 0.5).abs() < 0.001);
    }

    #[test]
    fn parses_lspci_gpu_name() {
        let lspci = "Slot:\t03:00.0\nClass:\tVGA compatible controller\nVendor:\tAMD\nDevice:\tNavi 31 [Radeon RX 7900 XTX]\n\n";
        assert_eq!(
            parse_lspci_gpu_name(lspci).as_deref(),
            Some("Radeon RX 7900 XTX")
        );
    }

    #[test]
    fn parses_net_dev_skipping_loopback() {
        let dev = "\
Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo: 999999      10    0    0    0     0          0         0   999999      10    0    0    0     0       0          0
 enp5s0: 2048      10    0    0    0     0          0         0     1024      10    0    0    0     0       0          0
 wlan0:   512       2    0    0    0     0          0         0      256       2    0    0    0     0       0          0
";
        let (iface, rx, tx) = parse_net_dev(dev);
        assert_eq!(iface, "enp5s0");
        assert_eq!(rx, 2560);
        assert_eq!(tx, 1280);
    }

    #[test]
    fn formats_bytes_and_rates() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2.0 KB");
        assert_eq!(format_rate(1024 * 1024), "1.00 MB/s");
    }
}
