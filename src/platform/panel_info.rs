//! Host measurements shown by the auxiliary panels.
use std::path::{Path, PathBuf};

pub(crate) fn memory() -> Vec<(&'static str, u64, u64)> {
    let mut metrics = Vec::new();
    if let Ok(data) = std::fs::read_to_string("/proc/meminfo") {
        let value = |key: &str| {
            data.lines()
                .find_map(|l| l.strip_prefix(key))?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()?
                .checked_mul(1024)
        };
        if let (Some(total), Some(committed)) = (value("CommitLimit:"), value("Committed_AS:")) {
            metrics.push(("Commit limit", total, total.saturating_sub(committed)));
        }
        #[cfg(target_os = "linux")]
        if let Some(limit) = address_space_limit() {
            if let Some(used) =
                std::fs::read_to_string("/proc/self/status")
                    .ok()
                    .and_then(|status| {
                        status
                            .lines()
                            .find_map(|line| line.strip_prefix("VmSize:"))?
                            .split_whitespace()
                            .next()?
                            .parse::<u64>()
                            .ok()?
                            .checked_mul(1024)
                    })
            {
                metrics.push(("Address space", limit, limit.saturating_sub(used)));
            }
        }
        if let (Some(total), Some(available)) = (value("MemTotal:"), value("MemAvailable:")) {
            metrics.push(("Physical memory", total, available));
        }
    }
    metrics
}

#[cfg(target_os = "linux")]
fn address_space_limit() -> Option<u64> {
    let mut limits = std::mem::MaybeUninit::<libc::rlimit>::uninit();
    // A successful getrlimit initializes both fields of the supplied structure.
    if unsafe { libc::getrlimit(libc::RLIMIT_AS, limits.as_mut_ptr()) } != 0 {
        return None;
    }
    let max = unsafe { limits.assume_init() }.rlim_cur;
    (max != libc::RLIM_INFINITY).then_some(max as u64)
}

pub(crate) fn access() -> Option<(&'static str, bool)> {
    #[cfg(unix)]
    {
        let (uid, euid) = unsafe { (libc::getuid(), libc::geteuid()) };
        Some((if uid == 0 { "Administrator" } else { "User" }, euid == 0))
    }
    #[cfg(not(unix))]
    None
}

pub(crate) fn volume(path: &Path) -> Option<(PathBuf, String, String)> {
    #[cfg(target_os = "linux")]
    {
        let path = path.canonicalize().ok()?;
        let data = std::fs::read("/proc/self/mountinfo").ok()?;
        data.split(|&b| b == b'\n')
            .filter_map(|line| {
                let mut columns = line.split(|&b| b == b' ');
                let mount = super::fs::decode_mount_path(columns.nth(4)?);
                if !path.starts_with(&mount) {
                    return None;
                }
                columns.find(|field| *field == b"-")?;
                let filesystem = String::from_utf8_lossy(columns.next()?).into_owned();
                let device = super::fs::decode_mount_path(columns.next()?)
                    .display()
                    .to_string();
                Some((mount, filesystem, device))
            })
            .max_by_key(|(p, _, _)| p.components().count())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = path;
        None
    }
}

/// Registered MIME types are the Linux counterpart to the shell file type.
pub(crate) fn file_type(path: &Path) -> Option<&'static str> {
    use std::{collections::HashMap, sync::OnceLock};
    static TYPES: OnceLock<HashMap<String, String>> = OnceLock::new();
    let types = TYPES.get_or_init(|| {
        let mut types = HashMap::new();
        if let Ok(table) = std::fs::read_to_string("/etc/mime.types") {
            for line in table.lines() {
                let mut fields = line.split('#').next().unwrap_or("").split_whitespace();
                if let Some(mime) = fields.next() {
                    for extension in fields {
                        types
                            .entry(extension.to_ascii_lowercase())
                            .or_insert_with(|| mime.to_owned());
                    }
                }
            }
        }
        types
    });
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    name.match_indices('.')
        .find_map(|(split, _)| types.get(&name[split + 1..]).map(String::as_str))
}

pub(crate) fn volume_labels(device: &str, optical: bool) -> Vec<(&'static str, String)> {
    let mut labels = Vec::new();
    let path = Path::new(device);
    if !path.starts_with("/dev") {
        return labels;
    }
    let Ok(target) = path.canonicalize() else {
        return labels;
    };
    for (dir, label) in [("by-label", "Volume label"), ("by-uuid", "Volume UUID")] {
        if let Ok(items) = std::fs::read_dir(Path::new("/dev/disk").join(dir)) {
            if let Some(entry) = items
                .flatten()
                .find(|e| e.path().canonicalize().is_ok_and(|p| p == target))
            {
                labels.push((label, entry.file_name().to_string_lossy().into_owned()));
            }
        }
    }
    if optical {
        if let Some(name) = target.file_name() {
            if let Some(model) = optical_model(&Path::new("/sys/class/block").join(name)) {
                labels.push(("Optical drive", model));
            }
        }
    }
    labels
}

