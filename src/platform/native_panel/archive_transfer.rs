//! Stage regular archive members one at a time for the ordinary copy job.
//! A second archive handle keeps the user's panel, selection and cursor intact.
use super::{string, transfer::TempDir, NativePanel};
use crate::{
    filelist::{
        provider::{PanelItem, PanelProvider},
        Entry, ItemSource,
    },
    platform::{
        fs_move::Source,
        native_analysis::{Opened, Probes},
    },
};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

#[derive(Clone, Debug)]
enum Pending {
    Read(PathBuf),
    Parent,
}

#[derive(Clone, Debug)]
pub(crate) struct ArchiveStage {
    root: Rc<TempDir>,
    reader: Rc<NativePanel>,
    pub(crate) container: PathBuf,
    source: Source,
    destination: Option<Source>,
    missing_directories: Vec<PathBuf>,
    directory: PathBuf,
    pending: Vec<Pending>,
    rows: HashMap<String, PanelItem>,
}

fn valid_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['/', '\\', '\0'])
}

impl NativePanel {
    pub(crate) fn archive_path(&self) -> Option<PathBuf> {
        let path = unsafe { string(self.info().host_file) };
        (!path.is_empty() && unsafe { self.plugin.symbol::<*const ()>(b"AnalyseW\0").is_some() })
            .then(|| path.into())
    }
}

impl ArchiveStage {
    pub(crate) fn new(panel: &NativePanel, entries: &mut [Entry]) -> Result<Self, String> {
        let container = panel.archive_path().ok_or("Missing archive path")?;
        let source = Source::capture_followed(&container).map_err(|e| e.to_string())?;
        let probe = Probes::collect(std::slice::from_ref(&panel.plugin), &container, false, 0)
            .ok_or("The archive is no longer available")?;
        let Opened::Panel(plugin, handle) = probe.open(0) else {
            return Err("Could not reopen archive".into());
        };
        let mut reader = NativePanel::new(plugin, handle);
        reader.keep_archive_backing(panel.archive_backing.clone());
        let reader = Rc::new(reader);
        for dir in panel
            .current_directory()
            .split('/')
            .filter(|s| !s.is_empty())
        {
            if !valid_name(dir) || !reader.set_directory(dir, None) {
                return Err("Could not reopen archive directory".into());
            }
        }
        let root = Rc::new(TempDir::new()?);
        let mut pending = Vec::new();
        for entry in entries.iter_mut().rev() {
            if !valid_name(&entry.info.name) || entry.info.is_symlink {
                return Err("Invalid archive entry".into());
            }
            pending.push(Pending::Read(PathBuf::from(&entry.info.name)));
            entry.info.path = root.0.join(&entry.info.name);
            entry.source = ItemSource::Disk;
        }
        let mut stage = Self {
            root,
            reader,
            source,
            destination: None,
            missing_directories: Vec::new(),
            directory: PathBuf::from(panel.current_directory()),
            container,
            pending,
            rows: HashMap::new(),
        };
        stage.refresh()?;
        Ok(stage)
    }

    pub(crate) fn display_source(&self, path: &Path) -> PathBuf {
        match path.strip_prefix(&self.root.0) {
            Ok(relative) => self.container.join(&self.directory).join(relative),
            Err(_) => path.to_owned(),
        }
    }

    pub(crate) fn pin_destination(&mut self, directory: &Path) -> Result<(), String> {
        for ancestor in directory.ancestors() {
            match fs::metadata(ancestor) {
                Ok(meta) if meta.is_dir() => {
                    self.destination =
                        Some(Source::capture_followed(ancestor).map_err(|e| e.to_string())?);
                    return Ok(());
                }
                Ok(_) => return Err("Destination parent is not a directory".into()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    self.missing_directories.push(ancestor.to_owned());
                }
                Err(e) => return Err(e.to_string()),
            }
        }
        Err("Could not resolve extraction destination".into())
    }

    pub(crate) fn check_destination(&mut self) -> Result<(), String> {
        if self
            .destination
            .as_ref()
            .is_some_and(|pin| pin.check(false).is_err())
        {
            return Err("Destination directory changed during extraction".into());
        }
        while let Some(path) = self.missing_directories.last() {
            match fs::symlink_metadata(path) {
                Ok(meta) if meta.is_dir() => {
                    self.destination = Some(Source::capture(path).map_err(|e| e.to_string())?);
                    self.missing_directories.pop();
                }
                Ok(_) => return Err("Destination directory changed during extraction".into()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                Err(e) => return Err(e.to_string()),
            }
        }
        Ok(())
    }

    fn refresh(&mut self) -> Result<(), String> {
        self.rows.clear();
        for row in self.reader.listing()?.items {
            let name = &row.info.name;
            if matches!(name.as_str(), "." | "..") {
                continue;
            }
            if !valid_name(name)
                || row.info.is_symlink
                || self.rows.insert(name.clone(), row).is_some()
            {
                return Err("Archive has an unsafe or duplicate entry".into());
            }
        }
        Ok(())
    }

    pub(crate) fn step(&mut self) -> Result<Option<String>, String> {
        let Some(task) = self.pending.pop() else {
            return Ok(None);
        };
        self.source.check(true).map_err(|e| e.to_string())?;
        let Pending::Read(relative) = task else {
            if !self.reader.set_directory("..", None) {
                return Err("Could not leave archive directory".into());
            }
            self.refresh()?;
            return Ok(Some(self.reader.current_directory()));
        };
        let name = relative
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("Missing archive name")?;
        let row = self
            .rows
            .get(name)
            .ok_or("Selected archive member disappeared")?;
        let target = self.root.0.join(&relative);
        if row.info.is_dir {
            fs::create_dir(&target).map_err(|e| e.to_string())?;
            if !self.reader.set_directory(name, Some(row.data.key)) {
                return Err("Could not enter archive directory".into());
            }
            self.refresh()?;
            self.pending.push(Pending::Parent);
            let mut children: Vec<_> = self.rows.keys().collect();
            children.sort_unstable();
            self.pending.extend(
                children
                    .into_iter()
                    .rev()
                    .map(|name| Pending::Read(relative.join(name))),
            );
        } else {
            let folder = TempDir::new()?;
            let file = self.reader.extract(row.data.key, name, &folder.0, 0)?;
            fs::rename(file, target).map_err(|e| e.to_string())?;
        }
        Ok(Some(relative.display().to_string()))
    }
}
