//! Far hotkey headers and indented commands share a profile with legacy label|command entries.
use crate::{
    actions,
    config::{Config, UserItem},
    dialog::{Control, DialogBuilder},
    menus,
    platform::{env, fs},
    state::App,
    widgets::{Modal, VItem, VMenu},
};
use std::{io, ops::Range, path::Path};

#[derive(Clone, Debug)]
struct Record {
    children: Option<Range<usize>>,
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
    records_in(text, 0..text.len())
}

fn records_in(text: &str, scope: Range<usize>) -> Vec<Record> {
    let mut result: Vec<Record> = Vec::new();
    let mut offset = scope.start;
    let mut depth = 0usize;
    for line in text[scope.clone()].split_inclusive('\n') {
        let header = offset..offset + line.len();
        offset = header.end;
        let content = line.trim_end_matches(['\r', '\n']);
        if content.trim_end() == "{" {
            if depth == 0 && result.last().is_some_and(|row| row.hotkey.is_some()) {
                result.last_mut().unwrap().children = Some(header.end..scope.end);
            }
            depth += 1;
            continue;
        }
        if content.trim_end() == "}" {
            if depth == 1 {
                if let Some(range) = result.last_mut().and_then(|r| r.children.as_mut()) {
                    range.end = header.start;
                }
            }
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
            children: None,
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

fn display_item(record: &Record) -> UserItem {
    let mut item = record.item.clone();
    if let Some(key) = record
        .hotkey
        .as_deref()
        .filter(|key| key.chars().count() == 1)
    {
        if let Some((at, _)) = item
            .label
            .char_indices()
            .find(|(_, c)| c.to_string().eq_ignore_ascii_case(key))
        {
            item.label.insert(at, '&');
        } else {
            item.label = format!("&{key}  {}", item.label);
        }
    }
    item
}

pub(crate) fn read(path: &Path) -> Vec<UserItem> {
    match current_text(path) {
        Ok(Some(text)) => records(&text).iter().map(display_item).collect(),
        _ => Config::default().user_menu,
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Page {
    source: std::sync::Arc<String>,
    scope: Range<usize>,
    entries: Vec<Record>,
    pub nested: bool,
}

impl Page {
    fn menu(
        source: std::sync::Arc<String>,
        scope: Range<usize>,
        title: &str,
        nested: bool,
    ) -> VMenu {
        let entries = records_in(&source, scope.clone());
        let mut items = Vec::new();
        for (i, entry) in entries.iter().enumerate() {
            let key = entry.hotkey.as_deref().unwrap_or("");
            let mut item = VItem::item(
                &i.to_string(),
                &display_item(entry).label,
                if key.starts_with(['F', 'f']) && key.len() > 1 {
                    key
                } else {
                    ""
                },
            );
            item.separator = key == "--";
            items.push(item);
        }
        let mut menu = VMenu::new("usermenu", title, items);
        menu.user_page = Some(Page {
            source,
            scope,
            entries,
            nested,
        });
        menu
    }

    pub(crate) fn submenu_at(&self, index: usize) -> bool {
        self.entries
            .get(index)
            .is_some_and(|r| r.children.is_some())
    }
}

pub(crate) fn open(app: &mut App) {
    let path = env::config_dir().join("usermenu.txt");
    match current_text(&path) {
        Ok(Some(text)) => {
            app.config.user_menu = records(&text).iter().map(display_item).collect();
            let len = text.len();
            app.modal.push(Modal::List(Page::menu(
                std::sync::Arc::new(text),
                0..len,
                "User menu",
                false,
            )));
        }
        Ok(None) => app.modal.push(Modal::List(menus::user_menu(app))),
        Err(e) => actions::warn(app, "User menu", &e.to_string()),
    }
}

pub(crate) fn choose(app: &mut App, index: usize) -> bool {
    let Some(Modal::List(menu)) = app.modal.last() else {
        return false;
    };
    let Some(page) = menu.user_page.as_ref() else {
        return false;
    };
    let Some(entry) = page.entries.get(index) else {
        return true;
    };
    if let Some(scope) = entry.children.clone() {
        let title = format!("{} » {}", menu.title, entry.item.label);
        let submenu = Page::menu(page.source.clone(), scope, &title, true);
        app.modal.push(Modal::List(submenu));
    } else {
        let command = entry.item.command.clone();
        while matches!(app.modal.last(), Some(Modal::List(m)) if m.id == "usermenu") {
            app.modal.pop();
        }
        actions::run_user_command(app, command);
    }
    true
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

pub(crate) fn delete(app: &mut App, confirmed: bool) {
    let Some(Modal::List(menu)) = app.modal.last() else {
        return;
    };
    let cursor = menu.cursor;
    let path = env::config_dir().join("usermenu.txt");
    let (text, scope) = if let Some(page) = &menu.user_page {
        (page.source.to_string(), page.scope.clone())
    } else {
        let text: String = app
            .config
            .user_menu
            .iter()
            .map(|item| serialize(item, "\n"))
            .collect();
        let len = text.len();
        (text, 0..len)
    };
    let rows = records_in(&text, scope);
    let Some(row) = rows.get(cursor) else { return };
    if !confirmed {
        let question = if row.children.is_some() {
            "Delete this submenu and its entries?"
        } else {
            "Delete this menu entry?"
        };
        actions::ask(
            app,
            "usermenu.delete",
            "User menu",
            vec![question.into(), row.item.label.clone()],
            &["&Delete", "&Cancel"],
            true,
        );
        return;
    }
    match current_text(&path) {
        Ok(current) if current.as_deref() == menu.user_page.as_ref().map(|p| p.source.as_str()) => {
        }
        Ok(_) => {
            actions::warn(
                app,
                "User menu",
                "The file changed. Reopen the menu before deleting.",
            );
            return;
        }
        Err(e) => {
            actions::warn(app, "User menu", &e.to_string());
            return;
        }
    }
    let mut updated = text.clone();
    if let Some(children) = &row.children {
        let end = text[children.end..]
            .find('\n')
            .map_or(text.len(), |n| children.end + n + 1);
        updated.replace_range(row.header.start..end, "");
    } else {
        for range in row.commands.iter().rev() {
            updated.replace_range(range.clone(), "");
        }
        updated.replace_range(row.header.clone(), "");
    }
    env::ensure_dirs();
    match fs::replace_bytes(&path, updated.as_bytes(), false) {
        Ok(()) => refresh(app),
        Err(e) => actions::warn(app, "User menu", &e.to_string()),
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
    let page = menu.user_page.clone();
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
    if let Some(page) = &page {
        if original.as_ref() != Some(&page.source) {
            actions::warn(
                app,
                "User menu",
                "The file changed. Reopen the menu before editing.",
            );
            return;
        }
    }
    if page.is_none() && records(&text).is_empty() {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push_str(eol);
        }
        for item in &app.config.user_menu {
            text.push_str(&serialize(item, eol));
        }
    }
    let scope = page.as_ref().map_or(0..text.len(), |p| p.scope.clone());
    let entries = records_in(&text, scope.clone());
    let item = entries.get(index);
    if item.is_none() && !insert {
        return;
    }
    let at = item.map_or(scope.end..scope.end, |r| {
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
    let path = env::config_dir().join("usermenu.txt");
    let Ok(Some(text)) = current_text(&path) else {
        return;
    };
    let source = std::sync::Arc::new(text);
    let mut scope = 0..source.len();
    for modal in &mut app.modal {
        let Modal::List(menu) = modal else { continue };
        if menu.id != "usermenu" {
            continue;
        }
        let index = menu.cursor;
        let mut refreshed = Page::menu(
            source.clone(),
            scope,
            &menu.title,
            menu.user_page.as_ref().is_some_and(|p| p.nested),
        );
        refreshed.cursor = index.min(refreshed.items.len().saturating_sub(1));
        scope = refreshed
            .user_page
            .as_ref()
            .and_then(|p| p.entries.get(index))
            .and_then(|r| r.children.clone())
            .unwrap_or(0..0);
        *menu = refreshed;
    }
}
