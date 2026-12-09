//! Linux metadata changes on the selected inode, including links themselves.
use std::{
    fs::{File, OpenOptions, Permissions},
    io,
    os::fd::AsRawFd,
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub(crate) struct Snapshot {
    pub path: PathBuf,
    dev: u64,
    ino: u64,
    pub mode: u32,
    pub symlink: bool,
    pub directory: bool,
    pub owner: u32,
    pub group: u32,
    pub accessed: (i64, i64),
    pub modified: (i64, i64),
}

impl Snapshot {
    pub fn read(path: &Path) -> io::Result<Self> {
        // A trailing slash or "/." forces Linux to follow a directory link
        // even with O_NOFOLLOW. Temporary panels can supply either spelling.
        let path = path.components().as_path();
        let metadata = std::fs::symlink_metadata(path)?;
        Ok(Self {
            path: path.to_owned(),
            dev: metadata.dev(),
            ino: metadata.ino(),
            mode: metadata.mode() & 0o7777,
            symlink: metadata.file_type().is_symlink(),
            directory: metadata.is_dir(),
            owner: metadata.uid(),
            group: metadata.gid(),
            accessed: (metadata.atime(), metadata.atime_nsec()),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
        })
    }

    fn pin(&self) -> io::Result<File> {
        // O_PATH avoids read access requirements and opening FIFOs or devices.
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_PATH | libc::O_NOFOLLOW)
            .open(&self.path)?;
        let meta = file.metadata()?;
        if (meta.dev(), meta.ino(), meta.file_type().is_symlink())
            != (self.dev, self.ino, self.symlink)
        {
            return Err(io::Error::other("item changed while the dialog was open"));
        }
        Ok(file)
    }

    /// Open each child relative to its pinned parent. Apply directory edits after
    /// visiting children so permission changes cannot cut off traversal.
    pub fn apply(&self, changes: &Changes, recursive: bool, errors: &mut Vec<String>) {
        enum Visit {
            Open(PathBuf, Snapshot),
            Children(PathBuf, Snapshot, File, std::fs::ReadDir),
        }
        let mut work = vec![Visit::Open(self.path.clone(), self.clone())];
        let mut ancestors = std::collections::HashSet::new();
        while let Some(visit) = work.pop() {
            let (display, target, file) = match visit {
                Visit::Open(display, target) => {
                    let file = match target.pin() {
                        Ok(file) => file,
                        Err(error) => {
                            errors.push(format!("{}: {error}", display.display()));
                            continue;
                        }
                    };
                    if recursive && target.directory {
                        if ancestors.contains(&(target.dev, target.ino)) {
                            continue;
                        }
                        match std::fs::read_dir(format!("/proc/self/fd/{}", file.as_raw_fd())) {
                            Ok(entries) => {
                                ancestors.insert((target.dev, target.ino));
                                work.push(Visit::Children(display, target, file, entries));
                                continue;
                            }
                            Err(error) => errors.push(format!("{}: {error}", display.display())),
                        }
                    }
                    (display, target, file)
                }
                Visit::Children(display, target, file, mut entries) => {
                    if let Some(entry) = entries.next() {
                        let child = match entry {
                            Ok(entry) => {
                                let path = display.join(entry.file_name());
                                match Self::read(&entry.path()) {
                                    Ok(child) => Some(Visit::Open(path, child)),
                                    Err(error) => {
                                        errors.push(format!("{}: {error}", path.display()));
                                        None
                                    }
                                }
                            }
                            Err(error) => {
                                errors.push(format!("{}: {error}", display.display()));
                                None
                            }
                        };
                        work.push(Visit::Children(display, target, file, entries));
                        work.extend(child);
                        continue;
                    }
                    ancestors.remove(&(target.dev, target.ino));
                    (display, target, file)
                }
            };
            for result in [
                target.apply_owner(&file, changes),
                target.apply_permissions(&file, changes),
                target.apply_times(&file, changes),
            ] {
                if let Err(error) = result {
                    errors.push(format!("{}: {error}", display.display()));
                }
            }
        }
    }

    fn apply_owner(&self, file: &File, changes: &Changes) -> io::Result<()> {
        if changes.owner.is_none() && changes.group.is_none() {
            return Ok(());
        }
        let current = file.metadata()?;
        if changes.owner.unwrap_or(current.uid()) == current.uid()
            && changes.group.unwrap_or(current.gid()) == current.gid()
        {
            return Ok(());
        }
        let result = unsafe {
            libc::fchownat(
                file.as_raw_fd(),
                c"".as_ptr(),
                changes.owner.unwrap_or(u32::MAX),
                changes.group.unwrap_or(u32::MAX),
                libc::AT_EMPTY_PATH | libc::AT_SYMLINK_NOFOLLOW,
            )
        };
        if result == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    fn apply_permissions(&self, file: &File, changes: &Changes) -> io::Result<()> {
        if changes.permissions.is_some() || changes.read_only.is_some() {
            if self.symlink {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "Linux cannot change symbolic link permissions",
                ));
            }
            let old = file.metadata()?.mode() & 0o7777;
            let mut mode = changes.permissions.map_or(old, |rwx| (old & 0o7000) | rwx);
            match changes.read_only {
                Some(true) => mode &= !0o222,
                Some(false) if mode & 0o222 == 0 => mode |= 0o200,
                _ => {}
            }
            if old != mode {
                // chmod through procfs references the pinned inode. fchmod on an O_PATH fd fails.
                std::fs::set_permissions(
                    format!("/proc/self/fd/{}", file.as_raw_fd()),
                    Permissions::from_mode(mode),
                )?;
                if file.metadata()?.mode() & 0o7777 != mode {
                    return Err(io::Error::other(
                        "kernel did not retain the requested permission bits",
                    ));
                }
            }
        }
        Ok(())
    }

    fn apply_times(&self, file: &File, changes: &Changes) -> io::Result<()> {
        if changes.accessed.is_some() || changes.modified.is_some() {
            let times = [changes.accessed, changes.modified].map(|value| match value {
                Some((seconds, nanos)) => libc::timespec {
                    tv_sec: seconds as _,
                    tv_nsec: nanos as _,
                },
                None => libc::timespec {
                    tv_sec: 0,
                    tv_nsec: libc::UTIME_OMIT,
                },
            });
            // AT_EMPTY_PATH uses the fd itself, including when it pins a dangling symlink.
            let result = unsafe {
                libc::utimensat(
                    file.as_raw_fd(),
                    c"".as_ptr(),
                    times.as_ptr(),
                    libc::AT_EMPTY_PATH | libc::AT_SYMLINK_NOFOLLOW,
                )
            };
            if result != 0 {
                let err = io::Error::last_os_error();
                return Err(io::Error::new(
                    err.kind(),
                    format!("updating timestamps: {err}"),
                ));
            }
        }
        Ok(())
    }
}

