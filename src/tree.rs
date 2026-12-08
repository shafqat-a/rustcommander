//! Directory trees shared by the normal panel and the modal folder picker.

use crate::filelist::Place;
use crate::keys::{BaseKey, Key};
use crate::platform::{fs, path};
use crate::state::{App, PanelView, SideId};
use crate::widgets::{Field, Modal};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Row {
    pub path: PathBuf,
    pub name: String,
    pub depth: usize,
}

#[derive(Clone, Debug, Default)]
pub struct TreePanel {
    root: PathBuf,
    synced_dir: PathBuf,
    pub rows: Vec<Row>,
    pub cursor: usize,
    pub scroll: usize,
    // Children of all rows before this index have been inserted in preorder.
    scanned: usize,
}

impl TreePanel {
    pub fn from_root(root: &Path) -> Self {
        let mut tree = Self {
            root: root.to_owned(),
            synced_dir: root.to_owned(),
            ..Default::default()
        };
        if fs::is_dir(root) {
            tree.rows.push(Row {
                path: root.to_owned(),
                name: path::display(root),
                depth: 0,
            });
        }
        tree
    }
    pub fn current(&self) -> Option<&Row> {
        self.rows.get(self.cursor)
    }
    fn scan_next(&mut self) -> bool {
        let Some(row) = self.rows.get(self.scanned) else {
            return false;
        };
        let depth = row.depth + 1;
        let mut children = Vec::new();
        if let Ok(items) = fs::read_directory(&row.path) {
            children.extend(
                items
                    .into_iter()
                    .filter(|f| f.is_dir && !f.is_symlink)
                    .map(|f| Row {
                        path: f.path,
                        name: f.name,
                        depth,
                    }),
            );
            children.sort_by_cached_key(|r| (r.name.to_lowercase(), r.name.clone()));
        }
        self.scanned += 1;
        self.rows.splice(self.scanned..self.scanned, children);
        true
    }
    fn scan_to(&mut self, end: usize) {
        while self.scanned < end && self.scan_next() {}
    }
    pub fn ensure(&mut self, height: usize) {
        let height = height.max(1);
        self.scroll = self
            .scroll
            .min(self.cursor)
            .max((self.cursor + 1).saturating_sub(height));
        self.scan_to(self.scroll.saturating_add(height));
    }
    pub fn move_by(&mut self, delta: isize) {
        let pos = self.cursor.saturating_add_signed(delta);
        self.scan_to(pos);
        self.cursor = pos.min(self.rows.len().saturating_sub(1));
    }
    fn refresh(&mut self) {
        let current = self.current().map(|r| r.path.clone());
        let old_cursor = self.cursor;
        let synced_dir = self.synced_dir.clone();
        *self = Self::from_root(&self.root);
        self.synced_dir = synced_dir;
        if let Some(current) = current {
            // Current and all ancestors lie in the old cursor's prefix unless the
            // directory changed. Stop after passing its branch, including stale paths.
            let mut best = 0;
            while let Some(row) = self.rows.get(self.scanned) {
                if current.starts_with(&row.path) {
                    best = self.scanned;
                    if row.path == current {
                        break;
                    }
                } else if !row.path.starts_with(&self.rows[best].path) {
                    break;
                }
                self.scan_next();
                if self.scanned > old_cursor && !fs::is_dir(&current) {
                    break;
                }
            }
            self.cursor = best;
        }
    }
    fn peer(&mut self, forward: bool) {
        let Some(depth) = self.current().map(|r| r.depth) else {
            return;
        };
        if depth == 0 {
            return;
        }
        if forward {
            let mut pos = self.cursor + 1;
            loop {
                self.scan_to(pos);
                let Some(row) = self.rows.get(pos) else { break };
                if row.depth == depth {
                    self.cursor = pos;
                    break;
                }
                pos += 1;
            }
        } else if let Some(pos) = self.rows[..self.cursor]
            .iter()
            .rposition(|r| r.depth == depth)
        {
            self.cursor = pos;
        }
    }
    fn navigate(&mut self, key: Key, height: usize) -> bool {
        use BaseKey::*;
        match (key.ctrl, key.alt, key.shift, key.base) {
            (true, false, false, Char('r' | 'R')) => self.refresh(),
            (false, false, false, Up) => self.move_by(-1),
            (false, false, false, Down) => self.move_by(1),
            (false, false, false, PageUp) => self.move_by(-(height as isize)),
            (false, false, false, PageDown) => self.move_by(height as isize),
            (false, false, false, Home) => self.cursor = 0,
            (false, false, false, End) => {
                while self.scan_next() {}
                self.cursor = self.rows.len().saturating_sub(1);
            }
            (false, false, false, Char('+' | '-')) => self.peer(key.base == Char('+')),
            _ => return false,
        }
        self.ensure(height);
        true
    }
    fn chosen(&mut self, height: usize) -> Option<PathBuf> {
        let path = self.current()?.path.clone();
        if fs::is_dir(&path) {
            Some(path)
        } else {
            self.refresh();
            self.ensure(height);
            None
        }
    }
}

