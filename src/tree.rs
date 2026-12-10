//! Directory trees shared by the normal panel and the modal folder picker.

mod cache;
mod change;
pub(crate) use change::{directory_created, record, Change, Writes};
mod scan;
use crate::filelist::Place;
use crate::keys::{BaseKey, Key, Mouse, MouseButton, MouseKind};
use crate::platform::{fs, path};
use crate::state::{App, PanelView, SideId};
use crate::widgets::Modal;
use std::path::{Path, PathBuf};
use std::sync::Arc;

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

#[derive(Clone, Debug)]
struct Click {
    time: std::time::Instant,
    at: (u16, u16),
    path: PathBuf,
    released: bool,
}

#[derive(Clone, Debug, Default)]
pub struct TreePanel {
    root: PathBuf,
    free_picker: bool,
    synced_dir: PathBuf,
    pub(crate) work_dir: PathBuf,
    pub(crate) command_dir_override: Option<PathBuf>,
    // The user may navigate while a missed SetCurDir is retrying against the cache.
    retry_on_load: Option<(Option<PathBuf>, PathBuf)>,
    missing_branches: std::collections::VecDeque<PathBuf>,
    pub rows: Arc<Vec<Row>>,
    pub cursor: usize,
    pub scroll: usize,
    mounts: Vec<PathBuf>,
    cache: Option<cache::Cache>,
    min_count: usize,
    work: scan::Work,
    indexed: bool,
    last_click: Option<Click>,
    held_arrow: Option<(isize, std::time::Instant)>,
    pending_changes: Vec<Change>,
    persist_scan: bool,
    pub notice: Option<String>,
}

