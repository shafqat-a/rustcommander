//! Far file types and their six independently enabled commands.
use super::{io_err, ConfigDb};
use crate::config::Association;
use rusqlite::params;
use std::io;

impl ConfigDb {
    pub(crate) fn associations(&self, legacy: &[Association]) -> io::Result<Vec<Association>> {
        if !self.get_bool("Meta", "FileTypesImported", false) {
            self.atomic(|| {
                let count: i64 = self
                    .conn
                    .query_row("SELECT count(*) FROM filetypes", [], |r| r.get(0))
                    .map_err(io_err)?;
                if count == 0 {
                    for association in legacy {
                        self.write_association(None, association)?;
                    }
                }
                self.set_bool("Meta", "FileTypesImported", true)
            })?;
        }
        self.read_associations()
    }

    fn read_associations(&self) -> io::Result<Vec<Association>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id,COALESCE(mask,''),COALESCE(description,''),
            commands.type, commands.enabled, COALESCE(command,'') FROM filetypes
            LEFT JOIN commands ON commands.ft_id=filetypes.id ORDER BY weight,id,commands.type",
            )
            .map_err(io_err)?;
        let mut rows = stmt.query([]).map_err(io_err)?;
        let mut result: Vec<Association> = Vec::new();
        while let Some(row) = rows.next().map_err(io_err)? {
            let id = row.get(0).map_err(io_err)?;
            if result.last().is_none_or(|a| a.db_id != Some(id)) {
                result.push(Association {
                    db_id: Some(id),
                    mask: row.get(1).map_err(io_err)?,
                    description: row.get(2).map_err(io_err)?,
                    ..Default::default()
                });
            }
            let association = result.last_mut().unwrap();
            let Some(kind) = row.get::<_, Option<usize>>(3).map_err(io_err)? else {
                continue;
            };
            let command = match kind {
                0 => &mut association.command,
                1 => &mut association.alternate_execute,
                2 => &mut association.view,
                3 => &mut association.alternate_view,
                4 => &mut association.edit,
                5 => &mut association.alternate_edit,
                _ => continue,
            };
            *command = row.get(5).map_err(io_err)?;
            association.disabled[kind] = !row.get::<_, bool>(4).map_err(io_err)?;
        }
        Ok(result)
    }

    fn write_association(
        &self,
        existing: Option<i64>,
        association: &Association,
    ) -> io::Result<()> {
        let id = if let Some(id) = existing {
            let changed = self
                .conn
                .execute(
                    "UPDATE filetypes SET mask=?1,description=?2 WHERE id=?3",
                    params![association.mask, association.description, id],
                )
                .map_err(io_err)?;
            if changed == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "This association has been removed.",
                ));
            }
            id
        } else {
            self.conn.execute("INSERT INTO filetypes(weight,mask,description) SELECT COALESCE(MAX(weight),0)+1,?1,?2 FROM filetypes",
                params![association.mask,association.description]).map_err(io_err)?;
            self.conn.last_insert_rowid()
        };
        for (kind, command) in association.commands().iter().enumerate() {
            self.conn.execute("INSERT OR REPLACE INTO commands(ft_id,type,enabled,command) VALUES(?1,?2,?3,?4)",
                params![id,kind,!association.disabled[kind],command]).map_err(io_err)?;
        }
        Ok(())
    }

    pub(crate) fn change_association(
        &self,
        existing: Option<i64>,
        new: Option<&Association>,
    ) -> io::Result<Vec<Association>> {
        self.atomic(|| {
            if let Some(association) = new {
                self.write_association(existing, association)?;
            } else {
                self.conn
                    .execute("DELETE FROM filetypes", [])
                    .map_err(io_err)?;
            }
            self.read_associations()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filetypes_import_only_once_and_edits_preserve_other_records() {
        let db = ConfigDb::open_at(std::path::Path::new(":memory:")).unwrap();
        let old: Association =
            serde_json::from_str(r#"{"mask":"*.old","command":"run !.!"}"#).unwrap();
        let mut first = db
            .associations(std::slice::from_ref(&old))
            .unwrap()
            .remove(0);
        let next = Association {
            mask: "*.new".into(),
            view: "cat !.!".into(),
            ..Default::default()
        };
        db.change_association(None, Some(&next)).unwrap();
        first.edit = "edit !.!".into();
        first.disabled[0] = true;
        let saved = db.change_association(first.db_id, Some(&first)).unwrap();
        assert_eq!(saved.len(), 2);
        assert!(saved[0].disabled[0]);
        assert_eq!(saved[0].edit, "edit !.!");
        assert_eq!(saved[1].view, "cat !.!");
        db.change_association(None, None).unwrap();
        assert!(db.associations(&[old]).unwrap().is_empty());
    }
}
