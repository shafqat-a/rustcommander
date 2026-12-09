//! Prepared contents of an information or quick-view panel.
use crate::{
    actions,
    config::Config,
    filelist::{ItemSource, Place},
    filemasks::Mask,
    helptext::Topic,
    keys::{BaseKey, Key},
    platform::{self, env, fs},
    state::{App, PanelView, SideId},
    viewer::{Viewer, ViewerOut},
    widgets::{Modal, VItem, VMenu},
};
use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

const SECTIONS: [&str; 5] = [
    "Disk information",
    "Memory",
    "Directory description",
    "Plugin information",
    "Power status",
];

#[derive(Clone, Debug, PartialEq, Eq)]
struct Source {
    view: PanelView,
    location: String,
    directory: Option<PathBuf>,
    item: Option<(String, ItemSource)>,
    path: Option<PathBuf>,
    is_directory: bool,
    provider: Option<(u64, String)>,
    revision: u64,
    stamp: Option<SystemTime>,
    size: u64,
    section_bits: [bool; 5],
    folder_masks: String,
    computer_format: i64,
    user_format: i64,
    show_cd: bool,
    show_power: bool,
}

#[derive(Clone, Debug, Default)]
struct DirectoryStats {
    pending: Vec<PathBuf>,
    files: u64,
    folders: u64,
    bytes: u64,
    interrupted: bool,
    error: Option<String>,
}
impl DirectoryStats {
    fn step(&mut self) {
        let Some(dir) = self.pending.pop() else {
            return;
        };
        match fs::read_directory(&dir) {
            Ok(items) => {
                for item in items {
                    if item.is_dir {
                        self.folders += 1;
                        if !item.is_symlink {
                            self.pending.push(item.path);
                        }
                    } else {
                        self.files += 1;
                        self.bytes = self.bytes.saturating_add(item.size);
                    }
                }
            }
            Err(e) => self.error = Some(format!("{}: {e}", dir.display())),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct PanelContent {
    source: Option<Source>,
    model: PanelModel,
}

#[derive(Clone, Debug, Default)]
enum PanelModel {
    #[default]
    Closed,
    Info(InfoList),
    Quick(QuickView),
}

#[derive(Clone, Debug, Default)]
struct PanelText {
    lines: Vec<PanelLine>,
    viewer: Option<Viewer>,
}

#[derive(Clone, Debug)]
enum PanelLine {
    Text(String),
    Disk { free: u64, total: u64 },
    Memory { available: u64, total: u64 },
}

fn metric(bytes: u64, show_bytes: bool) -> String {
    let mut value = crate::interf::panel_size(bytes, show_bytes);
    if !show_bytes && !value.ends_with('B') {
        value.push('B');
    }
    value
}

impl PanelLine {
    fn display(&self, show_bytes: bool) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Disk { free, total } => format!(
                "Disk: {} of {} free",
                metric(*free, show_bytes),
                metric(*total, show_bytes)
            ),
            Self::Memory { available, total } => format!(
                "Memory: {} / {} available",
                metric(*available, show_bytes),
                metric(*total, show_bytes)
            ),
        }
    }
}

#[derive(Clone, Debug, Default)]
struct InfoList {
    text: PanelText,
}

#[derive(Clone, Debug, Default)]
struct QuickView {
    text: PanelText,
    stats: Option<DirectoryStats>,
}

fn sections(value: &str) -> [bool; 5] {
    std::array::from_fn(|i| value.as_bytes().get(i).is_none_or(|&b| b == b'1'))
}

fn source(app: &App, id: SideId) -> Source {
    let view = app.side(id).view;
    let other = app.side(id.other());
    let files = &other.files;
    let tree_dir = if other.view == PanelView::Tree {
        other.tree.current().map(|row| row.path.clone())
    } else {
        None
    };
    let directory = if other.view == PanelView::Tree {
        tree_dir.clone()
    } else {
        match &files.place {
            Place::Dir(path) => Some(path.clone()),
            _ => None,
        }
    };
    let entry = (view == PanelView::Quick && other.view == PanelView::Files)
        .then(|| files.current())
        .flatten();
    let path = tree_dir.clone().or_else(|| {
        entry.and_then(|entry| match (&files.place, entry.source) {
            (Place::Dir(_), ItemSource::Parent) => directory.clone(),
            (Place::Dir(_), ItemSource::Disk) | (Place::Temp { .. }, ItemSource::Temporary)
                if entry.inner.is_none() =>
            {
                Some(entry.info.path.clone())
            }
            _ => None,
        })
    });
    Source {
        view,
        location: tree_dir
            .as_ref()
            .map_or_else(|| files.place.title(), |p| p.display().to_string()),
        directory,
        item: entry.map(|e| (e.info.name.clone(), e.source)),
        path,
        is_directory: tree_dir.is_some() || entry.is_some_and(|e| e.is_up || e.info.is_dir),
        provider: entry.and_then(|e| e.provider.as_ref().map(|p| (p.key, e.description.clone()))),
        revision: files.revision,
        stamp: entry.and_then(|e| e.info.written),
        size: entry.map_or(0, |e| e.info.size),
        section_bits: sections(&app.config.info_panel.sections),
        folder_masks: app.config.system.folder_info_files.clone(),
        computer_format: app.config.info_panel.computer_name_format,
        user_format: app.config.info_panel.user_name_format,
        show_cd: app.config.info_panel.show_cd_info,
        show_power: app.config.info_panel.show_power_status,
    }
}

impl PanelText {
    fn open(&mut self, path: &Path, cfg: &Config) {
        match Viewer::preview(
            path,
            cfg.viewer_wrap,
            cfg.viewer.tab_size,
            cfg.viewer.visible_0x00,
        ) {
            Ok(v) => self.viewer = Some(v),
            Err(e) => self
                .lines
                .push(PanelLine::Text(format!("Cannot read: {e}"))),
        }
    }
}
impl InfoList {
    fn new(key: &Source, config: &Config) -> Self {
        let mut text = PanelText::default();
        text.lines.extend(
            [
                format!("Computer: {}", env::panel_host_name(key.computer_format)),
                format!("User: {}", env::panel_user_name(key.user_format)),
                key.location.clone(),
            ]
            .map(PanelLine::Text),
        );
        if let Some(dir) = &key.directory {
            if key.section_bits[0] {
                if let Some((total, free)) = fs::disk_space(dir) {
                    text.lines.push(PanelLine::Disk { free, total });
                }
                if key.show_cd {
                    text.lines.extend(platform::cd_info().map(PanelLine::Text));
                }
            }
        } else if key.section_bits[3] {
            text.lines.push(PanelLine::Text("Virtual panel".into()));
        }
        if key.section_bits[1] {
            text.lines.extend(
                platform::memory_bytes()
                    .map(|(available, total)| PanelLine::Memory { available, total }),
            );
        }
        if key.show_power && key.section_bits[4] {
            text.lines
                .extend(platform::power_status().map(PanelLine::Text));
        }
        if key.section_bits[2] {
            if let Some(dir) = &key.directory {
                match description(dir, &key.folder_masks) {
                    Ok(Some(path)) => {
                        text.lines.push(PanelLine::Text(format!(
                            "Directory description: {}",
                            path.file_name().unwrap_or_default().to_string_lossy()
                        )));
                        text.open(&path, config);
                    }
                    Ok(None) => {}
                    Err(e) => text
                        .lines
                        .push(PanelLine::Text(format!("{}: {e}", dir.display()))),
                }
            }
        }
        Self { text }
    }
}
impl QuickView {
    fn new(key: &Source, config: &Config) -> Self {
        let mut panel = Self::default();
        if let Some(path) = &key.path {
            panel.text.lines.push(PanelLine::Text(
                path.file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy()
                    .into_owned(),
            ));
            if key.is_directory {
                panel.stats = Some(DirectoryStats {
                    pending: vec![path.clone()],
                    ..Default::default()
                });
            } else {
                panel.text.open(path, config);
            }
        } else if let Some((name, _)) = &key.item {
            panel.text.lines.push(PanelLine::Text(name.clone()));
            if let Some(metadata) = &key.provider {
                if !metadata.1.is_empty() {
                    panel.text.lines.push(PanelLine::Text(metadata.1.clone()));
                }
            }
            panel
                .text
                .lines
                .push(PanelLine::Text("Preview unavailable for this item".into()));
        }
        panel
    }
}
impl PanelContent {
    fn load(&mut self, key: Source, cfg: &Config) {
        self.model = match key.view {
            PanelView::Info => PanelModel::Info(InfoList::new(&key, cfg)),
            PanelView::Quick => PanelModel::Quick(QuickView::new(&key, cfg)),
            _ => PanelModel::Closed,
        };
        self.source = Some(key);
    }
    fn text(&self) -> Option<&PanelText> {
        match &self.model {
            PanelModel::Info(p) => Some(&p.text),
            PanelModel::Quick(p) => Some(&p.text),
            PanelModel::Closed => None,
        }
    }
    pub(crate) fn viewer_mut(&mut self) -> Option<&mut Viewer> {
        match &mut self.model {
            PanelModel::Info(p) => p.text.viewer.as_mut(),
            PanelModel::Quick(p) => p.text.viewer.as_mut(),
            PanelModel::Closed => None,
        }
    }
    pub(crate) fn viewer(&self) -> Option<&Viewer> {
        self.text()?.viewer.as_ref()
    }
    fn stats_mut(&mut self) -> Option<&mut DirectoryStats> {
        if let PanelModel::Quick(p) = &mut self.model {
            p.stats.as_mut()
        } else {
            None
        }
    }
    pub(crate) fn screen_name(&self) -> String {
        if let Some(viewer) = self.viewer() {
            return viewer.path.display().to_string();
        }
        let Some(source) = &self.source else { return String::new() };
        if source.view == PanelView::Quick {
            if let Some(path) = &source.path {
                return path.display().to_string();
            }
            if let Some((name, _)) = &source.item {
                return format!("{} / {name}", source.location);
            }
        }
        source.location.clone()
    }

