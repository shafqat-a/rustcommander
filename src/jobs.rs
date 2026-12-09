//! Stepped file jobs: copy, move, delete, find, folder size.
//! One step is one file (or one directory expansion) so the screen can refresh.

use std::path::{Path, PathBuf};

use crate::archive;
use crate::dizlist::jobs::DescriptionUpdates;
use crate::filelist::{Entry, FileList, Place, SelectionItem};
use crate::filemasks::Mask;
use crate::findfile::{FindQuery, Hit};
use crate::platform::fs::{self, RenameOutcome};
use crate::platform::fs_move;
use crate::state::{App, Screen};

#[derive(Clone, Debug)]
pub enum Job {
    Transfer(Transfer),
    Delete(DeleteJob),
    Find(FindJob),
    Count(CountJob),
}

impl Job {
    pub fn paused(&self) -> bool {
        match self {
            Self::Transfer(t) => t.paused.is_some(),
            _ => false,
        }
    }
    pub fn title(&self) -> &str {
        match self {
            Self::Transfer(t) => t.label,
            Self::Delete(d) => {
                if d.wipe {
                    "Wipe"
                } else {
                    "Delete"
                }
            }
            Self::Find(_) => "Find",
            Self::Count(_) => "Folder size",
        }
    }
    pub fn line(&self) -> String {
        match self {
            Self::Transfer(t) => format!(
                "{}  {} files  {}",
                t.current,
                t.files,
                crate::interf::thousands(t.bytes)
            ),
            Self::Delete(d) => format!("{}  {} items", d.current, d.done),
            Self::Find(f) => f.current.clone(),
            Self::Count(c) => format!("{} files  {}", c.files, crate::interf::thousands(c.bytes)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    Ask,
    Overwrite,
    Skip,
}

#[derive(Clone, Debug)]
pub struct Conflict {
    pub src: PathBuf,
    pub dst: PathBuf,
}

#[derive(Clone, Debug)]
enum Node {
    Dir {
        moving: bool,
        src: PathBuf,
        dst: PathBuf,
    },
    FinishDir {
        src: PathBuf,
        identity: PathBuf,
        source: fs_move::Source,
        metadata: Option<(PathBuf, std::fs::Metadata)>,
        moving: bool,
        symlink: bool,
        skipped: u64,
    },
    File {
        moving: bool,
        src: PathBuf,
        dst: PathBuf,
    },
    Extract {
        archive: PathBuf,
        inner: String,
        dst: PathBuf,
        is_dir: bool,
    },
    AddZip {
        archive: PathBuf,
        src: PathBuf,
        inner: String,
    },
}

#[derive(Clone, Debug)]
pub struct Transfer {
    pub(crate) current_only: bool,
    pub(crate) tree_target: Option<crate::tree::OperationTarget>,
    tree_volume: Option<PathBuf>,
    pub(crate) descriptions: Option<DescriptionUpdates>,
    pub label: &'static str,
    pub moving: bool,
    stack: Vec<Node>,
    // Stack depth before each panel item and all of its descendants.
    root_boundaries: Vec<(usize, SelectionItem)>,
    skipped_in_item: bool,
    skip_count: u64,
    mounts: Option<Vec<PathBuf>>,
    tree_change: Option<crate::tree::Change>,
    pub policy: Policy,
    pub follow_links: bool,
    pub current: String,
    pub files: u64,
    pub bytes: u64,
    pub error: Option<String>,
    pub cancel: bool,
    pub paused: Option<Conflict>,
    pub dest_hint: String,
    /// Overwrite the next existing file, then go back to asking.
    once: bool,
    conflict_source: Vec<fs_move::Source>,
    rename_directory: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct DeleteJob {
    pub(crate) tree_target: Option<crate::tree::OperationTarget>,
    pub(crate) descriptions: Option<DescriptionUpdates>,
    stack: Vec<(PathBuf, SelectionItem)>,
    pub wipe: bool,
    pub trash: bool,
    pub current: String,
    pub done: u64,
    pub error: Option<String>,
    pub cancel: bool,
}

#[derive(Clone, Debug)]
pub struct FindJob {
    query: FindQuery,
    mask: Mask,
    stack: Vec<PathBuf>,
    hold: Vec<Hit>,
    pub current: String,
    pub cancel: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct CountJob {
    stack: Vec<PathBuf>,
    pub files: u64,
    pub bytes: u64,
    pub dirs: u64,
    pub cancel: bool,
    pub title: String,
}

impl Transfer {
    pub(crate) fn track_descriptions(&mut self, panel: &FileList, entries: &[Entry]) {
        let Some(mut updates) = DescriptionUpdates::prepare(panel, self.moving) else {
            return;
        };
        for ((depth, _), entry) in self
            .root_boundaries
            .iter()
            .zip(entries.iter().rev().filter(|e| e.is_file_target()))
        {
            if let Node::File { dst, .. } | Node::Dir { dst, .. } = &self.stack[*depth] {
                updates.plan(entry, Some(dst));
            }
        }
        self.descriptions = Some(updates);
    }
}

impl DeleteJob {
    pub(crate) fn track_descriptions(&mut self, panel: &FileList, entries: &[Entry]) {
        let Some(mut updates) = DescriptionUpdates::prepare(panel, true) else {
            return;
        };
        for entry in entries {
            updates.plan(entry, None);
        }
        self.descriptions = Some(updates);
    }
}

pub fn plan_transfer(
    entries: &[Entry],
    dest_input: &str,
    base: &Path,
    moving: bool,
    follow_links: bool,
) -> Result<Transfer, String> {
    let multi = entries.len() > 1;
    let ends = crate::platform::path::ends_with_separator(dest_input);
    let dest = crate::platform::path::parse_user(base, dest_input);
    let dest_is_dir = fs::is_dir(&dest) || ends || multi;
    if multi && !dest_is_dir && fs::exists(&dest) && !fs::is_dir(&dest) {
        return Err("destination is not a directory".into());
    }
    let mut stack = Vec::new();
    let mut root_boundaries = Vec::new();
    for ent in entries.iter().rev() {
        if !ent.is_file_target() {
            continue;
        }
        root_boundaries.push((stack.len(), ent.selection_item()));
        let target = if dest_is_dir {
            dest.join(if ent.inner.is_some() {
                std::ffi::OsStr::new(&ent.info.name)
            } else {
                ent.info.path.file_name().unwrap_or_default()
            })
        } else {
            dest.clone()
        };
        push_entry(&mut stack, ent, &target, moving, follow_links)?;
    }
    Ok(Transfer {
        tree_target: None,
        tree_volume: None,
        current_only: false,
        descriptions: None,
        label: if moving { "Move" } else { "Copy" },
        moving,
        stack,
        policy: Policy::Ask,
        follow_links,
        current: String::new(),
        files: 0,
        bytes: 0,
        error: None,
        cancel: false,
        paused: None,
        dest_hint: crate::platform::path::display(&dest),
        once: false,
        conflict_source: vec![],
        rename_directory: None,
        root_boundaries,
        skipped_in_item: false,
        skip_count: 0,
        mounts: None,
        tree_change: None,
    })
}

fn push_entry(
    stack: &mut Vec<Node>,
    ent: &Entry,
    target: &Path,
    moving: bool,
    follow_links: bool,
) -> Result<(), String> {
    match &ent.inner {
        Some(inner) => {
            if let Place::Archive { path, .. } = place_of(ent) {
                stack.push(Node::Extract {
                    archive: path,
                    inner: inner.clone(),
                    dst: target.to_path_buf(),
                    is_dir: ent.info.is_dir,
                });
                return Ok(());
            }
        }
        None => {}
    }
    if ent.info.is_dir && !(ent.info.is_symlink && !follow_links) {
        stack.push(Node::Dir {
            moving,
            src: ent.info.path.clone(),
            dst: target.to_path_buf(),
        });
    } else {
        stack.push(Node::File {
            moving,
            src: ent.info.path.clone(),
            dst: target.to_path_buf(),
        });
    }
    Ok(())
}

fn place_of(ent: &Entry) -> Place {
    // Archive entries carry the archive path in `info.path` (the archive file) and `inner`.
    if ent.inner.is_some() {
        Place::Archive {
            path: ent.info.path.clone(),
            prefix: String::new(),
        }
    } else {
        Place::Dir(ent.info.path.clone())
    }
}

pub fn plan_zip_add(entries: &[Entry], archive_path: &Path) -> Transfer {
    let mut stack = Vec::new();
    for ent in entries.iter().rev() {
        if !ent.is_file_target() || ent.inner.is_some() {
            continue;
        }
        stack.push(Node::AddZip {
            archive: archive_path.to_path_buf(),
            src: ent.info.path.clone(),
            inner: ent.info.name.clone(),
        });
    }
    Transfer {
        tree_target: None,
        tree_volume: None,
        current_only: false,
        descriptions: None,
        label: "Add to archive",
        moving: false,
        stack,
        policy: Policy::Overwrite,
        follow_links: true,
        current: archive_path.display().to_string(),
        files: 0,
        bytes: 0,
        error: None,
        cancel: false,
        paused: None,
        dest_hint: archive_path.display().to_string(),
        once: false,
        conflict_source: vec![],
        rename_directory: None,
        root_boundaries: Vec::new(),
        skipped_in_item: false,
        skip_count: 0,
        mounts: None,
        tree_change: None,
    }
}

pub fn plan_delete(entries: &[Entry], wipe: bool, trash: bool) -> DeleteJob {
    let mut stack = Vec::new();
    for ent in entries.iter().rev() {
        if !ent.is_file_target() || ent.inner.is_some() {
            continue;
        }
        stack.push((ent.info.path.clone(), ent.selection_item()));
    }
    DeleteJob {
        tree_target: None,
        descriptions: None,
        stack,
        wipe,
        trash,
        current: String::new(),
        done: 0,
        error: None,
        cancel: false,
    }
}

pub fn plan_find(query: FindQuery) -> FindJob {
    plan_find_with_groups(query, &crate::filemasks::MaskGroups::default())
}

pub fn plan_find_with_groups(query: FindQuery, groups: &crate::filemasks::MaskGroups) -> FindJob {
    FindJob {
        mask: Mask::with_groups(&query.mask, groups),
        stack: vec![query.root.clone()],
        hold: Vec::new(),
        current: crate::platform::path::display(&query.root),
        query,
        cancel: false,
        error: None,
    }
}

pub fn plan_count(path: PathBuf) -> CountJob {
    let title = path.display().to_string();
    CountJob {
        stack: vec![path],
        files: 0,
        bytes: 0,
        dirs: 0,
        cancel: false,
        title,
    }
}

/// Returns true when the job has finished (success or error).
pub fn step(app: &mut App) -> bool {
    if app.job.as_ref().is_none_or(|job| job.paused()) {
        return app.job.is_none();
    }
    if matches!(app.job, Some(Job::Find(_))) {
        return step_find_job(app);
    }
    let Some(job) = app.job.as_mut() else {
        return true;
    };
    let mut completed = None;
    let mut tree_change = None;
    let mut tree_delete_side = None;
    let done = match job {
        Job::Transfer(t) => {
            if t.mounts.is_none() {
                t.mounts = app.tree_mount_roots.clone();
            }
            let done = step_transfer(t);
            tree_change = t.tree_change.take();
            if !done {
                completed = complete_transfer_item(t);
            }
            done
        }
        Job::Delete(d) => {
            if let Some(target) = d.tree_target.take() {
                if !d.cancel {
                    let mounts = app
                        .tree_mount_roots
                        .clone()
                        .unwrap_or_else(fs::tree_mount_roots);
                    if let Err(e) = target.validate(&mounts, true) {
                        d.error = Some(e.to_string());
                        return true;
                    }
                    tree_delete_side = Some(target.side);
                }
            }
            step_delete(d, &mut completed, &mut tree_change)
        }
        Job::Find(_) => true,
        Job::Count(c) => step_count(c),
    };
    if let Some(item) = completed {
        let updates = match job {
            Job::Transfer(t) => t.descriptions.as_mut(),
            Job::Delete(d) => d.descriptions.as_mut(),
            _ => None,
        };
        if let Some(updates) = updates {
            updates.complete(item);
        }
        let keep_marks = matches!(job, Job::Transfer(transfer) if transfer.current_only);
        if !keep_marks && !app.active_side_mut().files.clear_completed_item(item) {
            let other = app.active.other();
            app.side_mut(other).files.clear_completed_item(item);
        }
    }
    if let Some(change) = tree_change {
        crate::tree::record(app, change);
        if let Some(side) = tree_delete_side {
            crate::tree::after_delete(app, side);
        }
    }
    done
}

fn step_find_job(app: &mut App) -> bool {
    let (hit, current, scanning_hit, scanning_miss, done) = {
        let Some(Job::Find(f)) = app.job.as_mut() else {
            return true;
        };
        let hit = step_find(f);
        let current = f.current.clone();
        let scanning_hit = !f.stack.is_empty();
        let scanning_miss = !f.stack.is_empty() && !f.cancel;
        let done = f.cancel || (f.stack.is_empty() && f.hold.is_empty()) || f.error.is_some();
        (hit, current, scanning_hit, scanning_miss, done)
    };
    if let Some(Screen::Find(session)) = app
        .screens
        .iter_mut()
        .rev()
        .find(|s| matches!(s, Screen::Find(_)))
    {
        if hit.is_some() {
            if let Some(hit) = hit {
                session.hits.push(hit);
            }
            session.scanning = scanning_hit;
        } else {
            session.scanning = scanning_miss;
        }
        session.current = current;
    }
    done
}

fn complete_transfer_item(t: &mut Transfer) -> Option<SelectionItem> {
    let &(depth, item) = t.root_boundaries.last()?;
    if t.stack.len() != depth {
        return None;
    }
    t.root_boundaries.pop();
    let skipped = std::mem::take(&mut t.skipped_in_item);
    if skipped {
        None
    } else {
        Some(item)
    }
}

fn step_transfer(t: &mut Transfer) -> bool {
    if t.cancel {
        return true;
    }
    if let Some(target) = t.tree_target.take() {
        let mounts = t.mounts.get_or_insert_with(fs::tree_mount_roots);
        if let Err(err) = target.validate(mounts, t.moving) {
            return fail_transfer(t, Err(err));
        }
        t.tree_volume = Some(crate::tree::volume_root(&target.entry.info.path, mounts));
    }
    let Some(node) = t.stack.pop() else {
        return true;
    };
    if t.moving {
        for ancestor in &t.stack {
            if let Node::FinishDir { source, .. } = ancestor {
                if let Err(e) = source.check(false) {
                    return fail_transfer(t, Err(e));
                }
            }
        }
    }
    match node {
        Node::Dir { src, dst, moving } => {
            t.current = src.display().to_string();
            let result = (|| -> std::io::Result<()> {
                let identity = fs::get_long_path_name(&src)?;
                if let (Some(volume), Some(mounts)) = (&t.tree_volume, &t.mounts) {
                    if crate::tree::volume_root(&identity, mounts) != *volume
                        || mounts
                            .iter()
                            .any(|m| *m != identity && m.starts_with(&identity))
                    {
                        return Err(std::io::Error::other(
                            "tree transfer would cross a mount boundary",
                        ));
                    }
                }
                let destination = fs_move::resolve_transfer_destination(&dst)?;
                if destination.starts_with(&identity) {
                    return Err(std::io::Error::other(
                        "destination is inside the source directory",
                    ));
                }
                if t.stack.iter().any(|node| matches!(node, Node::FinishDir { identity: ancestor, .. } if ancestor == &identity)) {
                    return Err(std::io::Error::other("symbolic link loop"));
                }
                if t.moving
                    && t.mounts
                        .get_or_insert_with(fs::tree_mount_roots)
                        .iter()
                        .any(|mount| mount.starts_with(&identity))
                {
                    return Err(std::io::Error::other("source contains a mounted directory"));
                }
                let source = fs_move::Source::capture(&src)?;
                let symlink = fs::metadata(&src)?.is_symlink;
                if symlink && !t.follow_links {
                    return Err(std::io::Error::other(
                        "source directory is now a symbolic link",
                    ));
                }
                if fs::metadata(&dst).is_ok_and(|m| m.is_symlink) {
                    return Err(std::io::Error::other(
                        "destination directory is a symbolic link",
                    ));
                }
                let exists = fs::exists(&dst);
                if moving
                    && !symlink
                    && !exists
                    && fs_move::rename_new(&src, &dst)? == RenameOutcome::Moved
                {
                    t.tree_change = Some(crate::tree::Change::Moved(src.clone(), dst.clone()));
                    return Ok(());
                }
                let metadata = if !exists && t.moving {
                    Some((dst.clone(), fs_move::followed_metadata(&src)?))
                } else {
                    None
                };
                fs::create_dir(&dst)?;
                if !exists {
                    t.tree_change = Some(crate::tree::Change::Created(dst.clone()));
                }
                if moving || t.follow_links {
                    t.stack.push(Node::FinishDir {
                        src: src.clone(),
                        identity,
                        source,
                        metadata,
                        moving,
                        symlink,
                        skipped: t.skip_count,
                    });
                }
                let move_children = moving && !symlink;
                for info in fs::read_transfer_directory(&src)?.into_iter().rev() {
                    let child = dst.join(info.path.file_name().unwrap());
                    if info.is_dir && (!info.is_symlink || t.follow_links) {
                        t.stack.push(Node::Dir {
                            src: info.path,
                            dst: child,
                            moving: move_children,
                        });
                    } else {
                        t.stack.push(Node::File {
                            src: info.path,
                            dst: child,
                            moving: move_children,
                        });
                    }
                }
                Ok(())
            })();
            fail_transfer(t, result)
        }
        Node::FinishDir {
            src,
            moving,
            symlink,
            skipped,
            source,
            metadata,
            ..
        } => {
            if let Err(e) = source.check(symlink) {
                return fail_transfer(t, Err(e));
            }
            if let Some((dst, meta)) = metadata {
                if let Err(e) = fs_move::preserve_metadata(&src, &dst, &meta) {
                    return fail_transfer(t, Err(e));
                }
            }
            if !moving || skipped != t.skip_count {
                return false;
            }
            let result = if symlink {
                fs::remove_file(&src)
            } else {
                fs::remove_directory(&src)
            };
            if result.is_ok() && !symlink {
                t.tree_change = Some(crate::tree::Change::Removed(src));
            }
            fail_transfer(t, result)
        }
        Node::File {
            src,
            mut dst,
            moving,
        } => {
            if let Err(e) = t.conflict_source.iter().try_for_each(|pin| pin.check(true)) {
                return fail_transfer(t, Err(e));
            }
            let source = match fs::metadata(&src) {
                Ok(info) => info,
                Err(err) => return fail_transfer(t, Err(err)),
            };
            let copy_link = source.is_symlink && !t.follow_links;
            if source.is_dir && !copy_link {
                return fail_transfer(
                    t,
                    Err(std::io::Error::other("source file is now a directory")),
                );
            }
            t.current = src.display().to_string();
            if fs::exists(&dst) {
                if let Some(dir) = &t.rename_directory {
                    let next = suggest_rename(&dst, dir);
                    retarget_description(t, &src, &next);
                    dst = next;
                }
            }
            let exists = fs::exists(&dst);
            if exists && (moving || copy_link) && fs_move::replaces_source_or_link_target(&src, &dst) {
                return fail_transfer(
                    t,
                    Err(std::io::Error::other(
                        "destination would replace the source or its symbolic link target",
                    )),
                );
            }
            if exists && t.policy == Policy::Ask {
                if t.conflict_source.is_empty() {
                    let pins = (|| -> std::io::Result<_> {
                        let mut pins = vec![fs_move::Source::capture(&src)?];
                        if t.follow_links && source.is_symlink {
                            pins.push(fs_move::Source::capture_followed(&src)?);
                        }
                        Ok(pins)
                    })();
                    match pins {
                        Ok(pins) => t.conflict_source = pins,
                        Err(err) => return fail_transfer(t, Err(err)),
                    }
                }
                t.stack.push(Node::File {
                    src: src.clone(),
                    dst: dst.clone(),
                    moving,
                });
                t.paused = Some(Conflict { src, dst });
                return false;
            }
            if exists && t.policy == Policy::Skip {
                t.skipped_in_item = true;
                t.skip_count += 1;
                return false;
            }
            let result = if t.moving || copy_link {
                fs_move::transfer_file_entry(&src, &dst, t.follow_links, exists, moving)
            } else {
                let flag = if exists { fs::CopyFlag::AllowOverwrite } else { fs::CopyFlag::FailIfExists };
                fs::copy_file(&src, &dst, flag, None)
            };
            match result {
                Ok(bytes) => {
                    t.files += 1;
                    t.bytes += bytes;
                }
                Err(e) if !exists && e.kind() == std::io::ErrorKind::AlreadyExists => {
                    t.stack.push(Node::File { src, dst, moving });
                    return false;
                }
                Err(e) => return fail_transfer(t, Err(e)),
            }
            t.conflict_source.clear();
            if t.once {
                t.policy = Policy::Ask;
                t.once = false;
            }
            false
        }
        Node::Extract {
            archive,
            inner,
            dst,
            is_dir,
        } => {
            t.current = inner.clone();
            if is_dir {
                if let Err(err) = fs::create_dir(&dst) {
                    t.error = Some(err.to_string());
                    return true;
                }
                match archive::list(&archive, &inner) {
                    Ok(members) => {
                        for member in members.into_iter().rev() {
                            let child_inner = if inner.is_empty() {
                                member.name.clone()
                            } else {
                                format!("{}/{}", inner.trim_matches('/'), member.name)
                            };
                            t.stack.push(Node::Extract {
                                archive: archive.clone(),
                                inner: child_inner,
                                dst: dst.join(&member.name),
                                is_dir: member.is_dir,
                            });
                        }
                        false
                    }
                    Err(err) => {
                        t.error = Some(err.to_string());
                        true
                    }
                }
            } else {
                match archive::extract_one(&archive, &inner, &dst) {
                    Ok(n) => {
                        t.files += 1;
                        t.bytes += n;
                        false
                    }
                    Err(err) => {
                        t.error = Some(err.to_string());
                        true
                    }
                }
            }
        }
        Node::AddZip {
            archive,
            src,
            inner,
        } => {
            t.current = inner.clone();
            match archive::zip_add(&archive, &[(src, inner)]) {
                Ok(()) => {
                    t.files += 1;
                    false
                }
                Err(err) => {
                    t.error = Some(err.to_string());
                    true
                }
            }
        }
    }
}

fn fail_transfer(t: &mut Transfer, result: std::io::Result<()>) -> bool {
    if let Err(e) = result {
        t.error = Some(e.to_string());
        return true;
    }
    false
}

fn suggest_rename(original: &Path, directory: &Path) -> PathBuf {
    let mut candidate = directory.join(original.file_name().unwrap_or_default());
    let stem = original.file_stem().unwrap_or_default();
    let extension = original.extension();
    for n in 2u64.. {
        if !fs::exists(&candidate) {
            break;
        }
        let mut name = stem.to_os_string();
        name.push(format!(" ({n})"));
        if let Some(ext) = extension {
            name.push(".");
            name.push(ext);
        }
        candidate = directory.join(name);
    }
    candidate
}
fn retarget_description(t: &mut Transfer, src: &Path, dst: &Path) {
    if let (Some(updates), Some(&(_, item))) = (&mut t.descriptions, t.root_boundaries.last()) {
        updates.retarget(item, src, dst);
    }
}
pub(crate) fn rename_suggestion(t: &Transfer) -> Option<PathBuf> {
    let dst = &t.paused.as_ref()?.dst;
    Some(suggest_rename(dst, dst.parent()?))
}
pub(crate) fn rename_conflict(t: &mut Transfer, input: &str, remember: bool) -> Result<(), String> {
    let conflict = t.paused.as_ref().ok_or("No paused transfer")?;
    let text = crate::platform::env::expand_percent(input);
    if text.is_empty() {
        return Err("A new name is required".into());
    }
    let new_path = conflict
        .dst
        .parent()
        .unwrap_or(Path::new(""))
        .join(crate::platform::path::typed_path(&text));
    if new_path.file_name().is_none() || fs::is_directory(&new_path) {
        return Err("The new name must identify a file".into());
    }
    let Some(Node::File { dst, .. }) = t.stack.last_mut() else {
        return Err("No paused file".into());
    };
    *dst = new_path.clone();
    let source = conflict.src.clone();
    retarget_description(t, &source, &new_path);
    if remember {
        t.rename_directory = new_path.parent().map(Path::to_owned);
    }
    t.paused = None;
    Ok(())
}

pub fn resolve_conflict(t: &mut Transfer, choice: OverwriteChoice) {
    if t.paused.take().is_none() {
        return;
    }
    match choice {
        OverwriteChoice::Overwrite => {
            t.policy = Policy::Overwrite;
            t.once = true;
        }
        OverwriteChoice::All => {
            t.policy = Policy::Overwrite;
            t.once = false;
        }
        OverwriteChoice::Skip | OverwriteChoice::SkipAll => {
            t.conflict_source.clear();
            t.skipped_in_item = true;
            t.skip_count += 1;
            t.stack.pop();
            // A skipped final child also closes its root, without clearing the mark.
            complete_transfer_item(t);
            t.policy = if choice == OverwriteChoice::SkipAll {
                Policy::Skip
            } else {
                Policy::Ask
            };
        }
        OverwriteChoice::Cancel => {
            t.cancel = true;
            t.stack.clear();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverwriteChoice {
    Overwrite,
    All,
    Skip,
    SkipAll,
    Cancel,
}

fn step_delete(
    d: &mut DeleteJob,
    completed: &mut Option<SelectionItem>,
    tree_change: &mut Option<crate::tree::Change>,
) -> bool {
    if d.cancel {
        return true;
    }
    let Some((path, item)) = d.stack.pop() else {
        return true;
    };
    d.current = path.display().to_string();
    let directory = fs::metadata(&path).is_ok_and(|m| m.is_dir && !m.is_symlink);
    let result = if d.trash {
        fs::move_to_trash(&path)
    } else if d.wipe {
        fs::wipe(&path)
    } else {
        fs::remove_tree(&path)
    };
    match result {
        Ok(()) => {
            if directory {
                *tree_change = Some(crate::tree::Change::Removed(path));
            }
            *completed = Some(item);
            d.done += 1;
            false
        }
        Err(err) => {
            d.error = Some(format!("{}: {err}", path.display()));
            true
        }
    }
}

fn step_find(f: &mut FindJob) -> Option<Hit> {
    if f.cancel {
        f.stack.clear();
        f.hold.clear();
        return None;
    }
    if !f.hold.is_empty() {
        return Some(f.hold.remove(0));
    }
    let dir = f.stack.pop()?;
    f.current = crate::platform::path::display(&dir);
    let list = match fs::read_directory(&dir) {
        Ok(v) => v,
        Err(err) => {
            f.error = Some(err.to_string());
            return None;
        }
    };
    let mask = &f.mask;
    for info in list {
        if info.is_dir && !info.is_symlink {
            f.stack.push(info.path.clone());
        }
        if !mask.matches(&info.name, info.is_dir) {
            continue;
        }
        if !f.query.text.is_empty()
            && !info.is_dir
            && !file_contains(&info.path, &f.query.text, f.query.case_sensitive)
        {
            continue;
        }
        f.hold.push(Hit {
            path: info.path,
            name: info.name,
            dir: dir.clone(),
            size: info.size,
            is_dir: info.is_dir,
        });
    }
    if f.hold.is_empty() {
        None
    } else {
        Some(f.hold.remove(0))
    }
}

fn file_contains(path: &Path, needle: &str, case_sensitive: bool) -> bool {
    let Ok(len) = fs::file_len(path) else {
        return false;
    };
    if len > 2 * 1024 * 1024 {
        return false;
    }
    let Ok(bytes) = fs::read_bytes(path) else {
        return false;
    };
    if bytes.iter().take(8000).any(|b| *b == 0) {
        return false;
    }
    let text = String::from_utf8_lossy(&bytes);
    if case_sensitive {
        text.contains(needle)
    } else {
        text.to_ascii_lowercase()
            .contains(&needle.to_ascii_lowercase())
    }
}

fn step_count(c: &mut CountJob) -> bool {
    if c.cancel {
        return true;
    }
    let Some(dir) = c.stack.pop() else {
        return true;
    };
    let Ok(list) = fs::read_directory(&dir) else {
        return false;
    };
    for info in list {
        if info.is_dir && !info.is_symlink {
            c.dirs += 1;
            c.stack.push(info.path);
        } else if !info.is_dir {
            c.files += 1;
            c.bytes += info.size;
        }
    }
    false
}

#[cfg(all(test, unix))]
mod move_tests;
