//! Folder tree panel (Far Ctrl+T). Children load the first time a node is expanded.

use std::path::{Path, PathBuf};

use crate::platform::fs;

#[derive(Clone, Debug)]
pub struct Row {
    pub path: PathBuf,
    pub name: String,
    pub depth: usize,
    pub expanded: bool,
}

#[derive(Clone, Debug)]
pub struct TreePanel {
    pub rows: Vec<Row>,
    pub cursor: usize,
    pub scroll: usize,
}

impl TreePanel {
    pub fn from_root(root: &Path) -> Self {
        let mut tree = Self {
            rows: Vec::new(),
            cursor: 0,
            scroll: 0,
        };
        tree.rows = load_children(root, 0);
        tree
    }

    pub fn current(&self) -> Option<&Row> {
        self.rows.get(self.cursor)
    }

    pub fn move_by(&mut self, delta: isize) {
        if self.rows.is_empty() {
            return;
        }
        let n = self.rows.len() as isize;
        let c = (self.cursor as isize + delta).clamp(0, n - 1);
        self.cursor = c as usize;
    }

    pub fn ensure(&mut self, rows: usize) {
        if rows == 0 {
            return;
        }
        if self.cursor < self.scroll {
            self.scroll = self.cursor;
        } else if self.cursor >= self.scroll + rows {
            self.scroll = self.cursor + 1 - rows;
        }
    }

    pub fn toggle(&mut self) {
        let Some(row) = self.rows.get(self.cursor) else {
            return;
        };
        if row.expanded {
            let depth = row.depth;
            let mut end = self.cursor + 1;
            while end < self.rows.len() && self.rows[end].depth > depth {
                end += 1;
            }
            self.rows.drain(self.cursor + 1..end);
            if let Some(row) = self.rows.get_mut(self.cursor) {
                row.expanded = false;
            }
        } else {
            let path = self.rows[self.cursor].path.clone();
            let depth = self.rows[self.cursor].depth;
            let kids = load_children(&path, depth + 1);
            let n = kids.len();
            self.rows.splice(self.cursor + 1..self.cursor + 1, kids);
            if let Some(row) = self.rows.get_mut(self.cursor) {
                row.expanded = n > 0;
            }
        }
    }
}

fn load_children(dir: &Path, depth: usize) -> Vec<Row> {
    let mut rows = Vec::new();
    let Ok(list) = fs::read_directory(dir) else {
        return rows;
    };
    let mut dirs: Vec<_> = list
        .into_iter()
        .filter(|i| i.is_dir && !i.attributes.hidden)
        .collect();
    dirs.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
    });
    for info in dirs {
        rows.push(Row {
            path: info.path,
            name: info.name,
            depth,
            expanded: false,
        });
    }
    rows
}
