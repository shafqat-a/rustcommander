//! Linux plugin installation directories follow the XDG data search order.
use super::native_plugin::NativePlugin;
use std::{collections::HashSet, env, fs, path::PathBuf, rc::Rc};

pub(crate) fn discover(follow_links: bool) -> Vec<Rc<NativePlugin>> {
    let data_home = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| super::env::home().join(".local/share"));
    let system = env::var_os("XDG_DATA_DIRS")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let roots =
        std::iter::once(data_home).chain(env::split_paths(&system).filter(|p| p.is_absolute()));
    let mut files_seen = HashSet::new();
    let mut guids = HashSet::new();
    let mut modules = Vec::new();
    for root in roots {
        let mut pending = vec![root.join("rustcommander/plugins")];
        while let Some(path) = pending.pop() {
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.is_symlink() && !follow_links {
                continue;
            }
            let Ok(canonical) = path.canonicalize() else {
                continue;
            };
            let directory = canonical.is_dir();
            if !directory
                && (!path.extension().is_some_and(|ext| ext == "so") || !canonical.is_file())
            {
                continue;
            }
            if !files_seen.insert(canonical.clone()) {
                continue;
            }
            if directory {
                if let Ok(dir) = fs::read_dir(canonical) {
                    let mut entries: Vec<_> = dir.flatten().map(|entry| entry.path()).collect();
                    entries.sort_unstable_by(|a, b| b.cmp(a));
                    pending.extend(entries);
                }
            } else {
                match NativePlugin::load_unique(&canonical, &guids) {
                    Ok(Some(plugin)) => {
                        guids.insert(plugin.guid);
                        modules.push(Rc::new(plugin));
                    }
                    Ok(_) => {}
                    Err(err) => eprintln!("Plugin {}: {err}", path.display()),
                }
            }
        }
    }
    modules
}
