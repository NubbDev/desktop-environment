use tokio::fs;

const STAT_PATH: &str = "/proc/stat";
const FREQ_PATH: &str = "/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq";
const CPU_INFO_PATH: &str = "/proc/cpuinfo";

/// CPU model, utilization (`0.0..=1.0`), and current frequency in MHz.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct CpuInfo {
    pub name: String,
    pub usage: f32,
    pub speed_mhz: f32,
}

impl CpuInfo {
    pub fn speed_formatted(&self) -> String {
        if self.speed_mhz >= 1000.0 {
            format!("{:.2} GHz", self.speed_mhz / 1000.0)
        } else {
            format!("{:.0} MHz", self.speed_mhz)
        }
    }
}

/// Tracks previous `/proc/stat` jiffies between polls.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct CpuTracker {
    prev: Option<(u64, u64)>,
}

impl CpuTracker {
    pub(super) async fn poll(&mut self, name: &str) -> CpuInfo {
        let (usage, speed_mhz) = tokio::join!(self.poll_usage(), poll_speed());
        CpuInfo {
            name: name.to_string(),
            usage,
            speed_mhz,
        }
    }

    async fn poll_usage(&mut self) -> f32 {
        let Ok(text) = fs::read_to_string(STAT_PATH).await else {
            return 0.0;
        };
        let Some((idle, total)) = parse_proc_stat(&text) else {
            return 0.0;
        };

        let usage = match self.prev {
            Some((prev_idle, prev_total)) => {
                let idle_diff = idle.saturating_sub(prev_idle);
                let total_diff = total.saturating_sub(prev_total);
                if total_diff > 0 {
                    (1.0 - (idle_diff as f32 / total_diff as f32)).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            }
            None => 0.0,
        };

        self.prev = Some((idle, total));
        usage
    }
}

/// Reads the CPU model name once from `/proc/cpuinfo`.
pub async fn read_name() -> String {
    let Ok(info) = fs::read_to_string(CPU_INFO_PATH).await else {
        return "Unknown CPU".to_string();
    };
    parse_cpu_name(&info).unwrap_or_else(|| "Unknown CPU".to_string())
}

pub(super) fn parse_cpu_name(cpuinfo: &str) -> Option<String> {
    for line in cpuinfo.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key.trim() == "model name" {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

pub(super) fn parse_proc_stat(stat: &str) -> Option<(u64, u64)> {
    let cpu_line = stat.lines().find(|line| line.starts_with("cpu "))?;
    let mut nums = cpu_line
        .split_whitespace()
        .skip(1)
        .filter_map(|part| part.parse::<u64>().ok());

    let user = nums.next()?;
    let nice = nums.next()?;
    let system = nums.next()?;
    let idle = nums.next()?;
    let iowait = nums.next().unwrap_or(0);
    let rest: u64 = nums.sum();

    let total_idle = idle.saturating_add(iowait);
    let total = user
        .saturating_add(nice)
        .saturating_add(system)
        .saturating_add(total_idle)
        .saturating_add(rest);

    Some((total_idle, total))
}

async fn poll_speed() -> f32 {
    let Ok(text) = fs::read_to_string(FREQ_PATH).await else {
        return 0.0;
    };
    text.trim().parse::<f32>().unwrap_or(0.0) / 1000.0
}
