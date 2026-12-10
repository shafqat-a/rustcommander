//! File positions and numbered bookmarks in Far's profile tables.
use super::{history_ticks, io_err, ConfigDb};
use crate::poscache::{Bookmarks, Point};
use rusqlite::{params, types::Value, OptionalExtension, TransactionBehavior};
use std::{io, path::Path};

#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Editor,
    Viewer,
}

#[derive(Default)]
pub(crate) struct Saved {
    pub cursor: Point,
    pub bookmarks: Bookmarks,
    pub mode: i64,
    pub codepage: i64,
}

fn key(path: &Path) -> Value {
    let path = if path.is_absolute() {
        path.to_owned()
    } else {
        crate::platform::env::current_dir().join(path)
    };
    match path.to_str() {
        Some(name) => Value::Text(name.to_owned()),
        None => Value::Blob(path.as_os_str().as_encoded_bytes().to_vec()),
    }
}

fn point(row: &rusqlite::Row<'_>, index: usize) -> rusqlite::Result<Point> {
    let number = |i: usize| row.get::<_, i64>(i).map(|n| n.max(0) as usize);
    Ok(Point {
        offset: number(index)?,
        column: number(index + 1)?,
        screen_row: number(index + 2)?,
        left: number(index + 3)?,
    })
}

