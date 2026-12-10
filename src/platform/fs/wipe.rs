//! One overwrite block per UI step. The open file and its name must still identify
//! the same regular inode before the job truncates or removes the directory entry.
use std::{
    fs::{File, OpenOptions},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};

#[derive(Clone, Debug)]
pub(crate) struct WipeFile {
    file: Arc<File>,
    len: u64,
    offset: u64,
}
impl WipeFile {
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        let mut options = OpenOptions::new();
        options.write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        }
        #[cfg(target_os = "linux")]
        let file = match options.open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                use std::os::{
                    fd::AsRawFd,
                    unix::fs::{OpenOptionsExt, PermissionsExt},
                };
                let read = OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                    .open(path)?;
                let meta = read.metadata()?;
                if !meta.is_file() || meta.permissions().mode() & 0o222 != 0 {
                    return Err(e);
                }
                let original = meta.permissions();
                read.set_permissions(std::fs::Permissions::from_mode(original.mode() | 0o200))?;
                // Reopen the pinned inode without following its mutable directory name.
                let opened = OpenOptions::new()
                    .write(true)
                    .open(format!("/proc/self/fd/{}", read.as_raw_fd()));
                read.set_permissions(original)?;
                opened?
            }
            Err(e) => return Err(e),
        };
        #[cfg(not(target_os = "linux"))]
        let file = options.open(path)?;
        let meta = file.metadata()?;
        if !meta.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "only regular files can be overwritten",
            ));
        }
        Ok(Self {
            file: Arc::new(file),
            len: meta.len(),
            offset: 0,
        })
    }
    pub(crate) fn percent(&self) -> u64 {
        self.offset
            .saturating_mul(100)
            .checked_div(self.len)
            .unwrap_or(100)
    }
    #[cfg(target_os = "linux")]
    fn data_extent_end(&mut self) -> io::Result<u64> {
        use std::os::fd::AsRawFd;
        if self.offset == self.len {
            return Ok(self.len);
        }
        let fd = self.file.as_raw_fd();
        // Linux returns ENXIO when only holes remain. Filesystems without
        // extent seeking accept the ordinary sequential overwrite path.
        let data = unsafe { libc::lseek(fd, self.offset as libc::off_t, libc::SEEK_DATA) };
        if data < 0 {
            let e = io::Error::last_os_error();
            return match e.raw_os_error() {
                Some(libc::ENXIO) => {
                    self.offset = self.len;
                    Ok(self.len)
                }
                Some(libc::EINVAL | libc::EOPNOTSUPP) => Ok(self.len),
                _ => Err(e),
            };
        }
        self.offset = (data as u64).min(self.len);
        let hole = unsafe { libc::lseek(fd, data, libc::SEEK_HOLE) };
        if hole < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((hole as u64).min(self.len))
    }
    #[cfg(not(target_os = "linux"))]
    fn data_extent_end(&mut self) -> io::Result<u64> {
        Ok(self.len)
    }

    pub(crate) fn step(&mut self, path: &Path, symbol: i64) -> io::Result<bool> {
        let meta = self.file.metadata()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let name = std::fs::symlink_metadata(path)?;
            if (meta.dev(), meta.ino()) != (name.dev(), name.ino()) {
                return Err(io::Error::other("wipe target changed"));
            }
        }
        if meta.len() != self.len {
            return Err(io::Error::other("wipe target size changed"));
        }
        let end = self.data_extent_end()?;
        if self.offset < end {
            let mut buf = [symbol as u8; 65536];
            let n = (end - self.offset).min(buf.len() as u64) as usize;
            #[cfg(unix)]
            if symbol == -1 {
                File::open("/dev/urandom")?.read_exact(&mut buf[..n])?;
            }
            use std::io::{Seek, SeekFrom, Write};
            let mut file = &*self.file;
            file.seek(SeekFrom::Start(self.offset))?;
            file.write_all(&buf[..n])?;
            self.offset += n as u64;
            return Ok(false);
        }
        self.file.sync_data()?;
        self.file.set_len(0)?;
        self.file.sync_all()?;
        Ok(true)
    }
}

pub(crate) fn remove_erased(path: &Path, directory: bool) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let temp: PathBuf = loop {
            let candidate = parent.join(format!(
                ".rc-wipe-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match crate::platform::fs_move::rename_noreplace(path, &candidate) {
                Ok(()) => break candidate,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        };
        let result = if directory {
            std::fs::remove_dir(&temp)
        } else {
            std::fs::remove_file(&temp)
        };
        if let Err(error) = result {
            crate::platform::fs_move::rename_noreplace(&temp, path).map_err(|recover| {
                io::Error::other(format!("{error}; recover {}: {recover}", temp.display()))
            })?;
            return Err(error);
        }
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    {
        if directory {
            std::fs::remove_dir(path)
        } else {
            std::fs::remove_file(path)
        }
    }
}

/// Pin each expanded directory so a rename or a substituted symlink between UI
/// ticks cannot redirect a later unlink into the symlink target.
#[derive(Debug)]
pub(crate) struct Directory {
    #[cfg(target_os = "linux")]
    handle: File,
    #[cfg(not(target_os = "linux"))]
    path: PathBuf,
}
impl Directory {
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::OpenOptionsExt;
            Ok(Self {
                handle: OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
                    .open(path)?,
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(Self { path: path.into() })
        }
    }
    pub(crate) fn path(&self) -> PathBuf {
        #[cfg(target_os = "linux")]
        {
            use std::os::fd::AsRawFd;
            PathBuf::from(format!("/proc/self/fd/{}", self.handle.as_raw_fd()))
        }
        #[cfg(not(target_os = "linux"))]
        {
            self.path.clone()
        }
    }
}
