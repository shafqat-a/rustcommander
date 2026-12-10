//! File system API. Directory listings, copies, links, volumes, and trash.
//! [`backend`] is the only place that differs between hosts.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::security::Attributes;

#[derive(Clone, Debug, Default)]
pub struct FileInfo {
    pub name: String,
    pub alt_name: String,
    pub path: PathBuf,
    pub size: u64,
    pub allocation_size: u64,
    pub created: Option<SystemTime>,
    pub accessed: Option<SystemTime>,
    pub written: Option<SystemTime>,
    pub changed: Option<SystemTime>,
    /// Alternate streams are unavailable on the Linux file-system backend.
    pub stream_count: u64,
    pub streams_size: u64,
    pub attributes: Attributes,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub link_target: Option<String>,
}

impl FileInfo {
    pub fn display_name(&self, short: bool) -> String {
        if short && !self.alt_name.is_empty() {
            self.alt_name.clone()
        } else {
            self.name.clone()
        }
    }
}

#[derive(Clone, Debug)]
pub struct Volume {
    pub name: String,
    pub label: String,
    pub root: PathBuf,
    pub kind: VolumeKind,
    pub total: Option<u64>,
    pub free: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VolumeKind {
    Fixed,
    Removable,
    Remote,
    CdRom,
    Ram,
    Unknown,
}

impl VolumeKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Removable => "removable",
            Self::Remote => "remote",
            Self::CdRom => "cdrom",
            Self::Ram => "ram",
            Self::Unknown => "disk",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenameOutcome {
    Moved,
    CrossDevice,
}

/// `COPY_FILE_FAIL_IF_EXISTS` versus a normal overwrite. Phase F passes this through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyFlag {
    FailIfExists,
    AllowOverwrite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CopyProgress {
    pub total: u64,
    pub transferred: u64,
}

/// Bytes the caller can use, bytes free on the volume, and bytes free to this user.
/// Far's `get_disk_size` reports the same three counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiskSize {
    pub cluster_size: Option<u64>,
    pub user_total: u64,
    pub total_free: u64,
    pub user_free: u64,
}

/// `IO_REPARSE_TAG_SYMLINK`. Stored so later code can tell a link from the file it names.
pub const REPARSE_TAG_SYMLINK: u32 = 0xA000_000C;

/// One directory entry, in the shape of Far's `os::fs::find_data`.
#[derive(Clone, Debug)]
pub struct FindData {
    pub file_name: String,
    pub alternate_file_name: String,
    pub creation_time: Option<SystemTime>,
    pub last_access_time: Option<SystemTime>,
    pub last_write_time: Option<SystemTime>,
    pub change_time: Option<SystemTime>,
    pub file_size: u64,
    pub allocation_size: u64,
    pub file_id: u64,
    pub attributes: Attributes,
    pub reparse_tag: u32,
}

pub fn names_case_sensitive() -> bool {
    backend::names_case_sensitive()
}

/// New text files use CRLF only on Windows. Callers stay free of `cfg(windows)`.
pub fn prefer_crlf() -> bool {
    cfg!(windows)
}

/// A cloneable cursor over a directory stream. A search job normally owns the
/// only cursor. A cloned job shares entries already read and advances independently.
#[derive(Debug, Clone)]
pub(crate) struct ScanEntries {
    data: std::sync::Arc<std::sync::Mutex<ScanDirectory>>,
    offset: usize,
}

#[derive(Debug)]
struct ScanDirectory {
    entries: std::fs::ReadDir,
    seen: Vec<Option<FileInfo>>,
}

impl ScanEntries {
    pub fn open(path: &Path) -> io::Result<Self> {
        let entries = std::fs::read_dir(path)?;
        Ok(Self {
            data: std::sync::Arc::new(std::sync::Mutex::new(ScanDirectory { entries, seen: Vec::new() })),
            offset: 0,
        })
    }

    pub fn next(&mut self) -> Option<Option<FileInfo>> {
        let mut data = self.data.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = data.seen.get(self.offset) {
            self.offset += 1;
            return Some(entry.clone());
        }
        let info = data.entries.next()?.ok().and_then(|entry| info_from_entry(&entry).ok());
        // Single-owner scans do not keep the file metadata once it has been delivered.
        if std::sync::Arc::strong_count(&self.data) > 1 {
            data.seen.push(info.clone());
            self.offset += 1;
        } else {
            data.seen.clear();
            self.offset = 0;
        }
        Some(info)
    }
}

pub fn read_directory(path: &Path) -> io::Result<Vec<FileInfo>> {
    let mut out = Vec::new();
    for ent in std::fs::read_dir(path)? {
        let ent = match ent {
            Ok(ent) => ent,
            Err(_) => continue,
        };
        match info_from_entry(&ent) {
            Ok(info) => out.push(info),
            Err(_) => continue,
        }
    }
    Ok(out)
}

// Unlike panel display, a transfer must report a failed directory entry. Silently
// dropping children could mark an incomplete followed-link copy as finished.
pub(crate) fn read_transfer_directory(path: &Path) -> io::Result<Vec<FileInfo>> {
    std::fs::read_dir(path)?.map(|item| info_from_entry(&item?)).collect()
}

pub fn metadata(path: &Path) -> io::Result<FileInfo> {
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| super::path::display(path));
    let meta = std::fs::symlink_metadata(path)?;
    info_from_meta(path, &name, &meta)
}

/// Include volume and inode for multiply linked entries so directory sizes count their allocation once.
pub(crate) fn directory_allocations(dir: &Path) -> io::Result<Vec<(FileInfo, Option<(u64, u64)>)>> {
    std::fs::read_dir(dir)?
        .map(|entry| {
            let entry = entry?;
            let meta = entry.metadata()?;
            #[cfg(unix)]
            let identity = {
                use std::os::unix::fs::MetadataExt;
                (meta.nlink() > 1).then(|| (meta.dev(), meta.ino()))
            };
            #[cfg(not(unix))]
            let identity = None;
            let info = info_from_meta(&entry.path(), &entry.file_name().to_string_lossy(), &meta)?;
            Ok((info, identity))
        })
        .collect()
}

/// Update a panel row after chmod or utimensat. Resolving or reading a symlink
/// here would advance the link access time we just set.
#[cfg(target_os = "linux")]
pub(crate) fn refresh_attribute_fields(info: &mut FileInfo) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(info.path.components().as_path())?;
    info.is_symlink = meta.file_type().is_symlink();
    info.attributes = backend::attributes(&info.name, &meta, info.is_symlink, info.is_dir);
    info.accessed = meta.accessed().ok();
    info.written = meta.modified().ok();
    info.changed = change_time(&meta);
    Ok(())
}

fn info_from_entry(ent: &std::fs::DirEntry) -> io::Result<FileInfo> {
    let name = ent.file_name().to_string_lossy().to_string();
    let meta = ent.metadata()?;
    info_from_meta(&ent.path(), &name, &meta)
}

fn info_from_meta(path: &Path, name: &str, meta: &std::fs::Metadata) -> io::Result<FileInfo> {
    let is_symlink = meta.file_type().is_symlink();
    let is_dir = if is_symlink {
        std::fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false)
    } else {
        meta.is_dir()
    };
    let link_target = if is_symlink {
        std::fs::read_link(path)
            .ok()
            .map(|p| p.to_string_lossy().to_string())
    } else {
        None
    };
    let attributes = backend::attributes(name, meta, is_symlink, is_dir);
    let alt_name = backend::alternate_name(path, name);
    Ok(FileInfo {
        name: name.to_string(),
        alt_name,
        path: path.to_path_buf(),
        size: if is_dir && !is_symlink { 0 } else { meta.len() },
        allocation_size: backend::allocation_size(meta),
        created: meta.created().ok(),
        accessed: meta.accessed().ok(),
        written: meta.modified().ok(),
        changed: change_time(meta),
        stream_count: 0,
        streams_size: 0,
        attributes,
        is_dir,
        is_symlink,
        link_target,
    })
}

pub fn create_dir(path: &Path) -> io::Result<()> {
    std::fs::create_dir_all(path)
}

pub fn remove_file(path: &Path) -> io::Result<()> {
    std::fs::remove_file(path)
}

