//! Temporary selection lists kept alive until the command releases its last handle.
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug)]
pub(crate) struct CommandList(pub PathBuf);

impl CommandList {
    pub fn write(contents: &[u8]) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        loop {
            let path = super::env::temp_dir().join(format!(
                "rc-selection-{}-{}.lst",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match options.open(&path) {
                Ok(mut file) => {
                    let list = Self(path);
                    file.write_all(contents)?;
                    file.flush()?;
                    return Ok(list);
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
    }
}

impl Drop for CommandList {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
