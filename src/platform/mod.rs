//! Operating-system redirection layer.
//!
//! Everything under [`crate::platform`] is the only code allowed to talk to the
//! host: files, processes, clipboard, environment, drives, and the terminal.
//! The file manager above this module is the same on Windows, Linux, and macOS.
//!
//! Layout follows Far Manager's `platform.*` split (`os::fs`, `os::env`, …).

#[cfg(target_os = "linux")]
pub(crate) mod native_events;
#[cfg(target_os="linux")]
mod native_dialog;
#[cfg(target_os = "linux")]
pub(crate) mod native_screen_info;
#[cfg(target_os = "linux")]
pub mod native_messages;
#[cfg(target_os = "linux")]
pub mod native_plugin;
#[cfg(target_os = "linux")]
pub(crate) mod native_macro;
#[cfg(target_os = "linux")]
mod native_menu;
#[cfg(target_os = "linux")]
pub(crate) mod native_panel;
#[cfg(target_os = "linux")]
mod native_password;
#[cfg(target_os="linux")]
pub(crate) mod native_analysis;
pub mod chrono;
pub mod clipboard;
pub(crate) mod command_list;
pub mod console;
#[cfg(target_os="linux")]
pub(crate) mod hotplug;
pub mod collation;
pub mod env;
pub mod fs;
pub(crate) mod fs_move;
pub(crate) mod transfer_copy;
#[cfg(target_os = "linux")]
pub(crate) mod file_attributes;
#[cfg(target_os = "linux")]
pub(crate) mod plugin_discovery;
pub mod path;
pub(crate) mod panel_info;
pub mod process;
pub mod security;

pub fn init() {
    env::ensure_dirs();
}

/// Windows registered file types. The choice is stored; Linux cannot apply it.
pub fn use_registered_types() -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "registered file types are not available",
    ))
}

/// Reload the process environment from the system. Linux cannot apply it.
pub fn update_environment() -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "environment update is not available",
    ))
}

/// Raise the process with Far's elevation mode bits. Linux cannot apply it.
pub fn elevate(mode: i64) -> std::io::Result<()> {
    let _ = mode;
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "elevation is not available",
    ))
}

/// Far console icon. Linux cannot apply it, and the terminal is left unchanged.
pub fn set_console_icon(index: i64, admin: bool) -> std::io::Result<()> {
    let _ = (index, admin);
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "console icon is not available",
    ))
}

/// Windows OEM plugin loader. The choice is stored; this does not load a plugin.
pub fn apply_oem_plugins() -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "OEM plugins are not available",
    ))
}

/// Detach a virtual disk. Linux cannot do it.
pub fn detach_vhd() -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "virtual disk detach is not available",
    ))
}

/// Remove a SUBST drive. Linux cannot do it.
pub fn remove_subst() -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "SUBST removal is not available",
    ))
}

/// Legacy untargeted removal request. The Linux device menu calls hotplug::remove with a device identity.
pub fn remove_hotplug() -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "hotplug removal is not available",
    ))
}

/// Linux reports system memory in KiB through procfs.
pub fn memory_bytes() -> Option<(u64, u64)> {
    #[cfg(target_os = "linux")]
    {
        let data = std::fs::read_to_string("/proc/meminfo").ok()?;
        let value = |key:&str| data.lines().find_map(|l| l.strip_prefix(key))?.split_whitespace().next()?.parse::<u64>().ok();
        return Some((value("MemAvailable:")?.checked_mul(1024)?, value("MemTotal:")?.checked_mul(1024)?));
    }
    #[cfg(not(target_os = "linux"))]
    None
}

pub fn memory_status() -> Option<String> {
    let (available, total) = memory_bytes()?;
    Some(format!("Memory: {} / {} MiB available", available >> 20, total >> 20))
}

/// Present power supply status, when the kernel exposes the supply interface.
pub fn power_status() -> Option<String> {
    std::path::Path::new("/sys/class/power_supply").is_dir().then(|| panel_info::power_rows().join("\n"))
}

/// Model of the first optical drive reported by the kernel.
pub fn cd_info() -> Option<String> {
    std::fs::read_dir("/sys/class/block").ok()?.flatten().find_map(|entry| panel_info::optical_model(&entry.path()))
}
