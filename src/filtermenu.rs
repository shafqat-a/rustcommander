//! Ctrl+I edits a draft. Accepting the list publishes its definitions and
//! this panel's flags together; cancelling drops all edits.
use chrono::{DateTime, NaiveDate, Utc};
use std::collections::BTreeMap;
use std::time::{Duration, SystemTime};

use crate::actions::{ask, warn};
use crate::configdb::ConfigDb;
use crate::filefilter::{extension, extension_mask, extension_rule, PanelFilters};
use crate::filefilterparams::{
    attribute, DateType, FileFilterParams, FilterArea, FilterDates, FFF_EXCLUDE, FFF_INCLUDE,
    FFF_STRONG,
};
use crate::keys::{BaseKey, Key};
use crate::state::{App, SideId};
use crate::widgets::{edit_field, Button, Field, Form, Modal, VItem, VMenu};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Apply,
    Add,
    Edit,
    Copy,
    Delete,
    Up,
    Down,
    Set(char),
    ClearAll,
}

pub fn from_key(key: Key) -> Option<Command> {
    use BaseKey::*;
    if key.alt {
        return None;
    }
    Some(match (key.ctrl, key.shift, key.base) {
        (false, false, Enter) => Command::Apply,
        (false, false, Insert | Numpad0) => Command::Add,
        (false, false, F(4)) => Command::Edit,
        (false, false, F(5)) => Command::Copy,
        (false, false, Delete) => Command::Delete,
        (true, false, Up) => Command::Up,
        (true, false, Down) => Command::Down,
        (false, true, Backspace) => Command::ClearAll,
        (false, false, Backspace) => Command::Set('\0'),
        (false, _, Char(c @ ('+' | '-' | 'i' | 'I' | 'x' | 'X' | ' '))) => {
            Command::Set(c.to_ascii_uppercase())
        }
        _ => return None,
    })
}

#[derive(Clone, Debug)]
enum Row {
    User(usize),
    Separator,
    Folders,
    Extension(String),
}

#[derive(Clone, Debug)]
pub struct FilterEditor {
    draft: PanelFilters,
    area: FilterArea,
    masks: Vec<String>,
    rows: Vec<Row>,
    changed: bool,
    editing: Option<FileFilterParams>,
}

impl FilterEditor {
    fn items(&mut self) -> Vec<VItem> {
        self.rows = (0..self.draft.rules.len()).map(Row::User).collect();
        self.rows.extend([Row::Separator, Row::Folders]);
        self.rows
            .extend(self.masks.iter().cloned().map(Row::Extension));
        self.rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let label = match row {
                    Row::User(n) => {
                        let rule = &self.draft.rules[*n];
                        if rule.title.is_empty() {
                            rule.mask.as_str()
                        } else {
                            rule.title.as_str()
                        }
                    }
                    Row::Folders => "Folders",
                    Row::Extension(mask) => mask,
                    Row::Separator => return VItem::sep(),
                };
                let flags = self.rule(row).map_or(0, |r| r.flags(self.area));
                let mark = match (flags & FFF_INCLUDE != 0, flags & FFF_STRONG != 0) {
                    _ if flags == 0 => ' ',
                    (true, true) => 'I',
                    (true, false) => '+',
                    (false, true) => 'X',
                    (false, false) => '-',
                };
                VItem::item(
                    &i.to_string(),
                    &format!("{mark}  {}", label.replace('&', "&&")),
                    "",
                )
            })
            .collect()
    }

    fn rule(&self, row: &Row) -> Option<&FileFilterParams> {
        match row {
            Row::User(n) => self.draft.rules.get(*n),
            Row::Folders => Some(&self.draft.folders),
            Row::Extension(mask) => self
                .draft
                .extensions
                .iter()
                .find(|r| r.mask.trim_matches('"').to_lowercase() == mask.to_lowercase()),
            Row::Separator => None,
        }
    }

    fn set(&mut self, row: &Row, mark: char) {
        let rule = match row {
            Row::User(i) => &mut self.draft.rules[*i],
            Row::Folders => &mut self.draft.folders,
            Row::Extension(mask) => {
                let i =
                    self.draft.extensions.iter().position(|r| {
                        r.mask.trim_matches('"').to_lowercase() == mask.to_lowercase()
                    });
                match i {
                    Some(i) => &mut self.draft.extensions[i],
                    None => {
                        self.draft.extensions.push(extension_rule(mask));
                        self.draft.extensions.last_mut().unwrap()
                    }
                }
            }
            Row::Separator => return,
        };
        let old = rule.flags(self.area);
        let flags = match mark {
            '+' => FFF_INCLUDE,
            '-' => FFF_EXCLUDE,
            'I' => FFF_INCLUDE | FFF_STRONG,
            'X' => FFF_EXCLUDE | FFF_STRONG,
            ' ' if old == 0 => FFF_INCLUDE,
            _ => 0,
        };
        rule.set_flags(self.area, if flags == old { 0 } else { flags });
        self.changed = true;
    }
}

