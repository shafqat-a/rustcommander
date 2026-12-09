//! The Files menu and Alt+F6 use Far's ShellCopy link dialog.
use crate::{
    actions,
    dialog::{DialogBuilder, DialogResult},
    filefilter::PanelFilters,
    filefilterparams::{FilterArea, FilterFile},
    filelist::{Place, SelectionItem},
    lang::msg,
    platform::{
        env,
        fs::{self, FileInfo},
        path,
    },
    state::{App, PanelView, SideId},
    widgets::Modal,
};
use std::{
    io,
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

#[derive(Clone, Debug)]
struct Source {
    info: FileInfo,
    mark: Option<SelectionItem>,
}
fn sources(app: &mut App) -> Vec<Source> {
    match app.active_side().view {
        PanelView::Files if matches!(app.active_side().files.place, Place::Dir(_)) => app
            .active_side_mut()
            .files
            .job_targets()
            .into_iter()
            .map(|e| Source {
                mark: Some(e.selection_item()),
                info: e.info,
            })
            .collect(),
        PanelView::Tree => app
            .active_side()
            .tree
            .current()
            .and_then(|r| r.path.file_name().and_then(|_| fs::metadata(&r.path).ok()))
            .map(|info| Source { info, mark: None })
            .into_iter()
            .collect(),
        _ => vec![],
    }
}
const KINDS: [&str; 5] = [
    "MLinkTypeHardlink",
    "MLinkTypeJunction",
    "MLinkTypeSymlink",
    "MLinkTypeSymlinkFile",
    "MLinkTypeSymlinkDirectory",
];
pub(crate) fn open(app: &mut App) {
    if !matches!(app.side(app.active.other()).files.place, Place::Dir(_)) {
        return;
    }
    let items = sources(app);
    if items.is_empty() {
        return;
    }
    let first = &items[0].info;
    let other = app.side(app.active.other());
    let base = source_directory(app, first);
    let mut dest = if items.len() == 1 && (!other.visible || app.other_dir() == base) {
        first.name.clone()
    } else {
        path::append_with_slash(&path::display(&app.other_dir()))
    };
    if dest.contains([';', ',']) {
        dest = format!("\"{dest}\"");
    }
    let mut d = DialogBuilder::new("link", &msg("MLinkDlgTitle"), 76);
    let label = if items.len() == 1 {
        msg("MLinkFile")
            .replace("{1}", &msg("MCMLTargetIN"))
            .replace("{0}", &first.name.replace('&', "&&"))
    } else {
        msg("MLinkFiles")
            .replace("{0}", &items.len().to_string())
            .replace("{1}", "s")
            .replace("{2}", &msg("MCMLTargetIN"))
    };
    d.label(&label);
    d.edit("", &dest);
    d.separator();
    d.combo(
        &msg("MLinkType"),
        KINDS.map(msg).into(),
        usize::from(items.iter().all(|s| s.info.is_dir)),
    );
    d.checkbox(&msg("MCopyMultiActions"), app.config.multi_copy);
    let filter = d.checkbox(&msg("MCopyUseFilter"), false);
    d.set_disabled(filter, items.len() == 1 && !first.is_dir);
    crate::tree::destination_buttons(
        &mut d,
        !app.config.tree.turn_off_completely,
        &msg("MCopyDlgLink"),
        &msg("MCopyDlgCancel"),
    );
    app.modal.push(Modal::Dialog(d.build()));
}
fn source_directory(app: &App, first: &FileInfo) -> PathBuf {
    if app.active_side().view == PanelView::Tree {
        first
            .path
            .parent()
            .map(Path::to_owned)
            .unwrap_or_else(|| app.work_dir())
    } else {
        app.work_dir()
    }
}
fn included(info: &FileInfo, filters: Option<&PanelFilters>, now: SystemTime) -> bool {
    filters
        .is_none_or(|f| f.file_in_filter(&FilterFile::from_file_info(info), FilterArea::Copy, now))
}
pub(crate) fn submit(app: &mut App, result: DialogResult) {
    let items = sources(app);
    let (Some(first), Some(input)) = (items.first(), result.texts.first()) else {
        return;
    };
    let kind = result.combos[0];
    app.config.multi_copy = result.checks[0];
    if app.config.dialog.edit_history && !input.is_empty() {
        let saved = app
            .config
            .live_history_db
            .as_ref()
            .and_then(|p| crate::configdb::ConfigDb::open_at(p).ok())
            .is_some_and(|db| db.save_dialog_history("Copy", input).is_ok());
        app.config.pending_copy_history = (!saved).then(|| input.clone());
    }
    let base = env::current_dir().join(source_directory(app, &first.info));
    let names = crate::mkdir::names(&crate::mkdir::expand(input), app.config.multi_copy);
    if names.is_empty() {
        actions::warn(app, &msg("MError"), &msg("MIncorrectDirList"));
        return;
    }
    let destinations = names
        .into_iter()
        .map(|name| {
            let root = base.join(path::typed_path(&name));
            let container =
                items.len() > 1 || path::ends_with_separator(&name) || fs::is_directory(&root);
            Destination { root, container }
        })
        .collect();
    Pending {
        side: app.active,
        source_index: 0,
        skipped: vec![false; items.len()],
        items,
        destinations,
        kind,
        filter: result.checks[1].then(|| app.config.panel_filters.clone()),
        now: SystemTime::now(),
        steps: vec![],
        started: false,
        skip_errors: false,
    }
    .run(app);
}

#[derive(Clone, Debug)]
struct Destination {
    root: PathBuf,
    container: bool,
}

#[derive(Clone, Debug)]
struct Step {
    info: FileInfo,
    dest: PathBuf,
}

#[derive(Clone, Debug)]
pub(crate) struct Pending {
    side: SideId,
    items: Vec<Source>,
    source_index: usize,
    skipped: Vec<bool>,
    destinations: std::collections::VecDeque<Destination>,
    kind: usize,
    filter: Option<std::sync::Arc<PanelFilters>>,
    now: SystemTime,
    steps: Vec<Step>,
    started: bool,
    skip_errors: bool,
}

impl Pending {
    fn run(mut self, app: &mut App) {
        while let Some(target) = self.destinations.front() {
            let source = &self.items[self.source_index];
            if !self.started {
                self.started = true;
                if included(&source.info, self.filter.as_deref(), self.now) {
                    let dest = if target.container {
                        target.root.join(
                            source
                                .info
                                .path
                                .file_name()
                                .unwrap_or_else(|| source.info.name.as_ref()),
                        )
                    } else {
                        target.root.clone()
                    };
                    self.steps.push(Step {
                        info: source.info.clone(),
                        dest,
                    });
                } else {
                    self.skipped[self.source_index] = true;
                }
            }
            while let Some(step) = self.steps.pop() {
                match step.execute(app, self.kind, self.filter.as_deref(), self.now) {
                    Ok(children) => self.steps.extend(children.into_iter().rev()),
                    Err(_) if self.skip_errors => self.skipped[self.source_index] = true,
                    Err(err) => return self.report_error(app, step, err),
                }
            }
            if self.destinations.len() == 1 && !self.skipped[self.source_index] {
                if let Some(mark) = source.mark {
                    app.side_mut(self.side).files.clear_completed_item(mark);
                }
            }
            self.started = false;
            self.source_index += 1;
            if self.source_index == self.items.len() {
                self.source_index = 0;
                self.destinations.pop_front();
            }
        }
        app.refresh_both();
    }
    fn report_error(mut self, app: &mut App, step: Step, err: io::Error) {
        app.refresh_both();
        if self.kind != 0 {
            actions::warn(
                app,
                &msg("MError"),
                &format!(
                    "{}\n{}\n{err}",
                    msg("MCopyCannotCreateLink"),
                    path::display(&step.dest)
                ),
            );
            return;
        }
        let [retry, skip, skip_all, cancel] =
            ["MCopyRetry", "MCopySkip", "MCopySkipAll", "MCopyCancel"].map(msg);
        actions::ask(
            app,
            "link.error",
            &msg("MError"),
            vec![
                msg("MCannotLink"),
                path::display(&step.info.path),
                msg("MCannotCopyTo"),
                path::display(&step.dest),
                err.to_string(),
            ],
            &[&retry, &skip, &skip_all, &cancel],
            true,
        );
        self.steps.push(step);
        app.pending_links = Some(self);
    }
}

pub(crate) fn resume(app: &mut App, button: usize) {
    let Some(mut batch) = app.pending_links.take() else {
        return;
    };
    match button {
        0 => {}
        1 | 2 => {
            batch.skipped[batch.source_index] = true;
            batch.skip_errors = button == 2;
            batch.steps.pop();
        }
        _ => return,
    }
    batch.run(app);
}

impl Step {
    fn execute(
        &self,
        app: &mut App,
        kind: usize,
        filter: Option<&PanelFilters>,
        now: SystemTime,
    ) -> io::Result<Vec<Step>> {
        let src = env::current_dir().join(&self.info.path);
        let dest = &self.dest;
        match kind {
            0 if self.info.is_dir && !self.info.is_symlink => {
                return hard_link_directory(app, &src, dest, filter, now)
            }
            0 => {
                create_parents(app, dest)?;
                fs::create_hard_link(dest, &src)?;
            }
            1 => {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "Directory junctions require native reparse-point support",
                ))
            }
            2..=4 => {
                create_parents(app, dest)?;
                fs::create_symbolic_link(dest, &src, kind == 4 || (kind == 2 && self.info.is_dir))?;
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Unknown link type",
                ))
            }
        }
        Ok(vec![])
    }
}