/// Resolve a numeric ID or an account in the host's name service.
pub(crate) fn account_id(value: &str, group: bool) -> io::Result<u32> {
    if value.bytes().all(|b| b.is_ascii_digit()) {
        return value
            .parse::<u32>()
            .ok()
            .filter(|id| *id != u32::MAX)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "ID must be between 0 and 4294967294",
                )
            });
    }
    let name = std::ffi::CString::new(value)?;
    let mut buffer = vec![0u8; 1024];
    loop {
        // Both _r functions keep their strings in our buffer. Only copy the ID,
        // and only read a record when the function reported a match.
        let (status, id) = unsafe {
            if group {
                let mut entry = std::mem::MaybeUninit::<libc::group>::uninit();
                let mut found = std::ptr::null_mut();
                let status = libc::getgrnam_r(
                    name.as_ptr(),
                    entry.as_mut_ptr(),
                    buffer.as_mut_ptr().cast(),
                    buffer.len(),
                    &mut found,
                );
                (
                    status,
                    (status == 0 && !found.is_null()).then(|| (*found).gr_gid),
                )
            } else {
                let mut entry = std::mem::MaybeUninit::<libc::passwd>::uninit();
                let mut found = std::ptr::null_mut();
                let status = libc::getpwnam_r(
                    name.as_ptr(),
                    entry.as_mut_ptr(),
                    buffer.as_mut_ptr().cast(),
                    buffer.len(),
                    &mut found,
                );
                (
                    status,
                    (status == 0 && !found.is_null()).then(|| (*found).pw_uid),
                )
            }
        };
        match status {
            0 => {
                return id.filter(|id| *id != u32::MAX).ok_or_else(|| {
                    io::Error::new(io::ErrorKind::NotFound, format!("Unknown account {value}"))
                })
            }
            libc::ERANGE => buffer.resize(
                buffer
                    .len()
                    .checked_mul(2)
                    .ok_or_else(|| io::Error::other("Account entry too large"))?,
                0,
            ),
            _ => return Err(io::Error::from_raw_os_error(status)),
        }
    }
}

/// POSIX timestamps cannot encode a leap second. Check the host time_t too,
/// before another edit in the same dialog can modify any selected item.
pub(crate) fn timestamp(seconds: i64, nanos: u32) -> Option<(i64, i64)> {
    (nanos < 1_000_000_000 && libc::time_t::try_from(seconds).is_ok())
        .then_some((seconds, i64::from(nanos)))
}

#[derive(Default)]
pub(crate) struct Changes {
    pub owner: Option<u32>,
    pub group: Option<u32>,
    pub read_only: Option<bool>,
    pub permissions: Option<u32>,
    pub accessed: Option<(i64, i64)>,
    pub modified: Option<(i64, i64)>,
}
