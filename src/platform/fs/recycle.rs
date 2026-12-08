//! Linux recycle operations keep existing trash entries, including dangling links.
use std::collections::{HashMap, HashSet};
use std::ffi::{CString, OsStr};
use std::fs::{self, DirBuilder, File};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{symlink, DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) fn move_to_trash_in(source: &Path, trash: &Path) -> io::Result<()> {
    let name = source
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing item name"))?;
    fs::create_dir_all(trash)?;
    match move_unique(source, trash, name) {
        Err(e) if e.raw_os_error() == Some(libc::EXDEV) => move_across_devices(source, trash, name),
        result => result.map(|_| ()),
    }
}

fn move_unique(source: &Path, trash: &Path, name: &OsStr) -> io::Result<PathBuf> {
    let source = CString::new(source.as_os_str().as_bytes())?;
    for suffix in 0u64.. {
        let mut candidate = name.to_owned();
        if suffix != 0 {
            candidate.push(format!(".{suffix}"));
        }
        let dest = trash.join(candidate);
        let dst = CString::new(dest.as_os_str().as_bytes())?;
        // The kernel checks the destination in the same operation as the rename.
        let result = unsafe {
            libc::renameat2(
                libc::AT_FDCWD,
                source.as_ptr(),
                libc::AT_FDCWD,
                dst.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        };
        if result == 0 {
            return Ok(dest);
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::AlreadyExists {
            return Err(error);
        }
    }
    Err(io::Error::other("out of recycle names"))
}

fn move_across_devices(source: &Path, trash: &Path, name: &OsStr) -> io::Result<()> {
    let metadata = fs::symlink_metadata(source)?;
    if metadata.is_dir() {
        let root = fs::canonicalize(source)?;
        if fs::canonicalize(trash)?.starts_with(&root)
            || super::tree_mount_roots()
                .iter()
                .any(|mount| mount.starts_with(&root))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "source contains a mount or recycle folder",
            ));
        }
    }
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let staging = loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = trash.join(format!(".rc-recycle-{}-{n}", std::process::id()));
        match DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => break path,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let payload = staging.join("item");
    let mut copied = Vec::new();
    let copy = copy_entry(
        source,
        &payload,
        metadata.dev(),
        &mut copied,
        &mut HashMap::new(),
    )
    .and_then(|_| move_unique(&payload, trash, name));
    let cleanup = fs::remove_dir_all(&staging);
    let saved = copy?;
    cleanup?;
    remove_copied(&copied).map_err(|e| {
        io::Error::new(
            e.kind(),
            format!("recycled copy at {}, removing source: {e}", saved.display()),
        )
    })
}

struct Copied {
    path: PathBuf,
    before: fs::Metadata,
}

impl Copied {
    fn check(&self, contents: bool) -> io::Result<()> {
        let now = fs::symlink_metadata(&self.path)?;
        let old = &self.before;
        if (old.dev(), old.ino()) != (now.dev(), now.ino())
            || !old.is_dir()
                && (old.size(), old.mtime(), old.mtime_nsec(), old.mode())
                    != (now.size(), now.mtime(), now.mtime_nsec(), now.mode())
            || contents && (old.ctime(), old.ctime_nsec()) != (now.ctime(), now.ctime_nsec())
        {
            return Err(io::Error::other(format!(
                "source changed during recycling: {}",
                self.path.display()
            )));
        }
        Ok(())
    }
}

fn remove_copied(copied: &[Copied]) -> io::Result<()> {
    for entry in copied {
        entry.check(true)?;
    }
    let mut unlinked = HashSet::new();
    // Children precede their parents. A newly arrived child keeps its directory nonempty.
    for entry in copied {
        let is_dir = entry.before.is_dir();
        // Unlinking a sibling hard link updates ctime on the same inode.
        let first_link = entry.before.nlink() == 1 || unlinked.insert(entry.before.ino());
        entry.check(!is_dir && first_link)?;
        if is_dir {
            fs::remove_dir(&entry.path)?;
        } else {
            fs::remove_file(&entry.path)?;
        }
    }
    Ok(())
}

fn copy_entry(
    source: &Path,
    dest: &Path,
    device: u64,
    copied: &mut Vec<Copied>,
    links: &mut HashMap<u64, PathBuf>,
) -> io::Result<()> {
    let meta = fs::symlink_metadata(source)?;
    if meta.dev() != device {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "cannot recycle a nested mount",
        ));
    }
    let previous = if !meta.is_dir() && meta.nlink() > 1 {
        links.insert(meta.ino(), dest.to_owned())
    } else {
        None
    };
    if let Some(first) = &previous {
        fs::hard_link(first, dest)?;
    } else if meta.is_symlink() {
        symlink(fs::read_link(source)?, dest)?;
    } else if meta.is_dir() {
        fs::create_dir(dest)?;
        for child in fs::read_dir(source)? {
            let child = child?;
            copy_entry(
                &child.path(),
                &dest.join(child.file_name()),
                device,
                copied,
                links,
            )?;
        }
    } else if meta.is_file() {
        super::copy_file(source, dest, super::CopyFlag::FailIfExists, None)?;
    } else {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "cannot recycle special file across devices",
        ));
    }
    if !meta.is_symlink() && previous.is_none() {
        let output = File::open(dest)?;
        super::copy_description_metadata(&File::open(source)?, &output)?;
        output.set_times(
            fs::FileTimes::new()
                .set_accessed(meta.accessed()?)
                .set_modified(meta.modified()?),
        )?;
        output.sync_all()?;
    }
    let entry = Copied {
        path: source.to_owned(),
        before: meta,
    };
    entry.check(true)?;
    copied.push(entry);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_to_trash_preserves_source_modified_during_copy() {
        let dir = super::super::TestScratchDir::new();
        let source = dir.file("source");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("first"), b"old").unwrap();
        let mut copied = Vec::new();
        copy_entry(
            &source,
            &dir.file("saved"),
            source.metadata().unwrap().dev(),
            &mut copied,
            &mut HashMap::new(),
        )
        .unwrap();
        fs::write(source.join("second"), b"new").unwrap();
        assert!(remove_copied(&copied).is_err());
        assert_eq!(fs::read(source.join("first")).unwrap(), b"old");
        assert_eq!(fs::read(source.join("second")).unwrap(), b"new");
    }
}