pub fn remove_tree(path: &Path) -> io::Result<()> {
    if metadata(path).map(|m| m.is_dir).unwrap_or(false) {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

pub fn copy_file(
    src: &Path,
    dst: &Path,
    flag: CopyFlag,
    mut progress: Option<&mut dyn FnMut(CopyProgress)>,
) -> io::Result<u64> {
    let dst = dest_with_source_name(src, dst);
    if is_directory(&dst) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "destination is a directory",
        ));
    }
    let mut read_options = std::fs::OpenOptions::new();
    let mut write_options = std::fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        read_options.custom_flags(libc::O_NONBLOCK);
        write_options.custom_flags(libc::O_NONBLOCK);
    }
    let mut input = read_options.read(true).open(src)?;
    let source = input.metadata()?;
    if !source.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "source is not a regular file",
        ));
    }
    let total = source.len();
    write_options.write(true);
    match flag {
        CopyFlag::FailIfExists => write_options.create_new(true),
        CopyFlag::AllowOverwrite => write_options.create(true).truncate(false),
    };
    let mut output = write_options.open(&dst)?;
    if flag == CopyFlag::AllowOverwrite {
        let destination = output.metadata()?;
        if !destination.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "destination is not a regular file",
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if source.dev() == destination.dev() && source.ino() == destination.ino() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "source and destination are the same file",
                ));
            }
        }
        output.set_len(0)?;
    }
    let mut buf = vec![0u8; 64 * 1024];
    let mut transferred = 0u64;
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        output.write_all(&buf[..n])?;
        transferred += n as u64;
        if let Some(cb) = progress.as_mut() {
            cb(CopyProgress { total, transferred });
        }
    }
    if transferred == 0 {
        if let Some(cb) = progress.as_mut() {
            cb(CopyProgress {
                total,
                transferred: 0,
            });
        }
    }
    Ok(transferred)
}

fn dest_with_source_name(src: &Path, dst: &Path) -> PathBuf {
    let raw = dst.as_os_str().to_string_lossy();
    if raw.ends_with('/') || raw.ends_with('\\') {
        let name = src.file_name().unwrap_or_default();
        dst.join(name)
    } else {
        dst.to_path_buf()
    }
}

pub fn rename(src: &Path, dst: &Path) -> io::Result<RenameOutcome> {
    if let Some(parent) = dst.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    match std::fs::rename(src, dst) {
        Ok(()) => Ok(RenameOutcome::Moved),
        Err(err) if is_cross_device(&err) => Ok(RenameOutcome::CrossDevice),
        Err(err) => Err(err),
    }
}

pub fn hard_link(src: &Path, dst: &Path) -> io::Result<()> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::hard_link(src, dst)
}

pub fn symlink(target: &Path, link: &Path, target_is_dir: bool) -> io::Result<()> {
    if let Some(parent) = link.parent() {
        std::fs::create_dir_all(parent)?;
    }
    backend::symlink(target, link, target_is_dir)
}

pub fn read_bytes(path: &Path) -> io::Result<Vec<u8>> {
    std::fs::read(path)
}

/// Only regular description files can be consumed while loading a panel.
pub fn read_description_bytes(path: &Path) -> io::Result<Vec<u8>> {
    read_regular_bytes(path)
}

pub(crate) fn read_regular_bytes(path: &Path) -> io::Result<Vec<u8>> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let mut file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "expected a regular file"));
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The system code page used for unsigned description files on this host.
/// A caller must explicitly select a legacy page when the source is known to use one.
pub fn description_default_codepage(ansi: bool) -> io::Result<u32> {
    #[cfg(target_os = "linux")]
    {
        if ansi {
            Ok(65001)
        } else {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "no system OEM description code page is configured",
            ))
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = ansi;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "system description code page is unavailable on this platform",
        ))
    }
}

#[cfg(test)]
pub(crate) struct TestScratchDir(pub PathBuf);

#[cfg(test)]
impl TestScratchDir {
    pub(crate) fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "rc-diz-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(err) => panic!("cannot create description test directory: {err}"),
            }
        }
    }
    pub(crate) fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

#[cfg(test)]
impl Drop for TestScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn read_bytes_at(path: &Path, offset: u64, len: usize) -> io::Result<Vec<u8>> {
    use std::io::{Seek, SeekFrom};
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(offset))?;
    let mut buf = vec![0u8; len];
    let n = file.read(&mut buf)?;
    buf.truncate(n);
    Ok(buf)
}

/// A bounded snapshot for an automatically displayed file. Check the opened handle
/// so switching a selected path to a pipe cannot hang the terminal.
pub fn read_preview(path: &Path, offset:u64, length:u64) -> io::Result<(Vec<u8>, u64)> {
    use std::io::{Seek,SeekFrom};
    let mut file = open_regular_read(path)?;
    let metadata = file.metadata()?;
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(offset))?;
    file.take(length).read_to_end(&mut bytes)?;
    Ok((bytes, metadata.len()))
}

pub(crate) fn open_regular_read(path: &Path) -> io::Result<File> {
    if !std::fs::metadata(path)?.is_file() {
        return Err(io::Error::other("Not a regular file"));
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NONBLOCK);
    }
    let file = opts.open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() { return Err(io::Error::other("Not a regular file")); }
    Ok(file)
}

pub fn open_read(path: &Path) -> io::Result<File> {
    File::open(path)
}

pub fn create_file(path: &Path) -> io::Result<File> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    File::create(path)
}

pub fn write_bytes(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, bytes)
}

/// Size and write time of the referent, including when opened through a symlink.
pub(crate) fn editor_stamp(path: &Path) -> Option<(u64, std::time::SystemTime)> {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.len(), metadata.modified().ok()?))
}

/// Replace ordinary files atomically. Preserve the identity of a file with
/// multiple hard links, and follow an editor-opened symlink to its referent.
pub(crate) fn save_editor_bytes(path:&Path,bytes:&[u8])->io::Result<()> {
    #[cfg(target_os="linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let target=match std::fs::symlink_metadata(path) {
            Ok(m) if m.is_symlink()=>std::fs::canonicalize(path)?,
            Ok(_)=>path.to_owned(),
            Err(e) if e.kind()==io::ErrorKind::NotFound=>path.to_owned(),
            Err(e)=>return Err(e),
        };
        if let Some(parent)=target.parent().filter(|p|!p.as_os_str().is_empty()){std::fs::create_dir_all(parent)?;}
        if let Ok(meta) = std::fs::metadata(&target) {
            // A replace must respect the same write permissions as an in-place save.
            std::fs::OpenOptions::new().write(true).open(&target)?;
            if meta.nlink() > 1 { return write_bytes(&target,bytes); }
        }
        replace_bytes(&target,bytes,false)
    }
    #[cfg(not(target_os="linux"))]
    {write_bytes(path,bytes)}
}

/// Replace a description file only after its complete byte stream has been prepared.
/// The sibling temporary file keeps the rename on the same volume.
pub fn replace_bytes(path: &Path, bytes: &[u8], set_hidden: bool) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        let _ = set_hidden;
        replace_description_linux(path, bytes)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (path, bytes, set_hidden);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "description replacement is unavailable on this platform",
        ))
    }
}

/// Remove an emptied description file on hosts where the description write path is supported.
pub fn delete_description_file(path: &Path) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        std::fs::remove_file(path)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = path;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "description deletion is unavailable on this platform",
        ))
    }
}

