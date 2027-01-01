use std::time::Instant;

use tokio::fs;

use super::{format_bytes, format_rate};

const NET_DEV_PATH: &str = "/proc/net/dev";

/// Live aggregate network throughput and cumulative counters across non-loopback interfaces.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct NetworkInfo {
    pub interface: String,
    pub rx_bytes_per_sec: u64,
    pub tx_bytes_per_sec: u64,
    pub rx_total: u64,
    pub tx_total: u64,
}

impl NetworkInfo {
    pub fn rx_rate_formatted(&self) -> String {
        format_rate(self.rx_bytes_per_sec)
    }

    pub fn tx_rate_formatted(&self) -> String {
        format_rate(self.tx_bytes_per_sec)
    }

    pub fn rx_total_formatted(&self) -> String {
        format_bytes(self.rx_total)
    }

    pub fn tx_total_formatted(&self) -> String {
        format_bytes(self.tx_total)
    }
}

/// Tracks previous `/proc/net/dev` byte counters and timestamp between polls.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct NetTracker {
    prev: Option<(u64, u64, Instant)>,
}

impl NetTracker {
    pub(super) async fn poll(&mut self) -> NetworkInfo {
        let Ok(text) = fs::read_to_string(NET_DEV_PATH).await else {
            return NetworkInfo::default();
        };
        let (interface, rx_total, tx_total) = parse_net_dev(&text);
        let now = Instant::now();

        let (rx_bytes_per_sec, tx_bytes_per_sec) = match self.prev {
            Some((prev_rx, prev_tx, prev_at)) => {
                let elapsed = now.duration_since(prev_at).as_secs_f64();
                if elapsed > 0.05 {
                    let rx_rate = (rx_total.saturating_sub(prev_rx) as f64 / elapsed) as u64;
                    let tx_rate = (tx_total.saturating_sub(prev_tx) as f64 / elapsed) as u64;
                    (rx_rate, tx_rate)
                } else {
                    (0, 0)
                }
            }
            None => (0, 0),
        };

        self.prev = Some((rx_total, tx_total, now));

        NetworkInfo {
            interface,
            rx_bytes_per_sec,
            tx_bytes_per_sec,
            rx_total,
            tx_total,
        }
    }
}

pub(super) fn parse_net_dev(content: &str) -> (String, u64, u64) {
    let mut total_rx = 0u64;
    let mut total_tx = 0u64;
    let mut primary_iface = String::new();
    let mut primary_traffic = 0u64;

    for line in content.lines().skip(2) {
        let Some((iface, stats)) = line.split_once(':') else {
            continue;
        };
        let iface = iface.trim();
        if iface.is_empty() || iface == "lo" {
            continue;
        }

        let mut cols = stats
            .split_whitespace()
            .filter_map(|v| v.parse::<u64>().ok());

        let Some(rx_bytes) = cols.next() else {
            continue;
        };
        // Skip 7 rx fields to reach tx_bytes (column index 8).
        let Some(tx_bytes) = cols.nth(7) else {
            continue;
        };

        total_rx = total_rx.saturating_add(rx_bytes);
        total_tx = total_tx.saturating_add(tx_bytes);

        let traffic = rx_bytes.saturating_add(tx_bytes);
        if traffic >= primary_traffic {
            primary_traffic = traffic;
            primary_iface = iface.to_string();
        }
    }

    if primary_iface.is_empty() {
        primary_iface = "offline".to_string();
    }

    (primary_iface, total_rx, total_tx)
}
