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

pub(crate) fn same_transfer_entry(src: &Path, dst: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let (Ok(a), Ok(b)) = (
            std::fs::symlink_metadata(src),
            std::fs::symlink_metadata(dst),
        ) else {
            return false;
        };
        a.dev() == b.dev() && a.ino() == b.ino()
    }
    #[cfg(not(unix))]
    {
        std::fs::canonicalize(src)
            .ok()
            .is_some_and(|p| std::fs::canonicalize(dst).ok() == Some(p))
    }
}

pub(crate) fn rename_new(src: &Path, dst: &Path) -> io::Result<RenameOutcome> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)?;
    }
    #[cfg(target_os = "linux")]
    {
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
            return Ok(RenameOutcome::Moved);
        }
        let err = io::Error::last_os_error();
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

pub(crate) fn move_file_entry(
    src: &Path,
    dst: &Path,
    follow: bool,
    overwrite: bool,
) -> io::Result<u64> {
    let link = std::fs::symlink_metadata(src)?.is_symlink();
    if !(link && follow) {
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
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let stage = loop {
        let counter = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = parent.join(format!(".rc-move-{}-{counter}", std::process::id()));
        let mut options = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            options.mode(0o700);
        }
        match options.create(&dir) {
            Ok(()) => break dir,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let temp = stage.join("entry");
    let copied = (|| {
        let bytes = if link && !follow {
            let target = std::fs::read_link(src)?;
            fs::symlink(&target, &temp, fs::is_dir(src))?;
            0
        } else {
            let bytes = fs::copy_file(src, &temp, fs::CopyFlag::FailIfExists, None)?;
            std::fs::set_permissions(&temp, std::fs::metadata(src)?.permissions())?;
            bytes
        };
        if overwrite {
            std::fs::rename(&temp, dst)?;
        } else {
            rename_new(&temp, dst)?;
        }
        std::fs::remove_file(src)?;
        Ok(bytes)
    })();
    let _ = std::fs::remove_file(&temp);
    let _ = std::fs::remove_dir(&stage);
    copied
}