#[cfg(target_os = "linux")]
fn replace_description_linux(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let source = match std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Ok(file) => {
            let meta = file.metadata()?;
            if !meta.is_file() || meta.nlink() != 1 {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "description replacement requires a regular file with one link",
                ));
            }
            Some(file)
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => None,
        Err(err) => return Err(err),
    };
    for _ in 0..128 {
        let temp = parent.join(format!(
            ".rcdiz-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut output = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp)
        {
            Ok(output) => output,
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        };
        // Only this branch owns `temp`; a colliding sibling is never removed.
        let result = (|| {
            output.write_all(bytes)?;
            if let Some(original) = &source {
                copy_description_metadata(original, &output)?;
            }
            output.sync_all()?;
            drop(output);
            std::fs::rename(&temp, path)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        return result;
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not reserve a description temporary file",
    ))
}

#[cfg(target_os = "linux")]
pub(crate) fn copy_description_metadata(source: &File, target: &File) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let src = source.metadata()?;
    let dst = target.metadata()?;
    if (src.uid(), src.gid()) != (dst.uid(), dst.gid()) {
        let rc = unsafe { libc::fchown(target.as_raw_fd(), src.uid(), src.gid()) };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    target.set_permissions(std::fs::Permissions::from_mode(src.mode() & 0o7777))?;
    copy_description_xattrs(source, target)?;
    let after = target.metadata()?;
    if (src.uid(), src.gid(), src.mode() & 0o7777)
        != (after.uid(), after.gid(), after.mode() & 0o7777)
    {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "description ownership, group, or permissions could not be preserved",
        ));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn copy_description_xattrs(source: &File, target: &File) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    let src = source.as_raw_fd();
    let dst = target.as_raw_fd();
    let source_names = description_xattr_names(src)?;
    for name in description_xattr_names(dst)? {
        if !source_names.contains(&name) {
            let rc = unsafe { libc::fremovexattr(dst, name.as_ptr()) };
            if rc != 0 {
                return Err(io::Error::last_os_error());
            }
        }
    }
    for name in source_names {
        let length = unsafe { libc::fgetxattr(src, name.as_ptr(), std::ptr::null_mut(), 0) };
        if length < 0 {
            return Err(io::Error::last_os_error());
        }
        let mut value = vec![0u8; length as usize];
        let actual =
            unsafe { libc::fgetxattr(src, name.as_ptr(), value.as_mut_ptr().cast(), value.len()) };
        if actual < 0 {
            return Err(io::Error::last_os_error());
        }
        value.truncate(actual as usize);
        let rc =
            unsafe { libc::fsetxattr(dst, name.as_ptr(), value.as_ptr().cast(), value.len(), 0) };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn description_xattr_names(fd: std::os::fd::RawFd) -> io::Result<Vec<std::ffi::CString>> {
    use std::ffi::CString;
    let length = unsafe { libc::flistxattr(fd, std::ptr::null_mut(), 0) };
    if length < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut names = vec![0u8; length as usize];
    let actual = unsafe { libc::flistxattr(fd, names.as_mut_ptr().cast(), names.len()) };
    if actual < 0 {
        return Err(io::Error::last_os_error());
    }
    names.truncate(actual as usize);
    names
        .split(|b| *b == 0)
        .filter(|name| !name.is_empty())
        .map(|name| {
            CString::new(name)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid xattr name"))
        })
        .collect()
}

pub fn file_len(path: &Path) -> io::Result<u64> {
    Ok(std::fs::metadata(path)?.len())
}

pub fn exists(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

pub fn is_dir(path: &Path) -> bool {
    metadata(path).map(|m| m.is_dir).unwrap_or(false)
}

pub fn is_file(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|m| m.is_file())
        .unwrap_or(false)
}

pub fn is_directory(path: &Path) -> bool {
    std::fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false)
}

pub fn is_not_empty_directory(path: &Path) -> io::Result<bool> {
    if !is_directory(path) {
        return Err(io::Error::new(io::ErrorKind::Other, "not a directory"));
    }
    Ok(!enum_files(path)?.is_empty())
}

pub fn move_file(src: &Path, dst: &Path) -> io::Result<RenameOutcome> {
    let dst = dest_with_source_name(src, dst);
    match std::fs::rename(src, &dst) {
        Ok(()) => Ok(RenameOutcome::Moved),
        Err(err) if is_cross_device(&err) => Ok(RenameOutcome::CrossDevice),
        Err(err) => Err(err),
    }
}

pub fn delete_file(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

pub fn create_directory(path: &Path) -> io::Result<()> {
    std::fs::create_dir(path)
}

pub fn remove_directory(path: &Path) -> io::Result<()> {
    std::fs::remove_dir(path)
}

pub fn get_file_attributes(path: &Path) -> io::Result<Attributes> {
    Ok(get_find_data(path, true)?.attributes)
}

pub fn set_file_attributes(path: &Path, attr: &Attributes) -> io::Result<()> {
    super::security::apply(path, attr)
}

pub fn get_short_path_name(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let short = short_dos_name(&name);
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => {
            parent.join(short).to_string_lossy().into_owned()
        }
        _ => short,
    }
}

pub fn get_long_path_name(path: &Path) -> io::Result<PathBuf> {
    std::fs::canonicalize(path)
}

pub fn get_disk_size(path: &Path) -> io::Result<DiskSize> {
    backend::disk_size(path)
}

pub fn get_current_directory() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn set_current_directory(path: &Path) -> io::Result<()> {
    std::env::set_current_dir(path)
}

pub fn create_hard_link(link: &Path, existing: &Path) -> io::Result<()> {
    std::fs::hard_link(existing, link)
}

pub fn create_symbolic_link(link: &Path, target: &Path, target_is_dir: bool) -> io::Result<()> {
    backend::symlink(target, link, target_is_dir)
}

pub fn move_to_recycle_bin(path: &Path) -> io::Result<()> {
    move_to_trash(path)
}

pub fn enum_files(dir: &Path) -> io::Result<Vec<FindData>> {
    let mut out = Vec::new();
    for ent in std::fs::read_dir(dir)? {
        let ent = ent?;
        let name = ent.file_name().to_string_lossy().to_string();
        if name == "." || name == ".." {
            continue;
        }
        let meta = ent.metadata()?;
        out.push(find_data_from_meta(&ent.path(), &meta));
    }
    Ok(out)
}

pub fn enum_streams(path: &Path) -> io::Result<Vec<String>> {
    if !exists(path) {
        return Err(io::Error::new(io::ErrorKind::NotFound, "path not found"));
    }
    Ok(Vec::new())
}

pub fn set_file_encryption(path: &Path, _encrypt: bool) -> io::Result<()> {
    if !exists(path) {
        return Err(io::Error::new(io::ErrorKind::NotFound, "path not found"));
    }
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "file encryption is not available on this system",
    ))
}

pub fn get_find_data(path: &Path, scan_symlink: bool) -> io::Result<FindData> {
    let meta = if scan_symlink {
        std::fs::metadata(path)?
    } else {
        std::fs::symlink_metadata(path)?
    };
    Ok(find_data_from_meta(path, &meta))
}

fn find_data_from_meta(path: &Path, meta: &std::fs::Metadata) -> FindData {
    let file_name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let is_symlink = meta.file_type().is_symlink();
    let is_dir = meta.is_dir();
    FindData {
        alternate_file_name: backend::alternate_name(path, &file_name),
        creation_time: meta.created().ok(),
        last_access_time: meta.accessed().ok(),
        last_write_time: meta.modified().ok(),
        change_time: change_time(meta),
        file_size: if is_dir && !is_symlink { 0 } else { meta.len() },
        allocation_size: backend::allocation_size(meta),
        file_id: file_id(meta),
        attributes: backend::attributes(&file_name, meta, is_symlink, is_dir),
        reparse_tag: if is_symlink { REPARSE_TAG_SYMLINK } else { 0 },
        file_name,
    }
}

fn change_time(meta: &std::fs::Metadata) -> Option<SystemTime> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let secs = meta.ctime();
        if secs < 0 {
            return None;
        }
        let nanos = meta.ctime_nsec();
        if !(0..1_000_000_000).contains(&nanos) {
            return None;
        }
        return Some(SystemTime::UNIX_EPOCH + std::time::Duration::new(secs as u64, nanos as u32));
    }
    #[cfg(not(unix))]
    {
        meta.modified().ok()
    }
}

fn file_id(meta: &std::fs::Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        meta.ino()
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        0
    }
}

pub(crate) mod wipe;

/// Overwrite file contents with zeros, then delete. Directories are removed after their files are wiped.
pub fn wipe(path: &Path) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(path)?;
    if meta.is_dir() {
        let directory=wipe::Directory::open(path)?;
        for child in read_transfer_directory(&directory.path())? { wipe(&child.path)?; }
    } else if !meta.is_symlink() {
        let mut file=wipe::WipeFile::open(path)?;
        while !file.step(path,0)? {}
    }
    wipe::remove_erased(path,meta.is_dir())
}

pub fn move_to_trash(path: &Path) -> io::Result<()> {
    move_to_trash_in(path, &super::env::trash_dir())
}

#[cfg(target_os = "linux")]
mod recycle;
#[cfg(target_os = "linux")]
use recycle::move_to_trash_in;