/// Resolve existing ancestors before creating anything, including a symlinked destination parent.
fn resolved_destination(dest: &Path) -> io::Result<PathBuf> {
    let mut out = PathBuf::new();
    for part in dest.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            _ => {
                out.push(part.as_os_str());
                if fs::exists(&out) {
                    out = fs::get_long_path_name(&out)?;
                }
            }
        }
    }
    Ok(out)
}
fn create_parents(app: &mut App, dest: &Path) -> io::Result<()> {
    let mut missing = Vec::new();
    for ancestor in dest.ancestors().skip(1) {
        if fs::is_directory(ancestor) {
            break;
        }
        missing.push(ancestor);
    }
    for path in missing.into_iter().rev() {
        match fs::create_directory(path) {
            Ok(()) => crate::tree::directory_created(app, path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && fs::is_directory(path) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
fn hard_link_directory(
    app: &mut App,
    src: &Path,
    dest: &Path,
    filter: Option<&PanelFilters>,
    now: SystemTime,
) -> io::Result<Vec<Step>> {
    if resolved_destination(dest)?.starts_with(fs::get_long_path_name(src)?) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Cannot link a directory into itself",
        ));
    }
    create_parents(app, dest)?;
    match fs::create_directory(dest) {
        Ok(()) => crate::tree::directory_created(app, dest),
        Err(e)
            if e.kind() == io::ErrorKind::AlreadyExists
                && fs::metadata(dest).is_ok_and(|info| info.is_dir && !info.is_symlink) => {}
        Err(e) => return Err(e),
    }
    let mut steps = vec![];
    for info in fs::read_directory(src)? {
        if included(&info, filter, now) {
            let dest = dest.join(info.path.file_name().ok_or(io::ErrorKind::InvalidInput)?);
            steps.push(Step { info, dest });
        }
    }
    Ok(steps)
}