pub fn open(app: &mut App) {
    let files = &app.active_side().files;
    let mut masks = BTreeMap::new();
    for mask in files
        .view
        .iter()
        .map(|&i| &files.entries[i])
        .filter(|e| !e.is_up && !e.info.is_dir)
        .map(|e| extension_mask(extension(&e.info.name)))
        .chain(files.filtered_extensions.iter().map(|s| extension_mask(s)))
        .chain(
            files
                .opt
                .filters
                .extensions
                .iter()
                .filter(|r| r.flags(files.opt.filter_area) != 0)
                .map(|r| r.mask.trim_matches('"').to_string()),
        )
    {
        masks.entry(mask.to_lowercase()).or_insert(mask);
    }
    let mut editor = FilterEditor {
        draft: (*files.opt.filters).clone(),
        area: files.opt.filter_area,
        masks: masks.into_values().collect(),
        rows: vec![],
        changed: false,
        editing: None,
    };
    let mut menu = VMenu::new("panel.filters", "File filters", editor.items());
    menu.filter_editor = Some(Box::new(editor));
    app.modal.push(Modal::List(menu));
}

fn menu(app: &mut App) -> Option<&mut VMenu> {
    match app.modal.last_mut()? {
        Modal::List(m) if m.filter_editor.is_some() => Some(m),
        _ => None,
    }
}

fn redraw(menu: &mut VMenu, cursor: usize) {
    let items = menu.filter_editor.as_mut().unwrap().items();
    menu.replace_items(items);
    menu.cursor = cursor.min(menu.items.len() - 1);
    if menu.items[menu.cursor].separator {
        menu.move_cursor(1);
    }
}

