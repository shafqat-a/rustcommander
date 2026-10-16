//! File attributes. Windows attribute bits and Unix mode bits share one struct.
//! Backends fill it; the panel prints whatever [`summary`] returns.

use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attributes {
    pub read_only: bool,
    pub hidden: bool,
    pub system: bool,
    pub archive: bool,
    pub directory: bool,
    pub mode: u32,
    pub owner: String,
    pub group: String,
    pub nlink: u64,
}

impl Default for Attributes {
    fn default() -> Self {
        Self {
            read_only: false,
            hidden: false,
            system: false,
            archive: true,
            directory: false,
            mode: 0o644,
            owner: String::new(),
            group: String::new(),
            nlink: 1,
        }
    }
}

impl Attributes {
    pub fn is_executable(&self) -> bool {
        !self.directory && self.mode & 0o111 != 0
    }
}

/// Compact attribute text for the panel. Style follows the host.
pub fn summary(attr: &Attributes) -> String {
    if cfg!(windows) {
        let mut s = String::new();
        s.push(if attr.read_only { 'R' } else { ' ' });
        s.push(if attr.hidden { 'H' } else { ' ' });
        s.push(if attr.system { 'S' } else { ' ' });
        s.push(if attr.archive { 'A' } else { ' ' });
        s
    } else {
        mode_string(attr.mode, attr.directory)
    }
}

pub fn mode_string(mode: u32, directory: bool) -> String {
    let mut s = String::with_capacity(10);
    s.push(if directory { 'd' } else { '-' });
    for shift in [6u32, 3, 0] {
        let bits = (mode >> shift) & 0o7;
        s.push(if bits & 0o4 != 0 { 'r' } else { '-' });
        s.push(if bits & 0o2 != 0 { 'w' } else { '-' });
        s.push(if bits & 0o1 != 0 { 'x' } else { '-' });
    }
    s
}

/// Whether the hidden flag is a real attribute (Windows) or derived from a leading dot.
pub fn hidden_is_attribute() -> bool {
    cfg!(windows)
}

/// Apply the attribute struct. Unix changes mode bits. Windows changes attribute bits.
/// Toggling hidden on Unix renames the file by adding or removing a leading dot.
pub fn apply(path: &Path, attr: &Attributes) -> std::io::Result<()> {
    backend::apply(path, attr)
}

#[cfg(unix)]
mod backend {
    use super::Attributes;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    pub fn apply(path: &Path, attr: &Attributes) -> std::io::Result<()> {
        let mut mode = attr.mode & 0o777;
        if attr.read_only {
            mode &= !0o222;
        }
        if mode == 0 {
            mode = if attr.directory { 0o755 } else { 0o644 };
            if attr.read_only {
                mode &= !0o222;
            }
        }
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))?;
        if attr.hidden != super::name_is_dot_hidden(path) {
            if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                let new_name = if attr.hidden {
                    format!(".{name}")
                } else {
                    name.trim_start_matches('.').to_string()
                };
                if new_name != name && !new_name.is_empty() {
                    if let Some(parent) = path.parent() {
                        std::fs::rename(path, parent.join(new_name))?;
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
mod backend {
    use super::Attributes;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    const READONLY: u32 = 0x1;
    const HIDDEN: u32 = 0x2;
    const SYSTEM: u32 = 0x4;
    const DIRECTORY: u32 = 0x10;
    const ARCHIVE: u32 = 0x20;

    fn wide(path: &Path) -> Vec<u16> {
        OsStr::new(path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    pub fn apply(path: &Path, attr: &Attributes) -> std::io::Result<()> {
        let w = wide(path);
        let current =
            unsafe { windows_sys::Win32::Storage::FileSystem::GetFileAttributesW(w.as_ptr()) };
        if current == u32::MAX {
            return Err(std::io::Error::last_os_error());
        }
        let mut bits = current & DIRECTORY;
        if attr.read_only {
            bits |= READONLY;
        }
        if attr.hidden {
            bits |= HIDDEN;
        }
        if attr.system {
            bits |= SYSTEM;
        }
        if attr.archive {
            bits |= ARCHIVE;
        }
        let ok = unsafe {
            windows_sys::Win32::Storage::FileSystem::SetFileAttributesW(w.as_ptr(), bits)
        };
        if ok == 0 {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(())
        }
    }
}

pub fn name_is_dot_hidden(path: &Path) -> bool {
    path.file_name()
        .and_then(|s| s.to_str())
        .map(|n| n.starts_with('.') && n != "." && n != "..")
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_string_file() {
        assert_eq!(mode_string(0o755, false), "-rwxr-xr-x");
        assert_eq!(mode_string(0o644, true), "drw-r--r--");
    }
}
