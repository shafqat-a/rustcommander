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
    loaded: bool,
}

impl Row {
    fn child(path: PathBuf, depth: usize) -> Self {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        Self {
            path,
            name,
            depth,
            loaded: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct TreePanel {
    root: PathBuf,
    synced_dir: PathBuf,
    pub rows: Vec<Row>,
    pub cursor: usize,
    pub scroll: usize,
    mounts: Vec<PathBuf>,
}

fn volume_root(dir: &Path, mounts: &[PathBuf]) -> PathBuf {
    mounts
        .iter()
        .filter(|p| dir.starts_with(p))
        .max_by_key(|p| p.components().count())
        .cloned()
        .unwrap_or_else(|| path::root_of(dir))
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
                loaded: false,
            });
        }
        tree
    }
    pub fn current(&self) -> Option<&Row> {
        self.rows.get(self.cursor)
    }
    fn for_dir(dir: &Path, mounts: Vec<PathBuf>) -> Self {
        let root = volume_root(dir, &mounts);
        let mut tree = Self::from_root(&root);
        tree.mounts = mounts;
        tree.synced_dir = dir.to_owned();
        tree.position_on(dir);
        tree.scroll = tree.cursor;
        tree
    }
    fn position_on(&mut self, target: &Path) {
        let Ok(parts) = target.strip_prefix(&self.root) else {
            return;
        };
        let mut dir = self.root.clone();
        self.cursor = 0;
        for part in parts.components() {
            self.expand(self.cursor);
            dir.push(part);
            let Some(i) = self.rows.iter().position(|r| r.path == dir) else {
                break;
            };
            self.cursor = i;
        }
    }
    fn expand(&mut self, i: usize) {
        let Some(row) = self.rows.get_mut(i) else {
            return;
        };
        if row.loaded {
            return;
        }
        row.loaded = true;
        if row.depth != 0 && self.mounts.contains(&row.path) {
            return;
        }
        let depth = row.depth + 1;
        let Ok(paths) = fs::tree_children(&row.path) else {
            return;
        };
        if i < self.cursor {
            self.cursor += paths.len();
        }
        if i < self.scroll {
            self.scroll += paths.len();
        }
        let children = paths.into_iter().map(|path| Row::child(path, depth));
        self.rows.splice(i + 1..i + 1, children);
    }
    fn next(&mut self, i: usize) -> Option<usize> {
        self.expand(i);
        (i + 1 < self.rows.len()).then_some(i + 1)
    }
    fn last_descendant(&mut self, mut i: usize) -> usize {
        loop {
            self.expand(i);
            let depth = self.rows[i].depth;
            let end = self.rows[i + 1..]
                .iter()
                .take_while(|r| r.depth > depth)
                .count()
                + i;
            if end == i {
                return i;
            }
            i = end;
        }
    }
    fn prev(&mut self, i: usize) -> Option<usize> {
        let prev = i.checked_sub(1)?;
        Some(if self.rows[i].path.starts_with(&self.rows[prev].path) {
            prev
        } else {
            self.last_descendant(prev)
        })
    }
    pub fn ensure(&mut self, height: usize) {
        let height = height.max(1);
        self.scroll = self
            .scroll
            .min(self.cursor)
            .max((self.cursor + 1).saturating_sub(height));
        // Keep the current directory visible without enumerating unrelated subtrees
        // before it. Navigation materializes siblings and ancestors on demand.
        for i in self.cursor..self.scroll.saturating_add(height) {
            if i >= self.rows.len() {
                break;
            }
            self.expand(i);
        }
    }
    pub fn move_by(&mut self, delta: isize) {
        for _ in 0..delta.unsigned_abs() {
            let next = if delta > 0 {
                self.next(self.cursor)
            } else {
                self.prev(self.cursor)
            };
            let Some(next) = next else { break };
            self.cursor = next;
        }
    }
    fn refresh(&mut self) {
        let current = self
            .current()
            .map(|r| r.path.clone())
            .unwrap_or_else(|| self.root.clone());
        let synced = self.synced_dir.clone();
        *self = Self::for_dir(&current, std::mem::take(&mut self.mounts));
        self.synced_dir = synced;
    }
    fn peer(&mut self, forward: bool) {
        let Some(depth) = self.current().map(|r| r.depth) else {
            return;
        };
        if depth == 0 {
            return;
        }
        if forward {
            let mut i = self.cursor + 1;
            while i < self.rows.len() {
                let other = self.rows[i].depth;
                if other == depth {
                    self.cursor = i;
                    return;
                }
                if other < depth {
                    self.expand(i);
                }
                i += 1;
            }
        } else {
            let mut i = self.cursor;
            while let Some(prev) = self.prev(i) {
                if self.rows[prev].depth == depth {
                    self.cursor = prev;
                    return;
                }
                i = prev;
            }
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
                if !self.rows.is_empty() {
                    self.cursor = self.last_descendant(0);
                }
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
    let mut tree = TreePanel::for_dir(
        &root,
        app.tree_mount_roots
            .clone()
            .unwrap_or_else(fs::tree_mount_roots),
    );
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
        if tree.root == volume_root(&dir, &tree.mounts) {
            tree.position_on(&dir);
            tree.synced_dir = dir;
        } else {
            *tree = TreePanel::for_dir(&dir, tree.mounts.clone());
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
        let start = self.tree.cursor;
        let matches = |r: &Row| r.name.to_lowercase().starts_with(&needle);
        let n = self.tree.rows.len();
        if n == 0 {
            return;
        }
        let found = (0..n)
            .map(|d| {
                let step = d + usize::from(next);
                if direction > 0 {
                    (start + step) % n
                } else {
                    (start + n - step % n) % n
                }
            })
            .find(|&i| matches(&self.tree.rows[i]));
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
    if !fs::is_dir(&root) {
        return;
    }
    let tree = TreePanel::for_dir(
        &root,
        app.tree_mount_roots
            .clone()
            .unwrap_or_else(fs::tree_mount_roots),
    );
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
