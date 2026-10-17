//! Time formatting shared by panels, the viewer status line, and the clock.
//! Host clocks differ; callers pass [`std::time::SystemTime`] and stay unaware.

use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Local};

pub fn now() -> SystemTime { SystemTime::now() }

pub fn format_stamp(t: Option<SystemTime>) -> String {
    match to_local(t) {
        Some(dt) => dt.format("%d.%m.%y %H:%M").to_string(),
        None => String::new(),
    }
}

pub fn format_date(t: Option<SystemTime>) -> String {
    match to_local(t) {
        Some(dt) => dt.format("%d.%m.%y").to_string(),
        None => String::new(),
    }
}

pub fn format_clock(t: SystemTime) -> String {
    to_local(Some(t))
        .map(|dt| dt.format("%H:%M:%S").to_string())
        .unwrap_or_default()
}

pub fn epoch_secs(t: Option<SystemTime>) -> u64 {
    t.and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn to_local(t: Option<SystemTime>) -> Option<DateTime<Local>> {
    t.map(DateTime::<Local>::from)
}
