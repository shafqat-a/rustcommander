//! Per-file positions and the ten numbered bookmarks used by the native screens.
use crate::{
    configdb::{positions::Kind, ConfigDb},
    editor::Editor,
    keys::{BaseKey, Key},
    state::{App, Screen},
    viewer::Viewer,
};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Point {
    /// Line index in an editor or byte offset in a viewer.
    pub offset: usize,
    pub column: usize,
    pub screen_row: usize,
    pub left: usize,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Bookmarks {
    pub slots: [Option<Point>; 10],
    pub changed: u16,
    pub loaded_from: Option<PathBuf>,
}

impl Bookmarks {
    fn set(&mut self, slot: usize, p: Point) {
        self.slots[slot] = Some(p);
        self.changed |= 1 << slot;
    }

    pub(crate) fn adjust_lines(&mut self, first: usize, count: usize, inserted: bool) {
        for (slot, mark) in self.slots.iter_mut().enumerate() {
            if let Some(p) = mark {
                let old = p.offset;
                if old >= first {
                    p.offset = if inserted {
                        old.saturating_add(count)
                    } else {
                        old.saturating_sub(count).max(first)
                    };
                }
                if p.offset != old {
                    self.changed |= 1 << slot;
                }
            }
        }
    }
}

fn editor_point(ed: &Editor) -> Point {
    Point {
        offset: ed.row,
        column: ed.col,
        screen_row: ed.row.saturating_sub(ed.top),
        left: ed.left,
    }
}

fn goto_editor(ed: &mut Editor, point: Point, rows: usize) {
    ed.row = point.offset.min(ed.lines.len().saturating_sub(1));
    ed.col = point.column.min(ed.lines[ed.row].chars().count());
    ed.top = ed
        .row
        .saturating_sub(point.screen_row.min(rows.saturating_sub(1)));
    ed.left = point.left;
}

fn viewer_point(v: &Viewer) -> Point {
    Point {
        offset: v.byte_position() as usize,
        left: v.left,
        ..Default::default()
    }
}

pub(crate) fn bookmark_key(app: &mut App, key: Key) -> bool {
    if !key.ctrl || key.alt {
        return false;
    }
    let BaseKey::Char(c) = key.base else {
        return false;
    };
    let Some(n) = c.to_digit(10) else {
        return false;
    };
    let slot = n as usize;
    let rows = usize::from(app.rows.saturating_sub(3));
    match app.screens.last_mut() {
        Some(Screen::Editor(ed)) => {
            if key.shift {
                ed.bookmarks.set(slot, editor_point(ed));
            } else if let Some(p) = ed.bookmarks.slots[slot] {
                goto_editor(ed, p, rows);
            }
        }
        Some(Screen::Viewer(v)) => {
            if key.shift {
                v.bookmarks.set(slot, viewer_point(v));
            } else if let Some(p) = v.bookmarks.slots[slot] {
                v.seek_byte(p.offset as u64);
                v.left = p.left;
            }
        }
        _ => return false,
    }
    true
}

fn database(app: &App) -> Option<ConfigDb> {
    ConfigDb::open_at(app.config.live_history_db.as_deref()?).ok()
}

pub(crate) fn editor_codepage(app: &App, path: &Path) -> Option<i64> {
    if !app.config.editor.save_pos {
        return None;
    }
    let cp = database(app)?.position(Kind::Editor, path).ok()??.codepage;
    (cp != 0).then_some(cp)
}

pub(crate) fn restore_editor(app: &App, ed: &mut Editor) {
    let opt = &app.config.editor;
    if ed.temporary_source || !(opt.save_pos || opt.save_short_pos) {
        return;
    }
    let Some(saved) =
        database(app).and_then(|db| db.position(Kind::Editor, &ed.path).ok().flatten())
    else {
        return;
    };
    if opt.save_pos {
        let mut cursor = saved.cursor;
        let row = cursor.offset.min(ed.lines.len().saturating_sub(1));
        cursor.column = crate::editor::index_at(&ed.lines[row], cursor.column, ed.tab);
        goto_editor(ed, cursor, usize::from(app.rows.saturating_sub(3)));
    }
    if opt.save_short_pos {
        ed.bookmarks = saved.bookmarks;
        ed.bookmarks.loaded_from = Some(ed.path.clone());
    }
}

pub(crate) fn restore_viewer(app: &App, v: &mut Viewer) {
    let opt = &app.config.viewer;
    if v.temporary_source
        || !(opt.save_pos
            || opt.save_short_pos
            || opt.save_codepage
            || opt.save_view_mode
            || opt.save_wrap_mode)
    {
        return;
    }
    let Some(saved) =
        database(app).and_then(|db| db.position(Kind::Viewer, &v.path).ok().flatten())
    else {
        return;
    };
    if opt.save_pos || opt.save_codepage {
        if let Some(encoding) = crate::encoding::Encoding::from_id(saved.codepage) {
            let _ = v.set_encoding(encoding);
        }
    }
    v.restore_mode_flags(saved.mode, opt.save_view_mode, opt.save_wrap_mode);
    if opt.save_pos {
        v.seek_byte(saved.cursor.offset as u64);
        v.left = saved.cursor.left;
    }
    if opt.save_short_pos {
        v.bookmarks = saved.bookmarks;
        v.bookmarks.loaded_from = Some(v.path.clone());
    }
}

fn save(app: &App, screen: &Screen, db: &ConfigDb) -> std::io::Result<()> {
    match screen {
        Screen::Editor(ed) if !ed.temporary_source && ed.exists => {
            let opt = &app.config.editor;
            if opt.save_pos || opt.save_short_pos {
                let (cursor, codepage) = if opt.save_pos {
                    let mut cursor = editor_point(ed);
                    cursor.column = crate::editor::cell_at(&ed.lines[ed.row], ed.col, ed.tab);
                    (cursor, ed.encoding.id())
                } else {
                    (Point::default(), 0)
                };
                db.save_position(
                    Kind::Editor,
                    &ed.path,
                    cursor,
                    codepage,
                    0,
                    opt.save_short_pos.then_some(&ed.bookmarks),
                )?;
            }
        }
        Screen::Viewer(v) if !v.temporary_source => {
            let opt = &app.config.viewer;
            if opt.save_pos
                || opt.save_codepage
                || opt.save_view_mode
                || opt.save_wrap_mode
                || opt.save_short_pos
            {
                db.save_position(
                    Kind::Viewer,
                    &v.path,
                    if opt.save_pos {
                        viewer_point(v)
                    } else {
                        Point::default()
                    },
                    if opt.save_pos || opt.save_codepage {
                        v.encoding.id()
                    } else {
                        0
                    },
                    v.saved_mode_flags(),
                    opt.save_short_pos.then_some(&v.bookmarks),
                )?;
            }
        }
        _ => {}
    }
    Ok(())
}

pub(crate) fn save_current(app: &App) {
    if let (Some(screen), Some(db)) = (app.screens.last(), database(app)) {
        let _ = save(app, screen, &db);
    }
}

pub(crate) fn finish(app: &App) {
    if let Some(db) = database(app) {
        // Write the foreground screen last if two windows show the same path.
        let active = app.screens.current_index();
        for (index, screen) in app.screens.iter().enumerate() {
            if Some(index) != active {
                let _ = save(app, screen, &db);
            }
        }
        if let Some(screen) = app.screens.last() {
            let _ = save(app, screen, &db);
        }
        let _ = db.compact_positions();
    }
}
