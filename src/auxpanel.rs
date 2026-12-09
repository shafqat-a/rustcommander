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
    allocated: u64,
    slack: u64,
    cluster: Option<u64>,
    hardlinks: std::collections::HashSet<(u64, u64)>,
    interrupted: bool,
    error: Option<String>,
}
impl DirectoryStats {
    fn step(&mut self) {
        let Some(dir) = self.pending.pop() else {
            return;
        };
        match fs::directory_allocations(&dir) {
            Ok(items) => {
                for (item, identity) in items {
                    if item.is_dir {
                        self.folders += 1;
                        if !item.is_symlink {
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

#[derive(Clone, Debug, Default)]
pub struct PanelContent {
    source: Option<Source>,
    model: PanelModel,
    local_sections: Option<[bool; 5]>,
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
    Heading { section: usize, label: String, expanded: bool },
    Text(String),
    Metric { label: String, bytes: u64, percent: Option<u64> },
}

fn metric(bytes: u64, show_bytes: bool) -> String {
    let mut value = crate::interf::panel_size(bytes, show_bytes);
    if !show_bytes && !value.ends_with('B') {
        value.push('B');
    }
    value
}

fn percentage(value: u64, total: u64) -> u64 {
    (u128::from(value) * 100)
        .checked_div(u128::from(total))
        .unwrap_or(0)
        .min(u128::from(u64::MAX)) as u64
}

impl PanelLine {
    fn display(&self, show_bytes: bool) -> String {
        match self {
            Self::Heading { .. } => String::new(),
            Self::Text(text) => text.clone(),
            Self::Metric { label, bytes, percent } => {
                let value = metric(*bytes, show_bytes);
                match percent {
                    Some(pct) => format!("{label}: {pct}%, {value}"),
                    None => format!("{label}: {value}"),
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
struct InfoList {
    text: PanelText,
    host_rows: usize,
    measured: std::time::Instant,
}

#[derive(Clone, Debug, Default)]
struct QuickView {
    text: PanelText,
    stats: Option<DirectoryStats>,
    file_type: Option<&'static str>,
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
        section_bits: effective_sections(app, id),
        folder_masks: app.config.system.folder_info_files.clone(),
        computer_format: app.config.info_panel.computer_name_format,
        user_format: app.config.info_panel.user_name_format,
        show_cd: app.config.info_panel.show_cd_info,
        show_power: app.config.info_panel.show_power_status,
    }
}

impl PanelText {
    fn metrics(&mut self, label: &str, total: u64, available: u64) {
        let available = available.min(total);
        let percent = percentage(available, total);
        for (kind, bytes, percent) in [
            ("total", total, None),
            ("available", available, Some(percent)),
            (
                "used",
                total - available,
                Some(if total == 0 { 0 } else { 100 - percent }),
            ),
        ] {
            self.lines.push(PanelLine::Metric {
                label: format!("{label}, {kind}"),
                bytes,
                percent,
            });
        }
    }
    fn open(&mut self, path: &Path, cfg: &Config) -> Result<(), String> {
        self.viewer = Some(Viewer::preview(
            path,
            cfg.viewer_wrap,
            cfg.viewer.tab_size,
            cfg.viewer.visible_0x00,
        )?);
        Ok(())
    }
}
impl Source {
    fn heading(&self, section: usize, label: &str) -> PanelLine {
        PanelLine::Heading {
            section,
            label: label.into(),
            expanded: self.section_bits[section],
        }
    }
}

impl InfoList {
    fn system_fields(key: &Source) -> PanelText {
        let mut text = PanelText::default();
        text.lines.extend(
            [
                format!("Computer: {}", env::panel_host_name(key.computer_format)),
                format!("User: {}", env::panel_user_name(key.user_format)),
            ]
            .map(PanelLine::Text),
        );
        if let Some(description) = env::panel_user_description() {
            text.lines
                .push(PanelLine::Text(format!("User description: {description}")));
        }
        if let Some((access, elevated)) = platform::panel_info::access() {
            text.lines
                .push(PanelLine::Text(format!("Access level: {access}")));
            text.lines.push(PanelLine::Text(format!(
                "Elevated: {}",
                if elevated { "Yes" } else { "No" }
            )));
        }
        text.lines.push(key.heading(0, SECTIONS[0]));
        if let Some(dir) = &key.directory {
            if key.section_bits[0] {
                if let Some((root, filesystem, device)) = platform::panel_info::volume(dir) {
                    text.lines
                        .push(PanelLine::Text(format!("Mount point: {}", root.display())));
                    text.lines
                        .push(PanelLine::Text(format!("Filesystem: {filesystem}")));
                    text.lines
                        .push(PanelLine::Text(format!("Device: {device}")));
                    for (label, value) in platform::panel_info::volume_labels(&device, key.show_cd)
                    {
                        text.lines
                            .push(PanelLine::Text(format!("{label}: {value}")));
                    }
                }
                if let Some((total, free)) = fs::disk_space(dir) {
                    text.metrics("Disk space", total, free);
                }
            }
        }
        text.lines.push(key.heading(1, SECTIONS[1]));
        if key.section_bits[1] {
            for (kind, total, available) in platform::panel_info::memory() {
                text.metrics(kind, total, available);
            }
        }
        if key.show_power {
            text.lines.push(key.heading(4, SECTIONS[4]));
        }
        if key.show_power && key.section_bits[4] {
            text.lines.extend(
                platform::panel_info::power_rows()
                    .into_iter()
                    .map(PanelLine::Text),
            );
        }
        text
    }

    fn new(key: &Source, config: &Config) -> Self {
        let mut text = Self::system_fields(key);
        let host_rows = text.lines.len();
        if let Some(dir) = &key.directory {
            let row = text.lines.len();
            text.lines.push(key.heading(2, SECTIONS[2]));
            if key.section_bits[2] {
                let mut opened = false;
                for pattern in description_names(&key.folder_masks) {
                    if let Ok(Some(path)) = description_candidate(dir, pattern) {
                        if text.open(&path, config).is_ok() {
                            text.lines[row] = key.heading(
                                2,
                                &path.file_name().unwrap_or_default().to_string_lossy(),
                            );
                            opened = true;
                            break;
                        }
                    }
                }
                if !opened {
                    text.lines
                        .push(PanelLine::Text(crate::lang::msg("MInfoDizAbsent")));
                }
            }
        }
        if key.directory.is_none() {
            text.lines.push(key.heading(3, SECTIONS[3]));
            if key.section_bits[3] {
                text.lines.push(PanelLine::Text("Virtual panel".into()));
            }
        }
        Self {
            text,
            host_rows,
            measured: std::time::Instant::now(),
        }
    }

    fn update_measurements(&mut self, key: &Source) {
        if self.measured.elapsed() >= std::time::Duration::from_secs(5) {
            let fields = Self::system_fields(key);
            let count = fields.lines.len();
            self.text.lines.splice(..self.host_rows, fields.lines);
            self.host_rows = count;
            self.measured = std::time::Instant::now();
        }
    }
}
impl QuickView {
    fn new(key: &Source, config: &Config) -> Self {
        let mut panel = Self::default();
        if let Some(path) = &key.path {
            if key.is_directory {
                panel.text.lines.push(PanelLine::Text(String::new()));
                panel
                    .text
                    .lines
                    .push(PanelLine::Text(format!("Folder \"{}\"", path.display())));
                if let Some(target) = fs::metadata(path).ok().and_then(|v| v.link_target) {
                    panel
                        .text
                        .lines
                        .push(PanelLine::Text(format!("Symlink: {target}")));
                }
                panel.text.lines.resize(3, PanelLine::Text(String::new()));
                panel.stats = Some(DirectoryStats {
                    pending: vec![path.clone()],
                    cluster: fs::get_disk_size(path)
                        .ok()
                        .and_then(|size| size.cluster_size),
                    ..Default::default()
                });
            } else {
                panel.file_type = platform::panel_info::file_type(path);
                if let Err(error) = panel.text.open(path, config) {
                    panel
                        .text
                        .lines
                        .push(PanelLine::Text(format!("Cannot read: {error}")));
                }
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
        String::new()
    }

    pub(crate) fn viewer_rows(&self, height: u16) -> usize {
        let footer = usize::from(matches!(self.model, PanelModel::Quick(_))) * 2;
        usize::from(height.saturating_sub(2))
            .saturating_sub(self.text().map_or(0, |text| text.lines.len()) + footer)
    }
    pub(crate) fn system_row_count(&self) -> usize {
        match &self.model {
            PanelModel::Info(panel) => panel.host_rows,
            _ => 0,
        }
    }
    pub(crate) fn quick_directory(&self) -> bool {
        matches!(&self.model, PanelModel::Quick(panel) if panel.stats.is_some())
    }
    pub(crate) fn quick_type(&self) -> Option<&str> {
        match &self.model {
            PanelModel::Quick(panel) => panel.file_type,
            _ => None,
        }
    }
    pub(crate) fn headings(&self) -> impl Iterator<Item = (usize, &str, bool)> {
        self.text().into_iter().flat_map(|text| text.lines.iter()).enumerate().filter_map(|(row, line)| {
            match line {
                PanelLine::Heading { label, expanded, .. } => Some((row, label.as_str(), *expanded)),
                _ => None,
            }
        })
    }

    pub(crate) fn visible_lines(&self, show_bytes: bool, rows: usize, width: usize) -> Vec<String> {
        let Some(text) = self.text() else {
            return vec![];
        };
        let quick = matches!(self.model, PanelModel::Quick(_));
        let interior = rows;
        let rows = if quick { rows.saturating_sub(2) } else { rows };
        let mut lines: Vec<String> = text
            .lines
            .iter()
            .map(|line| line.display(show_bytes))
            .collect();
        if let PanelModel::Quick(QuickView {
            stats: Some(stats), ..
        }) = &self.model
        {
            let prefix = if stats.interrupted || stats.error.is_some() {
                "~"
            } else {
                ""
            };
            let labels = [
                "MQuickViewFolders",
                "MQuickViewFiles",
                "MQuickViewBytes",
                "MQuickViewAllocated",
                "MQuickViewCluster",
                "MQuickViewSlack",
            ]
            .map(crate::lang::msg);
            let column = labels
                .iter()
                .map(|label| unicode_width::UnicodeWidthStr::width(label.as_str()))
                .max()
                .unwrap_or(0)
                + 1;
            for (index, value) in [
                stats.folders.to_string(),
                stats.files.to_string(),
                metric(stats.bytes, show_bytes),
                format!(
                    "{} ({}%)",
                    metric(stats.allocated, show_bytes),
                    percentage(stats.allocated, stats.bytes)
                ),
                stats
                    .cluster
                    .map(|cluster| metric(cluster, true))
                    .unwrap_or_default(),
                format!(
                    "{} ({}%)",
                    metric(stats.slack, show_bytes),
                    percentage(stats.slack, stats.allocated)
                ),
            ]
            .into_iter()
            .enumerate()
            {
                if index == 4 {
                    lines.push(String::new());
                }
                let label = crate::interf::pad_fit(&labels[index], column, false);
                lines.push(if value.is_empty() {
                    String::new()
                } else {
                    format!("{label}{prefix}{value}")
                });
            }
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
        if quick && interior >= 2 {
            lines.resize(rows, String::new());
            lines.push(String::new());
            let name = self
                .source
                .as_ref()
                .and_then(|s| {
                    s.path
                        .as_deref()
                        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                        .or_else(|| s.item.as_ref().map(|(name, _)| name.clone()))
                })
                .unwrap_or_default();
            lines.push(name);
        }
        lines
    }
}

fn description_names(patterns: &str) -> impl Iterator<Item = &str> {
    let mut quoted = false;
    patterns
        .split(move |c| {
            if c == '"' {
                quoted = !quoted;
            }
            !quoted && matches!(c, ',' | ';')
        })
        .map(|s| s.trim().trim_matches('"'))
        .filter(|s| !s.is_empty())
}

fn description_candidate(dir: &Path, pattern: &str) -> std::io::Result<Option<PathBuf>> {
    let relative = Path::new(pattern);
    if relative.is_absolute() {
        return Ok(None);
    }
    let candidate = dir.join(relative);
    if fs::is_file(&candidate) {
        return Ok(Some(candidate));
    }
    let Some(leaf) = relative.file_name().and_then(|name| name.to_str()) else {
        return Ok(None);
    };
    if !leaf.contains(['*', '?', '[']) {
        return Ok(None);
    }
    let parent = dir.join(relative.parent().unwrap_or_else(|| Path::new("")));
    let mut entries = match fs::read_directory(&parent) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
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
    Ok(None)
}

/// Update cached source data before rendering and discard it when the panel closes.
pub fn refresh(app: &mut App) {
    for id in [SideId::Left, SideId::Right] {
        let side = app.side(id);
        if !matches!(side.view, PanelView::Quick | PanelView::Info) {
            if side.auxiliary.source.is_some() {
                app.side_mut(id).auxiliary = Default::default();
            }
            continue;
        }
        if !side.visible {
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
            let mut content = PanelContent { local_sections: app.side(id).auxiliary.local_sections, ..Default::default() };
            let quick = key.view == PanelView::Quick;
            content.load(key, &app.config);
            let remembered = if quick { app.quick_view_wrap } else { app.info_view_wrap };
            if let (Some(wrap), Some(viewer)) = (remembered, content.viewer_mut()) {
                viewer.wrap = wrap;
            }
            app.side_mut(id).auxiliary = content;
        }
    }
}

pub fn advance(app: &mut App) -> bool {
    let mut pending = false;
    for id in [SideId::Left, SideId::Right] {
        if !app.side(id).visible {
            continue;
        }
        let content = &mut app.side_mut(id).auxiliary;
        if let (PanelModel::Info(info), Some(key)) = (&mut content.model, &content.source) {
            info.update_measurements(key);
        }
        if let Some(scan) = content.stats_mut() {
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

fn effective_sections(app: &App, id: SideId) -> [bool; 5] {
    app.side(id).auxiliary.local_sections.unwrap_or_else(|| sections(&app.config.info_panel.sections))
}

pub(crate) fn info_press(app: &mut App, id: SideId, row: usize, left: bool, inside_viewer: bool) {
    let auxiliary = &app.side(id).auxiliary;
    let Some(text) = auxiliary.text() else { return };
    if let Some(PanelLine::Heading { section, .. }) = text.lines.get(row) {
        if left {
            let mut bits = effective_sections(app, id);
            bits[*section] = !bits[*section];
            app.side_mut(id).auxiliary.local_sections = Some(bits);
        }
    } else if row >= text.lines.len() {
        if let Some(viewer) = &text.viewer {
            let path = viewer.path.clone();
            if !left {
                actions::edit_path(app, &path);
                return;
            }
            if inside_viewer && row > text.lines.len() + 1 {
                actions::open_viewer(app, &path);
                return;
            }
        }
    }
    app.active = id;
}

pub(crate) fn section_menu(app: &mut App) {
    let flags = effective_sections(app, app.active);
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
    let mut bits = effective_sections(app, app.active);
    app.side_mut(app.active).auxiliary.local_sections = None;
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
    let area = ratatui::layout::Rect::new(0, 0, app.cols, app.rows);
    let height = crate::draw::layout(app, area).panel(id).map_or(0, |rect| rect.height);
    let page = app.side(id).auxiliary.viewer_rows(height);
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
        if view == PanelView::Info {
            app.side_mut(id).auxiliary.source = None;
        } else {
            app.side_mut(other).files.reload(None);
        }
        return true;
    }
    if view == PanelView::Info && key.ctrl && key.base == F(12) {
        section_menu(app);
        return true;
    }
    if view == PanelView::Quick && (plain || (!key.ctrl && !key.alt && key.base == KeypadBegin)) {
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
            F(3) | KeypadBegin => {
                if app.side(other).view == PanelView::Files {
                    let unavailable = app.side(id).auxiliary.source.as_ref().is_some_and(|source| {
                        !source.is_directory && source.path.as_ref().is_some_and(|path| !fs::is_file(path))
                    });
                    if unavailable {
                        actions::warn(app, "Quick view", "File is unavailable");
                    } else {
                        app.active = other;
                        actions::view(app);
                        app.active = id;
                    }
                }
                return true;
            }
            _ => {}
        }
    }
    if view == PanelView::Info && !key.ctrl && !key.alt
        && (key.base == KeypadBegin || (plain && matches!(key.base, F(3) | F(4))))
    {
        let panel = &app.side(id).auxiliary;
        let current = panel.viewer().filter(|_| page > 0).map(|v| v.path.clone());
        if key.base == F(4) {
            let path = current.or_else(|| {
                let source = panel.source.as_ref()?;
                let directory = source.directory.as_deref()?;
                let name = description_names(&source.folder_masks).find(|name| {
                    !name.contains(['*', '?']) && !Path::new(name).is_absolute()
                })?;
                Some(directory.join(name))
            });
            if let Some(path) = path { actions::edit_path(app, &path); }
        } else if let Some(path) = current {
            actions::open_viewer(app, &path);
        }
        return true;
    }
    if !app.cmdline.is_empty() && matches!(key.base, Left | Right | Home | End) {
        return false;
    }
    if page == 0 { return false; }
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
                let result = v.on_key(key, page);
                if key.base == F(2) {
                    let wrap = v.wrap;
                    if view == PanelView::Quick { app.quick_view_wrap = Some(wrap); }
                    else { app.info_view_wrap = Some(wrap); }
                }
                if let ViewerOut::Message(text) = result {
                    actions::warn(app, "Viewer", &text);
                }
            }
            _ => return false,
        }
        return true;
    }
    plain && matches!(key.base, Up | Down | Home | End | PageUp | PageDown)
}

#[cfg(test)]
mod info_measurement_tests {
    use super::*;

    #[test]
    fn updating_live_fields_preserves_description_position() {
        let scratch = fs::TestScratchDir::new();
        fs::write_bytes(&scratch.file("DirInfo"), b"first\nsecond\nthird\n").unwrap();
        let mut app = App::fresh(scratch.0.clone(), scratch.0.clone());
        app.left.view = PanelView::Info;
        app.config.system.folder_info_files = "DirInfo".into();
        refresh(&mut app);
        let PanelModel::Info(panel) = &mut app.left.auxiliary.model else { panic!("info panel") };
        panel.text.viewer.as_mut().unwrap().top = 1;
        panel.text.lines[0] = PanelLine::Text("stale".into());
        panel.measured -= std::time::Duration::from_secs(6);
        advance(&mut app);
        let PanelModel::Info(panel) = &app.left.auxiliary.model else { panic!("info panel") };
        assert!(matches!(&panel.text.lines[0], PanelLine::Text(value) if value.starts_with("Computer:")));
        assert_eq!(panel.text.viewer.as_ref().unwrap().top, 1);
    }
}
