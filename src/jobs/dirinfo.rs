use super::*;
#[derive(Clone, Debug, Default)]
pub struct DirectoryStats {
    pub(crate) pending: Vec<PathBuf>,
    pub(crate) follow_links: bool,
    ancestors: std::collections::HashMap<PathBuf, std::sync::Arc<Vec<PathBuf>>>,
    pub files: u64,
    pub dirs: u64,
    pub bytes: u64,
    pub allocated: u64,
    pub slack: u64,
    pub cluster: Option<u64>,
    hardlinks: std::collections::HashSet<(u64, u64)>,
    pub(crate) interrupted: bool,
    pub error: Option<String>,
}
impl DirectoryStats {
    pub(crate) fn new(path: PathBuf) -> Self {
        let cluster = fs::get_disk_size(&path)
            .ok()
            .and_then(|size| size.cluster_size);
        Self {
            pending: vec![path],
            cluster,
            ..Self::default()
        }
    }
    pub(crate) fn step(&mut self) {
        let Some(dir) = self.pending.pop() else {
            return;
        };
        let lineage = if self.follow_links {
            let mut lineage = self.ancestors.remove(&dir).unwrap_or_default();
            let real = match fs::get_long_path_name(&dir) {
                Ok(path) => path,
                Err(e) => {
                    self.error = Some(format!("{}: {e}", dir.display()));
                    return;
                }
            };
            if lineage.contains(&real) {
                return;
            }
            std::sync::Arc::make_mut(&mut lineage).push(real);
            Some(lineage)
        } else {
            None
        };
        match fs::directory_allocations(&dir) {
            Ok(items) => {
                for (item, identity) in items {
                    if item.is_dir {
                        self.dirs += 1;
                        if self.follow_links || !item.is_symlink {
                            if let Some(lineage) = &lineage {
                                self.ancestors.insert(item.path.clone(), lineage.clone());
                            }
                            self.pending.push(item.path);
                        }
                    } else {
                        self.files += 1;
                        self.bytes = self.bytes.saturating_add(item.size);
                        if identity.is_none_or(|id| self.hardlinks.insert(id)) {
                            self.allocated = self.allocated.saturating_add(item.allocation_size);
                            self.slack = self
                                .slack
                                .saturating_add(item.allocation_size.saturating_sub(item.size));
                        }
                    }
                }
            }
            Err(e) => self.error = Some(format!("{}: {e}", dir.display())),
        }
    }
}