pub fn command(app: &mut App, cmd: Command) {
    let auto_save = app.config.auto_save;
    let Some(menu) = menu(app) else { return };
    let cursor = menu.cursor;
    let editor = menu.filter_editor.as_mut().unwrap();
    let row = editor.rows[cursor].clone();
    match cmd {
        Command::Apply => {
            if !editor.changed {
                app.modal.pop();
                return;
            }
            let mut draft = editor.draft.clone();
            if auto_save {
                if let Err(err) = ConfigDb::open().and_then(|db| draft.save(&db)) {
                    warn(app, "File filters", &err.to_string());
                    return;
                }
            }
            draft.dirty = !auto_save;
            app.config.panel_filters = draft.into();
            app.modal.pop();
            update_panels(app, true);
        }
        Command::Set(mark) => {
            editor.set(&row, mark);
            redraw(menu, cursor);
            menu.move_cursor(1);
        }
        Command::ClearAll => {
            for rule in editor
                .draft
                .rules
                .iter_mut()
                .chain([&mut editor.draft.folders])
                .chain(&mut editor.draft.extensions)
            {
                rule.set_flags(editor.area, 0);
            }
            editor.changed = true;
            redraw(menu, cursor);
        }
        Command::Up | Command::Down => {
            if let Row::User(i) = row {
                let new = if cmd == Command::Up {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(editor.draft.rules.len() - 1)
                };
                editor.draft.rules.swap(i, new);
                editor.changed |= i != new;
                redraw(menu, new);
            }
        }
        Command::Delete => {
            if matches!(row, Row::User(_)) {
                ask(
                    app,
                    "panel.filter.delete",
                    "File filters",
                    vec!["Delete selected filter?".into()],
                    &["&Delete", "&Cancel"],
                    true,
                );
            }
        }
        Command::Add | Command::Copy | Command::Edit => {
            let rule = match (&cmd, &row) {
                (Command::Edit, Row::User(i)) => editor.draft.rules[*i].clone(),
                (Command::Edit, _) => {
                    warn(app, "File filters", "Only user filters can be edited.");
                    return;
                }
                (Command::Copy, _) => {
                    let mut rule = editor
                        .rule(&row)
                        .cloned()
                        .or_else(|| match &row {
                            Row::Extension(mask) => Some(extension_rule(mask)),
                            _ => None,
                        })
                        .unwrap_or_default();
                    rule.title.clear();
                    rule.clear_all_flags();
                    rule
                }
                _ => {
                    let mut rule = FileFilterParams::default();
                    rule.set_attr(true, 0, attribute::DIRECTORY);
                    rule
                }
            };
            let dialog = form(&rule, cmd == Command::Edit);
            editor.editing = Some(rule);
            app.modal.push(Modal::Form(dialog));
        }
    }
}

fn update_panels(app: &mut App, refresh: bool) {
    for id in [SideId::Left, SideId::Right] {
        let filters = app.config.panel_filters.clone();
        let files = &mut app.side_mut(id).files;
        files.opt.filters = filters;
        files.opt.filter_area = if id == SideId::Left {
            FilterArea::PanelLeft
        } else {
            FilterArea::PanelRight
        };
        if refresh {
            files.reload(None);
        } else {
            files.rebuild_view();
        }
        crate::input::ensure_file_visible(app, id);
    }
}

pub fn swap_panels(app: &mut App) {
    let filters = std::sync::Arc::make_mut(&mut app.config.panel_filters);
    if filters.is_enabled_on_panel(FilterArea::PanelLeft)
        || filters.is_enabled_on_panel(FilterArea::PanelRight)
    {
        filters.swap_panels();
        filters.dirty = true;
    }
    update_panels(app, false);
}

pub fn delete(app: &mut App) {
    let Some(menu) = menu(app) else { return };
    let cursor = menu.cursor;
    let editor = menu.filter_editor.as_mut().unwrap();
    if let Row::User(i) = editor.rows[cursor] {
        editor.draft.rules.remove(i);
        editor.changed = true;
        redraw(menu, cursor);
    }
}

fn combo(label: &str, value: i64, items: &[&str]) -> Field {
    Field::Combo {
        label: label.into(),
        value,
        items: items
            .iter()
            .enumerate()
            .map(|(i, s)| (i as i64, (*s).into()))
            .collect(),
    }
}

fn date_text(t: Option<SystemTime>) -> String {
    t.map(|v| DateTime::<Utc>::from(v).to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true))
        .unwrap_or_default()
}
fn duration_text(d: Option<Duration>) -> String {
    d.filter(|v| !v.is_zero()).map_or_else(String::new, |v| {
        format!("{}.{:09}s", v.as_secs(), v.subsec_nanos())
    })
}

