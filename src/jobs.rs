//! Stepped file jobs: copy, move, delete, find, folder size.
//! One step is one file (or one directory expansion) so the screen can refresh.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::SystemTime;
use crate::filefilter::PanelFilters;
use crate::filefilterparams::{FilterArea, FilterFile};

#[derive(Clone, Debug)]
struct TransferFilter {
    rules: Arc<PanelFilters>,
    now: SystemTime,
}
impl TransferFilter {
    fn includes(&self, info: &fs::FileInfo) -> bool {
        self.rules.file_in_filter(&FilterFile::from_file_info(info), FilterArea::Copy, self.now)
    }
}
#[derive(Clone, Debug)]
struct TransferRoot {
    depth: usize,
    item: SelectionItem,
    source: PathBuf,
    destination: PathBuf,
}

use crate::platform::transfer_copy::StagedCopy;
mod transfer_progress;
use transfer_progress::Totals;

use crate::archive;
use crate::dizlist::jobs::DescriptionUpdates;
use crate::filelist::{Entry, FileList, Place, SelectionItem};
use crate::findfile::FindQuery;
pub use crate::findfile::FindJob;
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
            Self::Delete(d) => d.waiting(),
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
            Self::Transfer(t) => {
                if let Some(copy) = &t.active {
                    let copy = copy.lock().unwrap();
                    let percent = transfer_progress::percent(copy.source_transferred(), copy.source_size());
                    format!("{percent}%  {} / {}  {}", crate::interf::thousands(copy.source_transferred()), crate::interf::thousands(copy.source_size()), t.current)
                } else {
                    format!("{} files  {} bytes  {}", t.files, crate::interf::thousands(t.bytes), t.current)
                }
            }
            Self::Delete(d) => d.progress(),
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
    Append,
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
        destination: fs_move::Source,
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
    #[cfg(target_os = "linux")]
    archive_stage: Option<crate::platform::native_panel::archive_transfer::ArchiveStage>,
    pub(crate) current_only: bool,
    pub(crate) tree_target: Option<crate::tree::OperationTarget>,
    tree_volume: Option<PathBuf>,
    pub(crate) descriptions: Option<DescriptionUpdates>,
    pub label: &'static str,
    pub moving: bool,
    stack: Vec<Node>,
    // Stack depth before each panel item and all of its descendants.
    root_boundaries: Vec<TransferRoot>,
    skipped_roots: HashSet<SelectionItem>,
    extra_destinations: HashMap<SelectionItem, usize>,
    filter: Option<TransferFilter>,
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
    active: Option<Arc<Mutex<StagedCopy>>>,
    totals: Option<Totals>,
    conflict_destination: Option<fs_move::Source>,
}

mod delete;
pub use delete::{DeleteJob,plan_delete};
mod dirinfo;
pub use dirinfo::DirectoryStats;

#[derive(Clone,Debug)]
pub struct CountJob {
    pub stats: DirectoryStats,
    pub cancel: bool,
    pub title: String,
}
impl std::ops::Deref for CountJob {
    type Target = DirectoryStats;
    fn deref(&self)->&Self::Target { &self.stats }
}

