//! Bounded regular-file transfers. Publish the staged result only after all bytes are durable.
use super::{
    fs,
    fs_move::{self, Source},
};
use std::{
    fs::{File, Metadata, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const CHUNK: usize = 256 * 1024;

#[derive(Debug)]
pub(crate) struct StagedCopy {
    source: Source,
    source_path: PathBuf,
    followed: Source,
    destination: PathBuf,
    original_destination: Option<Source>,
    metadata: Metadata,
    input: File,
    prefix: Option<File>,
    output: File,
    stage: fs_move::Stage,
    remove_source: bool,
    preserve_owner: bool,
    pub(crate) transferred: u64,
    pub(crate) total: u64,
    source_size: u64,
    buffer: Vec<u8>,
}

fn open_regular(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other(format!(
            "Not a regular file: {}",
            path.display()
        )));
    }
    Ok(file)
}

impl StagedCopy {
    pub(crate) fn new_destination_collision(&self) -> Option<(PathBuf, PathBuf, bool)> {
        self.original_destination.is_none().then(|| {
            (
                self.source_path.clone(),
                self.destination.clone(),
                self.remove_source,
            )
        })
    }
    pub(crate) fn source_size(&self) -> u64 {
        self.source_size
    }
    pub(crate) fn source_transferred(&self) -> u64 {
        self.transferred
            .saturating_sub(self.total - self.source_size)
            .min(self.source_size)
    }
    pub(crate) fn new(
        src: &Path,
        dst: &Path,
        exists: bool,
        append: bool,
        remove_source: bool,
        preserve_owner: bool,
    ) -> io::Result<Self> {
        let source = Source::capture(src)?;
        let followed = Source::capture_followed(src)?;
        let input = open_regular(src)?;
        let source_meta = input.metadata()?;
        let source_size = source_meta.len();
        let original_destination = if exists {
            Some(Source::capture(dst)?)
        } else {
            None
        };
        if exists && fs::is_directory(dst) {
            return Err(io::Error::other("Destination is a directory"));
        }
        let prefix = if append {
            if fs::metadata(dst)?.is_symlink {
                return Err(io::Error::other("Cannot append to a symbolic link"));
            }
            Some(open_regular(dst)?)
        } else {
            None
        };
        let metadata = if let Some(old) = &prefix {
            old.metadata()?
        } else {
            source_meta
        };
        let prefix_size = if append { metadata.len() } else { 0 };
        let stage = fs_move::Stage::new(dst.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
        let output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(stage.entry())?;
        Ok(Self {
            source,
            source_path: src.into(),
            followed,
            destination: dst.into(),
            original_destination,
            input,
            prefix,
            metadata,
            output,
            stage,
            remove_source,
            preserve_owner,
            source_size,
            transferred: 0,
            total: source_size.saturating_add(prefix_size),
            buffer: vec![0; CHUNK],
        })
    }

    /// Report source bytes on completion. An append also stages the original destination incrementally.
    pub(crate) fn advance(&mut self) -> io::Result<Option<u64>> {
        let mut room = self.buffer.len();
        while room != 0 && self.transferred < self.total {
            let input = self.prefix.as_mut().unwrap_or(&mut self.input);
            let count = input.read(&mut self.buffer[..room])?;
            if count == 0 {
                if self.prefix.take().is_some() {
                    continue;
                }
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "Source changed during transfer",
                ));
            }
            self.output.write_all(&self.buffer[..count])?;
            self.transferred += count as u64;
            room -= count;
        }
        if self.transferred < self.total {
            return Ok(None);
        }
        self.source.check(true)?;
        self.followed.check(true)?;
        if let Some(existing) = &self.original_destination {
            existing.check(true)?;
        }
        if self.preserve_owner {
            #[cfg(target_os = "linux")]
            fs::copy_description_metadata(&self.input, &self.output)?;
            #[cfg(not(target_os = "linux"))]
            self.output.set_permissions(self.metadata.permissions())?;
        } else {
            let mut permissions = self.metadata.permissions();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                permissions.set_mode(permissions.mode() & 0o1777);
            }
            self.output.set_permissions(permissions)?;
        }
        self.output.set_times(
            std::fs::FileTimes::new()
                .set_accessed(self.metadata.accessed()?)
                .set_modified(self.metadata.modified()?),
        )?;
        self.output.sync_all()?;
        if self.original_destination.is_some() {
            std::fs::rename(self.stage.entry(), &self.destination)?;
        } else {
            fs_move::rename_new(&self.stage.entry(), &self.destination)?;
        }
        if self.remove_source {
            self.source.remove_file()?;
        }
        Ok(Some(self.source_size))
    }
}