pub(super) fn optical_model(device: &Path) -> Option<String> {
    if std::fs::read_to_string(device.join("device/type"))
        .ok()?
        .trim()
        != "5"
    {
        return None;
    }
    std::fs::read_to_string(device.join("device/model"))
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

pub(crate) fn power_rows() -> Vec<String> {
    power(Path::new("/sys/class/power_supply"))
}

fn power(root: &Path) -> Vec<String> {
    let mut rows = Vec::new();
    let mut online = None;
    let mut batteries = 0;
    let supplies = std::fs::read_dir(root);
    let enumerated = supplies.is_ok();
    for item in supplies.into_iter().flatten().flatten() {
        let path = item.path();
        let read = |field| {
            std::fs::read_to_string(path.join(field))
                .ok()
                .map(|v| v.trim().to_owned())
        };
        let kind = read("type");
        match kind.as_deref() {
            Some("Battery") if read("present").as_deref() != Some("0") => {
                batteries += 1;
                let mut status = read("status").unwrap_or_else(|| "Unknown".into());
                if let Some(capacity) = read("capacity")
                    .and_then(|c| c.parse::<u8>().ok())
                    .filter(|&n| n <= 100)
                {
                    status.push_str(&format!(" ({capacity}%)"));
                }
                rows.push(format!(
                    "Battery: {} {status}",
                    item.file_name().to_string_lossy()
                ));
                let number = |field| read(field)?.parse::<u64>().ok();
                let estimate = |energy, power| {
                    number(energy)?
                        .checked_mul(3600)?
                        .checked_div(number(power)?)
                };
                let discharging = read("status").as_deref() == Some("Discharging");
                let remaining = number("time_to_empty_now").filter(|&s| s != 0).or_else(|| {
                    discharging
                        .then(|| {
                            estimate("energy_now", "power_now")
                                .or_else(|| estimate("charge_now", "current_now"))
                        })
                        .flatten()
                });
                let full = discharging
                    .then(|| {
                        estimate("energy_full", "power_now")
                            .or_else(|| estimate("charge_full", "current_now"))
                    })
                    .flatten();
                for (label, seconds) in [("Time remaining", remaining), ("Full battery life", full)]
                {
                    if let Some(seconds) = seconds {
                        rows.push(format!(
                            "{label}: {}:{:02}:{:02}",
                            seconds / 3600,
                            seconds / 60 % 60,
                            seconds % 60
                        ));
                    }
                }
            }
            Some("Battery") | None => {}
            Some(_) => {
                if let Some(value) = read("online").and_then(|s| s.parse::<u8>().ok()) {
                    online = Some(online.unwrap_or(false) || value != 0);
                }
            }
        }
    }
    if batteries == 0 {
        rows.push(format!(
            "Battery: {}",
            if enumerated {
                "No system battery"
            } else {
                "Unknown"
            }
        ));
    }
    let ac = match online {
        Some(true) => "Online",
        Some(false) => "Offline",
        None => "Unknown",
    };
    rows.insert(0, format!("AC power: {ac}"));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_reports_online_batteries_and_skips_absent_packs() {
        let tmp = crate::platform::fs::TestScratchDir::new();
        for (name, values) in [
            ("AC", vec![("type", "Mains"), ("online", "0")]),
            ("USB", vec![("type", "USB"), ("online", "1")]),
            ("BAT0", vec![("type", "Battery"), ("present", "0")]),
            (
                "BAT1",
                vec![
                    ("type", "Battery"),
                    ("capacity", "64"),
                    ("status", "Discharging"),
                    ("time_to_empty_now", "3660"),
                    ("energy_full", "50000000"),
                    ("power_now", "10000000"),
                ],
            ),
        ] {
            let device = tmp.0.join(name);
            std::fs::create_dir(&device).unwrap();
            for (field, value) in values {
                std::fs::write(device.join(field), value).unwrap();
            }
        }
        assert_eq!(
            power(&tmp.0),
            [
                "AC power: Online",
                "Battery: BAT1 Discharging (64%)",
                "Time remaining: 1:01:00",
                "Full battery life: 5:00:00"
            ]
        );
        assert_eq!(
            power(&tmp.0.join("absent")),
            ["AC power: Unknown", "Battery: Unknown"]
        );
    }
}
