//! `far.db` tables used by the options dialogs. JSON is imported once.

mod associations;
pub(crate) mod command_history;
pub(crate) mod positions;

use std::io;
use std::path::Path;

use rusqlite::OptionalExtension;

pub(crate) const SCAFFOLD_KEY: &str = "Scaffold";
pub(crate) const IMPORT_KEY: &str = "Meta";
pub(crate) const IMPORT_NAME: &str = "ScaffoldImported";
pub(crate) const IMPORT_MARKER: &str = "1";
pub(crate) const DOCUMENT_NAME: &str = "json";

const SET_VALUE: &str = "REPLACE INTO general_config (key, name, value) VALUES (?1, ?2, ?3)";
const GET_VALUE: &str = "SELECT value FROM general_config WHERE key=?1 AND name=?2";
const DELETE_VALUE: &str = "DELETE FROM general_config WHERE key=?1 AND name=?2";
const LIST_VALUES: &str = "SELECT name, value FROM general_config WHERE key=?1";

// Foreign keys are on before `table_keys` and `filetypes` so the root row and cascades stick.
const SCHEMA: &str = "
PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS general_config(key TEXT NOT NULL, name TEXT NOT NULL, value BLOB, PRIMARY KEY (key, name));
CREATE TABLE IF NOT EXISTS table_keys(id INTEGER PRIMARY KEY, parent_id INTEGER NOT NULL, name TEXT NOT NULL, description TEXT, FOREIGN KEY(parent_id) REFERENCES table_keys(id) ON UPDATE CASCADE ON DELETE CASCADE, UNIQUE (parent_id,name));
CREATE TABLE IF NOT EXISTS table_values(key_id INTEGER NOT NULL, name TEXT NOT NULL, value BLOB, FOREIGN KEY(key_id) REFERENCES table_keys(id) ON UPDATE CASCADE ON DELETE CASCADE, PRIMARY KEY (key_id, name), CHECK (key_id <> 0));
INSERT OR IGNORE INTO table_keys VALUES (0,0,'','Root - do not edit');
CREATE TABLE IF NOT EXISTS colors(name TEXT NOT NULL PRIMARY KEY, value BLOB);
CREATE TABLE IF NOT EXISTS filetypes(id INTEGER PRIMARY KEY, weight INTEGER NOT NULL, mask TEXT, description TEXT);
CREATE TABLE IF NOT EXISTS commands(ft_id INTEGER NOT NULL, type INTEGER NOT NULL, enabled INTEGER NOT NULL, command TEXT, FOREIGN KEY(ft_id) REFERENCES filetypes(id) ON UPDATE CASCADE ON DELETE CASCADE, PRIMARY KEY (ft_id, type));
CREATE TABLE IF NOT EXISTS history(id INTEGER PRIMARY KEY, kind INTEGER NOT NULL, key TEXT NOT NULL, type INTEGER NOT NULL, lock INTEGER NOT NULL, name TEXT NOT NULL, time INTEGER NOT NULL, guid TEXT NOT NULL, file TEXT NOT NULL, data TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS history_idx1 ON history (kind, key);
CREATE INDEX IF NOT EXISTS history_idx2 ON history (kind, key, time);
CREATE INDEX IF NOT EXISTS history_idx3 ON history (kind, key, lock DESC, time DESC);
CREATE INDEX IF NOT EXISTS history_idx4 ON history (kind, key, time DESC);
CREATE TABLE IF NOT EXISTS editorposition_history(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, time INTEGER NOT NULL, line INTEGER NOT NULL, linepos INTEGER NOT NULL, screenline INTEGER NOT NULL, leftpos INTEGER NOT NULL, codepage INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS editorbookmarks_history(pid INTEGER NOT NULL REFERENCES editorposition_history(id) ON UPDATE CASCADE ON DELETE CASCADE, num INTEGER NOT NULL, line INTEGER NOT NULL, linepos INTEGER NOT NULL, screenline INTEGER NOT NULL, leftpos INTEGER NOT NULL, PRIMARY KEY(pid,num));
CREATE INDEX IF NOT EXISTS editorposition_history_idx1 ON editorposition_history(time DESC);
CREATE TABLE IF NOT EXISTS viewerposition_history(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, time INTEGER NOT NULL, filepos INTEGER NOT NULL, leftpos INTEGER NOT NULL, hex INTEGER NOT NULL, codepage INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS viewerbookmarks_history(pid INTEGER NOT NULL REFERENCES viewerposition_history(id) ON UPDATE CASCADE ON DELETE CASCADE, num INTEGER NOT NULL, filepos INTEGER NOT NULL, leftpos INTEGER NOT NULL, PRIMARY KEY(pid,num));
CREATE INDEX IF NOT EXISTS viewerposition_history_idx1 ON viewerposition_history(time DESC);
";

pub struct ConfigDb {
    conn: rusqlite::Connection,
}

impl ConfigDb {
    pub fn open() -> io::Result<Self> {
        crate::platform::env::ensure_dirs();
        Self::open_at(&crate::platform::env::config_dir().join("far.db"))
    }

    pub fn open_at(path: &Path) -> io::Result<Self> {
        let conn = rusqlite::Connection::open(path).map_err(io_err)?;
        conn.execute_batch(SCHEMA).map_err(io_err)?;
        Ok(Self { conn })
    }

    /// Far HISTORYTYPE_DIALOG uses kind 3 and HR_DEFAULT uses type 0.
    pub fn last_dialog_history(&self, key: &str) -> Option<String> {
        self.conn
            .query_row(
                "SELECT name FROM history WHERE kind=3 AND key=?1 ORDER BY time DESC,id DESC LIMIT 1",
                [key],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    pub(crate) fn dialog_history(&self, key: &str) -> io::Result<Vec<String>> {
        let mut query = self.conn.prepare("SELECT name FROM history WHERE kind=3 AND key=?1 ORDER BY time DESC,id DESC").map_err(io_err)?;
        let rows = query.query_map([key], |row| row.get(0)).map_err(io_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(io_err)
    }

    pub fn save_dialog_history(&self, key: &str, name: &str) -> io::Result<()> {
        let ticks = history_ticks();
        let tx = self.conn.unchecked_transaction().map_err(io_err)?;
        let updated = tx
            .execute(
                "UPDATE history SET time=?3 WHERE id=(SELECT id FROM history
                 WHERE kind=3 AND key=?1 AND type=0 AND name=?2 AND guid='' AND file='' AND data=''
                 ORDER BY time DESC,id DESC LIMIT 1)",
                rusqlite::params![key, name, ticks],
            )
            .map_err(io_err)?;
        if updated == 0 {
            tx.execute(
                "INSERT INTO history(kind,key,type,lock,name,time,guid,file,data)
                     VALUES(3,?1,0,0,?2,?3,'','','')",
                rusqlite::params![key, name, ticks],
            )
            .map_err(io_err)?;
        }
        tx.commit().map_err(io_err)
    }

    pub fn get_string(&self, key: &str, name: &str) -> Option<String> {
        string_value(self.raw_value(key, name).ok()??)
    }

    pub fn set_string(&self, key: &str, name: &str, value: &str) -> io::Result<()> {
        self.set_raw(key, name, value)
    }

    pub fn delete_string(&self, key: &str, name: &str) -> io::Result<()> {
        self.conn
            .execute(DELETE_VALUE, rusqlite::params![key, name])
            .map_err(io_err)?;
        Ok(())
    }

    /// String rows for one `general_config` key, in storage order. Integers are skipped.
    pub fn list_strings(&self, key: &str) -> io::Result<Vec<(String, String)>> {
        let mut stmt = self.conn.prepare(LIST_VALUES).map_err(io_err)?;
        let mut rows = stmt.query(rusqlite::params![key]).map_err(io_err)?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(io_err)? {
            let name: String = row.get(0).map_err(io_err)?;
            let value: rusqlite::types::Value = row.get(1).map_err(io_err)?;
            if let Some(text) = string_value(value) {
                out.push((name, text));
            }
        }
        Ok(out)
    }

    pub fn get_bool(&self, key: &str, name: &str, default: bool) -> bool {
        match self.raw_value(key, name) {
            Ok(Some(rusqlite::types::Value::Integer(value))) => value != 0,
            _ => default,
        }
    }

    pub fn set_bool(&self, key: &str, name: &str, value: bool) -> io::Result<()> {
        self.set_raw(key, name, if value { 1i64 } else { 0i64 })
    }

    /// Missing row, or a value that is not an integer, returns `default`.
    pub fn get_i64(&self, key: &str, name: &str, default: i64) -> i64 {
        self.get_optional_i64(key, name).unwrap_or(default)
    }

    pub fn get_optional_i64(&self, key: &str, name: &str) -> Option<i64> {
        match self.raw_value(key, name) {
            Ok(Some(rusqlite::types::Value::Integer(value))) => Some(value),
            _ => None,
        }
    }

    pub fn set_i64(&self, key: &str, name: &str, value: i64) -> io::Result<()> {
        self.set_raw(key, name, value)
    }

    /// One `colors` blob. A missing row, or a value that is not a blob, is `None`.
    pub fn get_color(&self, name: &str) -> Option<Vec<u8>> {
        self.conn
            .query_row(
                "SELECT value FROM colors WHERE name=?1",
                rusqlite::params![name],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    pub fn set_color(&self, name: &str, value: &[u8]) -> io::Result<()> {
        self.conn
            .execute(
                "REPLACE INTO colors (name, value) VALUES (?1, ?2)",
                rusqlite::params![name, value],
            )
            .map_err(io_err)?;
        Ok(())
    }

    /// Commit all steps together, rolling back on error.
    pub(crate) fn atomic<T>(&self, write: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
        let transaction = self.conn.unchecked_transaction().map_err(io_err)?;
        let result = write()?;
        transaction.commit().map_err(io_err)?;
        Ok(result)
    }

    /// Child of `parent` named `name`. `parent` 0 is the root row.
    /// Pass `create` to insert the row when it is missing. Never returns id 0.
    pub fn child_key(&self, parent: i64, name: &str, create: bool) -> io::Result<Option<i64>> {
        if let Some(id) = self.find_child(parent, name)? {
            return Ok(Some(id));
        }
        if !create {
            return Ok(None);
        }
        self.conn
            .execute(
                "INSERT INTO table_keys (parent_id, name, description) VALUES (?1, ?2, NULL)",
                rusqlite::params![parent, name],
            )
            .map_err(io_err)?;
        let id = self.conn.last_insert_rowid();
        if id == 0 {
            return Err(io::Error::new(
                io::ErrorKind::Other,
                "table key id 0 is reserved",
            ));
        }
        Ok(Some(id))
    }

    /// One `table_values` cell. Text stays text. An integer stays an integer.
    pub fn get_value(&self, key_id: i64, name: &str) -> Option<StoredValue> {
        let value = self
            .conn
            .query_row(
                "SELECT value FROM table_values WHERE key_id=?1 AND name=?2",
                rusqlite::params![key_id, name],
                |row| row.get(0),
            )
            .optional()
            .ok()??;
        match value {
            rusqlite::types::Value::Text(text) => Some(StoredValue::Text(text)),
            rusqlite::types::Value::Integer(value) => Some(StoredValue::Integer(value)),
            rusqlite::types::Value::Blob(bytes) => {
                String::from_utf8(bytes).ok().map(StoredValue::Text)
            }
            _ => None,
        }
    }

    pub fn set_value(&self, key_id: i64, name: &str, value: &StoredValue) -> io::Result<()> {
        let updated = match value {
            StoredValue::Text(text) => self.conn.execute(
                "REPLACE INTO table_values (key_id, name, value) VALUES (?1, ?2, ?3)",
                rusqlite::params![key_id, name, text],
            ),
            StoredValue::Integer(value) => self.conn.execute(
                "REPLACE INTO table_values (key_id, name, value) VALUES (?1, ?2, ?3)",
                rusqlite::params![key_id, name, value],
            ),
        };
        updated.map_err(io_err)?;
        Ok(())
    }

    /// One `table_values` blob. Text and integers stay on `get_value`.
    pub fn get_blob(&self, key_id: i64, name: &str) -> Option<Vec<u8>> {
        let value = self
            .conn
            .query_row(
                "SELECT value FROM table_values WHERE key_id=?1 AND name=?2",
                rusqlite::params![key_id, name],
                |row| row.get(0),
            )
            .optional()
            .ok()??;
        match value {
            rusqlite::types::Value::Blob(bytes) => Some(bytes),
            _ => None,
        }
    }

    pub fn set_blob(&self, key_id: i64, name: &str, value: &[u8]) -> io::Result<()> {
        self.conn
            .execute(
                "REPLACE INTO table_values (key_id, name, value) VALUES (?1, ?2, ?3)",
                rusqlite::params![key_id, name, value],
            )
            .map_err(io_err)?;
        Ok(())
    }

    /// Children of `parent`, excluding the root row. Order is not by name.
    pub fn list_children(&self, parent: i64) -> io::Result<Vec<(i64, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name FROM table_keys WHERE parent_id=?1 AND id<>0")
            .map_err(io_err)?;
        let mut rows = stmt.query(rusqlite::params![parent]).map_err(io_err)?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(io_err)? {
            let id: i64 = row.get(0).map_err(io_err)?;
            let name: String = row.get(1).map_err(io_err)?;
            out.push((id, name));
        }
        Ok(out)
    }

    /// Delete one key. The root row is refused. Children and values cascade.
    pub fn delete_key(&self, id: i64) -> io::Result<()> {
        if id == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "cannot delete the root key",
            ));
        }
        self.conn
            .execute(
                "DELETE FROM table_keys WHERE id=?1 AND id<>0",
                rusqlite::params![id],
            )
            .map_err(io_err)?;
        Ok(())
    }

    fn find_child(&self, parent: i64, name: &str) -> io::Result<Option<i64>> {
        self.conn
            .query_row(
                "SELECT id FROM table_keys WHERE parent_id=?1 AND name=?2 AND id<>0",
                rusqlite::params![parent, name],
                |row| row.get(0),
            )
            .optional()
            .map_err(io_err)
    }

    pub fn import_scaffold_json(&self, json_path: &Path) -> io::Result<bool> {
        if self.imported() {
            return Ok(false);
        }
        let bytes = match crate::platform::fs::read_bytes(json_path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(err) => return Err(err),
        };
        let text = String::from_utf8(bytes)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        let value: serde_json::Value = serde_json::from_str(&text)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        let Some(map) = value.as_object() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "scaffold json must be an object",
            ));
        };

        self.conn.execute_batch("BEGIN").map_err(io_err)?;
        let finished = (|| -> io::Result<()> {
            for (name, item) in map {
                let Some(stored) = scaffold_text(item) else {
                    continue;
                };
                self.set_string(SCAFFOLD_KEY, name, &stored)?;
            }
            self.set_string(IMPORT_KEY, IMPORT_NAME, IMPORT_MARKER)?;
            Ok(())
        })();
        match finished {
            Ok(()) => {
                if let Err(err) = self.conn.execute_batch("COMMIT") {
                    let _ = self.conn.execute_batch("ROLLBACK");
                    return Err(io_err(err));
                }
            }
            Err(err) => {
                let _ = self.conn.execute_batch("ROLLBACK");
                return Err(err);
            }
        }
        Ok(true)
    }

    fn imported(&self) -> bool {
        self.get_string(IMPORT_KEY, IMPORT_NAME).as_deref() == Some(IMPORT_MARKER)
    }

    fn raw_value(&self, key: &str, name: &str) -> rusqlite::Result<Option<rusqlite::types::Value>> {
        self.conn
            .query_row(GET_VALUE, rusqlite::params![key, name], |row| row.get(0))
            .optional()
    }

    fn set_raw(&self, key: &str, name: &str, value: impl rusqlite::ToSql) -> io::Result<()> {
        self.conn
            .execute(SET_VALUE, rusqlite::params![key, name, value])
            .map_err(io_err)?;
        Ok(())
    }
}

fn string_value(value: rusqlite::types::Value) -> Option<String> {
    match value {
        rusqlite::types::Value::Text(text) => Some(text),
        rusqlite::types::Value::Blob(bytes) => String::from_utf8(bytes).ok(),
        _ => None,
    }
}

fn scaffold_text(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::Bool(true) => Some("true".to_string()),
        serde_json::Value::Bool(false) => Some("false".to_string()),
        serde_json::Value::Number(number) => Some(number.to_string()),
        serde_json::Value::String(text) => Some(text.clone()),
        _ => None,
    }
}