pub(crate) fn volume_root(dir: &Path, mounts: &[PathBuf]) -> PathBuf {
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
            work_dir: root.to_owned(),
            ..Default::default()
        };
        if fs::is_dir(root) {
            Arc::make_mut(&mut tree.rows).push(Row {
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
    pub(crate) fn current_dir(&self) -> Option<&Path> {
        self.current()
            .map(|row| row.path.as_path())
            .or_else(|| (self.free_picker && self.rows.is_empty()).then_some(self.root.as_path()))
    }
    fn for_dir(dir: &Path, mounts: Vec<PathBuf>) -> Self {
        let root = volume_root(dir, &mounts);
        let mut tree = Self::from_root(&root);
        tree.mounts = mounts;
        tree.synced_dir = dir.to_owned();
        tree.position_on(dir);
        tree
    }
    fn position_on(&mut self, target: &Path) -> bool {
        let Ok(parts) = target.strip_prefix(&self.root) else {
            return false;
        };
        if self.rows.is_empty() {
            return false;
        }
        let mut dir = self.root.clone();
        let mut index = 0;
        for part in parts.components() {
            self.expand(index);
            dir.push(part);
            let Some(i) = self.rows.iter().position(|r| r.path == dir) else {
                return false;
            };
            index = i;
        }
        self.cursor = index;
        self.work_dir = self.rows[index].path.clone();
        true
    }
    fn sync_file_directory(&mut self, dir: &Path, height: usize) -> bool {
        if self.rows.is_empty() {
            self.rows = Self::from_root(&self.root).rows;
        }
        let mut found = self.position_on(dir);
        if !found && fs::tree_directory_is_current(&self.root, dir) {
            self.apply_change(&Change::Created(dir.to_owned()));
            found = self.position_on(dir);
            if found && !self.missing_branches.iter().any(|path| path == dir) {
                self.missing_branches.push_back(dir.to_owned());
            }
        }
        if found {
            self.center_cursor(height);
        }
        found
    }
    fn center_cursor(&mut self, height: usize) {
        self.scroll = self.cursor.saturating_sub(height.div_ceil(2));
        self.ensure(height);
    }
    fn expand(&mut self, i: usize) {
        if self.rows.get(i).is_none_or(|row| row.loaded) {
            return;
        }
        let rows = Arc::make_mut(&mut self.rows);
        let row = &mut rows[i];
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
        rows.splice(i + 1..i + 1, children);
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
        self.cursor = self.cursor.min(self.rows.len().saturating_sub(1));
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
        self.scroll = self.scroll.min(self.rows.len().saturating_sub(height));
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
    fn scroll_by(&mut self, delta: isize) {
        self.move_by(delta);
        self.scroll = self.scroll.saturating_add_signed(delta);
    }
    fn refresh(&mut self) {
        let current = self
            .current()
            .map(|r| r.path.clone())
            .unwrap_or_else(|| self.root.clone());
        let synced = self.synced_dir.clone();
        let cache = self.cache.take();
        let min_count = self.min_count;
        let free_picker = self.free_picker;
        *self = Self::for_dir(&current, std::mem::take(&mut self.mounts));
        self.synced_dir = synced;
        self.free_picker = free_picker;
        self.cache = cache;
        self.min_count = min_count;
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
    fn load_cache(&mut self, profile: Option<PathBuf>, min_count: i64) {
        let cache = cache::Cache::new(&self.root, profile);
        self.work.0 = Some(scan::Task::load(cache.clone(), self.mounts.clone()));
        self.cache = Some(cache);
        self.min_count = usize::try_from(min_count).unwrap_or(usize::MAX);
    }

    fn start_scan(&mut self, persist: bool) {
        if self.rows.is_empty() {
            return;
        }
        self.pending_changes.clear();
        self.persist_scan = persist;
        self.notice = None;
        self.work.0 = Some(scan::Task::scan(self.root.clone(), self.mounts.clone()));
    }

    fn scanning(&self) -> bool {
        self.work
            .0
            .as_ref()
            .is_some_and(|w| matches!(w.kind, scan::Kind::Scan | scan::Kind::Branch))
    }
    pub fn status(&self) -> Option<String> {
        if let Some(w) = self
            .work
            .0
            .as_ref()
            .filter(|w| matches!(w.kind, scan::Kind::Scan | scan::Kind::Branch))
        {
            return Some(format!(
                "Reading tree: {} folders (Esc to cancel)",
                w.count()
            ));
        }
        self.notice.clone()
    }
    fn cancel_scan(&mut self, modal: bool) -> bool {
        if !self.scanning() {
            return false;
        }
        if modal {
            self.work.0 = None;
        } else if let Some(task) = &self.work.0 {
            task.cancel();
        }
        true
    }
    fn has_work(&self) -> bool {
        self.work.0.is_some() || !self.missing_branches.is_empty()
    }
    fn poll(&mut self, height: usize) {
        if self.work.0.is_none() {
            if let Some(dir) = self.missing_branches.pop_front() {
                self.work.0 = Some(scan::Task::discover(
                    self.root.clone(),
                    dir,
                    self.mounts.clone(),
                    self.cache.clone(),
                ));
            }
        }
        let Some(task) = &self.work.0 else { return };
        let Some(result) = task.poll() else { return };
        let cancelled = task.cancelled();
        self.work.0 = None;
        let from_scan = matches!(result, scan::Result::Index(_));
        let retry = self.retry_on_load.take().filter(|(before, _)| {
            matches!(result, scan::Result::Cache(Some(_)))
                && before.as_deref() == self.current_dir()
        });
        let pending = std::mem::take(&mut self.pending_changes);
        let mut full_index = !cancelled;
        let mut rows = match result {
            scan::Result::Branch { rows, cache } => {
                let current = self.current_dir();
                if let Some(cached) =
                    cache.filter(|cached| cached.iter().any(|r| Some(r.path.as_path()) == current))
                {
                    cached
                } else {
                    let mut listing = self.rows.as_ref().clone();
                    change::merge_branch(&self.root, &mut listing, &rows);
                    full_index = self.indexed;
                    listing
                }
            }
            scan::Result::Cache(Some(rows)) | scan::Result::Index(rows) => rows,
            scan::Result::Cache(None) | scan::Result::Saved => return,
            scan::Result::Error(error) => {
                self.notice = Some(error);
                return;
            }
        };
        for change in pending {
            change.apply(&self.root, &mut rows, !cancelled);
        }
        if rows.is_empty() {
            return;
        }
        let current = self.current().map(|r| r.path.clone());
        let index = current
            .as_ref()
            .and_then(|p| rows.iter().position(|r| r.path == *p));
        let retry_index =
            retry.and_then(|(_, requested)| rows.iter().position(|r| r.path == requested));
        if !from_scan && index.is_none() && retry_index.is_none() {
            return;
        }
        let cursor_row = self.cursor.saturating_sub(self.scroll);
        self.rows = Arc::new(rows);
        self.cursor = index.unwrap_or_else(|| self.cursor.min(self.rows.len() - 1));
        self.scroll = self.cursor.saturating_sub(cursor_row);
        self.indexed = full_index;
        if let Some(i) = retry_index {
            self.cursor = i;
            self.work_dir = self.rows[i].path.clone();
            self.command_dir_override = None;
            self.center_cursor(height);
        } else {
            self.ensure(height);
        }
        if from_scan && !cancelled && self.persist_scan && self.rows.len() >= self.min_count {
            if let Some(cache) = self.cache.clone() {
                self.work.0 = Some(scan::Task::save(
                    cache,
                    self.mounts.clone(),
                    self.rows.clone(),
                ));
            }
        }
    }

    fn navigate(&mut self, key: Key, height: usize) -> bool {
        use BaseKey::*;
        match (key.ctrl, key.alt, key.shift, key.base) {
            (true, false, false, Char('r' | 'R')) => self.start_scan(true),
            (false, false, false, Up) => self.move_by(-1),
            (false, false, false, Down) => self.move_by(1),
            (false, false, false, PageUp) => self.scroll_by(-(height.max(1) as isize)),
            (false, false, false, PageDown) => self.scroll_by(height.max(1) as isize),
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
        let path = self.current_dir()?.to_owned();
        if fs::tree_directory_is_current(&self.root, &path) {
            Some(path)
        } else {
            self.refresh();
            self.ensure(height);
            None
        }
    }
}

/// A Tree command acts on one directory. Keep its identity while the dialog or picker is open.
#[derive(Clone, Debug)]
pub(crate) struct OperationTarget {
    pub(crate) side: SideId,
    pub(crate) entry: crate::filelist::Entry,
    root: PathBuf,
    source: crate::platform::fs_move::Source,
}

impl OperationTarget {
    pub(crate) fn capture(app: &App, destructive: bool) -> std::io::Result<Option<Self>> {
        let tree = &app.active_side().tree;
        let Some(row) = tree.current() else {
            return Ok(None);
        };
        if destructive && (row.path == tree.root || tree.mounts.contains(&row.path)) {
            return Ok(None);
        }
        if !fs::tree_directory_is_current(&tree.root, &row.path) {
            return Err(std::io::Error::other("selected directory no longer exists"));
        }
        Ok(Some(Self {
            side: app.active,
            entry: crate::filelist::Entry::disk(fs::metadata(&row.path)?, 0, String::new()),
            root: tree.root.clone(),
            source: crate::platform::fs_move::Source::capture(&row.path)?,
        }))
    }
    pub(crate) fn validate(&self, mounts: &[PathBuf], destructive: bool) -> std::io::Result<()> {
        let path = &self.entry.info.path;
        if !fs::tree_directory_is_current(&self.root, path) {
            return Err(std::io::Error::other("selected directory no longer exists"));
        }
        self.source.check(false)?;
        if mounts
            .iter()
            .any(|m| (m != path || destructive) && m.starts_with(path))
        {
            return Err(std::io::Error::other(
                "operation would include a mounted directory",
            ));
        }
        Ok(())
    }
}

fn panel_dir(app: &App, side: SideId) -> Option<PathBuf> {
    if app.side(side).view == PanelView::Tree {
        return app.side(side).tree.current_dir().map(Path::to_owned);
    }
    match &app.side(side).files.place {
        Place::Dir(p) => Some(p.clone()),
        _ => None,
    }
}

fn panel_height(app: &App, side: SideId) -> usize {
    let layout = crate::draw::layout(app, ratatui::layout::Rect::new(0, 0, app.cols, app.rows));
    let rect = match side {
        SideId::Left => layout.left,
        SideId::Right => layout.right,
    };
    rect.map_or(1, |r| usize::from(r.height.saturating_sub(3)).max(1))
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
    tree.load_cache(app.tree_cache_dir.clone(), app.config.tree.min_tree_count);
    app.side_mut(side).change_view(PanelView::Tree);
    if app.side(side).view != PanelView::Tree { return; }
    tree.center_cursor(panel_height(app, side));
    app.side_mut(side).tree = tree;
}

/// Apply a programmatic directory change to a Tree. Far refreshes its root from the
/// peer before retrying a missed row, and gives the focused command line the
/// requested path even when no row matches.
pub(crate) fn set_cur_dir(app: &mut App, side: SideId, dir: &Path) -> bool {
    let height = panel_height(app, side);
    app.side_mut(side).tree.retry_on_load = None;
    let mut found = app.side_mut(side).tree.position_on(dir);
    if !found {
        let peer_dir =
            panel_dir(app, side.other()).unwrap_or_else(|| app.side(side).tree.root.clone());
        let mounts = app.side(side).tree.mounts.clone();
        let mut refreshed = TreePanel::for_dir(&peer_dir, mounts);
        refreshed.load_cache(app.tree_cache_dir.clone(), app.config.tree.min_tree_count);
        found = refreshed.position_on(dir);
        if !found {
            refreshed.retry_on_load =
                Some((refreshed.current_dir().map(Path::to_owned), dir.to_owned()));
        }
        app.side_mut(side).tree = refreshed;
    }
    let focused = app.active == side;
    let tree = &mut app.side_mut(side).tree;
    tree.center_cursor(height);
    if focused {
        tree.command_dir_override = (!found).then(|| dir.to_owned());
    }
    found
}

pub(crate) fn sync_panels(app: &mut App) {
    for side in [app.active.other(), app.active] {
        if app.side(side).view != PanelView::Tree {
            continue;
        }
        let peer_view = app.side(side.other()).view;
        let Some(dir) = panel_dir(app, side.other()) else {
            if peer_view == PanelView::Files {
                let tree = &mut app.side_mut(side).tree;
                *tree = TreePanel {
                    mounts: std::mem::take(&mut tree.mounts),
                    ..TreePanel::default()
                };
            }
            continue;
        };
        if app.side(side).tree.synced_dir == dir {
            continue;
        }
        let height = panel_height(app, side);
        let profile = app.tree_cache_dir.clone();
        let min_count = app.config.tree.min_tree_count;
        let tree = &mut app.side_mut(side).tree;
        if tree.root == volume_root(&dir, &tree.mounts) {
            let matched = if peer_view == PanelView::Files {
                tree.sync_file_directory(&dir, height)
            } else if tree.position_on(&dir) {
                tree.center_cursor(height);
                true
            } else {
                false
            };
            if matched {
                tree.command_dir_override = None;
            }
            tree.synced_dir = dir;
        } else {
            *tree = TreePanel::for_dir(&dir, tree.mounts.clone());
            tree.load_cache(profile, min_count);
            tree.center_cursor(height);
        }
    }
}

fn activate(app: &mut App, height: usize) {
    let other = app.active.other();
    if app.side(other).view != PanelView::Files || panel_dir(app, other).is_none() {
        return;
    }
    if let Some(path) = app.active_side_mut().tree.chosen(height) {
        set_cur_dir(app, app.active, &path);
        crate::actions::open_on_side(app, other, path);
    }
}

pub(crate) fn after_delete(app: &mut App, side: SideId) {
    let peer = side.other();
    if app.side(side).view != PanelView::Tree || app.side(peer).view != PanelView::Files {
        return;
    }
    let Some(previous) = panel_dir(app, peer) else {
        return;
    };
    let destination = if app.config.tree.auto_change_folder {
        let height = app.rows.saturating_sub(5) as usize;
        app.side_mut(side).tree.chosen(height)
    } else {
        previous
            .ancestors()
            .find(|p| fs::is_dir(p))
            .map(Path::to_owned)
    };
    if let Some(dir) = destination.filter(|p| *p != previous) {
        crate::actions::open_on_side(app, peer, dir);
    }
}

pub(crate) fn panel_key(app: &mut App, key: Key, height: usize) -> bool {
    if app.active_side().view != PanelView::Tree || !app.active_side().visible {
        return false;
    }
    if key == Key::plain(BaseKey::F(1)) {
        crate::actions::help(app, crate::helptext::Topic::TreePanel);
        return true;
    }
    if key == Key::plain(BaseKey::F(4)) {
        crate::actions::run_menu(app, "attr");
        return true;
    }
    if key == Key::plain(BaseKey::Esc) && app.active_side_mut().tree.cancel_scan(false) {
        return true;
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
impl TreePanel {
    pub(crate) fn release_arrow(&mut self) {
        self.held_arrow = None;
    }

    pub(crate) fn clear_click(&mut self) {
        self.last_click = None;
        self.held_arrow = None;
    }

    pub(crate) fn wheel(&mut self, mouse: Mouse, height: usize) {
        self.clear_click();
        let count = if mouse.alt { 1 } else { 3 };
        let delta = if mouse.kind == MouseKind::ScrollUp {
            -count
        } else {
            count
        };
        self.scroll_by(delta);
        self.ensure(height);
    }

    fn hold_step(&mut self, height: usize) -> bool {
        let Some((delta, next)) = self.held_arrow.as_mut() else {
            return false;
        };
        let now = std::time::Instant::now();
        if now < *next {
            return false;
        }
        *next = now + std::time::Duration::from_millis(80);
        let delta = *delta;
        let old = self.cursor;
        self.move_by(delta);
        self.ensure(height);
        self.cursor != old
    }

    /// Returns whether an arrow or panel edge moved the cursor. A trough click only positions it.
    fn scroll_control(
        &mut self,
        rect: ratatui::layout::Rect,
        mouse: Mouse,
        scrollbar: bool,
        picker: bool,
    ) -> Option<bool> {
        let height = rect.height.saturating_sub(3) as usize;
        let left = matches!(
            mouse.kind,
            MouseKind::Down(MouseButton::Left) | MouseKind::Drag(MouseButton::Left)
        );
        let right = matches!(
            mouse.kind,
            MouseKind::Down(MouseButton::Right) | MouseKind::Drag(MouseButton::Right)
        );
        if !left && !right {
            self.held_arrow = None;
            return None;
        }
        let top = rect.y + 1;
        let bottom = rect.bottom().saturating_sub(3);
        let delta = if left
            && scrollbar
            && mouse.x == rect.right() - 1
            && height >= 2
            && (top..=bottom).contains(&mouse.y)
        {
            if mouse.y == top {
                -1
            } else if mouse.y == bottom {
                1
            } else {
                self.clear_click();
                self.cursor =
                    self.rows.len().saturating_sub(1) * usize::from(mouse.y - top) / (height - 2);
                self.ensure(height);
                return Some(false);
            }
        } else if !picker && mouse.y == rect.y {
            -1
        } else if mouse.y >= rect.bottom().saturating_sub(2) && !picker {
            1
        } else {
            self.held_arrow = None;
            return None;
        };
        let old = self.cursor;
        if self
            .held_arrow
            .is_none_or(|(direction, _)| direction != delta)
        {
            self.clear_click();
            self.move_by(delta);
            self.ensure(height);
            self.held_arrow = Some((
                delta,
                std::time::Instant::now() + std::time::Duration::from_millis(350),
            ));
        }
        Some(self.cursor != old)
    }

    /// Returns whether the pointer changed the row and completed a double-left click.
    fn point(&mut self, row: usize, mouse: Mouse, height: usize) -> Option<(bool, bool)> {
        self.ensure(height);
        let last = self.rows.len().checked_sub(1)?;
        let index = (self.scroll + row).min(last);
        let at = (mouse.x, mouse.y);
        let path = &self.rows[index].path;
        match mouse.kind {
            MouseKind::Up(MouseButton::Left) => {
                if let Some(click) = &mut self.last_click {
                    click.released = click.at == at && click.path == *path;
                }
                return None;
            }
            MouseKind::Down(MouseButton::Left | MouseButton::Right) => {}
            MouseKind::Moved if self.last_click.as_ref().is_some_and(|c| c.at == at) => {
                return None;
            }
            _ => {
                self.clear_click();
                return None;
            }
        }
        let double = mouse.kind == MouseKind::Down(MouseButton::Left)
            && self.last_click.take().is_some_and(|click| {
                click.released
                    && click.at == at
                    && click.path == *path
                    && click.time.elapsed() <= std::time::Duration::from_millis(500)
            });
        self.last_click =
            (mouse.kind == MouseKind::Down(MouseButton::Left) && !double).then(|| Click {
                time: std::time::Instant::now(),
                at,
                path: path.clone(),
                released: false,
            });
        let changed = self.cursor != index;
        self.cursor = index;
        Some((changed, double))
    }
}

pub(crate) fn panel_mouse(app: &mut App, side: SideId, rect: ratatui::layout::Rect, mouse: Mouse) {
    let height = rect.height.saturating_sub(3) as usize;
    let down = matches!(
        mouse.kind,
        MouseKind::Down(MouseButton::Left | MouseButton::Right)
    );
    if down {
        app.active = side;
    }
    let scrollbar = app.config.panel.scrollbar;
    if let Some(moved) = app
        .side_mut(side)
        .tree
        .scroll_control(rect, mouse, scrollbar, false)
    {
        if moved && app.config.tree.auto_change_folder && app.cmdline.is_empty() {
            activate(app, height);
        }
        return;
    }
    if mouse.x <= rect.x
        || mouse.x >= rect.right().saturating_sub(1)
        || mouse.y <= rect.y
        || mouse.y >= rect.bottom().saturating_sub(2)
    {
        app.side_mut(side).tree.clear_click();
        return;
    }
    let row = (mouse.y - rect.y - 1) as usize;
    if let Some((changed, double)) = app.side_mut(side).tree.point(row, mouse, height) {
        if double
            || mouse.kind == MouseKind::Down(MouseButton::Right)
            || (changed && app.config.tree.auto_change_folder && app.cmdline.is_empty())
        {
            activate(app, height);
        }
    }
}

#[derive(Clone, Debug)]
pub struct FolderPicker {
    pub tree: TreePanel,
    pub fullscreen: bool,
    pub search: String,
    pending_find: Option<(String, isize, bool)>,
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
            self.pending_find = None;
        } else if !self.tree.indexed {
            self.pending_find = Some((text, direction, next));
            if !self.tree.scanning() {
                self.tree.start_scan(false);
            }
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
    if !rect.contains((mouse.x, mouse.y).into()) {
        let key = match mouse.kind {
            MouseKind::Down(MouseButton::Left) if app.config.dialog.mouse_button & 1 != 0 => {
                Some(BaseKey::Esc)
            }
            MouseKind::Down(MouseButton::Right) if app.config.dialog.mouse_button & 2 != 0 => {
                Some(BaseKey::Enter)
            }
            _ => None,
        };
        picker.tree.clear_click();
        if let Some(key) = key {
            modal_key(app, Key::plain(key));
        }
        return true;
    }
    if picker
        .tree
        .scroll_control(rect, mouse, app.config.panel.scrollbar, true)
        .is_some()
    {
        picker.search.clear();
        picker.pending_find = None;
        return true;
    }
    if mouse.x <= rect.x
        || mouse.x >= rect.right().saturating_sub(1)
        || mouse.y <= rect.y
        || mouse.y >= rect.bottom().saturating_sub(2)
    {
        picker.tree.clear_click();
        return true;
    }
    match mouse.kind {
        MouseKind::Down(_) | MouseKind::Up(_) | MouseKind::Moved | MouseKind::Drag(_) => {
            let row = (mouse.y - rect.y - 1) as usize;
            if let Some((_, double)) = picker.tree.point(row, mouse, height) {
                picker.search.clear();
                picker.pending_find = None;
                if double {
                    modal_key(app, Key::plain(BaseKey::Enter));
                }
            }
        }
        MouseKind::ScrollLeft | MouseKind::ScrollRight => {}
        MouseKind::ScrollDown | MouseKind::ScrollUp => {
            picker.tree.wheel(mouse, height);
            picker.pending_find = None;
            picker.search.clear();
        }
    }
    true
}

pub(crate) enum PickerRoot {
    Active,
    Passive,
    Free(PathBuf),
}

fn picker_panel_dir(app: &App, side: SideId) -> Option<PathBuf> {
    if app.side(side).view == PanelView::Tree {
        if side == app.active {
            if let Some(target) = &app.pending_tree_target {
                return Some(target.entry.info.path.clone());
            }
        }
        return app.side(side).tree.current_dir().map(Path::to_owned);
    }
    panel_dir(app, side)
}

pub(crate) fn open_picker(app: &mut App, mode: PickerRoot) {
    if app.config.tree.turn_off_completely {
        return;
    }
    let free_picker = matches!(mode, PickerRoot::Free(_));
    let root = match mode {
        PickerRoot::Active => picker_panel_dir(app, app.active),
        PickerRoot::Passive => picker_panel_dir(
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
    let mut tree = TreePanel::for_dir(
        &root,
        app.tree_mount_roots
            .clone()
            .unwrap_or_else(fs::tree_mount_roots),
    );
    if tree.rows.is_empty() {
        return;
    }
    tree.load_cache(app.tree_cache_dir.clone(), app.config.tree.min_tree_count);
    tree.free_picker = free_picker;
    let mut picker = FolderPicker {
        tree,
        fullscreen: false,
        search: String::new(),
        pending_find: None,
    };
    picker.tree.center_cursor(picker.height(app.rows));
    app.modal.push(Modal::Folder(picker));
}

pub(crate) fn destination_buttons(
    dialog: &mut crate::dialog::DialogBuilder,
    tree_enabled: bool,
    filter: Option<crate::dialog::ItemId>,
    accept: &str,
    cancel: &str,
) {
    use crate::dialog::{ButtonRole, DialogCommand};
    dialog.separator();
    let ok = dialog.button(accept, ButtonRole::Accept);
    dialog.set_default(ok);
    if tree_enabled {
        dialog.button(
            &crate::lang::msg("MCopyDlgTree"),
            ButtonRole::Command(DialogCommand::ChooseFolder),
        );
    }
    if let Some(filter) = filter {
        let button = dialog.button(&crate::lang::msg("MCopySetFilter"), ButtonRole::Command(DialogCommand::EditCopyFilters));
        dialog.link_disable(filter, button);
    }
    dialog.button(cancel, ButtonRole::Cancel);
}

fn destination(dialog: &crate::dialog::Dialog) -> Option<(&str, bool)> {
    if !matches!(dialog.id.as_str(), "link" | "copy" | "move") {
        return None;
    }
    Some((
        dialog.first_edit_text()?,
        match dialog.id.as_str() { "link" => dialog.checks().first() == Some(&true), "copy" => dialog.checks().get(1) == Some(&true), _ => false },
    ))
}

pub(crate) fn modal_key(app: &mut App, key: Key) -> bool {
    if !app.config.tree.turn_off_completely
        && !key.ctrl
        && !(key.alt && key.shift)
        && key.base == BaseKey::F(10)
    {
        if let Some((text, multi)) = app.modal.last().and_then(|modal| match modal {
            Modal::Dialog(d) => destination(d),
            _ => None,
        }) {
            let mode = if key.shift {
                let Some(first) = crate::mkdir::names(text, multi).pop_front() else {
                    return true;
                };
                let base = app
                    .pending_tree_target
                    .as_ref()
                    .map(|t| t.entry.info.path.clone())
                    .unwrap_or_else(|| app.work_dir());
                PickerRoot::Free(path::parse_user(&base, &first))
            } else if key.alt {
                PickerRoot::Passive
            } else {
                PickerRoot::Active
            };
            open_picker(app, mode);
            return true;
        }
    }
    let Some(Modal::Folder(picker)) = app.modal.last_mut() else {
        return false;
    };
    use BaseKey::*;
    let height = picker.height(app.rows);
    match (key.ctrl, key.alt, key.shift, key.base) {
        (false, false, false, F(1)) => {
            app.modal.push(Modal::Help(crate::helptext::Help::localized(
                crate::helptext::Topic::FindFolder,&app.config.language.help,
            )));
        }
        (false, false, false, Esc) if picker.tree.cancel_scan(true) => {
            picker.pending_find = None;
        }
        (false, false, false, Esc | F(10)) => {
            app.modal.pop();
        }
        (false, false, false, Enter) => {
            if let Some(path) = picker.tree.chosen(height) {
                app.modal.pop();
                if let Some(Modal::Dialog(dialog)) = app.modal.last_mut() {
                    if let Some((old, multi)) = destination(dialog) {
                        let mut chosen = path::append_with_slash(&path::display(&path));
                        if multi && chosen.contains([',', ';']) {
                            chosen = format!("\"{chosen}\"");
                        }
                        if multi && !old.is_empty() {
                            chosen = format!("{old};{chosen}");
                        }
                        dialog.replace_first_edit(&chosen);
                    }
                } else if app.active_side().view == PanelView::Tree {
                    let height = panel_height(app, app.active);
                    if set_cur_dir(app, app.active, &path) && app.cmdline.is_empty() {
                        activate(app, height);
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
            picker.tree.start_scan(true);
        }
        (true, false, reverse, Enter) => {
            picker.search(picker.search.clone(), if reverse { -1 } else { 1 }, true);
            picker.tree.ensure(height);
        }
        _ if picker.tree.navigate(key, height) => {
            picker.search.clear();
            picker.pending_find = None;
        }
        (false, _, _, Char(c)) => {
            let mut text = picker
                .pending_find
                .as_ref()
                .map(|f| f.0.clone())
                .unwrap_or_else(|| picker.search.clone());
            text.push(c);
            picker.search(text, 1, false);
            picker.tree.ensure(height);
        }
        (false, false, false, Backspace) => {
            picker.pending_find = None;
            picker.search.pop();
        }
        _ => {}
    }
    true
}

/// Service tree workers from the terminal event loop. The return value requests a short poll interval.
pub fn poll(app: &mut App) -> bool {
    if app.job.is_none() {
        app.tree_writes.submit();
    }
    let mut write_error = None;
    app.tree_writes.tasks.retain(|task| match task.poll() {
        None => true,
        Some(result) => {
            if let scan::Result::Error(e) = result {
                write_error = Some(e);
            }
            false
        }
    });
    if let Some(error) = write_error {
        crate::actions::warn(app, "Tree cache", &error);
    }
    let mut busy = !app.tree_writes.tasks.is_empty();
    let active = app.active;
    if app.modal.is_empty()
        && app.screens.is_empty()
        && app.side(active).view == PanelView::Tree
        && app.side(active).visible
        && app.side(active).tree.held_arrow.is_some()
    {
        let height = panel_height(app, active);
        let moved = app.side_mut(active).tree.hold_step(height);
        busy |= app.side(active).tree.held_arrow.is_some();
        if moved && app.config.tree.auto_change_folder && app.cmdline.is_empty() {
            activate(app, height);
        }
    }
    for id in [SideId::Left, SideId::Right] {
        let side = app.side(id);
        if !side.tree.has_work() {
            continue;
        }
        if side.view == PanelView::Tree && side.visible {
            let height = panel_height(app, id);
            let tree = &mut app.side_mut(id).tree;
            tree.poll(height);
            busy |= tree.has_work();
        } else {
            let tree = &mut app.side_mut(id).tree;
            tree.work.0 = None;
            tree.missing_branches.clear();
        }
    }
    for modal in &mut app.modal {
        if let Modal::Folder(picker) = modal {
            let height = picker.height(app.rows);
            picker.tree.hold_step(height);
            busy |= picker.tree.held_arrow.is_some();
            picker.tree.poll(height);
            if picker.tree.indexed && !picker.tree.scanning() {
                if let Some((text, direction, next)) = picker.pending_find.take() {
                    picker.search(text, direction, next);
                    picker.tree.ensure(height);
                }
            }
            busy |= picker.tree.has_work();
        }
    }
    busy
}

/// Finish accepted cache writes when the terminal exits.
pub fn flush(app: &mut App) {
    app.tree_writes.submit();
    for task in app.tree_writes.tasks.drain(..) {
        task.wait();
    }
    for side in [&mut app.left, &mut app.right] {
        if side
            .tree
            .work
            .0
            .as_ref()
            .is_some_and(|task| task.kind == scan::Kind::Save)
        {
            side.tree.work.0.take().unwrap().wait();
        }
    }
}

#[cfg(test)]
mod tests;
