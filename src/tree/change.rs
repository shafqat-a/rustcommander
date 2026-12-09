//! Apply completed host directory operations to open trees and existing cache files.
use super::{cache::Cache, scan, volume_root, Row, TreePanel};
use crate::{platform::fs, state::App, widgets::Modal};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub(crate) enum Change {
    Created(PathBuf),
    Removed(PathBuf),
    Moved(PathBuf, PathBuf),
}

impl Change {
    fn old(&self) -> Option<&Path> {
        match self {
            Self::Removed(p) | Self::Moved(p, _) => Some(p),
            _ => None,
        }
    }
    fn new(&self) -> Option<&Path> {
        match self {
            Self::Created(p) | Self::Moved(_, p) => Some(p),
            _ => None,
        }
    }

    fn cursor_after(&self, at: &Path) -> PathBuf {
        if let Some(old) = self.old() {
            if let Ok(suffix) = at.strip_prefix(old) {
                return self
                    .new()
                    .map(|p| p.join(suffix))
                    .unwrap_or_else(|| old.parent().unwrap_or(old).to_owned());
            }
        }
        at.to_owned()
    }

    pub(super) fn apply(&self, root: &Path, rows: &mut Vec<Row>, complete: bool) -> bool {
        if rows.is_empty() {
            return false;
        }
        let mut added = vec![];
        let mut changed = false;
        if let Some(old) = self.old().filter(|p| *p != root && p.starts_with(root)) {
            rows.retain(|row| {
                let Ok(suffix) = row.path.strip_prefix(old) else {
                    return true;
                };
                changed = true;
                if let Some(new) = self.new().filter(|p| p.starts_with(root)) {
                    let dest = new.join(suffix);
                    let mut moved = Row::child(
                        dest.clone(),
                        dest.strip_prefix(root).unwrap().components().count(),
                    );
                    moved.loaded = row.loaded;
                    added.push(moved);
                }
                false
            });
        }
        if let Some(new) = self.new().filter(|p| *p != root && p.starts_with(root)) {
            let mut path = root.to_owned();
            for part in new.strip_prefix(root).unwrap().components() {
                let parent_loaded = rows.iter().any(|r| r.path == path && r.loaded);
                path.push(part);
                if rows.iter().chain(&added).any(|r| r.path == path) {
                    continue;
                }
                if !complete && !parent_loaded {
                    break;
                }
                let mut row = Row::child(
                    path.clone(),
                    path.strip_prefix(root).unwrap().components().count(),
                );
                row.loaded = complete;
                rows.push(row);
                changed = true;
            }
        }
        rows.append(&mut added);
        if changed {
            rows.sort_by_cached_key(|r| {
                r.path
                    .components()
                    .map(|part| {
                        let name = part.as_os_str();
                        (name.to_string_lossy().to_lowercase(), name.to_os_string())
                    })
                    .collect::<Vec<_>>()
            });
        }
        changed
    }
}

pub(super) fn merge_branch(root: &Path, rows: &mut Vec<Row>, branch: &[Row]) {
    let Some(first) = branch.first() else { return };
    Change::Created(first.path.clone()).apply(root, rows, true);
    if let Some(start) = rows.iter().position(|row| row.path == first.path) {
        let children = rows[start + 1..]
            .iter()
            .take_while(|r| r.depth > first.depth)
            .count();
        rows.splice(start..start + children + 1, branch.iter().cloned());
    }
}

impl TreePanel {
    pub(super) fn apply_change(&mut self, change: &Change) {
        let Some(at) = self.current().map(|r| change.cursor_after(&r.path)) else {
            return;
        };
        if self.work.0.as_ref().is_some_and(|t| {
            matches!(
                t.kind,
                scan::Kind::Load | scan::Kind::Scan | scan::Kind::Branch
            )
        }) {
            self.pending_changes.push(change.clone());
        }
        if change.apply(&self.root, Arc::make_mut(&mut self.rows), self.indexed) {
            self.work_dir = change.cursor_after(&self.work_dir);
            self.cursor = at
                .ancestors()
                .find_map(|p| self.rows.iter().position(|r| r.path == p))
                .unwrap_or(0);
            self.scroll = self.scroll.min(self.cursor);
        }
    }
}

pub(crate) fn directory_created(app: &mut App, path: &Path) {
    if !app.config.tree.turn_off_completely {
        record(app, Change::Created(path.into()));
    }
}

pub(crate) fn record(app: &mut App, change: Change) {
    if app.config.tree.turn_off_completely {
        return;
    }
    let mounts = app
        .tree_mount_roots
        .clone()
        .unwrap_or_else(fs::tree_mount_roots);
    let mut roots = Vec::new();
    for p in change.old().into_iter().chain(change.new()) {
        let root = volume_root(p, &mounts);
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
    for root in roots {
        // A symlink path is never a tree row. Only read paths in the affected volume.
        let src = change.old().filter(|p| {
            volume_root(p, &mounts) == root
                && p.parent()
                    .is_some_and(|d| fs::tree_directory_is_current(&root, d))
        });
        let dst = change
            .new()
            .filter(|p| volume_root(p, &mounts) == root && fs::tree_directory_is_current(&root, p));
        let scoped = match (src, dst) {
            (Some(a), Some(b)) => Change::Moved(a.into(), b.into()),
            (Some(a), None) => Change::Removed(a.into()),
            (None, Some(b)) => Change::Created(b.into()),
            (None, None) => continue,
        };
        for panel in [&mut app.left.tree, &mut app.right.tree] {
            if panel.root == root {
                panel.apply_change(&scoped);
            }
        }
        for modal in &mut app.modal {
            if let Modal::Folder(picker) = modal {
                if picker.tree.root == root {
                    picker.tree.apply_change(&scoped);
                }
            }
        }
        if let Some(batch) = app.tree_writes.pending.iter_mut().find(|b| b.root == root) {
            batch.changes.push(scoped);
        } else {
            app.tree_writes.pending.push(Batch {
                cache: Cache::new(&root, app.tree_cache_dir.clone()),
                root,
                mounts: mounts.clone(),
                changes: vec![scoped],
            });
        }
    }
}

#[derive(Debug)]
struct Batch {
    root: PathBuf,
    mounts: Vec<PathBuf>,
    cache: Cache,
    changes: Vec<Change>,
}

#[derive(Default, Debug)]
pub(crate) struct Writes {
    pending: Vec<Batch>,
    pub(super) tasks: Vec<scan::Task>,
}
impl Writes {
    pub(super) fn submit(&mut self) {
        for batch in self.pending.drain(..) {
            self.tasks.push(scan::Task::write(move || {
                let Some(mut rows) = batch.cache.read(&batch.mounts) else {
                    return Ok(());
                };
                let mut changed = false;
                for change in batch.changes {
                    changed |= change.apply(&batch.root, &mut rows, true);
                }
                if changed {
                    batch.cache.write(&rows, &batch.mounts)?;
                }
                Ok(())
            }));
        }
    }
}
impl Clone for Writes {
    fn clone(&self) -> Self {
        Self::default()
    }
}
