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

    pub fn apply(&self, changes: &Changes) -> io::Result<()> {
        let file = self.pin()?;
        // A link can accept timestamps even when a requested chmod is unsupported.
        // Run the independent updates and retain both failure descriptions.
        let permissions = self.apply_permissions(&file, changes);
        let times = self.apply_times(&file, changes);
        match (permissions, times) {
            (Err(a), Err(b)) => Err(io::Error::other(format!("{a}; {b}"))),
            (a, b) => a.and(b),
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

/// POSIX timestamps cannot encode a leap second. Check the host time_t too,
/// before another edit in the same dialog can modify any selected item.
pub(crate) fn timestamp(seconds: i64, nanos: u32) -> Option<(i64, i64)> {
    (nanos < 1_000_000_000 && libc::time_t::try_from(seconds).is_ok())
        .then_some((seconds, i64::from(nanos)))
}

#[derive(Default)]
pub(crate) struct Changes {
    pub read_only: Option<bool>,
    pub permissions: Option<u32>,
    pub accessed: Option<(i64, i64)>,
    pub modified: Option<(i64, i64)>,
}
