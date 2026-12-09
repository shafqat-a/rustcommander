//! Far hotkey headers and indented commands share a profile with legacy label|command entries.
use crate::{
    actions,
    config::{Config, UserItem},
    dialog::{Control, DialogBuilder},
    menus,
    platform::{env, fs},
    state::App,
    widgets::Modal,
};
use std::{io, ops::Range, path::Path};

struct Record {
    item: UserItem,
    header: Range<usize>,
    commands: Vec<Range<usize>>,
    hotkey: Option<String>,
}

fn far_header(line: &str) -> Option<(&str, &str)> {
    if let Some(label) = line.strip_prefix("::") {
        return Some((":", label.trim_start()));
    }
    let (key, label) = line.split_once(':')?;
    if label.contains('|') && !label.starts_with([' ', '\t']) {
        return None;
    }
    let valid = key.chars().count() <= 1
        || key == "--"
        || key
            .strip_prefix(['F', 'f'])
            .and_then(|n| n.parse::<u8>().ok())
            .is_some_and(|n| (1..=24).contains(&n));
    valid.then_some((key, label.trim_start()))
}

fn records(text: &str) -> Vec<Record> {
    let mut result: Vec<Record> = Vec::new();
    let mut offset = 0;
    let mut depth = 0usize;
    for line in text.split_inclusive('\n') {
        let header = offset..offset + line.len();
        offset = header.end;
        let content = line.trim_end_matches(['\r', '\n']);
        if content == "{" {
            if depth == 0 && result.last().is_some_and(|row| row.hotkey.is_some()) {
                result.pop();
            }
            depth += 1;
            continue;
        }
        if content == "}" {
            depth = depth.saturating_sub(1);
            continue;
        }
        if depth != 0 || content.is_empty() {
            continue;
        }
        if content.starts_with([' ', '\t']) {
            if let Some(row) = result.last_mut().filter(|r| r.hotkey.is_some()) {
                if !row.commands.is_empty() {
                    row.item.command.push('\n');
                }
                row.item.command.push_str(content.trim());
                row.commands.push(header);
                continue;
            }
        }
        if content.trim_start().starts_with('#') {
            continue;
        }
        let (hotkey, label, command) = if let Some((key, label)) = far_header(content) {
            (Some(key.to_string()), label, "")
        } else if let Some((label, cmd)) = content.trim().split_once('|') {
            (None, label.trim(), cmd.trim())
        } else {
            continue;
        };
        result.push(Record {
            item: UserItem {
                label: label.into(),
                command: command.into(),
            },
            header,
            commands: Vec::new(),
            hotkey,
        });
    }
    result
}

fn write_record(item: &UserItem, eol: &str, existing_key: Option<&str>) -> String {
    if existing_key.is_none()
        && !item.command.contains('\n')
        && !item.label.contains('|')
        && !item.label.starts_with('#')
    {
        return format!("{}|{}{eol}", item.label, item.command);
    }
    let (key, label) = if let Some(key) = existing_key {
        (key.to_string(), item.label.clone())
    } else {
        let mut key = String::new();
        let mut chars = item.label.chars();
        while let Some(c) = chars.next() {
            if c == '&' {
                if let Some(mark) = chars.next().filter(|c| *c != '&') {
                    key.push(mark);
                    break;
                }
            }
        }
        (key, crate::interf::strip_hotkey(&item.label))
    };
    let mut output = format!("{:<5}{}{eol}", format!("{key}:"), label);
    for line in item.command.split('\n') {
        output.push_str("     ");
        output.push_str(line);
        output.push_str(eol);
    }
    output
}

pub(crate) fn serialize(item: &UserItem, eol: &str) -> String {
    write_record(item, eol, None)
}

pub(crate) fn read(path: &Path) -> Vec<UserItem> {
    let mut items = Vec::new();
    if let Ok(bytes) = fs::read_bytes(path) {
        items = records(&String::from_utf8_lossy(&bytes))
            .into_iter()
            .map(|mut r| {
                if let Some(key) = r.hotkey.filter(|key| !key.is_empty()) {
                    if key.chars().count() == 1 {
                        if let Some((at, _)) = r
                            .item
                            .label
                            .char_indices()
                            .find(|(_, c)| c.to_string().eq_ignore_ascii_case(&key))
                        {
                            r.item.label.insert(at, '&');
                        } else {
                            r.item.label = format!("&{key}  {}", r.item.label);
                        }
                    } else {
                        r.item.label = format!("{key}  {}", r.item.label);
                    }
                }
                r.item
            })
            .collect();
    }
    if items.is_empty() {
        Config::default().user_menu
    } else {
        items
    }
}

