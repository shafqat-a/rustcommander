//! Commands in the history menu operate on the record displayed when it opened.
use crate::{
    actions,
    config::Config,
    configdb::ConfigDb,
    keys::{BaseKey, Key},
    menus,
    state::App,
    widgets::{Modal, VMenu},
};
use std::io;

#[derive(Clone, Debug, Default)]
pub(crate) struct Record {
    pub id: i64,
    pub time: i64,
    pub name: String,
    pub directory: String,
    pub locked: bool,
}

fn database(cfg: &Config) -> io::Result<Option<ConfigDb>> {
    cfg.live_history_db
        .as_ref()
        .filter(|_| cfg.system.save_history)
        .map(|path| ConfigDb::open_at(path))
        .transpose()
}

fn menu(cfg: &mut Config) -> io::Result<VMenu> {
    let records = if let Some(db) = database(cfg)? {
        let records = db.command_records(|time| cfg.visible_command_time(cfg.system.isolate_command_history, time))?;
        cfg.history_cmd = records.iter().map(|r| r.name.clone()).collect();
        records
    } else {
        cfg.history_cmd
            .iter()
            .map(|name| {
                cfg.command_metadata
                    .iter()
                    .find(|r| r.name.eq_ignore_ascii_case(name))
                    .cloned()
                    .unwrap_or_else(|| Record {
                        name: name.clone(),
                        ..Record::default()
                    })
            })
            .collect()
    };
    let mut menu = menus::history_menu("history.cmd", "Command history", &cfg.history_cmd);
    for (record, item) in records.iter().zip(&mut menu.items) {
        item.checked = record.locked;
    }
    menu.command_records = records;
    Ok(menu)
}

pub(crate) fn open(app: &mut App) {
    match menu(&mut app.config) {
        Ok(menu) => app.modal.push(Modal::List(menu)),
        Err(error) => actions::warn(app, "Command history", &error.to_string()),
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Edit {
    Flip,
    Delete,
    Clear,
}

fn edit(app: &mut App, record: Option<&Record>, action: Edit) -> io::Result<()> {
    if let Some(db) = database(&app.config)? {
        db.edit_command(record, action)?;
    } else {
        if let Some(record) = record {
            if let Edit::Flip = action {
                let mut changed = record.clone();
                changed.locked = !changed.locked;
                app.config
                    .command_metadata
                    .retain(|r| r.name != record.name);
                app.config.command_metadata.push(changed);
            }
        }
        let keep = |name: &str| match action {
            Edit::Flip => true,
            Edit::Delete => record.is_none_or(|r| r.locked || r.name != name),
            Edit::Clear => app
                .config
                .command_metadata
                .iter()
                .any(|r| r.name == name && r.locked),
        };
        app.config.history_cmd.retain(|name| keep(name));
        app.config
            .command_metadata
            .retain(|r| app.config.history_cmd.contains(&r.name));
    }
    let replacement = menu(&mut app.config)?;
    app.cmdline.reset_history_navigation();
    app.cmdline.end_completion();
    if let Some(Modal::List(current)) = app.modal.last_mut() {
        current.replace_items(replacement.items);
        current.command_records = replacement.command_records;
    }
    Ok(())
}

pub(crate) fn clear(app: &mut App) {
    if let Err(error) = edit(app, None, Edit::Clear) {
        actions::warn(app, "Command history", &error.to_string());
    }
}

pub(crate) fn handle_key(app: &mut App, key: Key) -> bool {
    let Some(Modal::List(menu)) = app.modal.last() else {
        return false;
    };
    if menu.id != "history.cmd" || key.alt {
        return false;
    }
    let Some(record) = menu.command_records.get(menu.cursor).cloned() else {
        return false;
    };
    let result = match (key.ctrl, key.shift, key.base) {
        (false, false, BaseKey::F(3)) => {
            actions::ask(
                app,
                "history.cmd.directory",
                "Command information",
                vec!["Folder".into(), record.directory],
                &["&OK"],
                false,
            );
            Ok(())
        }
        (false, false, BaseKey::Insert | BaseKey::Numpad0) => edit(app, Some(&record), Edit::Flip),
        (false, true, BaseKey::Delete) => edit(app, Some(&record), Edit::Delete),
        (false, false, BaseKey::Delete) if app.config.confirmations.history_clear => {
            actions::ask(
                app,
                "history.cmd.clear",
                "Command history",
                vec!["Clear all unlocked history entries?".into()],
                &["&Clear", "&Cancel"],
                true,
            );
            Ok(())
        }
        (false, false, BaseKey::Delete) => edit(app, None, Edit::Clear),
        (true, false, BaseKey::Char('c' | 'C') | BaseKey::Insert | BaseKey::Numpad0) => {
            crate::platform::clipboard::set_text(&record.name)
        }
        _ => return false,
    };
    if let Err(error) = result {
        actions::warn(app, "Command history", &error.to_string());
    }
    true
}
