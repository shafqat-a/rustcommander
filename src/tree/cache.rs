//! Far's tree3.far format and the profile fallback used for read-only volumes.
use super::Row;
use crate::platform::{env, fs, path};
use std::collections::HashSet;
use std::io;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Debug)]
pub(super) struct Cache {
    root: PathBuf,
    local: PathBuf,
    profile: PathBuf,
    profile_only: bool,
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid folder tree cache")
}

impl Cache {
    pub fn new(root: &Path, profile: Option<PathBuf>) -> Self {
        let (key, profile_only) = fs::tree_cache_identity(root);
        Self {
            root: root.to_owned(),
            local: root.join("tree3.far"),
            profile: profile
                .unwrap_or_else(env::cache_dir)
                .join("tree3.cache")
                .join(key),
            profile_only,
        }
    }
    fn decode(&self, bytes: &[u8], mounts: &[PathBuf], replacing: bool) -> io::Result<Vec<Row>> {
        if bytes.len() % 2 != 0 {
            return Err(invalid());
        }
        let units: Vec<_> = bytes
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        let text = String::from_utf16(&units).map_err(|_| invalid())?;
        let mut seen = HashSet::new();
        let mut rows = Vec::new();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let relative = if let Some(name) = line.strip_prefix('/') {
                name.to_owned()
            } else if let Some(name) = line.strip_prefix('\\') {
                name.replace('\\', "/")
            } else if replacing && !line.is_empty() {
                return Err(invalid());
            } else {
                continue;
            };
            if relative.contains('\0') || relative.split('/').any(|s| s == "." || s == "..") {
                return Err(invalid());
            }
            let relative = Path::new(&relative);
            if relative
                .components()
                .any(|c| !matches!(c, Component::Normal(_)))
            {
                return Err(invalid());
            }
            let p = self.root.join(relative);
            let depth = relative.components().count();
            if depth > 0 {
                if !p.parent().is_some_and(|parent| seen.contains(parent)) {
                    return Err(invalid());
                }
                if mounts.iter().any(|m| {
                    m != &self.root && m.starts_with(&self.root) && p != *m && p.starts_with(m)
                }) {
                    return Err(invalid());
                }
            }
            if !seen.insert(p.clone()) {
                return Err(invalid());
            }
            let mut row = Row::child(p, depth);
            if depth == 0 {
                row.name = path::display(&self.root);
            }
            row.loaded = true;
            rows.push(row);
        }
        if rows.first().is_none_or(|r| r.depth != 0) {
            return Err(invalid());
        }
        Ok(rows)
    }

    fn read_file(&self, path: &Path, mounts: &[PathBuf], replacing: bool) -> io::Result<Vec<Row>> {
        self.decode(&fs::read_tree_cache_bytes(path)?, mounts, replacing)
    }

    pub fn read(&self, mounts: &[PathBuf]) -> Option<Vec<Row>> {
        if self.profile_only {
            return self.read_file(&self.profile, mounts, false).ok();
        }
        // A readable volume may reject replacement (for example, a read-only mount).
        // Prefer a newer complete profile snapshot in that case.
        let modified = |p: &Path| fs::metadata(p).ok().and_then(|info| info.written);
        let candidates = if modified(&self.profile)
            .is_some_and(|stamp| modified(&self.local).is_none_or(|local| stamp >= local))
        {
            [&self.profile, &self.local]
        } else {
            [&self.local, &self.profile]
        };
        candidates
            .into_iter()
            .find_map(|p| self.read_file(p, mounts, false).ok())
    }

    fn write_file(&self, path: &Path, bytes: &[u8], mounts: &[PathBuf]) -> io::Result<()> {
        // A collision with a user's file or a special file must survive a rescan.
        match self.read_file(path, mounts, true) {
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        fs::replace_bytes(path, bytes, false)
    }

    pub fn write(&self, rows: &[Row], mounts: &[PathBuf]) -> io::Result<()> {
        let mut bytes = Vec::new();
        for row in rows {
            let relative = row
                .path
                .strip_prefix(&self.root)
                .map_err(|_| invalid())?
                .to_str()
                .filter(|s| !s.contains(['\n', '\r']))
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "folder name cannot be represented in a UTF-16 line cache",
                    )
                })?;
            for unit in "/"
                .encode_utf16()
                .chain(relative.encode_utf16())
                .chain("\n".encode_utf16())
            {
                bytes.extend_from_slice(&unit.to_le_bytes());
            }
        }
        if !self.profile_only && self.write_file(&self.local, &bytes, mounts).is_ok() {
            return Ok(());
        }
        fs::create_dir(self.profile.parent().unwrap())?;
        self.write_file(&self.profile, &bytes, mounts)
    }
}
