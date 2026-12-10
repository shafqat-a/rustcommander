//! Incremental, files-first directory traversal used by Find. Each poll examines
//! at most one native directory entry and lets the event loop handle cancellation.
use crate::platform::fs::{self, FileInfo};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
struct Frame {
    canonical: PathBuf,
    entries: fs::ScanEntries,
    directories: VecDeque<FileInfo>,
    files_done: bool,
}

#[derive(Clone, Debug)]
pub(super) struct ScanTree {
    roots: VecDeque<PathBuf>,
    stack: Vec<Frame>,
    pending: Option<PathBuf>,
    recursive: bool,
    follow_links: bool,
    pub current: PathBuf,
    boundaries: Vec<PathBuf>,
}

pub(super) enum Step {
    Item(FileInfo),
    RootError(std::io::Error),
    Continue,
    Done,
}

impl ScanTree {
    pub fn new(
        roots: Vec<PathBuf>,
        recursive: bool,
        follow_links: bool,
        boundaries: Vec<PathBuf>,
    ) -> Self {
        Self {
            current: roots.first().cloned().unwrap_or_default(),
            roots: roots.into(),
            stack: Vec::new(),
            pending: None,
            recursive,
            follow_links,
            boundaries,
        }
    }
    fn enter(&mut self, path: &Path) -> std::io::Result<()> {
        let canonical = fs::get_long_path_name(path)?;
        if self
            .stack
            .iter()
            .any(|ancestor| ancestor.canonical == canonical)
        {
            return Ok(());
        }
        self.stack.push(Frame {
            entries: fs::ScanEntries::open(path)?,
            canonical,
            directories: VecDeque::new(),
            files_done: false,
        });
        Ok(())
    }
    pub fn next(&mut self) -> Step {
        if let Some(dir) = self.pending.take() {
            // A child may have disappeared or be unreadable while its siblings remain searchable.
            let _ = self.enter(&dir);
            self.current = dir;
            return Step::Continue;
        }
        if self.stack.is_empty() {
            let Some(root) = self.roots.pop_front() else {
                return Step::Done;
            };
            let opened = self.enter(&root);
            self.current = root;
            return opened.map_or_else(Step::RootError, |()| Step::Continue);
        }
        let Some(frame) = self.stack.last_mut() else {
            return Step::Done;
        };
        if !frame.files_done {
            match frame.entries.next() {
                Some(Some(entry)) if entry.is_dir => frame.directories.push_back(entry),
                Some(Some(entry)) => return Step::Item(entry),
                Some(None) => {}
                None => frame.files_done = true,
            }
            return Step::Continue;
        }
        if let Some(dir) = frame.directories.pop_front() {
            if self.recursive
                && (!dir.is_symlink || self.follow_links)
                && !self.boundaries.contains(&dir.path)
            {
                self.pending = Some(dir.path.clone());
            }
            return Step::Item(dir);
        }
        self.stack.pop();
        Step::Continue
    }
}
