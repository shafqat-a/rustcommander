//! Description records for successfully completed top-level disk job items.
use super::{DizList, FlushOutcome};
use crate::config::DizSettings;
use crate::filelist::{Entry, FileList, Place, SelectionItem};
use crate::platform::fs;
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
struct Record {
    name: String,
    short_name: String,
    destination: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub(crate) struct DescriptionUpdates {
    settings: DizSettings,
    source_dir: PathBuf,
    source: Result<DizList, String>,
    remove_source: bool,
    planned: HashMap<SelectionItem, Record>,
    completed: Vec<Record>,
}

impl DescriptionUpdates {
    pub(crate) fn prepare(panel: &FileList, remove_source: bool) -> Option<Self> {
        let Place::Dir(dir) = &panel.place else {
            return None;
        };
        if !panel.should_update_diz() {
            return None;
        }
        let settings = panel.opt.diz.clone();
        let mut list = DizList::new();
        // A move may take the source description file with it.
        let source = list
            .read(dir, None, &settings, true)
            .map(|()| list)
            .map_err(|err| format!("{}: {err}", dir.display()));
        Some(Self {
            settings,
            source_dir: dir.clone(),
            source,
            remove_source,
            planned: HashMap::new(),
            completed: Vec::new(),
        })
    }

    pub(crate) fn plan(&mut self, entry: &Entry, destination: Option<&Path>) {
        if let Ok(source) = &self.source {
            if source
                .lines(&entry.info.name, &entry.info.alt_name)
                .is_none()
            {
                return;
            }
        }
        self.planned.insert(
            entry.selection_item(),
            Record {
                name: entry.info.name.clone(),
                short_name: entry.info.alt_name.clone(),
                destination: destination.map(Path::to_owned),
            },
        );
    }

    pub(crate) fn complete_transfer(&mut self, item: SelectionItem, destination: &Path) {
        if let Some(record) = self.planned.get(&item) {
            let mut completed = record.clone();
            completed.destination = Some(destination.into());
            self.completed.push(completed);
        }
    }
    pub(crate) fn complete(&mut self, item: SelectionItem) {
        if let Some(record) = self.planned.remove(&item) {
            self.completed.push(record);
        }
    }

    /// Returns the file requiring confirmation. Each retry reads current bytes again.
    pub(crate) fn flush(&mut self, confirmed_path: Option<&Path>) -> io::Result<Option<PathBuf>> {
        if self.completed.is_empty() {
            return Ok(None);
        }
        let source = self
            .source
            .as_ref()
            .map_err(|err| io::Error::other(err.clone()))?;
        while let Some(dir) = self
            .completed
            .iter()
            .filter_map(|r| r.destination.as_deref()?.parent())
            .next()
            .map(Path::to_owned)
        {
            let mut dest = DizList::new();
            dest.read(&dir, None, &self.settings, true)?;
            let rename_in_place = self.remove_source
                && (dir == self.source_dir
                    || fs::get_long_path_name(&dir)? == fs::get_long_path_name(&self.source_dir)?);
            if rename_in_place {
                // The new long name can be the old record's short-name alias.
                for record in &self.completed {
                    dest.erase(&record.name, &record.short_name);
                }
            }
            for record in &self.completed {
                let Some(path) = record
                    .destination
                    .as_ref()
                    .filter(|p| p.parent() == Some(&dir))
                else {
                    continue;
                };
                let Some(name) = path.file_name().map(|s| s.to_string_lossy()) else {
                    continue;
                };
                let short = fs::short_dos_name(&name);
                source.copy_diz(&record.name, &record.short_name, &name, &short, &mut dest);
            }
            if let Some(path) = flush_or_confirm(&mut dest, &dir, &self.settings, confirmed_path)? {
                return Ok(Some(path));
            }
            if rename_in_place {
                self.remove_source = false;
            }
            for record in &mut self.completed {
                if record.destination.as_deref().and_then(Path::parent) == Some(&dir) {
                    record.destination = None;
                }
            }
        }
        if self.remove_source {
            let mut current = DizList::new();
            current.read(&self.source_dir, None, &self.settings, true)?;
            for record in &self.completed {
                current.erase(&record.name, &record.short_name);
            }
            return flush_or_confirm(
                &mut current,
                &self.source_dir,
                &self.settings,
                confirmed_path,
            );
        }
        Ok(None)
    }
}

fn flush_or_confirm(
    diz: &mut DizList,
    dir: &Path,
    settings: &DizSettings,
    confirmed: Option<&Path>,
) -> io::Result<Option<PathBuf>> {
    let mut requested = None;
    let outcome = diz.flush(dir, None, settings, |path| {
        if Some(path) == confirmed {
            return true;
        }
        requested = Some(path.to_owned());
        false
    })?;
    Ok(if outcome == FlushOutcome::Declined {
        requested
    } else {
        None
    })
}
