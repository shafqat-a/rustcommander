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
    state::{App, PanelView},
    widgets::Modal,
};
use std::{
    io,
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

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
    let filters = app.config.panel_filters.clone();
    let filter = result.checks[1].then_some(filters.as_ref());
    let now = SystemTime::now();
    for (index, name) in names.iter().enumerate() {
        let root = base.join(path::typed_path(name));
        let container =
            items.len() > 1 || path::ends_with_separator(name) || fs::is_directory(&root);
        for item in &items {
            if !included(&item.info, filter, now) {
                continue;
            }
            let dest = if container {
                root.join(
                    item.info
                        .path
                        .file_name()
                        .unwrap_or_else(|| item.info.name.as_ref()),
                )
            } else {
                root.clone()
            };
            if let Err(err) = link(app, &item.info, &dest, kind, filter, now) {
                actions::warn(
                    app,
                    &msg("MError"),
                    &format!(
                        "{}\n{}\n{err}",
                        msg("MCopyCannotCreateLink"),
                        path::display(&dest)
                    ),
                );
                app.refresh_both();
                return;
            }
            if index + 1 == names.len() {
                if let Some(mark) = item.mark {
                    app.active_side_mut().files.clear_completed_item(mark);
                }
            }
        }
    }
    app.refresh_both();
}

fn link(
    app: &mut App,
    info: &FileInfo,
    dest: &Path,
    kind: usize,
    filter: Option<&PanelFilters>,
    now: SystemTime,
) -> io::Result<()> {
    let src = env::current_dir().join(&info.path);
    match kind {
        0 if info.is_dir && !info.is_symlink => hard_link_tree(app, &src, dest, filter, now),
        0 => {
            create_parents(app, dest)?;
            fs::create_hard_link(dest, &src)
        }
        1 => Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Directory junctions require native reparse-point support",
        )),
        2..=4 => {
            create_parents(app, dest)?;
            fs::create_symbolic_link(dest, &src, kind == 4 || (kind == 2 && info.is_dir))
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Unknown link type",
        )),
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
fn hard_link_tree(
    app: &mut App,
    src: &Path,
    dest: &Path,
    filter: Option<&PanelFilters>,
    now: SystemTime,
) -> io::Result<()> {
    if resolved_destination(dest)?.starts_with(fs::get_long_path_name(src)?) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Cannot link a directory into itself",
        ));
    }
    create_parents(app, dest)?;
    let mut pending = vec![(src.to_owned(), dest.to_owned())];
    while let Some((from, to)) = pending.pop() {
        fs::create_directory(&to)?;
        crate::tree::directory_created(app, &to);
        for child in fs::read_directory(&from)? {
            if !included(&child, filter, now) {
                continue;
            }
            let name = to.join(child.path.file_name().ok_or(io::ErrorKind::InvalidInput)?);
            if child.is_dir && !child.is_symlink {
                pending.push((child.path, name));
            } else {
                fs::create_hard_link(&name, &child.path)?;
            }
        }
    }
    Ok(())
}
