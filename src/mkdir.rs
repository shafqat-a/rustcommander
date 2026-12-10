//! Far's F7 dialog and resumable directory creation.
use crate::{
    actions,
    dialog::{DialogBuilder, DialogResult},
    filelist::Place,
    lang::msg,
    platform::{env::expand_percent, fs},
    state::{App, PanelView, SideId},
    widgets::Modal,
};
use std::{
    collections::VecDeque,
    io,
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Debug)]
enum Link {
    None,
    Junction,
    Symbolic(PathBuf),
}

#[derive(Clone, Debug)]
pub(crate) struct Pending {
    side: SideId,
    base: PathBuf,
    names: VecDeque<String>,
    parts: VecDeque<PathBuf>,
    link: Link,
    focus: Option<String>,
    skip_errors: bool,
}

fn source_dir(app: &App) -> Option<PathBuf> {
    let side = app.active_side();
    let dir = match side.view {
        PanelView::Files => match &side.files.place {
            Place::Dir(path) => path.clone(),
            #[cfg(target_os = "linux")]
            Place::Provider(provider) => {
                let panel = provider.native_panel()?;
                let path = PathBuf::from(panel.current_directory());
                if !panel.filesystem_mkdir() || !path.is_absolute() {
                    return None;
                }
                path
            }
            _ => return None,
        },
        PanelView::Tree => side.tree.current()?.path.clone(),
        _ => return None,
    };
    fs::is_dir(&dir).then_some(dir)
}

pub fn open(app: &mut App) {
    #[cfg(target_os = "linux")]
    if app.active_side().view == PanelView::Files {
        if let Place::Provider(provider) = &app.active_side().files.place {
            if let Some(panel) = provider
                .native_panel()
                .filter(|panel| !panel.filesystem_mkdir())
            {
                let result = panel.make_directory();
                let name = result
                    .as_ref()
                    .ok()
                    .and_then(|name| name.as_deref())
                    .and_then(|name| name.rsplit(['/', '\\']).next());
                app.active_side_mut().files.reload(name);
                if let Err(name) = result {
                    actions::warn(
                        app,
                        &msg("MError"),
                        &format!("{} {}", msg("MCannotCreateFolder"), name),
                    );
                }
                return;
            }
        }
    }
    if source_dir(app).is_none() {
        return;
    }
    let mut dialog = DialogBuilder::new("mkdir", &msg("MMakeFolderTitle"), 76);
    let history = &app.config.new_folder_history;
    let use_history = app.config.dialog.edit_history;
    dialog.label(&msg("MCreateFolder"));
    dialog.history_edit(
        "",
        if use_history { &history[0] } else { "" },
        "NewFolder",
        use_history,
    );
    dialog.separator();
    let kind = dialog.combo(
        &msg("MMakeFolderLinkType"),
        [
            "MMakeFolderLinkNone",
            "MMakeFolderLinkJunction",
            "MMakeFolderLinkSymlink",
        ]
        .map(msg)
        .into(),
        0,
    );
    let target = dialog.history_edit(
        &msg("MMakeFolderLinkTarget"),
        if use_history { &history[1] } else { "" },
        "NewFolderLinkTarget",
        use_history,
    );
    dialog.link_disable(kind, target);
    dialog.checkbox(&msg("MMultiMakeDir"), app.config.multi_make_dir);
    dialog.ok_cancel();
    app.modal.push(Modal::Dialog(dialog.build()));
}

pub(crate) fn names(text: &str, multi: bool) -> VecDeque<String> {
    if !multi || !text.contains([';', ',', '"']) {
        let single = text.replace('"', "");
        return if single.is_empty() {
            VecDeque::new()
        } else {
            VecDeque::from([single])
        };
    }
    let mut quoted = false;
    let mut result = VecDeque::new();
    let pieces = text.split(|c| {
        if c == '"' {
            quoted = !quoted;
        }
        !quoted && matches!(c, ',' | ';')
    });
    for token in pieces {
        let name = token.trim().replace('"', "");
        if !name.is_empty() {
            result.push_back(name);
        }
    }
    result
}