    pub(crate) fn quick_title(&self) -> String {
        let name = self
            .source
            .as_ref()
            .and_then(|s| s.path.as_deref())
            .and_then(Path::file_name);
        match name {
            Some(name) => format!("{} - Quick view", name.to_string_lossy()),
            None => "Quick view".into(),
        }
    }

    pub(crate) fn visible_lines(&self, show_bytes: bool, rows: usize, width: usize) -> Vec<String> {
        let Some(text) = self.text() else {
            return vec![];
        };
        let mut lines: Vec<String> = text
            .lines
            .iter()
            .map(|line| line.display(show_bytes))
            .collect();
        if let PanelModel::Quick(QuickView {
            stats: Some(stats), ..
        }) = &self.model
        {
            lines.extend([
                format!("Folders: {}", stats.folders),
                format!("Files: {}", stats.files),
                format!("Bytes: {}", metric(stats.bytes, show_bytes)),
            ]);
            if !stats.pending.is_empty() {
                lines.push("Scanning directory…".into());
            }
            if stats.interrupted {
                lines.push("Scan interrupted".into());
            }
            lines.extend(stats.error.clone());
        }
        if let Some(v) = self.viewer() {
            let space = rows.saturating_sub(lines.len());
            if v.hex {
                lines.extend(v.hex_lines(space));
            } else {
                for line in v.lines.iter().skip(v.top) {
                    if lines.len() >= rows {
                        break;
                    }
                    let text: String = line.chars().skip(v.left).collect();
                    if v.wrap && width > 0 {
                        let mut chars = text.chars().peekable();
                        if chars.peek().is_none() {
                            lines.push(String::new());
                        }
                        while chars.peek().is_some() && lines.len() < rows {
                            lines.push(chars.by_ref().take(width).collect());
                        }
                    } else {
                        lines.push(text);
                    }
                }
            }
        }
        lines
    }
}

fn description(dir: &Path, patterns: &str) -> std::io::Result<Option<PathBuf>> {
    let mut quoted = false;
    for pattern in patterns
        .split(|c| {
            if c == '"' {
                quoted = !quoted;
            }
            !quoted && matches!(c, ',' | ';')
        })
        .map(|s| s.trim().trim_matches('"'))
        .filter(|s| !s.is_empty())
    {
        let relative = Path::new(pattern);
        if relative.is_absolute() {
            continue;
        }
        let candidate = dir.join(relative);
        if fs::is_file(&candidate) {
            return Ok(Some(candidate));
        }
        let Some(leaf) = relative.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !leaf.contains(['*', '?', '[']) {
            continue;
        }
        let parent = dir.join(relative.parent().unwrap_or_else(|| Path::new("")));
        let mut entries = match fs::read_directory(&parent) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        let mask = Mask::new(&format!("\"{leaf}\""));
        if let Some(e) = entries
            .iter()
            .find(|e| !e.is_dir && mask.matches(&e.name, false) && fs::is_file(&e.path))
        {
            return Ok(Some(e.path.clone()));
        }
    }
    Ok(None)
}

/// Update cached source data before rendering and discard it when the panel closes.
pub fn refresh(app: &mut App) {
    for id in [SideId::Left, SideId::Right] {
        let side = app.side(id);
        if !side.visible || !matches!(side.view, PanelView::Quick | PanelView::Info) {
            if side.auxiliary.source.is_some() {
                app.side_mut(id).auxiliary = Default::default();
            }
            continue;
        }
        let key = source(app, id);
        if app.side(id).auxiliary.source.as_ref() != Some(&key) {
            // A reread with unchanged file metadata preserves the embedded cursor.
            let previous = app.side(id).auxiliary.source.as_ref();
            if previous.is_some_and(|old| {
                old.view == PanelView::Quick
                    && old.path == key.path
                    && !old.is_directory
                    && old.stamp == key.stamp
                    && old.size == key.size
                    && old.item == key.item
                    && old.provider == key.provider
            }) && app.side(id).auxiliary.viewer().is_some()
            {
                app.side_mut(id).auxiliary.source = Some(key);
                continue;
            }
            let mut content = PanelContent::default();
            content.load(key, &app.config);
            app.side_mut(id).auxiliary = content;
        }
    }
}

pub fn advance(app: &mut App) -> bool {
    let mut pending = false;
    for id in [SideId::Left, SideId::Right] {
        if let Some(scan) = app.side_mut(id).auxiliary.stats_mut() {
            scan.step();
            pending |= !scan.pending.is_empty();
        }
    }
    pending
}

pub(crate) fn invalidate(app: &mut App) {
    for id in [SideId::Left, SideId::Right] {
        app.side_mut(id).auxiliary.source = None;
    }
}

pub(crate) fn section_menu(app: &mut App) {
    let flags = sections(&app.config.info_panel.sections);
    let items = SECTIONS
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let mut item = VItem::item(&i.to_string(), label, "");
            item.disabled = i == 4 && !app.config.info_panel.show_power_status;
            item.checked = flags[i] && !item.disabled;
            item
        })
        .collect();
    app.modal.push(Modal::List(VMenu::new(
        "panel.info.sections",
        "Information sections",
        items,
    )));
}
pub(crate) fn set_section(app: &mut App, id: &str, mode: Option<bool>) {
    let Ok(index) = id.parse::<usize>() else {
        return;
    };
    let mut bits = sections(&app.config.info_panel.sections);
    if let Some(value) = bits.get_mut(index) {
        *value = mode.unwrap_or(!*value);
    }
    app.config.info_panel.sections = bits.map(|v| if v { '1' } else { '0' }).iter().collect();
}