fn panel_dir(app: &App, side: SideId) -> Option<PathBuf> {
    match &app.side(side).files.place {
        Place::Dir(p) => Some(p.clone()),
        _ => None,
    }
}

pub(crate) fn open_panel(app: &mut App, side: SideId) {
    if app.config.tree.turn_off_completely {
        return;
    }
    let Some(root) = panel_dir(app, side.other()) else {
        return;
    };
    let mut tree = TreePanel::from_root(&root);
    if tree.rows.is_empty() {
        return;
    }
    tree.ensure(app.rows as usize);
    let panel = app.side_mut(side);
    panel.tree = tree;
    panel.view = PanelView::Tree;
}

pub(crate) fn sync_panels(app: &mut App) {
    for side in [SideId::Left, SideId::Right] {
        if app.side(side).view != PanelView::Tree {
            continue;
        }
        let Place::Dir(dir) = &app.side(side.other()).files.place else {
            app.side_mut(side).tree = TreePanel::default();
            continue;
        };
        if &app.side(side).tree.synced_dir == dir {
            continue;
        }
        let dir = dir.clone();
        let height = app.rows as usize;
        let tree = &mut app.side_mut(side).tree;
        if let Some(pos) = tree.rows.iter().position(|row| row.path == dir) {
            tree.cursor = pos;
            tree.synced_dir = dir;
        } else {
            *tree = TreePanel::from_root(&dir);
        }
        tree.ensure(height);
    }
}

fn activate(app: &mut App, height: usize) {
    let other = app.active.other();
    if app.side(other).view != PanelView::Files || panel_dir(app, other).is_none() {
        return;
    }
    if let Some(path) = app.active_side_mut().tree.chosen(height) {
        crate::actions::open_on_side(app, other, path);
    }
}

pub(crate) fn panel_key(app: &mut App, key: Key, height: usize) -> bool {
    if app.active_side().view != PanelView::Tree || !app.active_side().visible {
        return false;
    }
    if key.ctrl && !key.alt {
        match (key.shift, key.base) {
            (true, BaseKey::Char(c @ '0'..='9')) => {
                if let Some(path) = app.active_side().tree.current().map(|r| r.path.clone()) {
                    app.config.shortcuts.resize(10, None);
                    app.config.shortcuts[(c as u8 - b'0') as usize] = Some(path);
                }
                return true;
            }
            (false, BaseKey::Enter | BaseKey::Char('f' | 'F')) => {
                if let Some(row) = app.active_side().tree.current() {
                    let name = path::display(&row.path);
                    let text = if app.config.quote_names {
                        path::quote_if_needed(&name)
                    } else {
                        name
                    };
                    crate::input::insert_command_text(app, &format!("{text} "));
                }
                return true;
            }
            (false, BaseKey::Char('\\')) => {
                app.active_side_mut().tree.cursor = 0;
                app.active_side_mut().tree.ensure(height);
                activate(app, height);
                return true;
            }
            _ => {}
        }
    }
    if key == Key::plain(BaseKey::Enter) {
        if !app.cmdline.is_empty() {
            return false;
        }
        activate(app, height);
        return true;
    }
    let before = app.active_side().tree.cursor;
    if !app.active_side_mut().tree.navigate(key, height) {
        return false;
    }
    if before != app.active_side().tree.cursor
        && app.config.tree.auto_change_folder
        && app.cmdline.is_empty()
    {
        activate(app, height);
    }
    true
}

