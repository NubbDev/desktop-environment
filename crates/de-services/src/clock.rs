use std::time::Duration;

use chrono::{Local, Timelike};
use tokio::sync::mpsc;

/// Local date and time snapshot formatted for shell status bars and lockscreens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClockState {
    pub hour: u32,
    pub minute: u32,
    pub time_12h: String,
    pub date_label: String,
}

impl Default for ClockState {
    fn default() -> Self {
        Self::now()
    }
}

impl ClockState {
    pub fn now() -> Self {
        let now = Local::now();
        let hour = now.hour();
        let minute = now.minute();

        let hour_12 = match hour % 12 {
            0 => 12,
            h => h,
        };
        let suffix = if hour >= 12 { "PM" } else { "AM" };

        Self {
            hour,
            minute,
            time_12h: format!("{hour_12:02}:{minute:02} {suffix}"),
            date_label: now.format("%b %e, %Y").to_string(),
        }
    }
}

/// Emits an immediate [`ClockState`] snapshot and then wakes precisely on each minute boundary.
pub async fn watch(tx: mpsc::UnboundedSender<ClockState>) {
    if tx.send(ClockState::now()).is_err() {
        return;
    }

    loop {
        let now = Local::now();
        let secs_until_next_min = 60u64.saturating_sub(u64::from(now.second()));
        let nanos_past = u64::from(now.nanosecond());
        let wait = Duration::from_secs(secs_until_next_min)
            .saturating_sub(Duration::from_nanos(nanos_past))
            .max(Duration::from_millis(50));

        tokio::time::sleep(wait).await;

        if tx.send(ClockState::now()).is_err() {
            break;
        }
    }
}