#[cfg(not(target_os = "linux"))]
fn move_to_trash_in(path: &Path, trash: &Path) -> io::Result<()> {
    std::fs::create_dir_all(&trash)?;
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "item".to_string());
    let mut dest = trash.join(&name);
    if exists(&dest) {
        let stamp = super::chrono::epoch_secs(Some(SystemTime::now()));
        dest = trash.join(format!("{name}.{stamp}"));
    }
    match rename(path, &dest)? {
        RenameOutcome::Moved => Ok(()),
        RenameOutcome::CrossDevice => {
            if is_dir(path) {
                copy_tree(path, &dest)?;
                remove_tree(path)?;
            } else {
                copy_file(path, &dest, CopyFlag::AllowOverwrite, None)?;
                remove_file(path)?;
            }
            Ok(())
        }
    }
}

pub fn copy_tree(src: &Path, dst: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for ent in read_directory(src)? {
        let target = dst.join(&ent.name);
        if ent.is_dir && !ent.is_symlink {
            copy_tree(&ent.path, &target)?;
        } else if ent.is_symlink {
            if let Some(link) = &ent.link_target {
                let _ = symlink(Path::new(link), &target, ent.is_dir);
            }
        } else {
            copy_file(&ent.path, &target, CopyFlag::AllowOverwrite, None)?;
        }
    }
    Ok(())
}

/// Stable volume / mount identity for the per-user folder tree index.
pub fn tree_cache_identity(root: &Path) -> (String, bool) {
    let mut hash = 0xcbf29ce484222325u64;
    for &b in root.as_os_str().as_encoded_bytes() {
        hash = (hash ^ u64::from(b)).wrapping_mul(0x100000001b3);
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let Ok(meta) = std::fs::metadata(root) else {
            return (format!("{hash:016x}"), true);
        };
        let dev = meta.dev();
        let sys = PathBuf::from(format!(
            "/sys/dev/block/{}:{}",
            libc::major(dev),
            libc::minor(dev)
        ));
        let removable = [sys.join("removable"), sys.join("../removable")]
            .iter()
            .any(|p| std::fs::read_to_string(p).is_ok_and(|s| s.trim() == "1"));
        (format!("{dev:x}.{hash:016x}"), removable)
    }
    #[cfg(not(target_os = "linux"))]
    {
        (format!("{hash:016x}"), false)
    }
}

pub fn read_tree_cache_bytes(path: &Path) -> io::Result<Vec<u8>> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    let f = options.open(path)?;
    if !f.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "tree cache is not a regular file",
        ));
    }
    let mut bytes = Vec::new();
    let mut reader = std::io::BufReader::new(f);
    reader.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// All mount boundaries, including bind and virtual mounts omitted from the drive menu.
pub fn tree_mount_roots() -> Vec<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        let data = std::fs::read("/proc/self/mountinfo").unwrap_or_default();
        mountinfo_roots(&data)
    }
    #[cfg(not(target_os = "linux"))]
    {
        volumes().into_iter().map(|v| v.root).collect()
    }
}

#[cfg(target_os = "linux")]
fn mountinfo_roots(bytes: &[u8]) -> Vec<PathBuf> {
    bytes.split(|&b| b == b'\n')
        .filter_map(|line| line.split(|&b| b == b' ').nth(4))
        .map(decode_mount_path)
        .collect()
}
#[cfg(target_os = "linux")]
pub(super) fn decode_mount_path(field: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStringExt;
    let mut path = Vec::with_capacity(field.len());
    let mut pos = 0;
    while pos < field.len() {
        if field[pos] == b'\\'
            && field
                .get(pos + 1..pos + 4)
                .is_some_and(|s| s.iter().all(|b| (b'0'..=b'7').contains(b)) && s[0] <= b'3')
        {
            path.push(
                (field[pos + 1] - b'0') * 64
                    + (field[pos + 2] - b'0') * 8
                    + (field[pos + 3] - b'0'),
            );
            pos += 4;
        } else {
            path.push(field[pos]);
            pos += 1;
        }
    }
    PathBuf::from(std::ffi::OsString::from_vec(path))
}

/// Check a selected cache entry against the active volume without following symlink ancestors.
pub fn tree_directory_is_current(root: &Path, selected: &Path) -> bool {
    let Ok(relative) = selected.strip_prefix(root) else {
        return false;
    };
    let mut dir = root.to_owned();
    if !std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
        return false;
    }
    for part in relative.components() {
        let std::path::Component::Normal(part) = part else {
            return false;
        };
        dir.push(part);
        if !std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
            return false;
        }
    }
    true
}

/// Read immediate child directories using directory-entry types without following links.
pub fn tree_children(dir: &Path) -> io::Result<Vec<PathBuf>> {
    tree_children_until(dir, || false)
}

pub fn tree_children_until(dir: &Path, cancelled: impl Fn() -> bool) -> io::Result<Vec<PathBuf>> {
    let mut children = Vec::new();
    for item in std::fs::read_dir(dir)? {
        if cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let Ok(item) = item else { continue };
        if item.file_type().is_ok_and(|k| k.is_dir()) {
            children.push(item.path());
        }
    }
    children.sort_by_cached_key(|p| {
        (
            p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase(),
            p.clone(),
        )
    });
    Ok(children)
}

pub fn volumes() -> Vec<Volume> {
    backend::volumes()
}

pub fn disk_space(path: &Path) -> Option<(u64, u64)> {
    backend::disk_space(path)
}

pub fn is_executable(info: &FileInfo) -> bool {
    backend::is_executable(info)
}

pub fn open_helper_command(path: &Path) -> (String, Vec<String>) {
    backend::open_helper_command(path)
}

fn is_cross_device(err: &io::Error) -> bool {
    match err.raw_os_error() {
        Some(18) => true,          // EXDEV
        Some(17) => cfg!(windows), // ERROR_NOT_SAME_DEVICE
        _ => false,
    }
}

#[cfg(unix)]
mod backend {
    use super::FileInfo;
    use crate::platform::security::Attributes;
    use std::collections::HashMap;
    use std::fs::Metadata;
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;

    pub fn names_case_sensitive() -> bool {
        true
    }

    pub fn attributes(_name: &str, meta: &Metadata, _is_symlink: bool, is_dir: bool) -> Attributes {
        use std::os::unix::fs::MetadataExt;
        let mode = meta.mode() & 0o777;
        Attributes {
            read_only: mode & 0o222 == 0,
            // Unix has no independent hidden file attribute. The panel applies
            // Far's TreatDotFilesAsHidden option to names separately.
            hidden: false,
            system: false,
            archive: true,
            directory: is_dir,
            mode,
            owner: user_name(meta.uid()),
            group: group_name(meta.gid()),
            nlink: meta.nlink(),
        }
    }

    pub fn allocation_size(meta: &Metadata) -> u64 {
        use std::os::unix::fs::MetadataExt;
        meta.blocks() * 512
    }

    pub fn alternate_name(_path: &Path, name: &str) -> String {
        super::short_dos_name(name)
    }

    pub fn symlink(target: &Path, link: &Path, _target_is_dir: bool) -> std::io::Result<()> {
        std::os::unix::fs::symlink(target, link)
    }

    pub fn is_executable(info: &FileInfo) -> bool {
        !info.is_dir && info.attributes.mode & 0o111 != 0 && !info.is_symlink
    }

    pub fn open_helper_command(path: &Path) -> (String, Vec<String>) {
        let p = path.to_string_lossy().to_string();
        if cfg!(target_os = "macos") {
            ("open".to_string(), vec![p])
        } else {
            ("xdg-open".to_string(), vec![p])
        }
    }