fn form(r: &FileFilterParams, edit: bool) -> Form {
    let (relative, after, before) = match r.dates {
        FilterDates::Relative { after, before } => {
            (true, duration_text(after), duration_text(before))
        }
        FilterDates::Absolute { after, before } => (false, date_text(after), date_text(before)),
    };
    let check = |label: &str, value| Field::Check {
        label: label.into(),
        value,
        disabled: false,
    };
    let folder = if r.attr_used && r.attr_set & attribute::DIRECTORY != 0 {
        2
    } else if r.attr_used && r.attr_clear & attribute::DIRECTORY != 0 {
        1
    } else {
        0
    };
    Form {
        id: if edit {
            "panel.filter.edit"
        } else {
            "panel.filter.new"
        }
        .into(),
        title: "Edit file filter".into(),
        warn: false,
        width: 76,
        fields: vec![
            Field::Label("Name".into()),
            edit_field(&r.title),
            check("Match file mask", r.mask_used),
            edit_field(&r.mask),
            combo(
                "Entries",
                folder,
                &["Files and folders", "Files only", "Folders only"],
            ),
            check("Match size (minimum, maximum)", r.size_used),
            edit_field(&r.size_above),
            edit_field(&r.size_below),
            check("Match date (after, before)", r.date_used),
            combo(
                "Timestamp",
                r.date_type as i64,
                &["Modified", "Created", "Accessed", "Changed"],
            ),
            combo(
                "Bounds",
                i64::from(relative),
                &["UTC date or RFC3339", "Age (d/h/m/s)"],
            ),
            edit_field(after),
            edit_field(before),
            check(
                "Other attributes (required / excluded, hex)",
                r.attr_used && (r.attr_set | r.attr_clear) & !attribute::DIRECTORY != 0,
            ),
            edit_field(format!("{:X}", r.attr_set & !attribute::DIRECTORY)),
            edit_field(format!("{:X}", r.attr_clear & !attribute::DIRECTORY)),
            check("Match multiple hard links", r.hard_links_used),
        ],
        buttons: vec![
            Button {
                label: "&OK".into(),
            },
            Button {
                label: "&Cancel".into(),
            },
        ],
        focus: 0,
        button: 0,
    }
}

fn parse_date(s: &str) -> Result<Option<SystemTime>, String> {
    if s.trim().is_empty() {
        return Ok(None);
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(s.trim()) {
        return Ok(Some(dt.into()));
    }
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|v| Some(v.and_utc().into()))
        .ok_or_else(|| "Use YYYY-MM-DD or an RFC3339 timestamp.".into())
}
fn parse_age(s: &str) -> Result<Option<Duration>, String> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    let (digits, scale) = match s.as_bytes().last() {
        Some(b'd') => (&s[..s.len() - 1], 86400),
        Some(b'h') => (&s[..s.len() - 1], 3600),
        Some(b'm') => (&s[..s.len() - 1], 60),
        Some(b's') => (&s[..s.len() - 1], 1),
        _ => (s, 1),
    };
    let (whole, frac) = digits.split_once('.').unwrap_or((digits, ""));
    if frac.len() > 9 || !frac.bytes().all(|c| c.is_ascii_digit()) {
        return Err("Invalid age.".into());
    }
    let secs = whole
        .parse::<u64>()
        .ok()
        .and_then(|v| v.checked_mul(scale))
        .ok_or("Invalid age.")?;
    let nanos = format!("{frac:0<9}")
        .parse::<u64>()
        .map_err(|_| "Invalid age.")?
        * scale;
    Duration::from_secs(secs)
        .checked_add(Duration::from_nanos(nanos))
        .map(Some)
        .ok_or_else(|| "Age is too large.".into())
}

