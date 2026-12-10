//! Incremental walk of a native archive panel. Search hits keep a logical
//! location; reopening a result gets a fresh panel and fresh plugin item keys.
use super::Hit;
use crate::{
    actions,
    filelist::{
        provider::{self, PanelProvider},
        Entry, Place,
    },
    platform::{
        native_analysis::{Opened, Probes},
        native_panel::{transfer::Document, NativePanel},
        native_plugin::NativePlugin,
    },
    state::{App, PanelView, Screen},
};
use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

type Provider = Arc<dyn PanelProvider>;

fn open(
    plugins: &[Rc<NativePlugin>],
    path: &Path,
    search: bool,
) -> Option<(Rc<NativePlugin>, Provider)> {
    let mode = if search { 2 } else { 0 };
    match Probes::collect(plugins, path, false, mode)?.open(0) {
        Opened::Panel(plugin, handle) => {
            let panel = NativePanel::new_in_mode(plugin.clone(), handle, mode);
            Some((plugin, Arc::new(panel)))
        }
        _ => None,
    }
}
fn children(p: &Provider) -> Option<Vec<Entry>> {
    let mut rows = provider::entries(&**p).ok()?;
    rows.retain(|e| {
        !e.is_up
            && !matches!(e.info.name.as_str(), "" | "." | "..")
            && !e.info.name.contains(['/', '\\'])
    });
    rows.sort_by_key(|e| e.info.is_dir);
    Some(rows)
}

#[derive(Clone, Debug)]
pub(super) struct Location {
    plugin: Rc<NativePlugin>,
    pub container: PathBuf,
    parents: Vec<String>,
}
impl Location {
    fn resolve(&self, name: &str) -> Option<(Provider, Entry)> {
        let (_, p) = open(std::slice::from_ref(&self.plugin), &self.container, false)?;
        for d in &self.parents {
            let row = children(&p)?
                .into_iter()
                .find(|e| e.info.name == *d && e.info.is_dir)?;
            if !p.set_directory(d, row.provider.map(|r| r.key)) {
                return None;
            }
        }
        let row = children(&p)?.into_iter().find(|e| e.info.name == name)?;
        Some((p, row))
    }
}

#[derive(Clone, Debug)]
struct Frame {
    directory: String,
    rows: Vec<Entry>,
    cursor: usize,
}
#[derive(Clone, Debug)]
pub(super) struct Walk {
    provider: Provider,
    location: Location,
    stack: Vec<Frame>,
    pending: Option<Entry>,
}
pub(super) enum Step {
    Item(Hit, Entry),
    Continue,
    Done,
}
impl Walk {
    pub fn start(plugins: &[Rc<NativePlugin>], path: &Path) -> Option<Self> {
        let (plugin, provider) = open(plugins, path, true)?;
        let rows = children(&provider)?;
        let location = Location {
            plugin,
            container: path.to_owned(),
            parents: vec![],
        };
        Some(Self {
            provider,
            location,
            stack: vec![Frame {
                directory: String::new(),
                rows,
                cursor: 0,
            }],
            pending: None,
        })
    }
    pub fn step(&mut self) -> Step {
        if let Some(dir) = self.pending.take() {
            // Operations on siblings can replace the module's per-item data.
            let key = children(&self.provider)
                .and_then(|rows| {
                    rows.into_iter()
                        .find(|e| e.info.name == dir.info.name && e.info.is_dir)
                })
                .and_then(|e| e.provider.map(|r| r.key));
            if key.is_some() && self.provider.set_directory(&dir.info.name, key) {
                let current = self
                    .provider
                    .native_panel()
                    .map_or_else(String::new, NativePanel::current_directory);
                if !current.is_empty() && !self.stack.iter().any(|f| f.directory == current) {
                    if let Some(rows) = children(&self.provider) {
                        self.stack.push(Frame {
                            directory: current,
                            rows,
                            cursor: 0,
                        });
                        self.location.parents.push(dir.info.name);
                        return Step::Continue;
                    }
                }
                if !self.provider.set_directory("..", None) {
                    return Step::Done;
                }
            }
        }
        let Some(frame) = self.stack.last_mut() else {
            return Step::Done;
        };
        let Some(row) = frame.rows.get(frame.cursor).cloned() else {
            self.stack.pop();
            if self.stack.is_empty() || !self.provider.set_directory("..", None) {
                return Step::Done;
            }
            self.location.parents.pop();
            return Step::Continue;
        };
        frame.cursor += 1;
        if row.info.is_dir && !row.info.is_symlink {
            self.pending = Some(row.clone());
        }
        let mut dir = self.location.container.clone();
        dir.extend(&self.location.parents);
        let hit = Hit {
            path: dir.join(&row.info.name),
            name: row.info.name.clone(),
            dir,
            size: row.info.size,
            is_dir: row.info.is_dir,
            archive: Some(self.location.clone()),
        };
        Step::Item(hit, row)
    }
    pub fn document(&self, row: &Entry) -> Option<Rc<Document>> {
        Document::extract(&Place::Provider(self.provider.clone()), row, false)?.ok()
    }
}

pub(crate) fn view(app: &mut App, hit: &Hit) -> bool {
    let Some(location) = &hit.archive else {
        return false;
    };
    let result = (|| {
        let (provider, row) = location
            .resolve(&hit.name)
            .ok_or("Archive result is no longer available")?;
        let doc = Document::extract(&Place::Provider(provider), &row, false)
            .ok_or("Cannot open archive member")??;
        let mut viewer = actions::make_viewer(app, &doc.path)?;
        viewer.temporary_source = true;
        viewer.plugin_document = Some(doc);
        Ok::<_, String>(viewer)
    })();
    match result {
        Ok(v) => app.screens.push(Screen::Viewer(v)),
        Err(e) => actions::warn(app, "Viewer", &e),
    }
    true
}

pub(crate) fn locate(app: &mut App, hit: &Hit) -> bool {
    let Some(location) = &hit.archive else {
        return false;
    };
    let Some((provider, _)) = location.resolve(&hit.name) else {
        actions::warn(app, "Find file", "Archive result is no longer available");
        return true;
    };
    if app.active_side().view != PanelView::Files
        && app.side(app.active.other()).view == PanelView::Files
    {
        app.active = app.active.other();
    }
    app.active_side_mut().restore_files();
    app.active_side_mut().visible = true;
    if let Some(parent) = location.container.parent() {
        app.enter_dir(parent.to_owned());
    }
    let side = app.active_side_mut();
    if let Some(name) = location.container.file_name() {
        side.files.position_on(&name.to_string_lossy());
    }
    side.files.set_provider(provider);
    side.change_view(PanelView::Files);
    side.files.position_on(&hit.name);
    if matches!(app.screens.last(),Some(Screen::Find(f)) if f.scanning) {
        app.job = None;
    }
    app.screens.pop();
    true
}