pub(crate) fn scroll_panel(app: &mut App, delta: isize, height: usize) {
    let tree = &mut app.active_side_mut().tree;
    let before = tree.cursor;
    tree.move_by(delta);
    tree.ensure(height);
    if tree.cursor != before && app.config.tree.auto_change_folder && app.cmdline.is_empty() {
        activate(app, height);
    }
}
pub(crate) fn click_panel(app: &mut App, row: usize, height: usize) {
    let tree = &mut app.active_side_mut().tree;
    tree.ensure(height);
    let index = tree.scroll + row;
    if index < tree.rows.len() {
        let moved = tree.cursor != index;
        tree.cursor = index;
        if moved && app.config.tree.auto_change_folder && app.cmdline.is_empty() {
            activate(app, height);
        }
    }
}

#[derive(Clone, Debug)]
pub struct FolderPicker {
    pub tree: TreePanel,
    pub fullscreen: bool,
    pub search: String,
}

impl FolderPicker {
    pub fn rect(&self, area: ratatui::layout::Rect) -> ratatui::layout::Rect {
        if self.fullscreen {
            area
        } else {
            crate::interf::center(
                area,
                area.width.saturating_sub(8).max(1),
                area.height.saturating_sub(4).max(1),
            )
        }
    }
    pub fn height(&self, app_rows: u16) -> usize {
        (app_rows.saturating_sub(if self.fullscreen { 3 } else { 7 }) as usize).max(1)
    }
    fn search(&mut self, text: String, direction: isize, next: bool) {
        if text.is_empty() {
            self.search = text;
            return;
        }
        let needle = text.to_lowercase();
        // Scan forward on demand until a match. Reverse wrap needs the last row.
        let start = self.tree.cursor;
        let matches = |row: &Row| row.name.to_lowercase().starts_with(&needle);
        let found = if direction > 0 {
            let mut i = start + usize::from(next);
            loop {
                self.tree.scan_to(i);
                match self.tree.rows.get(i) {
                    Some(row) if matches(row) => break Some(i),
                    Some(_) => i += 1,
                    None => {
                        break self.tree.rows[..start.min(self.tree.rows.len())]
                            .iter()
                            .position(matches)
                    }
                }
            }
        } else {
            self.tree.rows[..start]
                .iter()
                .rposition(matches)
                .or_else(|| {
                    while self.tree.scan_next() {}
                    self.tree.rows[start..]
                        .iter()
                        .rposition(matches)
                        .map(|i| start + i)
                })
        };
        if let Some(i) = found {
            self.tree.cursor = i;
            self.search = text;
        }
    }
}

pub(crate) fn picker_mouse(app: &mut App, mouse: crate::keys::Mouse) -> bool {
    use crate::keys::{MouseButton, MouseKind};
    let Some(Modal::Folder(picker)) = app.modal.last_mut() else {
        return false;
    };
    let rect = picker.rect(ratatui::layout::Rect::new(0, 0, app.cols, app.rows));
    let height = picker.height(app.rows);
    if mouse.x <= rect.x
        || mouse.x >= rect.right().saturating_sub(1)
        || mouse.y <= rect.y
        || mouse.y >= rect.bottom().saturating_sub(2)
    {
        return true;
    }
    match mouse.kind {
        MouseKind::Down(MouseButton::Left) => {
            let index = picker.tree.scroll + (mouse.y - rect.y - 1) as usize;
            if index < picker.tree.rows.len() {
                picker.tree.cursor = index;
                picker.search.clear();
            }
        }
        MouseKind::ScrollDown | MouseKind::ScrollUp => {
            picker.tree.move_by(if mouse.kind == MouseKind::ScrollDown {
                3
            } else {
                -3
            });
            picker.tree.ensure(height);
            picker.search.clear();
        }
        _ => {}
    }
    true
}