fn set_conditions(
    groups: &crate::filemasks::MaskGroups,
    rule: &mut FileFilterParams,
    texts: &[String],
    checks: &[bool],
    combos: &[i64],
) -> Result<(), String> {
    let get = |i: usize| texts.get(i).map(String::as_str).unwrap_or("");
    let mask = get(1);
    if checks[0]
        && (!crate::filelist::valid_selection_mask(mask)
            || !crate::filemasks::FileMasks::new().set_with_groups(mask, groups))
    {
        return Err("Enter a valid file mask.".into());
    }
    if checks[1]
        && [get(2), get(3)]
            .iter()
            .any(|s| !s.is_empty() && !crate::filefilterparams::valid_size(s))
    {
        return Err(
            "Invalid size. Use a number with an optional B, K, M, G, T, P or E suffix.".into(),
        );
    }
    let dates = if combos[2] == 1 {
        parse_age(get(4)).and_then(|after| {
            parse_age(get(5)).map(|before| FilterDates::Relative { after, before })
        })
    } else {
        parse_date(get(4)).and_then(|after| {
            parse_date(get(5)).map(|before| FilterDates::Absolute { after, before })
        })
    };
    let dates = if checks[2] {
        dates?
    } else {
        dates.unwrap_or(rule.dates)
    };
    rule.title = get(0).into();
    rule.mask_used = checks[0];
    rule.mask = mask.to_owned();
    rule.compile_mask(groups);
    rule.set_size(checks[1], get(2), get(3));
    let kind = match combos[1] {
        1 => DateType::Created,
        2 => DateType::Opened,
        3 => DateType::Changed,
        _ => DateType::Modified,
    };
    rule.set_date(checks[2], kind, dates);
    let bits = |s: &str| -> Result<u32, String> {
        if !checks[3] || s.trim().is_empty() {
            return Ok(0);
        }
        u32::from_str_radix(s.trim().trim_start_matches("0x"), 16)
            .map(|v| v & !attribute::DIRECTORY)
            .map_err(|_| "Use hexadecimal attribute flags.".into())
    };
    let mut set = bits(get(6))?;
    let mut clear = bits(get(7))?;
    if combos[0] == 1 {
        clear |= attribute::DIRECTORY;
    } else if combos[0] == 2 {
        set |= attribute::DIRECTORY;
    }
    rule.set_attr(checks[3] || combos[0] != 0, set, clear);
    rule.set_hard_links(checks[4], rule.hard_links_above, rule.hard_links_below);
    Ok(())
}

pub(crate) fn validation_error(groups: &crate::filemasks::MaskGroups, done: &crate::widgets::Done) -> Option<String> {
    if let crate::widgets::Done::Form {
        id,
        texts,
        checks,
        combos,
        button: 0,
    } = done
    {
        if id == "panel.filter.new" || id == "panel.filter.edit" {
            return set_conditions(groups, &mut FileFilterParams::default(), texts, checks, combos).err();
        }
    }
    None
}