pub(crate) fn handle_key(app: &mut App, key: Key) -> bool {
    use BaseKey::*;
    let id = app.active;
    let view = app.side(id).view;
    if !matches!(view, PanelView::Info | PanelView::Quick) || !app.side(id).visible {
        return false;
    }
    let other = id.other();
    let plain = !key.ctrl && !key.alt && !key.shift;
    if plain && key.base == F(1) {
        actions::help(
            app,
            if view == PanelView::Quick {
                Topic::QuickView
            } else {
                Topic::InfoPanel
            },
        );
        return true;
    }
    if key.ctrl && !key.alt && !key.shift && matches!(key.base, Char('r' | 'R')) {
        app.side_mut(other).files.reload(None);
        return true;
    }
    if view == PanelView::Info && key.ctrl && key.base == F(12) {
        section_menu(app);
        return true;
    }
    if view == PanelView::Quick && plain {
        if key.base == Esc {
            if let Some(stats) = app.side_mut(id).auxiliary.stats_mut() {
                if !stats.pending.is_empty() {
                    stats.pending.clear();
                    stats.interrupted = true;
                    return true;
                }
            }
        }
        match key.base {
            Char('+' | '-') if app.cmdline.is_empty() => {
                if app.side(other).view == PanelView::Files {
                    app.side_mut(other)
                        .files
                        .move_by(if key.base == Char('+') { 1 } else { -1 });
                    crate::input::ensure_file_visible(app, other);
                }
                return true;
            }
            F(3) => {
                if app.side(other).view == PanelView::Files {
                    if let Some(source) = &app.side(id).auxiliary.source {
                        if let Some(path) = &source.path {
                            if source.is_directory || fs::is_file(path) {
                                app.active = other;
                                actions::view(app);
                                app.active = id;
                            } else {
                                actions::warn(app, "Quick view", "File is unavailable");
                            }
                        }
                    }
                }
                return true;
            }
            _ => {}
        }
    }
    if view == PanelView::Info && plain && matches!(key.base, F(3) | F(4)) {
        if let Some(v) = app.side(id).auxiliary.viewer() {
            let path = v.path.clone();
            if fs::is_file(&path) {
                if key.base == F(3) {
                    actions::open_viewer(app, &path);
                } else {
                    actions::edit_path(app, &path);
                }
            }
        }
        return true;
    }
    if !app.cmdline.is_empty() && matches!(key.base, Left | Right | Home | End) {
        return false;
    }
    let page = crate::input::panel_page(app)
        .saturating_sub(app.side(id).auxiliary.text().map_or(0, |t| t.lines.len()))
        .max(1);
    if let Some(v) = app.side_mut(id).auxiliary.viewer_mut() {
        match (key.ctrl, key.alt, key.shift, key.base) {
            (false, false, false, F(7)) => actions::search_dialog(app),
            (false, false, true, F(7)) => {
                v.search_next();
            }
            (false, true, false, F(8)) => actions::goto_dialog(app),
            (
                false,
                false,
                false,
                Up | Down | PageUp | PageDown | Home | End | Left | Right | F(2) | F(4) | F(8),
            ) => {
                if let ViewerOut::Message(text) = v.on_key(key, page) {
                    actions::warn(app, "Viewer", &text);
                }
            }
            _ => return false,
        }
        return true;
    }
    plain && matches!(key.base, Up | Down | Home | End | PageUp | PageDown)
}