fn current_text(path: &Path) -> io::Result<Option<String>> {
    match fs::read_bytes(path) {
        Ok(bytes) => String::from_utf8(bytes)
            .map(Some)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub(crate) fn edit(app: &mut App, insert: bool) {
    let Some(Modal::List(menu)) = app
        .modal
        .last()
        .filter(|m| matches!(m, Modal::List(v) if v.id=="usermenu"))
    else {
        return;
    };
    let index = menu.cursor;
    let path = env::config_dir().join("usermenu.txt");
    let original = match current_text(&path) {
        Ok(text) => text,
        Err(e) => {
            actions::warn(app, "User menu", &e.to_string());
            return;
        }
    };
    let mut text = original
        .clone()
        .unwrap_or_else(|| "# label | command\n".into());
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    if records(&text).is_empty() {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push_str(eol);
        }
        for item in &app.config.user_menu {
            text.push_str(&serialize(item, eol));
        }
    }
    let entries = records(&text);
    let item = entries.get(index);
    if item.is_none() && !insert {
        return;
    }
    let at = item.map_or(text.len()..text.len(), |r| {
        if insert {
            r.header.start..r.header.start
        } else {
            r.header.clone()
        }
    });
    let existing = item.filter(|_| !insert);
    let hotkey = existing.and_then(|r| r.hotkey.clone());
    let old_commands = existing.map_or_else(Vec::new, |r| r.commands.clone());
    let initial = item.filter(|_| !insert).map(|r| &r.item);
    let mut dialog = DialogBuilder::new(
        "usermenu.item",
        if insert {
            "Insert user menu item"
        } else {
            "Edit user menu item"
        },
        68,
    );
    dialog.edit("&Label", initial.map_or("", |r| &r.label));
    dialog.separator_text("Commands");
    let mut rows: Vec<_> = initial.map_or("", |r| &r.command).split('\n').collect();
    rows.resize(rows.len().max(10), "");
    dialog.editor_lines(&rows);
    dialog.ok_cancel();
    let original_item = initial.cloned();
    dialog.on_close(move |d, button| {
        if button.is_none() {
            return Ok(());
        }
        let mut edits = d.items().filter_map(|(_, item)| match &item.control {
            Control::Edit(edit) => Some(edit.text.as_str()),
            _ => None,
        });
        let label = edits.next().unwrap().trim();
        if label.is_empty() {
            return Err("Enter a label.".into());
        }
        let mut commands: Vec<_> = edits.collect();
        while commands.last() == Some(&"") {
            commands.pop();
        }
        let item = UserItem {
            label: label.into(),
            command: commands.join("\n"),
        };
        if current_text(&path).map_err(|e| e.to_string())? != original {
            return Err(
                "The user menu file changed. Reopen the entry to edit the current version.".into(),
            );
        }
        if original_item
            .as_ref()
            .is_some_and(|old| old.label == item.label && old.command == item.command)
        {
            return Ok(());
        }
        let mut updated = text.clone();
        for range in old_commands.iter().rev() {
            updated.replace_range(range.clone(), "");
        }
        updated.replace_range(at.clone(), &write_record(&item, eol, hotkey.as_deref()));
        env::ensure_dirs();
        fs::replace_bytes(&path, updated.as_bytes(), false).map_err(|e| e.to_string())
    });
    app.modal.push(Modal::Dialog(dialog.build()));
}

pub(crate) fn refresh(app: &mut App) {
    app.config.user_menu = read(&env::config_dir().join("usermenu.txt"));
    let items = menus::user_menu(app).items;
    if let Some(Modal::List(menu)) = app.modal.last_mut() {
        if menu.id == "usermenu" {
            let cursor = menu.cursor;
            menu.replace_items(items);
            menu.cursor = cursor.min(menu.items.len().saturating_sub(1));
        }
    }
}
