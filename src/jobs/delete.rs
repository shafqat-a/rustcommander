use super::*;
use crate::platform::fs::wipe::{remove_erased, WipeFile};
use std::{collections::HashSet, io, sync::Arc};

#[derive(Clone, Debug)]
struct Parent {
    parent: Option<Arc<Parent>>,
    directory: Arc<fs::wipe::Directory>,
    source: fs_move::Source,
}
impl Parent {
    fn check(&self) -> io::Result<()> {
        if let Some(parent) = &self.parent {
            parent.check()?;
        }
        self.source.check(false)
    }
}
#[derive(Clone, Debug)]
struct Node {
    parent: Option<Arc<Parent>>,
    path: PathBuf,
    item: Option<SelectionItem>,
    source: Option<fs_move::Source>,
    leave: bool,
    permanent: bool,
    folder_ok: bool,
    readonly_ok: bool,
    hardlink_ok: bool,
    erased: bool,
    writer: Option<WipeFile>,
}
impl Node {
    fn new(path: PathBuf, item: Option<SelectionItem>, permanent: bool) -> Self {
        let source = fs_move::Source::capture(&path).ok();
        Self {
            parent: None,
            path,
            item,
            source,
            leave: false,
            permanent,
            folder_ok: false,
            readonly_ok: false,
            hardlink_ok: false,
            erased: false,
            writer: None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Question {
    Folder,
    ReadOnly,
    Hardlinks,
    Error,
    Recycle,
}
#[derive(Debug, Clone)]
struct Prompt {
    kind: Question,
    message: String,
}

#[derive(Clone, Debug)]
pub struct DeleteJob {
    pub(crate) tree_target: Option<crate::tree::OperationTarget>,
    pub(super) tree_side: Option<crate::state::SideId>,
    pub(crate) descriptions: Option<DescriptionUpdates>,
    stack: Vec<Node>,
    skipped_parents: HashSet<PathBuf>,
    pub wipe: bool,
    pub trash: bool,
    pub current: String,
    pub done: u64,
    pub error: Option<String>,
    pub cancel: bool,
    pub(crate) confirm_folders: bool,
    pub(crate) confirm_readonly: bool,
    pub(crate) wipe_symbol: i64,
    hardlinks: Option<bool>,
    readonly: Option<bool>,
    skip_errors: bool,
    prompt: Option<Prompt>,
    scans: Vec<(PathBuf, DirectoryStats)>,
    total: Option<u64>,
    recycle_counts: std::collections::HashMap<PathBuf, u64>,
}
pub fn plan_delete(entries: &[Entry], wipe: bool, trash: bool) -> DeleteJob {
    let stack = entries
        .iter()
        .rev()
        .filter(|e| e.is_file_target() && e.inner.is_none() && e.info.path.file_name().is_some())
        .map(|e| Node::new(e.info.path.clone(), Some(e.selection_item()), !trash))
        .collect();
    DeleteJob {
        stack,
        tree_target: None,
        tree_side: None,
        descriptions: None,
        skipped_parents: HashSet::new(),
        wipe,
        trash,
        current: String::new(),
        done: 0,
        error: None,
        cancel: false,
        confirm_folders: false,
        confirm_readonly: false,
        wipe_symbol: 0,
        hardlinks: None,
        readonly: None,
        skip_errors: false,
        prompt: None,
        scans: Vec::new(),
        total: None,
        recycle_counts: Default::default(),
    }
}
impl DeleteJob {
    pub(crate) fn enable_total(&mut self) {
        self.total = Some(self.stack.len() as u64);
        self.scans = self
            .stack
            .iter()
            .filter(|n| fs::metadata(&n.path).is_ok_and(|i| i.is_dir && !i.is_symlink))
            .map(|n| (n.path.clone(), DirectoryStats::new(n.path.clone())))
            .collect();
    }
    pub(super) fn waiting(&self) -> bool {
        self.prompt.is_some() && !self.cancel
    }
    pub(super) fn progress(&self) -> String {
        let mut line = match self.total {
            Some(total) => format!("{}  {}/{} items", self.current, self.done, total),
            None => format!("{}  {} items", self.current, self.done),
        };
        if let Some(w) = self.stack.last().and_then(|n| n.writer.as_ref()) {
            line.push_str(&format!("  {}%", w.percent()));
        }
        line
    }
    pub(crate) fn progress_rows(&self, width: usize) -> Vec<String> {
        let bar = |percent: u64| {
            let label = format!(" {percent}%");
            let length = width.saturating_sub(label.len());
            let fill = length * percent.min(100) as usize / 100;
            format!("{}{}{label}", "█".repeat(fill), "░".repeat(length - fill))
        };
        let mut rows = vec![
            crate::lang::msg(if self.wipe {
                "MDeletingWiping"
            } else {
                "MDeleting"
            }),
            self.current.clone(),
        ];
        if self.wipe {
            let percent = self
                .stack
                .last()
                .and_then(|n| n.writer.as_ref())
                .map_or(0, WipeFile::percent);
            rows.push(bar(percent));
        }
        let label = crate::lang::msg("MCopyFilesTotalInfo");
        rows.push(match self.total {
            Some(total) => format!("{label} {} / {total}", self.done),
            None => format!("{label} {}", self.done),
        });
        if let Some(total) = self.total {
            rows.push(bar(super::transfer_progress::percent(self.done, total)));
        }
        rows
    }
    fn skip(&mut self) {
        if let Some(n) = self.stack.pop() {
            // Do not retry rmdir on parents that still contain a deliberately skipped child.
            for parent in n.path.ancestors().skip(1) {
                self.skipped_parents.insert(parent.into());
            }
        }
    }
    pub(crate) fn buttons(&self) -> Option<(&'static str, Vec<String>, &'static [&'static str])> {
        let prompt = self.prompt.as_ref()?;
        let action = if self.wipe {
            "&Wipe"
        } else if self.trash {
            "&Recycle"
        } else {
            "&Delete"
        };
        let (title, buttons): (&str, &[&str]) = match prompt.kind {
            Question::Folder => (
                "Nonempty directory",
                if self.wipe {
                    &["&Wipe", "&All", "&Skip", "&Cancel"]
                } else if self.trash {
                    &["&Recycle", "&All", "&Skip", "&Cancel"]
                } else {
                    &["&Delete", "&All", "&Skip", "&Cancel"]
                },
            ),
            Question::Hardlinks => (
                "Wipe hard-linked file",
                &["&Wipe", "&All", "&Skip", "S&kip all", "&Cancel"],
            ),
            Question::ReadOnly => (
                "Read-only file",
                match action {
                    "&Wipe" => &["&Wipe", "&All", "&Skip", "S&kip all", "&Cancel"],
                    "&Recycle" => &["&Recycle", "&All", "&Skip", "S&kip all", "&Cancel"],
                    _ => &["&Delete", "&All", "&Skip", "S&kip all", "&Cancel"],
                },
            ),
            Question::Error => ("Delete error", &["&Retry", "&Skip", "S&kip all", "&Cancel"]),
            Question::Recycle => (
                "Cannot recycle",
                &["&Delete permanently", "&Skip", "S&kip all", "&Cancel"],
            ),
        };
        Some((
            title,
            vec![self.current.clone(), prompt.message.clone()],
            buttons,
        ))
    }
    pub(crate) fn respond(&mut self, button: usize) {
        let Some(prompt) = self.prompt.take() else {
            return;
        };
        let Some(node) = self.stack.last_mut() else {
            return;
        };
        match prompt.kind {
            Question::Folder => match button {
                0 => node.folder_ok = true,
                1 => self.confirm_folders = false,
                2 => self.skip(),
                _ => self.cancel = true,
            },
            Question::ReadOnly | Question::Hardlinks => {
                let policy = if matches!(prompt.kind, Question::Hardlinks) {
                    &mut self.hardlinks
                } else {
                    &mut self.readonly
                };
                match button {
                    0 => {
                        if matches!(prompt.kind, Question::Hardlinks) {
                            node.hardlink_ok = true
                        } else {
                            node.readonly_ok = true
                        }
                    }
                    1 => *policy = Some(true),
                    2 => self.skip(),
                    3 => {
                        *policy = Some(false);
                        self.skip();
                    }
                    _ => self.cancel = true,
                }
            }
            Question::Error | Question::Recycle => match button {
                0 => {
                    if matches!(prompt.kind, Question::Recycle) {
                        node.permanent = true;
                        node.folder_ok = true;
                    }
                }
                1 => self.skip(),
                2 => {
                    self.skip_errors = true;
                    self.skip();
                }
                _ => self.cancel = true,
            },
        }
    }

    pub(super) fn step(
        &mut self,
        completed: &mut Option<SelectionItem>,
        change: &mut Option<crate::tree::Change>,
    ) -> bool {
        if self.cancel || self.stack.is_empty() {
            return true;
        }
        if let Some((root, scan)) = self.scans.last_mut() {
            self.current = scan.pending.last().unwrap_or(root).display().to_string();
            scan.step();
            if scan.error.is_some() {
                self.scans.clear();
                self.total = None;
            } else if scan.pending.is_empty() {
                let count = scan.files + scan.dirs;
                if let Some(total) = &mut self.total {
                    *total += count;
                }
                self.recycle_counts.insert(root.clone(), count);
                self.scans.pop();
            }
            return false;
        }
        self.current = self.stack.last().unwrap().path.display().to_string();
        if let Err(e) = self.process(completed, change) {
            if self.skip_errors {
                self.skip();
            } else {
                self.prompt = Some(Prompt {
                    kind: Question::Error,
                    message: e.to_string(),
                });
            }
        }
        false
    }

    fn process(
        &mut self,
        completed: &mut Option<SelectionItem>,
        change: &mut Option<crate::tree::Change>,
    ) -> io::Result<()> {
        let node = self.stack.last_mut().unwrap();
        if node.leave && self.skipped_parents.remove(&node.path) {
            self.stack.pop();
            return Ok(());
        }
        let target = if let Some(parent) = &node.parent {
            parent.check()?;
            parent
                .directory
                .path()
                .join(node.path.file_name().ok_or(io::ErrorKind::InvalidInput)?)
        } else {
            node.path.clone()
        };
        if let Some(source) = &node.source {
            source.check(false)?;
        } else {
            node.source = Some(fs_move::Source::capture(&node.path)?);
        }
        let info = fs::metadata(&target)?;
        let dir = info.is_dir && !info.is_symlink;
        if !node.leave
            && !info.is_symlink
            && !dir
            && info.attributes.read_only
            && self.confirm_readonly
            && !node.readonly_ok
        {
            match self.readonly {
                None => {
                    self.prompt = Some(Prompt {
                        kind: Question::ReadOnly,
                        message: "Remove this read-only file?".into(),
                    });
                    return Ok(());
                }
                Some(false) => {
                    self.skip();
                    return Ok(());
                }
                Some(true) => {}
            }
        }
        if dir && !node.leave && (node.permanent || (self.confirm_folders && !node.folder_ok)) {
            let directory = Arc::new(fs::wipe::Directory::open(&target)?);
            let children = fs::read_transfer_directory(&directory.path())?;
            if !children.is_empty() && self.confirm_folders && !node.folder_ok {
                self.prompt = Some(Prompt {
                    kind: Question::Folder,
                    message: "Remove this directory and its contents?".into(),
                });
                return Ok(());
            }
            if node.permanent {
                node.leave = true;
                let original = node.path.clone();
                let parent = Arc::new(Parent {
                    parent: node.parent.clone(),
                    directory,
                    source: node.source.as_ref().unwrap().clone(),
                });
                self.stack.extend(children.into_iter().rev().map(|entry| {
                    let mut child =
                        Node::new(original.join(entry.path.file_name().unwrap()), None, true);
                    child.parent = Some(parent.clone());
                    child
                }));
                return Ok(());
            }
        }
        if !node.permanent {
            if let Err(e) = fs::move_to_recycle_bin(&target) {
                if self.skip_errors {
                    self.skip();
                } else {
                    self.prompt = Some(Prompt {
                        kind: Question::Recycle,
                        message: format!("{e}. Delete permanently?"),
                    });
                }
                return Ok(());
            }
        } else if self.wipe {
            if !dir && !info.is_symlink && !node.erased {
                if info.attributes.nlink > 1 && !node.hardlink_ok {
                    match self.hardlinks {
                        None => {
                            self.prompt = Some(Prompt {
                                kind: Question::Hardlinks,
                                message: "Other hard links share this file's data. Wipe it?".into(),
                            });
                            return Ok(());
                        }
                        Some(false) => {
                            self.skip();
                            return Ok(());
                        }
                        Some(true) => {}
                    }
                }
                if node.writer.is_none() {
                    node.writer = Some(WipeFile::open(&target)?);
                }
                if !node
                    .writer
                    .as_mut()
                    .unwrap()
                    .step(&target, self.wipe_symbol)?
                {
                    return Ok(());
                }
                node.erased = true;
                node.writer = None;
            }
            remove_erased(&target, dir)?;
        } else if dir {
            fs::remove_directory(&target)?;
        } else {
            fs::remove_file(&target)?;
        }
        let node = self.stack.pop().unwrap();
        if !node.permanent {
            self.done += self.recycle_counts.remove(&node.path).unwrap_or(0);
        }
        if dir {
            *change = Some(crate::tree::Change::Removed(node.path));
        }
        *completed = node.item;
        self.done += 1;
        Ok(())
    }
}
