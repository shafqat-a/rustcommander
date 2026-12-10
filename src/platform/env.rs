//! Home, config, trash, and environment variables.

use std::path::{Path, PathBuf};

pub(crate) fn is_defined(key: &str) -> bool {
    !key.is_empty() && !key.contains(['=', '\0']) && std::env::var_os(key).is_some()
}

pub fn var(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|s| !s.is_empty())
}

/// Expand Far-style percent-delimited environment variables, leaving unknown names intact.
pub(crate) fn expand_percent(input: &str) -> String {
    let mut rest = input;
    let mut text = String::new();
    while let Some((head, tail)) = rest.split_once('%') {
        text.push_str(head);
        let Some((key, after)) = tail.split_once('%') else {
            text.push('%');
            rest = tail;
            break;
        };
        if let Some(value) = var(key) {
            text.push_str(&value);
        } else {
            text.push('%');
            text.push_str(key);
            text.push('%');
        }
        rest = after;
    }
    text.push_str(rest);
    text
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

/// Far groups virtual/physical host name formats into short, domain and full names.
pub fn panel_host_name(format: i64) -> String {
    let name = host_name();
    let (short,domain)=name.split_once('.').unwrap_or((&name,""));
    match format {
        0|1|4|5=>short.to_owned(),
        2|6 if !domain.is_empty()=>domain.to_owned(),
        _=>name,
    }
}

/// Use the local login when the requested directory-service format is unavailable.
pub fn panel_user_name(format: i64) -> String {
    let login=user_name();
    if format == 3 {
        if let Some(name) = panel_user_description() { return name; }
    }
    login
}

pub(crate) fn panel_user_description() -> Option<String> {
    let login = user_name();
    let passwd = std::fs::read_to_string("/etc/passwd").ok()?;
    passwd.lines().find_map(|line| {
        let mut fields = line.split(':');
        if fields.next()? != login { return None; }
        fields.nth(3)?.split(',').next().filter(|name| !name.is_empty()).map(str::to_owned)
    })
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

pub fn cache_dir() -> PathBuf {
    #[cfg(unix)]
    {
        var("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join(".cache"))
            .join("rustcommander")
    }
    #[cfg(windows)]
    {
        var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(home)
            .join("rustcommander")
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
