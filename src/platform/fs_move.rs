//! Host move primitives used by panel transfer jobs.
use super::fs::{self, RenameOutcome};
use std::io;
use std::path::{Path, PathBuf};

pub(crate) fn resolve_transfer_destination(path: &Path) -> io::Result<PathBuf> {
    match std::fs::canonicalize(path) {
        Ok(p) => Ok(p),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let name = path.file_name().ok_or(e)?;
            Ok(resolve_transfer_destination(path.parent().unwrap())?.join(name))
        }
        Err(e) => Err(e),
    }
}

pub(crate) fn replaces_source_or_link_target(src: &Path, dst: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let Ok(destination) = std::fs::symlink_metadata(dst) else {
            return false;
        };
        let mut current = src.to_owned();
        let mut visited = std::collections::HashSet::new();
        while let Ok(entry) = std::fs::symlink_metadata(&current) {
            let id = (entry.dev(), entry.ino());
            if id == (destination.dev(), destination.ino()) {
                return true;
            }
            if !entry.is_symlink() || !visited.insert(id) {
                break;
            }
            let Ok(target) = std::fs::read_link(&current) else {
                break;
            };
            current = current
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(target);
        }
        false
    }
    #[cfg(not(unix))]
    {
        std::fs::canonicalize(src)
            .ok()
            .is_some_and(|p| std::fs::canonicalize(dst).ok() == Some(p))
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn rename_noreplace(src: &Path, dst: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let a = CString::new(src.as_os_str().as_bytes())?;
    let b = CString::new(dst.as_os_str().as_bytes())?;
    // Both C strings live across the call. NOREPLACE protects a competing creator.
    if unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            a.as_ptr(),
            libc::AT_FDCWD,
            b.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    } == 0
    {
        return Ok(());
    }
    Err(io::Error::last_os_error())
}

pub(crate) fn rename_new(src: &Path, dst: &Path) -> io::Result<RenameOutcome> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)?;
    }
    #[cfg(target_os = "linux")]
    {
        let Err(err) = rename_noreplace(src, dst) else {
            return Ok(RenameOutcome::Moved);
        };
        if err.kind() == io::ErrorKind::CrossesDevices {
            return Ok(RenameOutcome::CrossDevice);
        }
        Err(err)
    }
    #[cfg(not(target_os = "linux"))]
    {
        if fs::exists(dst) {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        fs::rename(src, dst)
    }
}

#[derive(Debug)]
pub(crate) struct Stage(PathBuf);

impl Stage {
    pub(crate) fn new(parent: &Path) -> io::Result<Self> {
        std::fs::create_dir_all(parent)?;
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        loop {
            let counter = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = parent.join(format!(".rc-move-{}-{counter}", std::process::id()));
            let mut options = std::fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                options.mode(0o700);
            }
            match options.create(&dir) {
                Ok(()) => return Ok(Self(dir)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
    }
    pub(crate) fn entry(&self) -> PathBuf {
        self.0.join("entry")
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.entry());
        let _ = std::fs::remove_dir(&self.0);
    }
}

pub(crate) fn transfer_file_entry(
    src: &Path,
    dst: &Path,
    follow: bool,
    overwrite: bool,
    remove_source: bool,
) -> io::Result<u64> {
    let source = Source::capture(src)?;
    let link = source.original.is_symlink();
    if remove_source && !(link && follow) {
        let result = if overwrite {
            fs::rename(src, dst)?
        } else {
            rename_new(src, dst)?
        };
        if result == RenameOutcome::Moved {
            return Ok(0);
        }
    }
    let parent = dst.parent().ok_or(io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(parent)?;
    // Stage on the destination filesystem. A failed copy leaves an existing
    // destination (including a symbolic link) and its referent untouched.
    let stage = Stage::new(parent)?;
    let temp = stage.entry();
    let copied = (|| {
        let bytes = if link && !follow {
            let target = std::fs::read_link(src)?;
            fs::symlink(&target, &temp, fs::is_dir(src))?;
            #[cfg(target_os = "linux")]
            preserve_link_metadata(src, &temp, &source.original)?;
            0
        } else {
            let before = std::fs::metadata(src)?;
            let bytes = fs::copy_file(src, &temp, fs::CopyFlag::FailIfExists, None)?;
            preserve_metadata(src, &temp, &before)?;
            bytes
        };
        source.check(true)?;
        if overwrite {
            std::fs::rename(&temp, dst)?;
        } else {
            rename_new(&temp, dst)?;
        }
        if remove_source {
            source.remove_file()?;
        }
        Ok(bytes)
    })();
    copied
}

#[derive(Clone, Debug)]
pub(crate) struct Source {
    follow: bool,
    path: PathBuf,
    original: std::fs::Metadata,
}
impl Source {
    pub(crate) fn remove_file(&self) -> io::Result<()> {
        self.check(true)?;
        std::fs::remove_file(&self.path)
    }

    pub(crate) fn capture(path: &Path) -> io::Result<Self> {
        Ok(Self {
            path: path.into(),
            original: std::fs::symlink_metadata(path)?,
            follow: false,
        })
    }
    pub(crate) fn capture_followed(path: &Path) -> io::Result<Self> {
        Ok(Self {
            path: path.into(),
            original: std::fs::metadata(path)?,
            follow: true,
        })
    }
    pub(crate) fn check(&self, contents: bool) -> io::Result<()> {
        let now = if self.follow {
            std::fs::metadata(&self.path)?
        } else {
            std::fs::symlink_metadata(&self.path)?
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let old = &self.original;
            if (old.dev(), old.ino(), old.mode(), old.uid(), old.gid())
                != (now.dev(), now.ino(), now.mode(), now.uid(), now.gid())
                || contents
                    && (
                        old.size(),
                        old.mtime(),
                        old.mtime_nsec(),
                        old.ctime(),
                        old.ctime_nsec(),
                    ) != (
                        now.size(),
                        now.mtime(),
                        now.mtime_nsec(),
                        now.ctime(),
                        now.ctime_nsec(),
                    )
            {
                return Err(io::Error::other(format!(
                    "source changed during move: {}",
                    self.path.display()
                )));
            }
        }
        #[cfg(not(unix))]
        if self.original.file_type() != now.file_type()
            || contents && self.original.modified()? != now.modified()?
        {
            return Err(io::Error::other("source changed during move"));
        }
        Ok(())
    }
}

pub(crate) fn preserve_copy_metadata(dst: &Path, meta: &std::fs::Metadata) -> io::Result<()> {
    let target = std::fs::File::open(dst)?;
    let mut permissions = meta.permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        permissions.set_mode(permissions.mode() & 0o1777);
    }
    target.set_permissions(permissions)?;
    target.set_times(
        std::fs::FileTimes::new()
            .set_accessed(meta.accessed()?)
            .set_modified(meta.modified()?),
    )
}

pub(crate) fn preserve_metadata(
    src: &Path,
    dst: &Path,
    meta: &std::fs::Metadata,
) -> io::Result<()> {
    let target = std::fs::File::open(dst)?;
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let source = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(src)?;
        fs::copy_description_metadata(&source, &target)?;
    }
    #[cfg(not(target_os = "linux"))]
    target.set_permissions(meta.permissions())?;
    target.set_times(
        std::fs::FileTimes::new()
            .set_accessed(meta.accessed()?)
            .set_modified(meta.modified()?),
    )?;
    target.sync_all()
}