// Far stores 100-nanosecond ticks since 1601.
pub(crate) fn history_ticks() -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    (now.as_nanos() / 100) as i64 + 116_444_736_000_000_000
}

fn io_err(err: rusqlite::Error) -> io::Error {
    io::Error::new(io::ErrorKind::Other, err)
}

/// One `table_values` cell. Strings are text. Far mode flags are an integer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoredValue {
    Text(String),
    Integer(i64),
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::ConfigDb;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(label: &str) -> Self {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0);
            let dir = crate::platform::env::temp_dir().join(format!("rc-configdb-{label}-{stamp}"));
            crate::platform::fs::create_dir(&dir).unwrap();
            Self(dir)
        }

        fn db_path(&self) -> PathBuf {
            self.0.join("far.db")
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = crate::platform::fs::remove_tree(&self.0);
        }
    }

    fn open_db(scratch: &Scratch) -> ConfigDb {
        ConfigDb::open_at(&scratch.db_path()).unwrap()
    }

    #[test]
    fn bool_is_integer_zero_or_one_and_survives_reopen() {
        let scratch = Scratch::new("bool");
        let path = scratch.db_path();
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert!(db.get_bool("SystemSettings", "DeleteToRecycleBin", true));
            db.set_bool("SystemSettings", "DeleteToRecycleBin", false)
                .unwrap();
            assert!(!db.get_bool("SystemSettings", "DeleteToRecycleBin", true));
            assert_eq!(
                db.get_string("SystemSettings", "DeleteToRecycleBin"),
                None,
                "bools are integers, not the text true/false"
            );
            let kind: String = db
                .conn
                .query_row(
                    "SELECT typeof(value) FROM general_config WHERE key='SystemSettings' AND name='DeleteToRecycleBin'",
                    (),
                    |row| row.get(0),
                )
                .unwrap();
            let stored: i64 = db
                .conn
                .query_row(
                    "SELECT value FROM general_config WHERE key='SystemSettings' AND name='DeleteToRecycleBin'",
                    (),
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(kind, "integer");
            assert_eq!(stored, 0);
            db.set_bool("SystemSettings", "DeleteToRecycleBin", true)
                .unwrap();
        }
        let db = ConfigDb::open_at(&path).unwrap();
        assert!(db.get_bool("SystemSettings", "DeleteToRecycleBin", false));
        let stored: i64 = db
            .conn
            .query_row(
                "SELECT value FROM general_config WHERE key='SystemSettings' AND name='DeleteToRecycleBin'",
                (),
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stored, 1);
    }

    #[test]
    fn string_roundtrip_and_blob_text() {
        let scratch = Scratch::new("text");
        let db = open_db(&scratch);
        db.set_string("SystemSettings", "Title", "Far").unwrap();
        assert_eq!(
            db.get_string("SystemSettings", "Title").as_deref(),
            Some("Far")
        );
        db.conn
            .execute(
                "INSERT INTO general_config (key, name, value) VALUES ('Blob', 'raw', X'68656C6C6F')",
                (),
            )
            .unwrap();
        assert_eq!(db.get_string("Blob", "raw").as_deref(), Some("hello"));
        db.conn
            .execute(
                "INSERT INTO general_config (key, name, value) VALUES ('Blob', 'bad', X'FF')",
                (),
            )
            .unwrap();
        assert_eq!(db.get_string("Blob", "bad"), None);
    }

    #[test]
    fn import_scaffold_json_once_and_missing_file_skips_marker() {
        let scratch = Scratch::new("import");
        let db = open_db(&scratch);
        let missing = scratch.0.join("missing.json");
        assert_eq!(db.import_scaffold_json(&missing).unwrap(), false);
        assert_eq!(db.get_string("Meta", "ScaffoldImported"), None);

        let json_path = scratch.0.join("config.json");
        write_json(&json_path, b"[]");
        assert!(db.import_scaffold_json(&json_path).is_err());
        assert_eq!(db.get_string("Meta", "ScaffoldImported"), None);
        write_json(&json_path, b"{");
        assert!(db.import_scaffold_json(&json_path).is_err());
        assert_eq!(db.get_string("Meta", "ScaffoldImported"), None);

        write_json(
            &json_path,
            br#"{"DeleteToRecycleBin":false,"count":3,"title":"far","flag":true,"nested":{"a":1},"list":[1],"nothing":null}"#,
        );
        assert_eq!(db.import_scaffold_json(&json_path).unwrap(), true);
        assert_eq!(
            db.get_string("Scaffold", "DeleteToRecycleBin").as_deref(),
            Some("false")
        );
        assert_eq!(db.get_string("Scaffold", "count").as_deref(), Some("3"));
        assert_eq!(db.get_string("Scaffold", "title").as_deref(), Some("far"));
        assert_eq!(db.get_string("Scaffold", "flag").as_deref(), Some("true"));
        assert_eq!(db.get_string("Scaffold", "nested"), None);
        assert_eq!(db.get_string("Scaffold", "list"), None);
        assert_eq!(db.get_string("Scaffold", "nothing"), None);
        assert_eq!(
            db.get_string("Meta", "ScaffoldImported").as_deref(),
            Some("1")
        );
        assert!(db.get_bool("Scaffold", "DeleteToRecycleBin", true));

        db.set_string("Scaffold", "title", "edited").unwrap();
        write_json(
            &json_path,
            br#"{"DeleteToRecycleBin":true,"count":9,"title":"other","extra":"new"}"#,
        );
        assert_eq!(db.import_scaffold_json(&json_path).unwrap(), false);
        assert_eq!(
            db.get_string("Scaffold", "title").as_deref(),
            Some("edited")
        );
        assert_eq!(
            db.get_string("Scaffold", "DeleteToRecycleBin").as_deref(),
            Some("false")
        );
        assert_eq!(db.get_string("Scaffold", "count").as_deref(), Some("3"));
        assert_eq!(db.get_string("Scaffold", "extra"), None);

        let db_path = scratch.db_path();
        drop(db);
        let db = ConfigDb::open_at(&db_path).unwrap();
        assert_eq!(
            db.get_string("Scaffold", "title").as_deref(),
            Some("edited")
        );
        assert_eq!(
            db.get_string("Meta", "ScaffoldImported").as_deref(),
            Some("1")
        );
        assert_eq!(db.import_scaffold_json(&json_path).unwrap(), false);
        assert_eq!(
            db.get_string("Scaffold", "title").as_deref(),
            Some("edited")
        );
    }

    #[test]
    fn schema_has_far_tables_root_key_and_foreign_keys() {
        let scratch = Scratch::new("schema");
        let db = open_db(&scratch);
        let fk: i64 = db
            .conn
            .query_row("PRAGMA foreign_keys", (), |row| row.get(0))
            .unwrap();
        assert_eq!(fk, 1);

        let mut found = Vec::new();
        let mut stmt = db
            .conn
            .prepare("SELECT name, type FROM sqlite_master")
            .unwrap();
        let mut rows = stmt.query(()).unwrap();
        while let Some(row) = rows.next().unwrap() {
            let name: String = row.get(0).unwrap();
            let kind: String = row.get(1).unwrap();
            found.push((name, kind));
        }
        let has = |name: &str, kind: &str| found.iter().any(|(n, k)| n == name && k == kind);
        for name in [
            "general_config",
            "table_keys",
            "table_values",
            "colors",
            "filetypes",
            "commands",
            "history",
        ] {
            assert!(has(name, "table"), "missing table {name}");
        }
        for name in [
            "history_idx1",
            "history_idx2",
            "history_idx3",
            "history_idx4",
        ] {
            assert!(has(name, "index"), "missing index {name}");
        }
        for name in [
            "editorposition_history",
            "viewerposition_history",
            "editorbookmarks_history",
            "viewerbookmarks_history",
        ] {
            assert!(has(name, "table"), "missing position table {name}");
        }

        let (parent, name, description): (i64, String, String) = db
            .conn
            .query_row(
                "SELECT parent_id, name, description FROM table_keys WHERE id=0",
                (),
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(parent, 0);
        assert_eq!(name, "");
        assert_eq!(description, "Root - do not edit");

        assert!(
            db.conn
                .execute(
                    "INSERT INTO commands (ft_id, type, enabled, command) VALUES (99, 0, 1, 'nope')",
                    (),
                )
                .is_err(),
            "foreign keys must reject a command with no filetype"
        );
        assert!(db
            .conn
            .execute(
                "INSERT INTO table_values (key_id, name, value) VALUES (0, 'x', 'y')",
                (),
            )
            .is_err());

        let idx3: String = db
            .conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE name='history_idx3'",
                (),
                |row| row.get(0),
            )
            .unwrap();
        assert!(idx3.contains("lock DESC, time DESC"));
        let idx4: String = db
            .conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE name='history_idx4'",
                (),
                |row| row.get(0),
            )
            .unwrap();
        assert!(idx4.contains("time DESC"));
        let general: String = db
            .conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE name='general_config'",
                (),
                |row| row.get(0),
            )
            .unwrap();
        assert!(general.contains(
            "general_config(key TEXT NOT NULL, name TEXT NOT NULL, value BLOB, PRIMARY KEY (key, name))"
        ));
        let history: String = db
            .conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE name='history'",
                (),
                |row| row.get(0),
            )
            .unwrap();
        assert!(history.contains(
            "history(id INTEGER PRIMARY KEY, kind INTEGER NOT NULL, key TEXT NOT NULL, type INTEGER NOT NULL, lock INTEGER NOT NULL, name TEXT NOT NULL, time INTEGER NOT NULL, guid TEXT NOT NULL, file TEXT NOT NULL, data TEXT NOT NULL)"
        ));
        let keys: String = db
            .conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE name='table_keys'",
                (),
                |row| row.get(0),
            )
            .unwrap();
        assert!(keys.contains(
            "FOREIGN KEY(parent_id) REFERENCES table_keys(id) ON UPDATE CASCADE ON DELETE CASCADE"
        ));
        let commands: String = db
            .conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE name='commands'",
                (),
                |row| row.get(0),
            )
            .unwrap();
        assert!(commands.contains(
            "FOREIGN KEY(ft_id) REFERENCES filetypes(id) ON UPDATE CASCADE ON DELETE CASCADE"
        ));
    }

    fn write_json(path: &Path, bytes: &[u8]) {
        crate::platform::fs::write_bytes(path, bytes).unwrap();
    }
}