impl ConfigDb {
    pub(crate) fn position(&self, kind: Kind, path: &Path) -> io::Result<Option<Saved>> {
        let (position_sql, marks_sql) = match kind {
            Kind::Editor => (
                "SELECT id,line,linepos,screenline,leftpos,0,codepage FROM editorposition_history WHERE name=?1",
                "SELECT num,line,linepos,screenline,leftpos FROM editorbookmarks_history WHERE pid=?1"),
            Kind::Viewer => (
                "SELECT id,filepos,0,0,leftpos,hex,codepage FROM viewerposition_history WHERE name=?1",
                "SELECT num,filepos,0,0,leftpos FROM viewerbookmarks_history WHERE pid=?1"),
        };
        let tx = self.conn.unchecked_transaction().map_err(io_err)?;
        let row = tx
            .query_row(position_sql, [key(path)], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    Saved {
                        cursor: point(r, 1)?,
                        mode: r.get(5)?,
                        codepage: r.get(6)?,
                        ..Default::default()
                    },
                ))
            })
            .optional()
            .map_err(io_err)?;
        let Some((id, mut saved)) = row else {
            return Ok(None);
        };
        {
            let mut query = tx.prepare(marks_sql).map_err(io_err)?;
            let mut rows = query.query([id]).map_err(io_err)?;
            while let Some(row) = rows.next().map_err(io_err)? {
                let slot: i64 = row.get(0).map_err(io_err)?;
                if let Some(target) = saved.bookmarks.slots.get_mut(slot as usize) {
                    *target = Some(point(row, 1).map_err(io_err)?);
                }
            }
        }
        tx.commit().map_err(io_err)?;
        Ok(Some(saved))
    }

    pub(crate) fn save_position(
        &self,
        kind: Kind,
        path: &Path,
        cursor: Point,
        codepage: i64,
        mode: i64,
        bookmarks: Option<&Bookmarks>,
    ) -> io::Result<()> {
        let tx = rusqlite::Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)
            .map_err(io_err)?;
        let name = key(path);
        let time = history_ticks();
        let (id, marks_table) = match kind {
            Kind::Editor => {
                let id: i64 = tx.query_row("INSERT INTO editorposition_history(name,time,line,linepos,screenline,leftpos,codepage)
                    VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(name) DO UPDATE SET time=excluded.time,line=excluded.line,
                    linepos=excluded.linepos,screenline=excluded.screenline,leftpos=excluded.leftpos,codepage=excluded.codepage RETURNING id",
                    params![name,time,cursor.offset,cursor.column,cursor.screen_row,cursor.left,codepage],|r|r.get(0)).map_err(io_err)?;
                (id, "editorbookmarks_history")
            }
            Kind::Viewer => {
                let id: i64 = tx.query_row("INSERT INTO viewerposition_history(name,time,filepos,leftpos,hex,codepage)
                    VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(name) DO UPDATE SET time=excluded.time,filepos=excluded.filepos,
                    leftpos=excluded.leftpos,hex=excluded.hex,codepage=excluded.codepage RETURNING id",
                    params![name,time,cursor.offset,cursor.left,mode,codepage],|r|r.get(0)).map_err(io_err)?;
                (id, "viewerbookmarks_history")
            }
        };
        if let Some(marks) = bookmarks {
            for (slot, mark) in marks.slots.iter().enumerate() {
                let Some(p) = mark else { continue };
                if marks.changed & (1 << slot) == 0 && marks.loaded_from.as_deref() == Some(path) {
                    continue;
                }
                match kind {
                    Kind::Editor => tx.execute("INSERT OR REPLACE INTO editorbookmarks_history(pid,num,line,linepos,screenline,leftpos) VALUES(?1,?2,?3,?4,?5,?6)",
                        params![id,slot,p.offset,p.column,p.screen_row,p.left]),
                    Kind::Viewer => tx.execute("INSERT OR REPLACE INTO viewerbookmarks_history(pid,num,filepos,leftpos) VALUES(?1,?2,?3,?4)",params![id,slot,p.offset,p.left]),
                }.map_err(io_err)?;
            }
        } else {
            tx.execute(&format!("DELETE FROM {marks_table} WHERE pid=?1"), [id])
                .map_err(io_err)?;
        }
        tx.commit().map_err(io_err)
    }

    pub(crate) fn compact_positions(&self) -> io::Result<()> {
        let minimum = self
            .get_i64("History.ViewEditHistory", "Count", 1000)
            .max(0);
        let days = self
            .get_i64("History.ViewEditHistory", "Lifetime", 90)
            .max(0);
        let cutoff = history_ticks().saturating_sub(days.saturating_mul(864_000_000_000));
        let tx = self.conn.unchecked_transaction().map_err(io_err)?;
        for table in ["editorposition_history", "viewerposition_history"] {
            tx.execute(&format!("DELETE FROM {table} WHERE time<?1 AND id NOT IN (SELECT id FROM {table} ORDER BY time DESC,id DESC LIMIT ?2)"),
                params![cutoff,minimum]).map_err(io_err)?;
        }
        tx.commit().map_err(io_err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        actions,
        editor::Editor,
        input,
        keys::{BaseKey, Input, Key},
        platform::fs::TestScratchDir,
        state::{App, Screen},
    };

    #[test]
    fn get_editor_pos_uses_display_columns_but_numbered_marks_use_character_columns() {
        let dir = TestScratchDir::new();
        let file = dir.file("tabs");
        std::fs::write(&file, "\tαfter").unwrap();
        let db_path = dir.file("far.db");
        let db = ConfigDb::open_at(&db_path).unwrap();
        let mut app = App::fresh(dir.0.clone(), dir.0.clone());
        app.config.live_history_db = Some(db_path);
        let mut ed = Editor::open(&file, 8, false, false).unwrap();
        ed.col = 2;
        app.screens.push(Screen::Editor(ed));
        crate::poscache::bookmark_key(
            &mut app,
            Key {
                base: BaseKey::Char('1'),
                ctrl: true,
                shift: true,
                alt: false,
            },
        );
        input::on_input(&mut app, Input::Key(Key::plain(BaseKey::F(10))));
        let saved = db.position(Kind::Editor, &file).unwrap().unwrap();
        assert_eq!(saved.cursor.column, 9);
        assert_eq!(saved.bookmarks.slots[1].unwrap().column, 2);
        app.config.editor.tab_size = 8;
        actions::edit_path(&mut app, &file);
        assert!(matches!(app.screens.last(),Some(Screen::Editor(e)) if e.col==2));
    }

    #[test]
    fn compact_history_removes_only_expired_positions_beyond_the_profile_minimum_and_cascades_marks(
    ) {
        let dir = TestScratchDir::new();
        let db = ConfigDb::open_at(&dir.file("positions.db")).unwrap();
        db.set_i64("History.ViewEditHistory", "Count", 1).unwrap();
        db.set_i64("History.ViewEditHistory", "Lifetime", 1)
            .unwrap();
        let mut marks = Bookmarks::default();
        marks.slots[3] = Some(Point::default());
        for kind in [Kind::Editor, Kind::Viewer] {
            for name in ["older", "recent"] {
                db.save_position(
                    kind,
                    &dir.file(name),
                    Point::default(),
                    65001,
                    0,
                    Some(&marks),
                )
                .unwrap();
            }
        }
        db.conn
            .execute(
                "UPDATE editorposition_history SET time=1 WHERE name=?1",
                [key(&dir.file("older"))],
            )
            .unwrap();
        db.conn
            .execute(
                "UPDATE viewerposition_history SET time=1 WHERE name=?1",
                [key(&dir.file("older"))],
            )
            .unwrap();
        db.compact_positions().unwrap();
        for kind in [Kind::Editor, Kind::Viewer] {
            assert!(db.position(kind, &dir.file("older")).unwrap().is_none());
            assert!(db
                .position(kind, &dir.file("recent"))
                .unwrap()
                .unwrap()
                .bookmarks
                .slots[3]
                .is_some());
        }
        for table in ["editorbookmarks_history", "viewerbookmarks_history"] {
            let count: i64 = db
                .conn
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
                .unwrap();
            assert_eq!(count, 1);
        }
    }
}