impl Transfer {
    pub(crate) fn display_source(&self, source: &Path) -> String {
        #[cfg(target_os = "linux")]
        if let Some(stage) = &self.archive_stage { return stage.display_source(source).display().to_string(); }
        source.display().to_string()
    }
    pub(crate) fn enable_totals(&mut self) { self.totals = Totals::new(&self.stack, self.follow_links, self.filter.as_ref()); }
    pub(crate) fn enable_filter(&mut self, rules: Arc<PanelFilters>) {
        self.filter = Some(TransferFilter { rules, now: SystemTime::now() });
    }
    pub(crate) fn track_descriptions(&mut self, panel: &FileList, entries: &[Entry]) {
        let Some(mut updates) = DescriptionUpdates::prepare(panel, self.moving) else {
            return;
        };
        for entry in entries {
            updates.plan(entry, None);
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

pub(crate) fn plan_destinations(entries: &[Entry], mut names: VecDeque<String>, base: &Path, moving: bool, follow: bool) -> Result<Transfer, String> {
    let last = names.pop_back().ok_or_else(|| "A destination is required".to_string())?;
    let mut job = plan_transfer(entries, &last, base, moving, follow)?;
    for name in names.into_iter().rev() {
        let mut next = plan_transfer(entries, &name, base, moving, follow)?;
        for root in &mut next.root_boundaries {
            root.depth += job.stack.len();
            *job.extra_destinations.entry(root.item).or_default() += 1;
        }
        job.stack.extend(next.stack);
        job.root_boundaries.extend(next.root_boundaries);
        job.dest_hint = next.dest_hint;
    }
    Ok(job)
}

#[cfg(target_os = "linux")]
pub(crate) fn plan_native_extract(
    panel: &crate::platform::native_panel::NativePanel,
    mut entries: Vec<Entry>,
    destination: &str,
    base: &Path,
) -> Result<Transfer, String> {
    let mut stage = crate::platform::native_panel::archive_transfer::ArchiveStage::new(panel, &mut entries)?;
    let mut job = plan_transfer(&entries, destination, base, false, false)?;
    let parent = job.root_boundaries.last().and_then(|r| r.destination.parent()).ok_or("Missing destination directory")?;
    stage.pin_destination(parent)?;
    job.archive_stage = Some(stage);
    job.label = "Extract";
    Ok(job)
}

pub fn plan_transfer(
    entries: &[Entry],
    dest_input: &str,
    base: &Path,
    moving: bool,
    follow_links: bool,
) -> Result<Transfer, String> {
    let input = dest_input.trim();
    let input = input.strip_prefix('"').and_then(|value| value.strip_suffix('"')).unwrap_or(input);
    if input.is_empty() { return Err("A destination is required".into()); }
    let multi = entries.iter().filter(|e| e.is_file_target()).count() > 1;
    let ends = input.ends_with(['/', '\\']);
    let dest = base.join(crate::platform::path::typed_path(input));
    let dest = dest.components().as_path().to_owned();
    let dest_is_dir = fs::is_dir(&dest) || ends || multi;
    if dest_is_dir && fs::exists(&dest) && !fs::is_dir(&dest) {
        return Err("Destination is not a directory".into());
    }
    let mut stack = Vec::new();
    let mut root_boundaries = Vec::new();
    for ent in entries.iter().rev() {
        if !ent.is_file_target() {
            continue;
        }
        let target = if dest_is_dir {
            dest.join(if ent.inner.is_some() {
                std::ffi::OsStr::new(&ent.info.name)
            } else {
                ent.info.path.file_name().unwrap_or_default()
            })
        } else {
            dest.clone()
        };
        root_boundaries.push(TransferRoot { depth: stack.len(), item: ent.selection_item(), source: ent.info.path.clone(), destination: target.clone() });
        push_entry(&mut stack, ent, &target, moving, follow_links)?;
    }
    Ok(Transfer {
        tree_target: None,
        tree_volume: None,
        #[cfg(target_os = "linux")]
        archive_stage: None,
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
        active: None,
        totals: None,
        conflict_destination: None,
        root_boundaries,
        skipped_roots: HashSet::new(),
        extra_destinations: HashMap::new(),
        filter: None,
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
        #[cfg(target_os = "linux")]
        archive_stage: None,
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
        active: None,
        totals: None,
        conflict_destination: None,
        root_boundaries: Vec::new(),
        skipped_roots: HashSet::new(),
        extra_destinations: HashMap::new(),
        filter: None,
        skipped_in_item: false,
        skip_count: 0,
        mounts: None,
        tree_change: None,
    }
}

pub fn plan_find(query: FindQuery) -> FindJob {
    plan_find_with_groups(query, &crate::filemasks::MaskGroups::default())
}

pub fn plan_find_with_groups(query: FindQuery, groups: &crate::filemasks::MaskGroups) -> FindJob {
    let roots = vec![query.root.clone()];
    FindJob::new(query, groups, &Default::default(), roots, Vec::new())
}

pub fn plan_count(path: PathBuf) -> CountJob {
    let title = path.display().to_string();
    CountJob {
        stats: DirectoryStats::new(path),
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
            let mut done = step_transfer(t);
            while !done && !t.moving && t.active.is_none() && t.paused.is_none()
                && matches!(t.stack.last(), Some(Node::FinishDir { .. }))
            {
                done = step_transfer(t);
            }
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
                    d.tree_side = Some(target.side);
                }
            }
            tree_delete_side = d.tree_side;
            d.step(&mut completed, &mut tree_change)
        }
        Job::Find(_) => true,
        Job::Count(c) => step_count(c),
    };
    if let Some(item) = completed {
        let updates = match job {
            Job::Transfer(_) => None,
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
    let Some(Job::Find(find)) = app.job.as_mut() else { return true; };
    let (hit, done) = find.step();
    if let Some(Screen::Find(session)) = app
        .screens
        .iter_mut()
        .rev()
        .find(|s| matches!(s, Screen::Find(_)))
    {
        if let Some(hit) = hit { session.hits.push(hit); }
        session.scanning = !done;
        session.current.clone_from(&find.current);
    }
    done
}

fn complete_transfer_item(t: &mut Transfer) -> Option<SelectionItem> {
    let root = t.root_boundaries.last()?;
    if t.active.is_some() || t.stack.len() != root.depth { return None; }
    let root = t.root_boundaries.pop().unwrap();
    if std::mem::take(&mut t.skipped_in_item) {
        t.skipped_roots.insert(root.item);
    } else if let Some(updates) = &mut t.descriptions {
        updates.complete_transfer(root.item, &root.destination);
    }
    if let Some(remaining) = t.extra_destinations.get_mut(&root.item) {
        *remaining -= 1;
        if *remaining == 0 { t.extra_destinations.remove(&root.item); }
        return None;
    }
    (!t.skipped_roots.remove(&root.item)).then_some(root.item)
}

fn step_transfer(t: &mut Transfer) -> bool {
    if t.cancel {
        t.active = None;
        return true;
    }
    #[cfg(target_os = "linux")]
    if let Some(stage) = &mut t.archive_stage {
        if let Err(message) = stage.check_destination() { t.error = Some(message); return true; }
        match stage.step() {
            Ok(Some(path)) => { t.current = path; return false; }
            Ok(None) => {}
            Err(message) => { t.error = Some(message); return true; }
        }
    }
    if t.active.is_some() {
        #[cfg(target_os = "linux")]
        if t.archive_stage.is_some() {
            for ancestor in &t.stack {
                if let Node::FinishDir { destination, .. } = ancestor {
                    if let Err(err) = destination.check(false) { return fail_transfer(t, Err(err)); }
                }
            }
        }
        return advance_copy(t);
    }
    if let Some(target) = t.tree_target.take() {
        let mounts = t.mounts.get_or_insert_with(fs::tree_mount_roots);
        if let Err(err) = target.validate(mounts, t.moving) {
            return fail_transfer(t, Err(err));
        }
        t.tree_volume = Some(crate::tree::volume_root(&target.entry.info.path, mounts));
    }
    if let Some(totals) = &mut t.totals {
        if t.moving && t.mounts.is_none() { t.mounts = Some(fs::tree_mount_roots()); }
        match totals.scan_one(t.follow_links, t.filter.as_ref(), t.moving, t.tree_volume.as_deref(), t.mounts.as_deref().unwrap_or_default()) {
            Ok(Some(directory)) => { t.current = format!("Scanning {directory}"); return false; }
            Ok(None) => {}
            Err(err) => return fail_transfer(t, Err(err)),
        }
    }
    let Some(node) = t.stack.pop() else {
        return true;
    };
    {
        for ancestor in &t.stack {
            if let Node::FinishDir { source, destination, .. } = ancestor {
                if let Err(e) = source.check(false).and_then(|()| destination.check(false)) {
                    return fail_transfer(t, Err(e));
                }
            }
        }
    }
    if let Node::Dir { src, dst, .. } | Node::File { src, dst, .. } = &node {
        t.dest_hint = dst.display().to_string();
        if let Some(filter) = &t.filter {
            match fs::metadata(src) {
                Ok(info) if !filter.includes(&info) => {
                    t.skipped_in_item = true;
                    t.skip_count += 1;
                    return false;
                }
                Err(err) => return fail_transfer(t, Err(err)),
                _ => {}
            }
        }
    }
    match node {
        Node::Dir { src, dst, moving } => {
            t.current = t.display_source(&src);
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
                    && t.filter.is_none()
                    && !symlink
                    && !exists
                    && fs_move::rename_new(&src, &dst)? == RenameOutcome::Moved
                {
                    if let Some(totals) = &t.totals {
                        let amount = totals.directory(&src);
                        t.files += amount.items;
                        t.bytes += amount.bytes;
                    } else { t.files += 1; }
                    t.tree_change = Some(crate::tree::Change::Moved(src.clone(), dst.clone()));
                    return Ok(());
                }
                let metadata = if !exists {
                    Some((dst.clone(), fs_move::followed_metadata(&src)?))
                } else {
                    None
                };
                fs::create_dir(&dst)?;
                if !exists {
                    t.tree_change = Some(crate::tree::Change::Created(dst.clone()));
                }
                {
                    t.stack.push(Node::FinishDir {
                        destination: fs_move::Source::capture(&dst)?,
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
            destination,
            metadata,
            ..
        } => {
            if let Err(e) = source.check(symlink).and_then(|()| destination.check(false)) {
                return fail_transfer(t, Err(e));
            }
            if let Some((dst, meta)) = metadata {
                let result = if t.moving { fs_move::preserve_metadata(&src, &dst, &meta) }
                    else { fs_move::preserve_copy_metadata(&dst, &meta) };
                if let Err(e) = result {
                    return fail_transfer(t, Err(e));
                }
            }
            t.files += 1;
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
            t.current = t.display_source(&src);
            if fs::exists(&dst) {
                if let Some(dir) = &t.rename_directory {
                    let next = suggest_rename(&dst, dir);
                    retarget_description(t, &src, &next);
                    t.dest_hint = next.display().to_string();
                    dst = next;
                }
            }
            let exists = fs::exists(&dst);
            #[cfg(target_os = "linux")]
            if exists && t.archive_stage.as_ref().is_some_and(|s| fs_move::replaces_source_or_link_target(&s.container, &dst)) {
                return fail_transfer(t, Err(std::io::Error::other("destination would replace the open archive")));
            }
            if exists && fs_move::replaces_source_or_link_target(&src, &dst) {
                return fail_transfer(
                    t,
                    Err(std::io::Error::other(
                        "destination would replace the source or its symbolic link target",
                    )),
                );
            }
            if let Some(pin) = &t.conflict_destination {
                if let Err(error) = pin.check(true) { return fail_transfer(t, Err(error)); }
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
                match fs_move::Source::capture(&dst) {
                    Ok(pin) => t.conflict_destination = Some(pin),
                    Err(error) => return fail_transfer(t, Err(error)),
                }
                t.paused = Some(Conflict { src, dst });
                return false;
            }
            if exists && t.policy == Policy::Skip {
                if let Some(totals) = &mut t.totals { totals.skip(&src, t.follow_links); }
                t.skipped_in_item = true;
                t.skip_count += 1;
                return false;
            }
            let append = exists && t.policy == Policy::Append;
            let result = (|| -> std::io::Result<Option<u64>> {
                if copy_link {
                    if append { return Err(std::io::Error::other("Cannot append a symbolic link")); }
                    return fs_move::transfer_file_entry(&src, &dst, false, exists, moving).map(Some);
                }
                if moving && !append && !source.is_symlink {
                    let outcome = if exists { fs::rename(&src, &dst)? } else { fs_move::rename_new(&src, &dst)? };
                    if outcome == RenameOutcome::Moved { return Ok(Some(source.size)); }
                }
                let copy = StagedCopy::new(&src, &dst, exists, append, moving, t.moving && !append)?;
                t.active = Some(Arc::new(Mutex::new(copy)));
                Ok(None)
            })();
            match result {
                Ok(None) => return advance_copy(t),
                Ok(Some(bytes)) => finish_file(t, bytes),
                Err(e) if !exists && e.kind() == std::io::ErrorKind::AlreadyExists => {
                    t.stack.push(Node::File { src, dst, moving });
                    return false;
                }
                Err(e) => return fail_transfer(t, Err(e)),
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

fn finish_file(t: &mut Transfer, bytes: u64) {
    t.files += 1;
    t.bytes += bytes;
    t.conflict_source.clear();
    t.conflict_destination = None;
    if t.once {
        t.policy = Policy::Ask;
        t.once = false;
    }
}

fn advance_copy(t: &mut Transfer) -> bool {
    let result = t.active.as_ref().unwrap().lock().unwrap().advance();
    match result {
        Ok(None) => false,
        Ok(Some(bytes)) => {
            t.active = None;
            finish_file(t, bytes);
            false
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            let retry = t.active.take().unwrap().lock().unwrap().new_destination_collision();
            if let Some((src, dst, moving)) = retry {
                t.stack.push(Node::File { src, dst, moving });
                return false;
            }
            fail_transfer(t, Err(error))
        }
        Err(error) => {
            t.active = None;
            fail_transfer(t, Err(error))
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
    // Far treats a leading dot as the extension separator as well.
    let dotfile = extension.is_none() && stem.as_encoded_bytes().first() == Some(&b'.');
    for n in 2u64.. {
        if !fs::exists(&candidate) {
            break;
        }
        let mut name = if dotfile { std::ffi::OsString::new() } else { stem.to_os_string() };
        name.push(format!(" ({n})"));
        if dotfile { name.push(stem); } else if let Some(ext) = extension {
            name.push(".");
            name.push(ext);
        }
        candidate = directory.join(name);
    }
    candidate
}
fn retarget_description(t: &mut Transfer, src: &Path, dst: &Path) {
    if let Some(root) = t.root_boundaries.last_mut().filter(|root| root.source == src) {
        root.destination = dst.into();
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
    t.conflict_destination = None;
    t.paused = None;
    Ok(())
}

pub fn resolve_conflict(t: &mut Transfer, choice: OverwriteChoice) {
    let Some(conflict) = t.paused.take() else { return; };
    match choice {
        OverwriteChoice::Append | OverwriteChoice::AppendAll => {
            t.policy = Policy::Append;
            t.once = choice == OverwriteChoice::Append;
        }
        OverwriteChoice::Overwrite => {
            t.policy = Policy::Overwrite;
            t.once = true;
        }
        OverwriteChoice::All => {
            t.policy = Policy::Overwrite;
            t.once = false;
        }
        OverwriteChoice::Skip | OverwriteChoice::SkipAll => {
            if let Some(totals) = &mut t.totals { totals.skip(&conflict.src, t.follow_links); }
            t.conflict_destination = None;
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
    Append,
    AppendAll,
    Overwrite,
    All,
    Skip,
    SkipAll,
    Cancel,
}

fn step_count(c:&mut CountJob)->bool {
    if c.cancel || c.stats.pending.is_empty() { return true; }
    c.stats.step();
    c.stats.pending.is_empty()
}

#[cfg(all(test, unix))]
mod move_tests;