pub(crate) fn followed_metadata(path: &Path) -> io::Result<std::fs::Metadata> {
    std::fs::metadata(path)
}

#[cfg(target_os = "linux")]
fn preserve_link_metadata(src: &Path, dst: &Path, meta: &std::fs::Metadata) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::{ffi::OsStrExt, fs::MetadataExt};
    let source = CString::new(src.as_os_str().as_bytes())?;
    let target = CString::new(dst.as_os_str().as_bytes())?;
    let destination = std::fs::symlink_metadata(dst)?;
    if (meta.uid(), meta.gid()) != (destination.uid(), destination.gid())
        && unsafe { libc::lchown(target.as_ptr(), meta.uid(), meta.gid()) } != 0
    {
        return Err(io::Error::last_os_error());
    }
    let size = unsafe { libc::llistxattr(source.as_ptr(), std::ptr::null_mut(), 0) };
    if size < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut names = vec![0u8; size as usize];
    if size > 0 {
        let read =
            unsafe { libc::llistxattr(source.as_ptr(), names.as_mut_ptr().cast(), names.len()) };
        if read < 0 {
            return Err(io::Error::last_os_error());
        }
        names.truncate(read as usize);
    }
    for name in names.split(|b| *b == 0).filter(|s| !s.is_empty()) {
        let name = CString::new(name)?;
        let size =
            unsafe { libc::lgetxattr(source.as_ptr(), name.as_ptr(), std::ptr::null_mut(), 0) };
        if size < 0 {
            return Err(io::Error::last_os_error());
        }
        let mut value = vec![0u8; size as usize];
        let n = unsafe {
            libc::lgetxattr(
                source.as_ptr(),
                name.as_ptr(),
                value.as_mut_ptr().cast(),
                value.len(),
            )
        };
        if n < 0 || n as usize > value.len() {
            return Err(io::Error::other(
                "symbolic link attributes changed during move",
            ));
        }
        if unsafe {
            libc::lsetxattr(
                target.as_ptr(),
                name.as_ptr(),
                value.as_ptr().cast(),
                n as usize,
                0,
            )
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    let times = [
        libc::timespec {
            tv_sec: meta.atime(),
            tv_nsec: meta.atime_nsec(),
        },
        libc::timespec {
            tv_sec: meta.mtime(),
            tv_nsec: meta.mtime_nsec(),
        },
    ];
    if unsafe {
        libc::utimensat(
            libc::AT_FDCWD,
            target.as_ptr(),
            times.as_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn copied_file_changed_or_replaced_before_unlink_survives() {
        let fixture = fs::TestScratchDir::new();
        let path = fixture.file("source");
        std::fs::write(&path, b"first").unwrap();
        let source = Source::capture(&path).unwrap();
        std::fs::write(&path, b"modified").unwrap();
        assert!(source.remove_file().is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"modified");
        let source = Source::capture(&path).unwrap();
        std::fs::rename(&path, fixture.file("old")).unwrap();
        std::fs::write(&path, b"replacement").unwrap();
        assert!(source.remove_file().is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"replacement");
    }
}