    pub fn disk_size(path: &Path) -> std::io::Result<super::DiskSize> {
        use std::os::unix::ffi::OsStrExt;
        let c = std::ffi::CString::new(path.as_os_str().as_bytes())
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidInput, err))?;
        unsafe {
            let mut st: libc::statvfs = std::mem::zeroed();
            if libc::statvfs(c.as_ptr(), &mut st) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            let fr = if st.f_frsize == 0 {
                st.f_bsize
            } else {
                st.f_frsize
            } as u64;
            Ok(super::DiskSize {
                cluster_size: Some(fr),
                user_total: st.f_blocks as u64 * fr,
                total_free: st.f_bfree as u64 * fr,
                user_free: st.f_bavail as u64 * fr,
            })
        }
    }

    pub fn disk_space(path: &Path) -> Option<(u64, u64)> {
        disk_size(path)
            .ok()
            .map(|size| (size.user_total, size.user_free))
    }

    pub fn volumes() -> Vec<super::Volume> {
        let mut vols = Vec::new();
        let home = crate::platform::env::home();
        vols.push(volume_of("Home", "home", &home, super::VolumeKind::Fixed));
        vols.push(volume_of(
            "/",
            "root",
            Path::new("/"),
            super::VolumeKind::Fixed,
        ));
        for (mount, kind) in mounts() {
            if mount == Path::new("/") || mount == home {
                continue;
            }
            let name = mount.to_string_lossy().to_string();
            vols.push(volume_of(&name, "", &mount, kind));
        }
        vols
    }

    fn volume_of(name: &str, label: &str, root: &Path, kind: super::VolumeKind) -> super::Volume {
        let (total, free) = disk_space(root)
            .map(|(t, f)| (Some(t), Some(f)))
            .unwrap_or((None, None));
        super::Volume {
            name: name.to_string(),
            label: label.to_string(),
            root: root.to_path_buf(),
            kind,
            total,
            free,
        }
    }

    fn mounts() -> Vec<(PathBuf, super::VolumeKind)> {
        #[cfg(target_os = "linux")]
        {
            return linux_mounts();
        }
        #[cfg(not(target_os = "linux"))]
        {
            bsd_mounts()
        }
    }

    #[cfg(target_os = "linux")]
    fn linux_mounts() -> Vec<(PathBuf, super::VolumeKind)> {
        let text = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
        let skip = [
            "proc",
            "sysfs",
            "devtmpfs",
            "devpts",
            "cgroup",
            "cgroup2",
            "pstore",
            "bpf",
            "tracefs",
            "debugfs",
            "securityfs",
            "configfs",
            "fusectl",
            "mqueue",
            "hugetlbfs",
            "autofs",
            "binfmt_misc",
            "rpc_pipefs",
            "nsfs",
            "ramfs",
            "overlay",
        ];
        let mut out = Vec::new();
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            let _dev = parts.next();
            let Some(mnt) = parts.next() else { continue };
            let Some(fstype) = parts.next() else { continue };
            if skip.contains(&fstype) {
                continue;
            }
            let mnt = unescape_mount(mnt);
            if mnt.starts_with("/proc") || mnt.starts_with("/sys") || mnt.starts_with("/dev") {
                continue;
            }
            let kind = if fstype == "nfs" || fstype == "cifs" || fstype == "smbfs" || fstype == "9p"
            {
                super::VolumeKind::Remote
            } else if fstype == "tmpfs" {
                super::VolumeKind::Ram
            } else if fstype == "iso9660" || fstype == "udf" {
                super::VolumeKind::CdRom
            } else if fstype == "vfat" || fstype == "exfat" || fstype == "ntfs" || fstype == "msdos"
            {
                super::VolumeKind::Removable
            } else {
                super::VolumeKind::Fixed
            };
            let path = PathBuf::from(mnt);
            if !out.iter().any(|(p, _)| p == &path) {
                out.push((path, kind));
            }
        }
        out
    }

    #[cfg(target_os = "linux")]
    fn unescape_mount(s: &str) -> String {
        let mut out = String::new();
        let b = s.as_bytes();
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'\\' && i + 3 < b.len() {
                let oct = &s[i + 1..i + 4];
                if let Ok(v) = u8::from_str_radix(oct, 8) {
                    out.push(v as char);
                    i += 4;
                    continue;
                }
            }
            out.push(b[i] as char);
            i += 1;
        }
        out
    }

    #[cfg(not(target_os = "linux"))]
    fn bsd_mounts() -> Vec<(PathBuf, super::VolumeKind)> {
        let output = std::process::Command::new("mount").output();
        let Ok(output) = output else {
            return Vec::new();
        };
        let text = String::from_utf8_lossy(&output.stdout);
        let mut out = Vec::new();
        for line in text.lines() {
            let Some(start) = line.find(" on ") else {
                continue;
            };
            let rest = &line[start + 4..];
            let Some(end) = rest.find(" (") else { continue };
            let mnt = &rest[..end];
            if mnt == "/" || mnt.starts_with("/dev") || mnt.starts_with("/System") {
                continue;
            }
            let path = PathBuf::from(mnt);
            if !out.iter().any(|(p, _)| p == &path) {
                out.push((path, super::VolumeKind::Fixed));
            }
        }
        out
    }

    fn user_name(uid: u32) -> String {
        users()
            .get(&uid)
            .cloned()
            .unwrap_or_else(|| uid.to_string())
    }

    fn group_name(gid: u32) -> String {
        groups()
            .get(&gid)
            .cloned()
            .unwrap_or_else(|| gid.to_string())
    }

    fn users() -> &'static HashMap<u32, String> {
        static MAP: OnceLock<HashMap<u32, String>> = OnceLock::new();
        MAP.get_or_init(|| parse_id_file("/etc/passwd", 2))
    }

    fn groups() -> &'static HashMap<u32, String> {
        static MAP: OnceLock<HashMap<u32, String>> = OnceLock::new();
        MAP.get_or_init(|| parse_id_file("/etc/group", 2))
    }

    fn parse_id_file(path: &str, id_field: usize) -> HashMap<u32, String> {
        let mut map = HashMap::new();
        let Ok(text) = std::fs::read_to_string(path) else {
            return map;
        };
        for line in text.lines() {
            if line.starts_with('#') {
                continue;
            }
            let cols: Vec<&str> = line.split(':').collect();
            if cols.len() <= id_field {
                continue;
            }
            if let Ok(id) = cols[id_field].parse::<u32>() {
                map.entry(id).or_insert_with(|| cols[0].to_string());
            }
        }
        map
    }
}

#[cfg(windows)]
mod backend {
    use super::{FileInfo, Volume, VolumeKind};
    use crate::platform::security::Attributes;
    use std::fs::Metadata;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::MetadataExt;
    use std::path::Path;

    const READONLY: u32 = 0x1;
    const HIDDEN: u32 = 0x2;
    const SYSTEM: u32 = 0x4;
    const DIRECTORY: u32 = 0x10;
    const ARCHIVE: u32 = 0x20;

    pub fn names_case_sensitive() -> bool {
        false
    }

    pub fn attributes(name: &str, meta: &Metadata, is_symlink: bool, is_dir: bool) -> Attributes {
        let bits = meta.file_attributes();
        let read_only = bits & READONLY != 0;
        let mode = if is_dir {
            if read_only {
                0o555
            } else {
                0o755
            }
        } else if read_only {
            0o444
        } else {
            0o644
        };
        let _ = (name, is_symlink);
        Attributes {
            read_only,
            hidden: bits & HIDDEN != 0,
            system: bits & SYSTEM != 0,
            archive: bits & ARCHIVE != 0,
            directory: is_dir || bits & DIRECTORY != 0,
            mode,
            owner: String::new(),
            group: String::new(),
            nlink: 1,
        }
    }

    pub fn allocation_size(meta: &Metadata) -> u64 {
        meta.len()
    }

    pub fn alternate_name(path: &Path, name: &str) -> String {
        short_path(path).unwrap_or_else(|| super::short_dos_name(name))
    }