pub(crate) enum PickerRoot {
    Active,
    Passive,
    Free(PathBuf),
}

pub(crate) fn open_picker(app: &mut App, mode: PickerRoot) {
    if app.config.tree.turn_off_completely {
        return;
    }
    let root = match mode {
        PickerRoot::Active => panel_dir(app, app.active),
        PickerRoot::Passive => panel_dir(
            app,
            if app.side(app.active.other()).visible {
                app.active.other()
            } else {
                app.active
            },
        ),
        PickerRoot::Free(path) => Some(path),
    };
    let Some(root) = root else {
        return;
    };
    let tree = TreePanel::from_root(&root);
    if tree.rows.is_empty() {
        return;
    }
    let mut picker = FolderPicker {
        tree,
        fullscreen: false,
        search: String::new(),
    };
    picker.tree.ensure(picker.height(app.rows));
    app.modal.push(Modal::Folder(picker));
}

pub(crate) fn modal_key(app: &mut App, key: Key) -> bool {
    if matches!(app.modal.last(),Some(Modal::Form(f)) if f.id=="copy"||f.id=="move")
        && key.base == BaseKey::F(10)
        && !key.ctrl
    {
        let mode = if key.shift {
            let Some(Modal::Form(form)) = app.modal.last() else {
                return false;
            };
            let text = form.edits().into_iter().next().unwrap_or_default();
            let Some(base) = panel_dir(app, app.active) else {
                return true;
            };
            if text.trim().is_empty() {
                return true;
            }
            PickerRoot::Free(path::parse_user(&base, &text))
        } else if key.alt {
            PickerRoot::Passive
        } else {
            PickerRoot::Active
        };
        open_picker(app, mode);
        return true;
    }
    let Some(Modal::Folder(picker)) = app.modal.last_mut() else {
        return false;
    };
    use BaseKey::*;
    let height = picker.height(app.rows);
    match (key.ctrl, key.alt, key.shift, key.base) {
        (false, false, false, Esc | F(10)) => {
            app.modal.pop();
        }
        (false, false, false, Enter) => {
            if let Some(path) = picker.tree.chosen(height) {
                app.modal.pop();
                if let Some(Modal::Form(f)) = app.modal.last_mut() {
                    if let Some(field) = f
                        .fields
                        .iter_mut()
                        .find(|f| matches!(f, Field::Edit { .. }))
                    {
                        *field = crate::widgets::edit_field(format!(
                            "{}{sep}",
                            path::display(&path).trim_end_matches(std::path::MAIN_SEPARATOR),
                            sep = std::path::MAIN_SEPARATOR
                        ));
                    }
                } else {
                    crate::actions::open_on_side(app, app.active, path);
                }
            }
        }
        (false, false, false, F(5)) => {
            picker.fullscreen = !picker.fullscreen;
            picker.tree.ensure(picker.height(app.rows));
        }
        (false, false, false, F(2)) => {
            picker.tree.refresh();
            picker.tree.ensure(height);
        }
        (true, false, reverse, Enter) => {
            picker.search(picker.search.clone(), if reverse { -1 } else { 1 }, true);
            picker.tree.ensure(height);
        }
        _ if picker.tree.navigate(key, height) => picker.search.clear(),
        (false, _, _, Char(c)) => {
            let mut text = picker.search.clone();
            text.push(c);
            picker.search(text, 1, false);
            picker.tree.ensure(height);
        }
        (false, false, false, Backspace) => {
            picker.search.pop();
        }
        _ => {}
    }
    true
}

#[cfg(test)]
mod tests;
