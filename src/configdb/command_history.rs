//! Far HISTORYTYPE_CMD records. The command's directory is the data field.
use super::{io_err, ConfigDb, DOCUMENT_NAME, IMPORT_KEY, SCAFFOLD_KEY};
use rusqlite::{params, Transaction, TransactionBehavior};
use std::io;

pub(crate) const LIMIT: usize = 64;
const MIGRATED: &str = "ScaffoldCommandHistoryImported";
// Far's command line adds HR_DEFAULT, with no plugin guid or plugin file.
const COMMAND_SCOPE: &str = "kind=0 AND key='' AND type=0 AND guid='' AND file=''";
const INSERT: &str = "INSERT INTO history(kind,key,type,lock,name,time,guid,file,data)
                      VALUES(0,'',0,?1,?2,?3,'','',?4)";

impl ConfigDb {
    pub(crate) fn compact_history(&self) -> io::Result<()> {
        const TICKS_PER_DAY: i64 = 864_000_000_000;
        let now = super::history_ticks();
        let tx =
            Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate).map_err(io_err)?;
        for (kind, section) in [
            "History.CommandHistory",
            "History.FolderHistory",
            "History.ViewEditHistory",
            "History.DialogHistory",
        ]
        .into_iter()
        .enumerate()
        {
            let minimum = self.get_i64(section, "Count", 1000).max(0);
            let days = self.get_i64(section, "Lifetime", 90).max(0);
            let cutoff = now.saturating_sub(days.saturating_mul(TICKS_PER_DAY));
            // Far reserves the minimum newest records per key, with locked rows
            // taking priority. Newer unlocked records beyond the minimum survive.
            tx.execute(
                "WITH ranked AS (
                        SELECT id, ROW_NUMBER() OVER (
                            PARTITION BY key ORDER BY lock DESC, time DESC, id DESC
                        ) AS position
                        FROM history WHERE kind=?1 AND (?1=3 OR key='')
                    ) DELETE FROM history WHERE lock=0 AND time<?2
                        AND id IN (SELECT id FROM ranked WHERE position>?3)",
                params![kind as i64, cutoff, minimum],
            )
            .map_err(io_err)?;
        }
        tx.commit().map_err(io_err)
    }

    pub(crate) fn command_history(&self) -> io::Result<Vec<String>> {
        let mut query = self
            .conn
            .prepare(&format!(
            "SELECT name FROM history WHERE {COMMAND_SCOPE} ORDER BY time DESC,id DESC LIMIT ?1"
        ))
            .map_err(io_err)?;
        let rows = query
            .query_map([LIMIT as i64], |row| row.get(0))
            .map_err(io_err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(io_err)
    }

    pub(crate) fn command_records(&self, visible: impl Fn(i64) -> bool) -> io::Result<Vec<crate::command_history::Record>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT id,time,name,data,lock FROM history WHERE {COMMAND_SCOPE} ORDER BY time DESC,id DESC"
        )).map_err(io_err)?;
        let rows = statement
            .query_map([], |row| {
                Ok(crate::command_history::Record {
                    id: row.get(0)?,
                    time: row.get(1)?,
                    name: row.get(2)?,
                    directory: row.get(3)?,
                    locked: row.get(4)?,
                })
            })
            .map_err(io_err)?;
        rows.filter(|row| row.as_ref().map_or(true, |r| visible(r.time))).take(LIMIT)
            .collect::<rusqlite::Result<Vec<_>>>().map_err(io_err)
    }

    pub(crate) fn edit_command(
        &self,
        record: Option<&crate::command_history::Record>,
        edit: crate::command_history::Edit,
    ) -> io::Result<()> {
        use crate::command_history::Edit;
        match edit {
            Edit::Clear => {
                self.conn
                    .execute(
                        &format!("DELETE FROM history WHERE {COMMAND_SCOPE} AND lock=0"),
                        [],
                    )
                    .map_err(io_err)?;
            }
            Edit::Flip | Edit::Delete => {
                if let Some(r) = record {
                    let query = match edit {
                        Edit::Flip => "UPDATE history SET lock=NOT lock WHERE",
                        _ => "DELETE FROM history WHERE lock=0 AND",
                    };
                    self.conn
                        .execute(
                            &format!("{query} {COMMAND_SCOPE} AND id=?1 AND time=?2 AND name=?3"),
                            params![r.id, r.time, r.name],
                        )
                        .map_err(io_err)?;
                }
            }
        }
        Ok(())
    }

    pub(crate) fn add_command(&self, name: &str, directory: &str) -> io::Result<i64> {
        if name.trim().is_empty() {
            return Ok(0);
        }
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)
            .map_err(io_err)?;
        let same = format!("{COMMAND_SCOPE} AND name=?1 COLLATE NOCASE");
        let lock: i64 = tx
            .query_row(
                &format!("SELECT COALESCE(MAX(lock),0) FROM history WHERE {same}"),
                [name],
                |row| row.get(0),
            )
            .map_err(io_err)?;
        let newest: Option<i64> = tx
            .query_row(
                &format!("SELECT MAX(time) FROM history WHERE {COMMAND_SCOPE}"),
                [],
                |r| r.get(0),
            )
            .map_err(io_err)?;
        let ticks = super::history_ticks().max(newest.unwrap_or(0).saturating_add(1));
        tx.execute(&format!("DELETE FROM history WHERE {same}"), [name])
            .map_err(io_err)?;
        tx.execute(INSERT, params![lock, name, ticks, directory])
            .map_err(io_err)?;
        tx.commit().map_err(io_err)?;
        Ok(ticks)
    }

    pub(crate) fn migrate_command_history(&self) -> io::Result<()> {
        // Re-read the authoritative document after taking the writer lock. Another
        // process may already have imported it or inserted a more recent command.
        let legacy_document = || -> io::Result<Option<serde_json::Value>> {
            let stored = self
                .raw_value(SCAFFOLD_KEY, DOCUMENT_NAME)
                .map_err(io_err)?;
            let Some(raw) = stored.and_then(super::string_value) else {
                return Ok(None);
            };
            let parsed = serde_json::from_str::<serde_json::Value>(&raw).ok();
            Ok(parsed.filter(|doc| doc.get("history_cmd").is_some()))
        };
        if legacy_document()?.is_none() {
            return Ok(());
        }
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)
            .map_err(io_err)?;
        if let Some(mut doc) = legacy_document()? {
            let value = doc.as_object_mut().unwrap().remove("history_cmd").unwrap();
            let names: Vec<String> = serde_json::from_value(value)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            let migrated: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM general_config WHERE key=?1 AND name=?2 AND value='1')",
                [IMPORT_KEY,MIGRATED],|row| row.get(0)).map_err(io_err)?;
            if !migrated {
                let oldest: Option<i64> = tx
                    .query_row(
                        &format!("SELECT MIN(time) FROM history WHERE {COMMAND_SCOPE}"),
                        [],
                        |r| r.get(0),
                    )
                    .map_err(io_err)?;
                let mut ticks = oldest.unwrap_or_else(super::history_ticks);
                // The scaffold list is newest first. Existing native rows retain their lock,
                // spelling, timestamp and directory, ahead of the imported records.
                let mut insert = tx
                    .prepare(&format!(
                        "INSERT INTO history(kind,key,type,lock,name,time,guid,file,data)
                    SELECT 0,'',0,0,?1,?2,'','','' WHERE NOT EXISTS(
                        SELECT 1 FROM history WHERE {COMMAND_SCOPE} AND name=?1 COLLATE NOCASE)"
                    ))
                    .map_err(io_err)?;
                for name in names {
                    if !name.trim().is_empty() {
                        ticks = ticks.saturating_sub(1);
                        insert.execute(params![name, ticks]).map_err(io_err)?;
                    }
                }
                self.set_string(IMPORT_KEY, MIGRATED, "1")?;
            }
            self.set_string(SCAFFOLD_KEY, DOCUMENT_NAME, &doc.to_string())?;
        }
        tx.commit().map_err(io_err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier};

    #[test]
    fn compact_history_on_quit_preserves_locked_recent_and_minimum_entries_per_dialog() {
        let scratch = crate::platform::fs::TestScratchDir::new();
        let file = scratch.file("history.db");
        let db = ConfigDb::open_at(&file).unwrap();
        let mut app = crate::App::fresh(scratch.0.clone(), scratch.0.clone());
        app.config.live_history_db = Some(file);
        app.config.auto_save = false;
        app.config.confirm_quit = false;
        for key in ["History.CommandHistory", "History.DialogHistory"] {
            db.set_i64(key, "Count", 2).unwrap();
            db.set_i64(key, "Lifetime", 7).unwrap();
        }
        for (kind, key) in [(0, ""), (3, "ApplyCmd"), (3, "Copy")] {
            for (time, name, lock) in [
                (1, "expired", false),
                (2, "locked", true),
                (super::super::history_ticks(), "recent", false),
            ] {
                db.conn
                    .execute(
                        "INSERT INTO history(kind,key,type,lock,name,time,guid,file,data)
                        VALUES(?1,?2,0,?3,?4,?5,'','','')",
                        params![kind, key, lock, name, time],
                    )
                    .unwrap();
            }
        }
        db.save_dialog_history("Short", "kept").unwrap();
        crate::actions::quit_ask(&mut app);
        assert!(app.quit);
        assert_eq!(db.command_history().unwrap(), ["recent", "locked"]);
        assert_eq!(db.dialog_history("Copy").unwrap(), ["recent", "locked"]);
        assert_eq!(db.dialog_history("ApplyCmd").unwrap(), ["recent", "locked"]);
        assert_eq!(db.dialog_history("Short").unwrap(), ["kept"]);
    }

    #[test]
    fn concurrent_command_submissions_keep_one_locked_record_with_its_writers_directory() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let file = crate::platform::env::temp_dir().join(format!(
            "rc-concurrent-history-{}-{stamp}.db",
            std::process::id()
        ));
        let db = ConfigDb::open_at(&file).unwrap();
        db.conn
            .execute_batch(
                "INSERT INTO history VALUES
            (1,0,'',0,1,'echo JOB',100,'','','/initial'),
            (2,0,'',0,0,'Echo Job',101,'','','/duplicate')",
            )
            .unwrap();
        let gate = Arc::new(Barrier::new(2));
        std::thread::scope(|scope| {
            for (cmd, dir) in [("echo job", "/one"), ("ECHO JOB", "/two")] {
                let gate = gate.clone();
                let file = &file;
                scope.spawn(move || {
                    let db = ConfigDb::open_at(file).unwrap();
                    gate.wait();
                    db.add_command(cmd, dir).unwrap();
                });
            }
        });
        let rows: i64 = db
            .conn
            .query_row("SELECT count(*) FROM history", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 1);
        let (name, dir, lock): (String, String, i64) = db
            .conn
            .query_row("SELECT name,data,lock FROM history", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap();
        assert!(matches!(
            (name.as_str(), dir.as_str(), lock),
            ("echo job", "/one", 1) | ("ECHO JOB", "/two", 1)
        ));
        drop(db);
        std::fs::remove_file(file).unwrap();
    }
}
