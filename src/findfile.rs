//! Find-file session. The walk itself is a [`crate::jobs::Job`] so the panels keep redrawing.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug)]
pub struct Hit {
    #[cfg(target_os="linux")]
    archive:Option<archive::Location>,
    pub path: PathBuf,
    pub name: String,
    pub dir: PathBuf,
    pub size: u64,
    pub is_dir: bool,
}

#[derive(Clone, Debug)]
pub struct FindSession {
    pub hits: Vec<Hit>,
    pub cursor: usize,
    pub scroll: usize,
    pub scanning: bool,
    pub current: String,
    pub mask: String,
    pub text: String,
    pub root: PathBuf,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FindQuery {
    pub mask: String,
    pub text: String,
    pub root: PathBuf,
    pub case_sensitive: bool,
    pub archives: bool,
}

impl FindSession {
    pub fn start(query: &FindQuery) -> Self {
        Self {
            hits: Vec::new(),
            cursor: 0,
            scroll: 0,
            scanning: true,
            current: String::new(),
            mask: query.mask.clone(),
            text: query.text.clone(),
            root: query.root.clone(),
        }
    }

    pub(crate) fn ensure_visible(&mut self, rows: usize) {
        self.scroll = self
            .scroll
            .min(self.cursor)
            .max((self.cursor + 1).saturating_sub(rows.max(1)));
        self.scroll = self.scroll.min(self.hits.len().saturating_sub(rows));
    }
    pub fn move_by(&mut self, delta: isize) {
        if self.hits.is_empty() {
            return;
        }
        let n = self.hits.len() as isize;
        self.cursor = (self.cursor as isize + delta).clamp(0, n - 1) as usize;
    }
}

mod scan_tree;
#[cfg(target_os="linux")]
pub(crate) mod archive;

use crate::{
    filemasks::{Mask, MaskGroups},
    platform::fs,
};
use std::{
    io::{Read, Seek, SeekFrom},
    sync::{Arc, Mutex},
};

#[derive(Clone, Debug)]
pub(crate) struct Preferences {
    pub scope: usize,
    pub folders: bool,
    pub links: bool,
    pub not_containing: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            scope: 4,
            folders: true,
            links: true,
            not_containing: false,
        }
    }
}

pub(crate) const SCOPES: [&str; 7] = [
    "All drives",
    "All except network drives",
    "Directories in PATH",
    "From drive root",
    "From current folder",
    "Current folder only",
    "Selected folders",
];

#[derive(Clone, Debug)]
struct ContentSearch {
    file: Arc<Mutex<std::fs::File>>,
    hit: Hit,
    offset: u64,
    end: u64,
    overlap: Vec<u8>,
}

enum ContentStep {
    Found,
    More,
    Finished,
}

impl ContentSearch {
    fn open(hit: Hit,path:&std::path::Path) -> Option<Self> {
        let file = fs::open_regular_read(path).ok()?;
        let end = file.metadata().ok()?.len();
        Some(Self {
            file: Arc::new(Mutex::new(file)),
            hit,
            end,
            offset: 0,
            overlap: Vec::new(),
        })
    }
    fn step(&mut self, needle: &str, case_sensitive: bool) -> std::io::Result<ContentStep> {
        let bytes_remaining = (self.end - self.offset).min(64 * 1024);
        if bytes_remaining == 0 {
            return Ok(ContentStep::Finished);
        }
        let start = self.overlap.len();
        let mut file = self.file.lock().unwrap_or_else(|e| e.into_inner());
        file.seek(SeekFrom::Start(self.offset))?;
        let read = (&mut *file)
            .take(bytes_remaining)
            .read_to_end(&mut self.overlap)?;
        self.offset += read as u64;
        let chunk = String::from_utf8_lossy(&self.overlap);
        let found = if case_sensitive {
            chunk.contains(needle)
        } else {
            chunk.to_lowercase().contains(needle)
        };
        if found {
            return Ok(ContentStep::Found);
        }
        if read == 0 || self.offset >= self.end {
            return Ok(ContentStep::Finished);
        }
        // A case-folded Unicode character may have a different byte length from
        // the source. Keep enough raw bytes for every character and a split code point.
        let keep = needle.chars().count().saturating_add(1).saturating_mul(4);
        let discard = (start + read).saturating_sub(keep);
        self.overlap.drain(..discard);
        Ok(ContentStep::More)
    }
}