pub fn submit(app: &mut App, result: DialogResult) {
    let Some(base) = source_dir(app) else {
        actions::warn(app, &msg("MError"), &msg("MCannotCreateFolder"));
        return;
    };
    let base = crate::platform::env::current_dir().join(base);
    let [input, target] = result.texts.as_slice() else {
        return;
    };
    let multi = result.checks.first().copied().unwrap_or(false);
    let kind = result.combos.first().copied().unwrap_or(0);
    app.config.multi_make_dir = multi;
    if app.config.dialog.edit_history && app.history_allowed(crate::state::HistoryKind::Dialog) {
        let history_db = app
            .config
            .live_history_db
            .as_ref()
            .and_then(|path| crate::configdb::ConfigDb::open_at(path).ok());
        for (i, value) in [input, target].into_iter().enumerate() {
            if !value.is_empty() && (i == 0 || kind != 0) {
                app.config.new_folder_history[i].clone_from(value);
                let key = ["NewFolder", "NewFolderLinkTarget"][i];
                app.config.new_folder_history_dirty[i] = history_db
                    .as_ref()
                    .is_none_or(|db| db.save_dialog_history(key, value).is_err());
            }
        }
    }
    let names = names(&expand_percent(input), multi);
    if names.is_empty() {
        actions::warn(app, &msg("MWarning"), &msg("MIncorrectDirList"));
        return;
    }
    let link = match kind {
        0 => Link::None,
        1 => Link::Junction,
        _ => Link::Symbolic(crate::platform::path::typed_path(&expand_percent(
            &target.replace('"', ""),
        ))),
    };
    app.pending_mkdir = Some(Pending {
        side: app.active,
        base,
        names,
        parts: VecDeque::new(),
        link,
        focus: None,
        skip_errors: false,
    });
    resume(app, 0);
}

impl Pending {
    fn next_name(&mut self) -> bool {
        let Some(name) = self.names.pop_front() else {
            return false;
        };
        let typed = crate::platform::path::typed_path(&name);
        let mut path = PathBuf::new();
        for c in self.base.join(typed).components() {
            if c == Component::ParentDir {
                path.pop();
            } else {
                path.push(c);
            }
        }
        self.focus = path
            .strip_prefix(&self.base)
            .ok()
            .and_then(|p| p.components().next())
            .map(|c| c.as_os_str().to_string_lossy().into_owned());
        if matches!(self.link, Link::Junction) {
            self.parts.push_back(path);
            return true;
        }
        self.parts = path.ancestors().map(Path::to_path_buf).collect();
        self.parts.make_contiguous().reverse();
        true
    }
    /// True for a newly created real directory, including intermediate components.
    fn create(&self, path: &Path, leaf: bool) -> io::Result<bool> {
        if !leaf {
            if fs::is_dir(path) {
                return Ok(false);
            }
            return match fs::create_directory(path) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists && fs::is_dir(path) => Ok(false),
                result => result.map(|()| true),
            };
        }
        match &self.link {
            Link::None => fs::create_directory(path).map(|()| true),
            Link::Symbolic(target) => fs::create_symbolic_link(path, target, true).map(|()| false),
            Link::Junction => Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Directory junctions require Windows reparse-point support",
            )),
        }
    }
    fn refresh(&self, app: &mut App) {
        app.side_mut(self.side).files.reload(self.focus.as_deref());
        let other = app.side_mut(self.side.other());
        if matches!(&other.files.place,Place::Dir(p) if p==&self.base) {
            other.files.reload(None);
        }
        crate::auxpanel::refresh(app);
    }
}

/// Retry the current component, skip it, skip all further errors, or cancel the remaining work.
pub fn resume(app: &mut App, button: usize) {
    let Some(mut job) = app.pending_mkdir.take() else {
        return;
    };
    match button {
        0 => {}
        1 | 2 => {
            job.parts.pop_front();
            job.skip_errors = button == 2;
        }
        _ => {
            job.refresh(app);
            return;
        }
    }
    loop {
        if job.parts.is_empty() && !job.next_name() {
            break;
        }
        let leaf = job.parts.len() == 1;
        let path = job
            .parts
            .front()
            .expect("a normalized directory has a root");
        match job.create(path, leaf) {
            Ok(true) => crate::tree::directory_created(app, path),
            Err(err) if !job.skip_errors => {
                let description = if leaf && !matches!(job.link, Link::None) {
                    "MCopyCannotCreateLink"
                } else {
                    "MCannotCreateFolder"
                };
                actions::ask(
                    app,
                    "mkdir.error",
                    &msg("MError"),
                    vec![
                        msg(description),
                        path.display().to_string(),
                        err.to_string(),
                    ],
                    &["&Retry", "&Skip", "Skip &all", "&Cancel"],
                    true,
                );
                app.pending_mkdir = Some(job);
                return;
            }
            _ => {}
        }
        job.parts.pop_front();
    }
    job.refresh(app);
}
