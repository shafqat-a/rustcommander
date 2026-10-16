//! Home, config, trash, and environment variables.

use std::path::{Path, PathBuf};

pub fn var(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|s| !s.is_empty())
}

pub fn home() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(p) = var("USERPROFILE") {
            return PathBuf::from(p);
        }
    }
    if let Some(p) = var("HOME") {
        return PathBuf::from(p);
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn user_name() -> String {
    var("USER")
        .or_else(|| var("USERNAME"))
        .unwrap_or_else(|| "user".to_string())
}

pub fn host_name() -> String {
    var("HOSTNAME")
        .or_else(|| var("COMPUTERNAME"))
        .or_else(|| {
            std::fs::read_to_string("/etc/hostname")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| "localhost".to_string())
}

pub fn temp_dir() -> PathBuf {
    std::env::temp_dir()
}

/// Configuration directory. Windows uses `%APPDATA%`, macOS uses Application Support,
/// everywhere else uses `$XDG_CONFIG_HOME` or `~/.config`.
pub fn config_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(appdata) = var("APPDATA") {
            return PathBuf::from(appdata).join("rustcommander");
        }
    }
    #[cfg(target_os = "macos")]
    {
        return home()
            .join("Library")
            .join("Application Support")
            .join("rustcommander");
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        if let Some(xdg) = var("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg).join("rustcommander");
        }
        return home().join(".config").join("rustcommander");
    }
    #[cfg(windows)]
    {
        home().join("rustcommander")
    }
}

pub fn config_file() -> PathBuf {
    config_dir().join("config.json")
}

/// Trash folder. Unix follows the Freedesktop layout. Windows uses a folder under the config dir
/// because the Shell recycle bin is not available without a GUI API.
pub fn trash_dir() -> PathBuf {
    #[cfg(windows)]
    {
        return config_dir().join("trash");
    }
    #[cfg(not(windows))]
    {
        if let Some(xdg) = var("XDG_DATA_HOME") {
            return PathBuf::from(xdg).join("Trash").join("files");
        }
        home()
            .join(".local")
            .join("share")
            .join("Trash")
            .join("files")
    }
}

pub fn ensure_dirs() {
    let _ = std::fs::create_dir_all(config_dir());
}

pub fn current_dir() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn set_current_dir(path: &Path) -> std::io::Result<()> {
    std::env::set_current_dir(path)
}