#[derive(Clone, Debug)]
pub struct FindJob {
    #[cfg(target_os="linux")]
    archive_plugins:Vec<std::rc::Rc<crate::platform::native_plugin::NativePlugin>>,
    #[cfg(target_os="linux")]
    archive:Option<archive::Walk>,
    tree: scan_tree::ScanTree,
    mask: Mask,
    needle: String,
    case_sensitive: bool,
    folders: bool,
    content: Option<ContentSearch>,
    not_containing: bool,
    explicit_root: bool,
    pub cancel: bool,
    pub current: String,
    pub error: Option<String>,
}

impl FindJob {
    pub(crate) fn new(
        query: FindQuery,
        groups: &MaskGroups,
        preferences: &Preferences,
        roots: Vec<PathBuf>,
        boundaries: Vec<PathBuf>,
    ) -> Self {
        let needle = if query.case_sensitive {
            query.text
        } else {
            query.text.to_lowercase()
        };
        Self {
            #[cfg(target_os="linux")]
            archive_plugins:vec![],
            #[cfg(target_os="linux")]
            archive:None,
            mask: Mask::with_groups(&query.mask, groups),
            case_sensitive: query.case_sensitive,
            needle,
            folders: preferences.folders,
            current: query.root.display().to_string(),
            explicit_root: matches!(preferences.scope, 4 | 5),
            cancel: false,
            error: None,
            content: None,
            not_containing: preferences.not_containing,
            tree: scan_tree::ScanTree::new(
                roots,
                !matches!(preferences.scope, 2 | 5),
                preferences.links,
                boundaries,
            ),
        }
    }
    pub(crate) fn step(&mut self) -> (Option<Hit>, bool) {
        if self.cancel {
            self.content = None;
            return (None, true);
        }
        if let Some(content) = self.content.as_mut() {
            match content.step(&self.needle, self.case_sensitive) {
                Ok(ContentStep::More) => {}
                outcome => {
                    let include = matches!(outcome, Ok(ContentStep::Found)) != self.not_containing;
                    let hit = self.content.take().filter(|_| include).map(|c| c.hit);
                    return (hit, false);
                }
            }
            return (None, false);
        }
        #[cfg(target_os="linux")]
        if let Some(archive)=self.archive.as_mut() {
            match archive.step() {
                archive::Step::Done=>self.archive=None,
                archive::Step::Continue=>{},
                archive::Step::Item(hit,row)=>{
                    self.current=hit.path.display().to_string();
                    if self.mask.matches(&hit.name,hit.is_dir) && (!hit.is_dir || (self.folders && self.needle.is_empty())) {
                        if self.needle.is_empty(){return (Some(hit),false);}
                        self.content=archive.document(&row).and_then(|doc|ContentSearch::open(hit,&doc.path));
                    }
                }
            }
            return (None,false);
        }
        match self.tree.next() {
            scan_tree::Step::Continue => {
                self.current = self.tree.current.display().to_string();
                (None, false)
            }
            scan_tree::Step::RootError(error) => {
                if self.explicit_root {
                    self.error = Some(format!("{}: {error}", self.tree.current.display()));
                }
                (None, self.explicit_root)
            }
            scan_tree::Step::Done => (None, true),
            scan_tree::Step::Item(info) => {
                #[cfg(target_os="linux")]
                if !info.is_dir && !self.archive_plugins.is_empty() {
                    self.archive=archive::Walk::start(&self.archive_plugins,&info.path);
                }
                if !self.mask.matches(&info.name, info.is_dir)
                    || (info.is_dir && (!self.folders || !self.needle.is_empty()))
                {
                    return (None, false);
                }
                let hit = Hit {
                    #[cfg(target_os="linux")]
                    archive:None,
                    dir: info.path.parent().unwrap_or(&info.path).to_owned(),
                    path: info.path,
                    name: info.name,
                    size: info.size,
                    is_dir: info.is_dir,
                };
                if self.needle.is_empty() {
                    return (Some(hit), false);
                }
                self.current = hit.path.display().to_string();
                let path=hit.path.clone();
                self.content = ContentSearch::open(hit,&path);
                (None, false)
            }
        }
    }
}

