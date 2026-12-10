//! Far dialog edit histories are keyed independently for each kind of input.
use super::{Control, DialogBuilder, ItemId};
use crate::{
    configdb::ConfigDb,
    state::App,
    widgets::{Modal, VItem, VMenu},
};

impl DialogBuilder {
    pub(crate) fn history_edit(
        &mut self,
        label: &str,
        initial: &str,
        key: &'static str,
        enabled: bool,
    ) -> ItemId {
        let id = self.edit(label, initial);
        if enabled {
            self.dialog.items[id.0].history = Some(key);
        }
        id
    }
}

pub(crate) fn open(app: &mut App, key: &str) {
    if !app.config.dialog.edit_history {
        return;
    }
    let mut entries = Vec::new();
    if let Some(path) = &app.config.live_history_db {
        match ConfigDb::open_at(path).and_then(|db| db.dialog_history(key)) {
            Ok(names) => entries = names,
            Err(error) => {
                crate::actions::warn(app, "History", &error.to_string());
                return;
            }
        }
    }
    let recent = match key {
        "NewFolder" => Some(&app.config.new_folder_history[0]),
        "NewFolderLinkTarget" => Some(&app.config.new_folder_history[1]),
        "ApplyCmd" => Some(&app.last_apply_command),
        "Copy" => app.config.pending_copy_history.as_ref(),
        _ => None,
    };
    if let Some(recent) = recent.filter(|name| !name.is_empty()) {
        entries.retain(|name| name != recent);
        entries.insert(0, recent.clone());
    }
    if !entries.is_empty() {
        let items = entries
            .into_iter()
            .map(|name| VItem::item(&name, &name.replace('&', "&&"), ""))
            .collect();
        app.modal.push(Modal::List(VMenu::new(
            "dialog.edit.history",
            "History",
            items,
        )));
    }
}

pub(crate) fn accept(app: &mut App, value: &str) {
    let Some(Modal::Dialog(dialog)) = app.modal.last_mut() else {
        return;
    };
    let Some(id) = dialog.focused else { return };
    if dialog.items[id.0].history.is_some() {
        if let Control::Edit(edit) = &mut dialog.items[id.0].control {
            edit.clear();
            edit.insert(value);
        }
    }
}

pub(crate) fn remember_copy(app: &mut App, value: &str) {
    if app.config.dialog.edit_history && app.history_allowed(crate::state::HistoryKind::Dialog) && !value.is_empty() {
        let saved = app
            .config
            .live_history_db
            .as_ref()
            .and_then(|path| ConfigDb::open_at(path).ok())
            .is_some_and(|db| db.save_dialog_history("Copy", value).is_ok());
        app.config.pending_copy_history = (!saved).then(|| value.to_owned());
    }
}