pub fn submit(app: &mut App, id: &str, texts: &[String], checks: &[bool], combos: &[i64]) {
    let groups = app.config.mask_groups.clone();
    let Some(menu) = menu(app) else { return };
    let cursor = menu.cursor;
    let editor = menu.filter_editor.as_mut().unwrap();
    let edit = id == "panel.filter.edit";
    let Some(mut rule) = editor.editing.take() else {
        return;
    };
    if let Err(error) = set_conditions(&groups, &mut rule, texts, checks, combos) {
        warn(app, "File filters", &error);
        return;
    }
    let at = cursor.min(editor.draft.rules.len());
    if edit {
        editor.draft.rules[at] = rule;
    } else {
        editor.draft.rules.insert(at, rule);
    }
    editor.changed = true;
    redraw(menu, at);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::on_input;
    use crate::keys::Input;
    use crate::platform::{env, fs};
    use std::path::PathBuf;
    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            let dir = env::temp_dir().join(format!(
                "rc-c8-menu-{}",
                SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            fs::remove_tree(&self.0).unwrap();
        }
    }
    fn key(app: &mut App, base: BaseKey) {
        on_input(app, Input::Key(Key::plain(base)));
    }
    fn ctrl_i(app: &mut App) {
        on_input(
            app,
            Input::Key(Key {
                base: BaseKey::Char('i'),
                ctrl: true,
                alt: false,
                shift: false,
            }),
        );
    }
    fn entries(app: &App, id: SideId) -> Vec<String> {
        let l = &app.side(id).files;
        l.view
            .iter()
            .map(|&i| l.entries[i].info.name.clone())
            .collect()
    }

    #[test]
    fn edit_filters_ctrl_i_opens_list_and_cancel_preserves_rows() {
        let dir = Scratch::new();
        let mut app = App::fresh(dir.0.clone(), dir.0.clone());
        let before = app.left.files.view.clone();
        ctrl_i(&mut app);
        assert!(matches!(app.modal.last(),Some(Modal::List(menu)) if menu.id=="panel.filters"));
        key(&mut app, BaseKey::Esc);
        assert!(app.modal.is_empty());
        assert_eq!(app.left.files.view, before);
    }

    #[test]
    fn edit_filters_add_edit_delete_and_cancel_via_input() {
        use BaseKey::*;
        let dir = Scratch::new();
        for name in ["a.log", "z.txt"] {
            fs::write_bytes(&dir.0.join(name), b"x").unwrap();
        }
        let mut app = App::fresh(dir.0.clone(), dir.0.clone());
        ctrl_i(&mut app);
        key(&mut app, Insert);
        on_input(&mut app, Input::Paste("Logs".into()));
        key(&mut app, Tab);
        key(&mut app, Tab);
        on_input(&mut app, Input::Paste(".log".into()));
        key(&mut app, Enter);
        key(&mut app, Char('+'));
        key(&mut app, Enter);
        assert_eq!(entries(&app, SideId::Left), ["..", "a.log"]);
        assert_eq!(entries(&app, SideId::Right), ["..", "a.log", "z.txt"]);
        assert!(app.left.files.filtered_extensions.contains(".txt"));
        ctrl_i(&mut app);
        key(&mut app, F(4));
        key(&mut app, Tab);
        key(&mut app, Tab);
        for _ in 0..3 {
            key(&mut app, Backspace);
        }
        on_input(&mut app, Input::Paste("txt".into()));
        key(&mut app, Enter);
        key(&mut app, Esc);
        assert_eq!(entries(&app, SideId::Left), ["..", "a.log"]);
        ctrl_i(&mut app);
        key(&mut app, F(4));
        key(&mut app, Tab);
        key(&mut app, Tab);
        for _ in 0..3 {
            key(&mut app, Backspace);
        }
        on_input(&mut app, Input::Paste("txt".into()));
        key(&mut app, Enter);
        fs::write_bytes(&dir.0.join("new.txt"), b"live refresh").unwrap();
        key(&mut app, Enter);
        assert_eq!(entries(&app, SideId::Left), ["..", "new.txt", "z.txt"]);
        ctrl_i(&mut app);
        key(&mut app, Delete);
        key(&mut app, Enter);
        key(&mut app, Enter);
        assert_eq!(
            entries(&app, SideId::Left),
            ["..", "a.log", "new.txt", "z.txt"]
        );
    }

    #[test]
    fn file_filter_config_bad_size_retains_form_and_disabled_fields_are_ignored() {
        use BaseKey::*;
        let dir = Scratch::new();
        let mut app = App::fresh(dir.0.clone(), dir.0.clone());
        ctrl_i(&mut app);
        key(&mut app, Insert);
        let Some(Modal::Form(f)) = app.modal.last_mut() else {
            panic!("no edit form")
        };
        if let Field::Check { value, .. } = &mut f.fields[5] {
            *value = true;
        }
        f.fields[6] = edit_field("3ZZ");
        f.fields[11] = edit_field("invalid disabled date");
        key(&mut app, Enter);
        assert!(matches!(app.modal.last(), Some(Modal::Ask(_))));
        key(&mut app, Enter);
        let Some(Modal::Form(f)) = app.modal.last_mut() else {
            panic!("form discarded")
        };
        assert_eq!(f.edits()[2], "3ZZ");
        if let Field::Check { value, .. } = &mut f.fields[5] {
            *value = false;
        }
        key(&mut app, Enter);
        assert!(matches!(app.modal.last(), Some(Modal::List(_))));
        key(&mut app, Enter);
        assert_eq!(app.config.panel_filters.rules.len(), 1);
        assert!(!app.config.panel_filters.rules[0].size_used);
    }
}