fn volume_roots(
    volumes: Vec<fs::Volume>,
    mounts: &[PathBuf],
    include_remote: bool,
) -> Vec<PathBuf> {
    use fs::VolumeKind;
    let mut roots = Vec::new();
    for volume in volumes {
        if mounts.contains(&volume.root)
            && !roots.contains(&volume.root)
            && (matches!(volume.kind, VolumeKind::Fixed | VolumeKind::Ram)
                || (include_remote && matches!(volume.kind, VolumeKind::Remote)))
        {
            roots.push(volume.root);
        }
    }
    roots
}

pub(crate) fn start(app: &mut crate::App, query: FindQuery) {
    let pref = app.config.find_file.clone();
    let mounts = || {
        app.tree_mount_roots
            .clone()
            .unwrap_or_else(fs::tree_mount_roots)
    };
    let mut boundaries = Vec::new();
    let roots = match pref.scope {
        0 | 1 => {
            boundaries = mounts();
            volume_roots(fs::volumes(), &boundaries, pref.scope == 0)
        }
        2 => crate::platform::env::var("PATH")
            .map(|s| {
                std::env::split_paths(&s)
                    .filter(|p| !p.as_os_str().is_empty())
                    .collect()
            })
            .unwrap_or_default(),
        3 => vec![
            mounts()
                .into_iter()
                .filter(|p| query.root.starts_with(p))
                .max_by_key(|p| p.components().count())
                .unwrap_or_else(|| query.root.clone()),
        ],
        6 => app
            .active_side_mut()
            .files
            .job_targets()
            .into_iter()
            .filter(|e| e.info.is_dir && !e.is_up)
            .map(|e| e.info.path)
            .collect(),
        _ => vec![query.root.clone()],
    };
    app.last_find = Some(query.clone());
    app.screens
        .push(crate::state::Screen::Find(FindSession::start(&query)));
    #[cfg(target_os="linux")]
    let scan_archives=query.archives;
    #[allow(unused_mut)]
    let mut job=FindJob::new(
        query,
        &app.config.mask_groups,
        &pref,
        roots,
        boundaries,
    );
    #[cfg(target_os="linux")]
    if scan_archives {job.archive_plugins.clone_from(&app.native_plugins);}
    app.job=Some(crate::jobs::Job::Find(job));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_drives_searches_each_mounted_volume_once_and_can_exclude_remote_drives() {
        use fs::VolumeKind::*;
        let volume = |path: &str, kind| fs::Volume {
            root: path.into(),
            kind,
            name: String::new(),
            label: String::new(),
            total: None,
            free: None,
        };
        let volumes = vec![
            volume("/home/user", Fixed),
            volume("/", Fixed),
            volume("/ram", Ram),
            volume("/remote", Remote),
            volume("/media", Removable),
            volume("/", Fixed),
        ];
        let mounts = ["/", "/ram", "/remote", "/media"].map(PathBuf::from);
        assert_eq!(
            volume_roots(volumes.clone(), &mounts, true),
            ["/", "/ram", "/remote"].map(PathBuf::from)
        );
        assert_eq!(
            volume_roots(volumes, &mounts, false),
            ["/", "/ram"].map(PathBuf::from)
        );
    }
}