    fn short_path(path: &Path) -> Option<String> {
        use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;
        let wide: Vec<u16> = std::ffi::OsStr::new(path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut buf = vec![0u16; 1024];
        let n = unsafe { GetShortPathNameW(wide.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
        if n == 0 || n as usize >= buf.len() {
            return None;
        }
        buf.truncate(n as usize);
        let full = String::from_utf16_lossy(&buf);
        full.rsplit(['\\', '/']).next().map(|s| s.to_string())
    }

    pub fn symlink(target: &Path, link: &Path, target_is_dir: bool) -> std::io::Result<()> {
        if target_is_dir {
            std::os::windows::fs::symlink_dir(target, link)
        } else {
            std::os::windows::fs::symlink_file(target, link)
        }
    }

    pub fn is_executable(info: &FileInfo) -> bool {
        if info.is_dir {
            return false;
        }
        matches!(
            Path::new(&info.name)
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase())
                .as_deref(),
            Some("exe" | "bat" | "cmd" | "com")
        )
    }

    pub fn open_helper_command(path: &Path) -> (String, Vec<String>) {
        (
            "cmd".to_string(),
            vec![
                "/C".to_string(),
                "start".to_string(),
                "".to_string(),
                path.to_string_lossy().to_string(),
            ],
        )
    }

    pub fn disk_size(path: &Path) -> std::io::Result<super::DiskSize> {
        match disk_space(path) {
            Some((total, free)) => Ok(super::DiskSize {
                cluster_size: None,
                user_total: total,
                total_free: free,
                user_free: free,
            }),
            None => Err(std::io::Error::other("disk size")),
        }
    }

    pub fn disk_space(path: &Path) -> Option<(u64, u64)> {
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let wide: Vec<u16> = std::ffi::OsStr::new(path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut free = 0u64;
        let mut total = 0u64;
        let ok = unsafe {
            GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, std::ptr::null_mut())
        };
        if ok == 0 {
            None
        } else {
            Some((total, free))
        }
    }

    pub fn volumes() -> Vec<Volume> {
        use windows_sys::Win32::Storage::FileSystem::{
            GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW, DRIVE_CDROM, DRIVE_FIXED,
            DRIVE_RAMDISK, DRIVE_REMOTE, DRIVE_REMOVABLE,
        };
        let mask = unsafe { GetLogicalDrives() };
        let mut vols = Vec::new();
        for i in 0..26u32 {
            if mask & (1 << i) == 0 {
                continue;
            }
            let letter = (b'A' + i as u8) as char;
            let root = format!("{letter}:\\");
            let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
            let kind_n = unsafe { GetDriveTypeW(wide.as_ptr()) };
            let kind = match kind_n {
                DRIVE_REMOVABLE => VolumeKind::Removable,
                DRIVE_FIXED => VolumeKind::Fixed,
                DRIVE_REMOTE => VolumeKind::Remote,
                DRIVE_CDROM => VolumeKind::CdRom,
                DRIVE_RAMDISK => VolumeKind::Ram,
                _ => VolumeKind::Unknown,
            };
            let mut label_buf = vec![0u16; 64];
            let _ = unsafe {
                GetVolumeInformationW(
                    wide.as_ptr(),
                    label_buf.as_mut_ptr(),
                    label_buf.len() as u32,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                )
            };
            let label_end = label_buf
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(label_buf.len());
            let label = String::from_utf16_lossy(&label_buf[..label_end]);
            let (total, free) = disk_space(Path::new(&root))
                .map(|(t, f)| (Some(t), Some(f)))
                .unwrap_or((None, None));
            vols.push(Volume {
                name: format!("{letter}:"),
                label,
                root: PathBuf::from(&root),
                kind,
                total,
                free,
            });
        }
        vols
    }

    use std::path::PathBuf;
}

pub fn short_dos_name(name: &str) -> String {
    if name == "." || name == ".." {
        return name.to_string();
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i + 1..]),
        _ => (name, ""),
    };
    let stem: String = stem
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(8)
        .collect();
    let ext: String = ext
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(3)
        .collect();
    let stem = if stem.len() > 6 {
        format!("{}~1", &stem[..6])
    } else {
        stem
    };
    if ext.is_empty() {
        stem.to_ascii_uppercase()
    } else {
        format!("{}.{}", stem.to_ascii_uppercase(), ext.to_ascii_uppercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[cfg(target_os="linux")]
    #[test]
    fn mountinfo_roots_preserves_escaped_mount_names_and_nested_mounts() {
        use std::os::unix::ffi::OsStrExt;
        let roots=mountinfo_roots(b"11 8 0:1 / / rw - tmpfs tmpfs rw\n12 11 0:2 / /my\\040disk rw - ext4 dev rw\n13 12 0:2 / /my\\040disk/\\377 rw - ext4 dev rw\n");
        assert_eq!(roots[0],Path::new("/"));
        assert_eq!(roots[1],Path::new("/my disk"));
        assert_eq!(roots[2].as_os_str().as_bytes(),b"/my disk/\xff");
    }
    #[test]
    fn metadata_change_time_preserves_native_nanoseconds() {
        use std::os::unix::fs::MetadataExt;
        let scratch = Scratch::new("ctime-precision");
        let path = scratch.0.join("item");
        std::fs::write(&path, b"a").unwrap();
        let native = std::fs::metadata(&path).unwrap();
        let expected = SystemTime::UNIX_EPOCH
            + std::time::Duration::new(native.ctime() as u64, native.ctime_nsec() as u32);
        assert_eq!(metadata(&path).unwrap().changed, Some(expected));
    }

    #[test]
    fn short_name_fits_8_3() {
        let s = short_dos_name("longfilename.txt");
        assert!(s.len() <= 12);
        assert!(s.ends_with(".TXT"));
    }

    #[test]
    fn list_temp() {
        let dir = std::env::temp_dir().join(format!("rc-fs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), b"hi").unwrap();
        let list = read_directory(&dir).unwrap();
        assert!(list.iter().any(|f| f.name == "a.txt"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    struct Scratch(PathBuf);
    impl Scratch {
        fn new(label: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "rc-{label}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn description_replace_never_removes_colliding_sibling() {
        let dir = Scratch::new("diz-collision");
        let dest = dir.0.join("Descript.ion");
        std::fs::write(&dest, b"old").unwrap();
        let pid = std::process::id();
        let candidates: Vec<_> = (0..32)
            .map(|n| {
                let old = dir.0.join(format!(".Descript.ion.rustcommander-{pid}-{n}"));
                let new = dir.0.join(format!(".rcdiz-{pid}-{n}"));
                std::fs::write(&old, b"owned by another process").unwrap();
                std::fs::write(&new, b"owned by another process").unwrap();
                (old, new)
            })
            .collect();
        replace_bytes(&dest, b"new", false).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"new");
        for (old, new) in candidates {
            assert_eq!(std::fs::read(old).unwrap(), b"owned by another process");
            assert_eq!(std::fs::read(new).unwrap(), b"owned by another process");
        }
    }

    #[test]
    fn description_replace_handles_maximum_length_basename() {
        let dir = Scratch::new("diz-name");
        let dest = dir.0.join("a".repeat(240));
        std::fs::write(&dest, b"old").unwrap();
        replace_bytes(&dest, b"new", false).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"new");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn description_replace_preserves_private_mode_owner_and_xattr() {
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let dir = Scratch::new("diz-metadata");
        let dest = dir.0.join("Descript.ion");
        std::fs::write(&dest, b"private").unwrap();
        std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o600)).unwrap();
        let name = std::ffi::CString::new("user.rustcommander.test").unwrap();
        let cpath = std::ffi::CString::new(dest.as_os_str().as_bytes()).unwrap();
        let value = b"keep";
        let rc = unsafe {
            libc::setxattr(
                cpath.as_ptr(),
                name.as_ptr(),
                value.as_ptr().cast(),
                value.len(),
                0,
            )
        };
        assert_eq!(
            rc,
            0,
            "test filesystem must support user xattrs: {}",
            io::Error::last_os_error()
        );
        let before = std::fs::metadata(&dest).unwrap();
        replace_bytes(&dest, b"new private contents", false).unwrap();
        let after = std::fs::metadata(&dest).unwrap();
        assert_eq!(after.mode() & 0o777, 0o600);
        assert_eq!((after.uid(), after.gid()), (before.uid(), before.gid()));
        let mut got = [0u8; 32];
        let len = unsafe {
            libc::getxattr(
                cpath.as_ptr(),
                name.as_ptr(),
                got.as_mut_ptr().cast(),
                got.len(),
            )
        };
        assert_eq!(
            len,
            4,
            "xattr must survive replacement: {}",
            io::Error::last_os_error()
        );
        assert_eq!(&got[..len as usize], b"keep");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn description_replace_preserves_posix_acl() {
        use std::os::unix::ffi::OsStrExt;
        let dir = Scratch::new("diz-acl");
        let dest = dir.0.join("Descript.ion");
        std::fs::write(&dest, b"old").unwrap();
        let path = std::ffi::CString::new(dest.as_os_str().as_bytes()).unwrap();
        let name = std::ffi::CString::new("system.posix_acl_access").unwrap();
        let mut acl = 2u32.to_le_bytes().to_vec();
        for (tag, perm, id) in [
            (1u16, 6u16, u32::MAX),
            (2, 4, 65534),
            (4, 0, u32::MAX),
            (16, 4, u32::MAX),
            (32, 0, u32::MAX),
        ] {
            acl.extend_from_slice(&tag.to_le_bytes());
            acl.extend_from_slice(&perm.to_le_bytes());
            acl.extend_from_slice(&id.to_le_bytes());
        }
        let rc = unsafe {
            libc::setxattr(
                path.as_ptr(),
                name.as_ptr(),
                acl.as_ptr().cast(),
                acl.len(),
                0,
            )
        };
        assert_eq!(
            rc,
            0,
            "test filesystem must support POSIX ACLs: {}",
            io::Error::last_os_error()
        );
        replace_bytes(&dest, b"new", false).unwrap();
        let mut actual = vec![0u8; acl.len()];
        let len = unsafe {
            libc::getxattr(
                path.as_ptr(),
                name.as_ptr(),
                actual.as_mut_ptr().cast(),
                actual.len(),
            )
        };
        assert_eq!(
            len as usize,
            acl.len(),
            "ACL must survive replacement: {}",
            io::Error::last_os_error()
        );
        assert_eq!(actual, acl);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn description_replace_does_not_inherit_new_directory_acl() {
        use std::os::unix::ffi::OsStrExt;
        let dir = Scratch::new("diz-default-acl");
        let dest = dir.0.join("Descript.ion");
        std::fs::write(&dest, b"old").unwrap();
        let dir_path = std::ffi::CString::new(dir.0.as_os_str().as_bytes()).unwrap();
        let file_path = std::ffi::CString::new(dest.as_os_str().as_bytes()).unwrap();
        let default_name = std::ffi::CString::new("system.posix_acl_default").unwrap();
        let access_name = std::ffi::CString::new("system.posix_acl_access").unwrap();
        let mut acl = 2u32.to_le_bytes().to_vec();
        for (tag, perm, id) in [
            (1u16, 7u16, u32::MAX),
            (2, 4, 65534),
            (4, 0, u32::MAX),
            (16, 4, u32::MAX),
            (32, 0, u32::MAX),
        ] {
            acl.extend_from_slice(&tag.to_le_bytes());
            acl.extend_from_slice(&perm.to_le_bytes());
            acl.extend_from_slice(&id.to_le_bytes());
        }
        let rc = unsafe {
            libc::setxattr(
                dir_path.as_ptr(),
                default_name.as_ptr(),
                acl.as_ptr().cast(),
                acl.len(),
                0,
            )
        };
        assert_eq!(
            rc,
            0,
            "test filesystem must support default ACLs: {}",
            io::Error::last_os_error()
        );
        replace_bytes(&dest, b"new", false).unwrap();
        let len = unsafe {
            libc::getxattr(
                file_path.as_ptr(),
                access_name.as_ptr(),
                std::ptr::null_mut(),
                0,
            )
        };
        assert_eq!(len, -1, "an inherited ACL was published");
        assert_eq!(
            io::Error::last_os_error().raw_os_error(),
            Some(libc::ENODATA)
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn description_replace_rejects_fifo_without_blocking() {
        description_fifo_error(|path| replace_bytes(path, b"new", false));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn reading_description_list_rejects_fifo_without_blocking() {
        description_fifo_error(|path| {
            let mut list = crate::dizlist::DizList::new();
            list.read(path.parent().unwrap(), Some(path), &crate::config::DizSettings {
                ansi_by_default: true, ..Default::default()
            }, true)
        });
    }

    #[cfg(target_os = "linux")]
    fn description_fifo_error(operation: fn(&Path) -> io::Result<()>) {
        use std::os::unix::ffi::OsStrExt;
        let dir = Scratch::new("diz-fifo");
        let fifo = dir.0.join("Descript.ion");
        let cpath = std::ffi::CString::new(fifo.as_os_str().as_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(cpath.as_ptr(), 0o600) }, 0);
        let (sender, receiver) = std::sync::mpsc::channel();
        let path = fifo.clone();
        let worker = std::thread::spawn(move || {
            sender.send(operation(&path)).unwrap();
        });
        let immediate = receiver.recv_timeout(std::time::Duration::from_millis(300));
        if immediate.is_err() {
            let writer = unsafe { libc::open(cpath.as_ptr(), libc::O_RDWR | libc::O_NONBLOCK) };
            if writer >= 0 {
                unsafe { libc::close(writer) };
            }
        }
        let prompt = immediate.is_ok();
        let result = match immediate {
            Ok(result) => result,
            Err(_) => receiver
                .recv_timeout(std::time::Duration::from_secs(2))
                .expect("worker must be released"),
        };
        worker.join().unwrap();
        assert!(result.is_err());
        assert!(prompt, "FIFO rejection blocked in open");
    }

    #[test]
    fn enum_files_skips_dot_dot() {
        let dir = Scratch::new("enum");
        std::fs::write(dir.0.join("a.txt"), b"a").unwrap();
        std::fs::create_dir(dir.0.join("sub")).unwrap();
        let names: Vec<String> = enum_files(&dir.0)
            .unwrap()
            .into_iter()
            .map(|d| d.file_name)
            .collect();
        assert!(names.contains(&"a.txt".to_string()));
        assert!(names.contains(&"sub".to_string()));
        assert!(!names.iter().any(|n| n == "." || n == ".."));
    }

    #[cfg(unix)]
    #[test]
    fn symlink_is_not_followed_when_scan_symlink_is_false() {
        let dir = Scratch::new("link");
        let target = dir.0.join("target.bin");
        std::fs::write(&target, vec![7u8; 1000]).unwrap();
        let link = dir.0.join("link.bin");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let link_info = get_find_data(&link, false).unwrap();
        assert_eq!(link_info.file_name, "link.bin");
        assert_eq!(link_info.reparse_tag, REPARSE_TAG_SYMLINK);
        assert!(
            link_info.file_size < 1000,
            "lstat size {}",
            link_info.file_size
        );
        let followed = get_find_data(&link, true).unwrap();
        assert_eq!(followed.file_name, "link.bin");
        assert_eq!(followed.file_size, 1000);
        assert_eq!(followed.reparse_tag, 0);
    }

    #[test]
    fn move_file_on_same_device_moves_and_exdev_is_cross_device() {
        let err = io::Error::from_raw_os_error(18);
        assert!(is_cross_device(&err));
        let dir = Scratch::new("move");
        let src = dir.0.join("src.txt");
        let dst = dir.0.join("dst.txt");
        std::fs::write(&src, b"move-me").unwrap();
        assert_eq!(move_file(&src, &dst).unwrap(), RenameOutcome::Moved);
        assert!(!exists(&src));
        assert_eq!(std::fs::read(&dst).unwrap(), b"move-me");
    }

    #[cfg(unix)]
    #[test]
    fn move_file_across_devices_returns_cross_device() {
        use std::os::unix::fs::MetadataExt;
        let home = match std::env::var_os("HOME") {
            Some(h) => PathBuf::from(h),
            None => return,
        };
        let temp = std::env::temp_dir();
        let Ok(temp_meta) = std::fs::metadata(&temp) else {
            return;
        };
        let Ok(home_meta) = std::fs::metadata(&home) else {
            return;
        };
        if temp_meta.dev() == home_meta.dev() {
            return;
        }
        let src_dir = Scratch::new("xdev-src");
        let dst_dir = home.join(format!(".rc-xdev-{}", std::process::id()));
        std::fs::create_dir_all(&dst_dir).unwrap();
        let src = src_dir.0.join("src.txt");
        let dst = dst_dir.join("dst.txt");
        std::fs::write(&src, b"cross").unwrap();
        let outcome = move_file(&src, &dst).unwrap();
        let _ = std::fs::remove_dir_all(&dst_dir);
        assert_eq!(outcome, RenameOutcome::CrossDevice);
        assert!(exists(&src));
    }

    #[test]
    fn enum_streams_is_empty_for_a_normal_file_and_errors_when_missing() {
        let dir = Scratch::new("streams");
        let file = dir.0.join("plain.txt");
        std::fs::write(&file, b"abc").unwrap();
        assert!(enum_streams(&file).unwrap().is_empty());
        assert!(enum_streams(&dir.0.join("missing.txt")).is_err());
    }

    #[test]
    fn set_file_encryption_fails_on_linux_and_keeps_bytes() {
        let dir = Scratch::new("efs");
        let file = dir.0.join("secret.txt");
        std::fs::write(&file, b"unchanged").unwrap();
        assert!(set_file_encryption(&file, true).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"unchanged");
    }

    #[test]
    fn get_short_path_name_of_longname_fits_8_3() {
        let short = get_short_path_name(Path::new("longname.txt"));
        let name = short.rsplit(['/', '\\']).next().unwrap();
        assert_eq!(name, "LONGNA~1.TXT");
    }

    #[test]
    fn copy_file_preserves_source_through_aliases() {
        let dir = Scratch::new("aliases");
        let source = dir.0.join("source");
        std::fs::write(&source, b"keep").unwrap();
        let hard = dir.0.join("hard");
        std::fs::hard_link(&source, &hard).unwrap();
        let sym = dir.0.join("symbolic");
        symlink(&source, &sym, false).unwrap();
        for alias in [&source, &hard, &sym] {
            assert!(copy_file(&source, alias, CopyFlag::AllowOverwrite, None).is_err());
            assert_eq!(std::fs::read(&source).unwrap(), b"keep");
        }
    }

    #[test]
    fn copy_file_preserves_dangling_destination_with_no_overwrite() {
        let dir = Scratch::new("dangling");
        let source = dir.0.join("source");
        std::fs::write(&source, b"bytes").unwrap();
        let missing = dir.0.join("missing");
        let link = dir.0.join("link");
        symlink(&missing, &link, false).unwrap();
        assert_eq!(
            copy_file(&source, &link, CopyFlag::FailIfExists, None)
                .unwrap_err()
                .kind(),
            io::ErrorKind::AlreadyExists
        );
        assert!(!missing.exists());
    }

    #[test]
    fn copy_file_honors_fail_if_exists_and_overwrite() {
        let dir = Scratch::new("copy");
        let src = dir.0.join("src.txt");
        let dst = dir.0.join("dst.txt");
        std::fs::write(&src, b"new").unwrap();
        std::fs::write(&dst, b"old").unwrap();
        assert!(copy_file(&src, &dst, CopyFlag::FailIfExists, None).is_err());
        assert_eq!(std::fs::read(&dst).unwrap(), b"old");
        let mut seen = 0u64;
        let n = copy_file(
            &src,
            &dst,
            CopyFlag::AllowOverwrite,
            Some(&mut |p| seen = p.transferred),
        )
        .unwrap();
        assert_eq!(n, 3);
        assert_eq!(seen, 3);
        assert_eq!(std::fs::read(&dst).unwrap(), b"new");
        let into = dir.0.join("into");
        std::fs::create_dir(&into).unwrap();
        let into_slash = PathBuf::from(format!("{}/", into.display()));
        copy_file(&src, &into_slash, CopyFlag::AllowOverwrite, None).unwrap();
        assert_eq!(std::fs::read(into.join("src.txt")).unwrap(), b"new");
    }

    #[test]
    fn delete_file_removes_and_treats_missing_as_done() {
        let dir = Scratch::new("del");
        let file = dir.0.join("gone.txt");
        std::fs::write(&file, b"x").unwrap();
        delete_file(&file).unwrap();
        assert!(!exists(&file));
        delete_file(&file).unwrap();
    }

    #[test]
    fn remove_directory_refuses_a_non_empty_directory() {
        let dir = Scratch::new("rmdir");
        let nested = dir.0.join("empty");
        create_directory(&nested).unwrap();
        std::fs::write(nested.join("file"), b"x").unwrap();
        assert!(remove_directory(&nested).is_err());
        std::fs::remove_file(nested.join("file")).unwrap();
        remove_directory(&nested).unwrap();
        assert!(!exists(&nested));
    }

    #[test]
    fn directory_queries_and_attributes_round_trip() {
        let dir = Scratch::new("attr");
        let file = dir.0.join("mode.txt");
        std::fs::write(&file, b"m").unwrap();
        assert!(exists(&file));
        assert!(is_file(&file));
        assert!(!is_directory(&file));
        assert!(is_directory(&dir.0));
        assert!(is_not_empty_directory(&dir.0).unwrap());
        let empty = dir.0.join("empty");
        create_directory(&empty).unwrap();
        assert!(!is_not_empty_directory(&empty).unwrap());
        assert!(is_not_empty_directory(&file).is_err());
        let mut attr = get_file_attributes(&file).unwrap();
        attr.mode = 0o600;
        attr.read_only = false;
        set_file_attributes(&file, &attr).unwrap();
        assert_eq!(get_file_attributes(&file).unwrap().mode & 0o777, 0o600);
    }

    #[test]
    fn links_disk_size_and_long_name() {
        let dir = Scratch::new("misc");
        let file = dir.0.join("data.txt");
        std::fs::write(&file, b"data").unwrap();
        let hard = dir.0.join("data-hard.txt");
        create_hard_link(&hard, &file).unwrap();
        assert_eq!(std::fs::read(&hard).unwrap(), b"data");
        let link = dir.0.join("data-link");
        create_symbolic_link(&link, &file, false).unwrap();
        assert_eq!(std::fs::read_link(&link).unwrap(), file);
        let size = get_disk_size(&dir.0).unwrap();
        assert!(size.user_total > 0);
        assert!(size.user_free <= size.total_free);
        assert!(size.total_free <= size.user_total);
        let long = get_long_path_name(&file).unwrap();
        assert!(long.ends_with("data.txt"));
        assert!(exists(&long));
        move_to_recycle_bin(&file).unwrap();
        assert!(!exists(&file));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn move_to_trash_preserves_each_concurrent_duplicate() {
        let dir = TestScratchDir::new();
        let trash = dir.file("trash");
        std::fs::create_dir(&trash).unwrap();
        std::fs::write(trash.join("same"), b"earlier").unwrap();
        std::thread::scope(|scope| {
            for i in 0..8 {
                let parent = dir.file(&format!("parent-{i}"));
                std::fs::create_dir(&parent).unwrap();
                let src = parent.join("same");
                std::fs::write(&src, [i]).unwrap();
                let trash = &trash;
                scope.spawn(move || move_to_trash_in(&src, trash).unwrap());
            }
        });
        let mut copies: Vec<_> = std::fs::read_dir(&trash).unwrap()
            .map(|entry| std::fs::read(entry.unwrap().path()).unwrap()).collect();
        copies.sort();
        let mut expected: Vec<_> = (0..8).map(|i| vec![i]).collect();
        expected.push(b"earlier".to_vec());
        assert_eq!(copies, expected);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn move_to_trash_preserves_cross_device_link_and_raw_filename() {
        use std::os::unix::{ffi::OsStrExt, fs::MetadataExt};
        let source = TestScratchDir::new();
        let other_root = Path::new("/dev/shm");
        let Ok(meta) = other_root.metadata() else { return };
        if meta.dev() == source.0.metadata().unwrap().dev() { return; }
        let path = other_root.join(source.0.file_name().unwrap());
        std::fs::create_dir(&path).unwrap();
        let trash = TestScratchDir(path);
        let dir = source.file("folder");
        std::fs::create_dir(&dir).unwrap();
        let raw = std::ffi::OsStr::from_bytes(b"raw-\xff");
        std::fs::write(dir.join(raw), b"contents").unwrap();
        std::fs::hard_link(dir.join(raw), dir.join("same-inode")).unwrap();
        std::os::unix::fs::symlink(raw, dir.join("link")).unwrap();
        move_to_trash_in(&dir, &trash.0).unwrap();
        assert!(!dir.exists());
        assert_eq!(std::fs::read(trash.file("folder").join(raw)).unwrap(), b"contents");
        assert_eq!(trash.file("folder").join(raw).metadata().unwrap().ino(),
                   trash.file("folder/same-inode").metadata().unwrap().ino());
        assert_eq!(std::fs::read_link(trash.file("folder/link")).unwrap(), Path::new(raw));
        let blocked = source.file("with-socket");
        std::fs::create_dir(&blocked).unwrap();
        std::fs::write(blocked.join("keep"), b"keep").unwrap();
        let _socket = std::os::unix::net::UnixListener::bind(blocked.join("socket")).unwrap();
        assert_eq!(move_to_trash_in(&blocked, &trash.0).unwrap_err().kind(), io::ErrorKind::Unsupported);
        assert_eq!(std::fs::read(blocked.join("keep")).unwrap(), b"keep");
        assert!(blocked.join("socket").exists());
        assert_eq!(std::fs::read_dir(&trash.0).unwrap().count(), 1);
        let dangling = source.file("dangling");
        std::os::unix::fs::symlink("missing", &dangling).unwrap();
        move_to_trash_in(&dangling, &trash.0).unwrap();
        assert_eq!(std::fs::read_link(trash.file("dangling")).unwrap(), Path::new("missing"));
    }

    #[test]
    fn current_directory_round_trip() {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = LOCK.lock().unwrap();
        let dir = Scratch::new("cwd");
        let prev = get_current_directory();
        set_current_directory(&dir.0).unwrap();
        let now = get_current_directory();
        let restored = set_current_directory(&prev);
        assert!(now.ends_with(dir.0.file_name().unwrap()));
        restored.unwrap();
    }
}
