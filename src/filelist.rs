//! File panel model. Mirrors Far's `filelist`: directory, archive, or temporary listing,
//! with sort, filter, selection, and view mode. Drawing lives elsewhere.

pub mod provider;

use provider::{PanelProvider, ProviderData};
use std::sync::Arc;
use std::cmp::Ordering;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use unicode_width::UnicodeWidthStr;

use crate::archive;
use crate::config::{DizSettings, SortBy, SortLayer, SortOrder, default_sort_layers};
use crate::filefilterparams::{DEFAULT_SORT_GROUP, FileFilterParams, FilterFile};
use crate::filemasks::FileMasks;
use crate::dizlist::{self, DizList, FlushOutcome};
use crate::platform::fs::{self, FileInfo};
use crate::platform::security;

#[derive(Clone, Debug)]
pub enum Place {
    Dir(PathBuf),
    Archive { path: PathBuf, prefix: String },
    Temp { title: String, items: Vec<PathBuf> },
    Provider(Arc<dyn PanelProvider>),
}

impl Place {
    pub fn title(&self) -> String {
        match self {
            Self::Dir(p) => crate::platform::path::display(p),
            Self::Archive { path, prefix } => {
                let name = path
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "archive".into());
                if prefix.is_empty() {
                    format!("{name}:/")
                } else {
                    format!("{name}:/{prefix}")
                }
            }
            Self::Temp { title, .. } => title.clone(),
            Self::Provider(provider) => provider.title().to_owned(),
        }
    }

    pub fn is_temp(&self) -> bool {
        matches!(self, Self::Temp { .. })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Col {
    Name,
    Size,
    Date,
    Time,
    Write,
    Create,
    Access,
    Alloc,
    Attr,
    Owner,
    Links,
    Desc,
    Extension,
}

impl Col {
    pub fn header(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Size => "Size",
            Self::Date => "Date",
            Self::Time => "Time",
            Self::Write => "Write",
            Self::Create => "Created",
            Self::Access => "Accessed",
            Self::Alloc => "Alloc",
            Self::Attr => "Attr",
            Self::Owner => "Owner",
            Self::Links => "Links",
            Self::Desc => "Description",
            Self::Extension => "Ext",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ViewMode {
    pub id: u8,
    pub title: &'static str,
    pub columns: &'static [Col],
    /// Brief and medium repeat the name down several columns.
    pub name_columns: u8,
}

pub fn view_mode(id: u8) -> ViewMode {
    match id {
        0 => ViewMode {
            id: 0,
            title: "Alternative full",
            columns: &[Col::Name, Col::Size, Col::Date],
            name_columns: 1,
        },
        1 => ViewMode {
            id: 1,
            title: "Brief",
            columns: &[Col::Name, Col::Name, Col::Name],
            name_columns: 3,
        },
        2 => ViewMode {
            id: 2,
            title: "Medium",
            columns: &[Col::Name, Col::Name],
            name_columns: 2,
        },
        3 => ViewMode {
            id: 3,
            title: "Full",
            columns: &[Col::Name, Col::Size, Col::Date, Col::Time],
            name_columns: 1,
        },
        4 => ViewMode {
            id: 4,
            title: "Wide",
            columns: &[Col::Name, Col::Size],
            name_columns: 1,
        },
        5 => ViewMode {
            id: 5,
            title: "Detailed",
            columns: &[
                Col::Name,
                Col::Size,
                Col::Alloc,
                Col::Write,
                Col::Create,
                Col::Access,
                Col::Attr,
            ],
            name_columns: 1,
        },
        6 => ViewMode {
            id: 6,
            title: "Descriptions",
            columns: &[Col::Name, Col::Desc],
            name_columns: 1,
        },
        7 => ViewMode {
            id: 7,
            title: "Long descriptions",
            columns: &[Col::Name, Col::Size, Col::Desc],
            name_columns: 1,
        },
        8 => ViewMode {
            id: 8,
            title: "Owners",
            columns: &[Col::Name, Col::Size, Col::Owner],
            name_columns: 1,
        },
        9 => ViewMode {
            id: 9,
            title: "Links",
            columns: &[Col::Name, Col::Size, Col::Links],
            name_columns: 1,
        },
        _ => view_mode(3),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnWidth {
    Auto,
    Fixed(usize),
    Percent(usize),
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelColumn {
    pub kind: Col,
    pub width: ColumnWidth,
    pub flags: ColumnFlags,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ColumnFlags {
    pub mark: bool,
    pub right_align: bool,
    pub no_extension: bool,
    pub group_digits: bool,
}

#[derive(Clone, Debug)]
pub struct PanelModeSettings {
    pub columns: Vec<PanelColumn>,
    pub status: Vec<PanelColumn>,
    pub full_screen: bool,
    pub(crate) align_extensions: bool,
    pub(crate) align_folder_extensions: bool,
    pub(crate) folders_upper_case: bool,
    pub(crate) files_lower_case: bool,
    pub(crate) upper_to_lower_case: bool,
}

#[derive(Clone, Debug)]
pub struct PanelLayout {
    pub columns: Vec<(Col, usize, usize)>, // kind, x relative to panel interior, width
    pub flags: Vec<ColumnFlags>,
    pub stripes: usize,
    pub columns_per_stripe: usize,
}

impl PanelModeSettings {
    pub fn builtin(id: u8) -> Self {
        use Col::*;
        use ColumnWidth::*;
        let a = |kind| PanelColumn {
            kind,
            width: Auto,
            flags: ColumnFlags::default(),
        };
        let f = |kind, n| PanelColumn {
            kind,
            width: Fixed(n),
            flags: ColumnFlags::default(),
        };
        let p = |kind, n| PanelColumn {
            kind,
            width: Percent(n),
            flags: ColumnFlags::default(),
        };
        let detail_status = vec![a(Name), f(Size, 6), a(Date), f(Time, 5)];
        let (columns, status, full_screen) = match id {
            0 => (vec![a(Name), f(Size, 10), a(Date)], vec![a(Name)], false),
            1 => (vec![a(Name), a(Name), a(Name)], detail_status, false),
            2 => (vec![a(Name), a(Name)], detail_status, false),
            3 => (
                vec![a(Name), f(Size, 6), a(Date), f(Time, 5)],
                vec![a(Name)],
                false,
            ),
            4 => (vec![a(Name), f(Size, 6)], detail_status, false),
            5 => (
                vec![
                    a(Name),
                    f(Size, 6),
                    f(Alloc, 6),
                    f(Write, 14),
                    f(Create, 14),
                    f(Access, 14),
                    a(Attr),
                ],
                vec![a(Name)],
                true,
            ),
            6 => (vec![p(Name, 40), a(Desc)], detail_status, false),
            7 => (vec![a(Name), f(Size, 6), p(Desc, 70)], vec![a(Name)], true),
            8 => (
                vec![a(Name), f(Size, 6), f(Owner, 15)],
                vec![a(Name), f(Size, 6), a(Date), f(Time, 15)],
                false,
            ),
            9 => (vec![a(Name), f(Size, 6), f(Links, 3)], detail_status, false),
            _ => return Self::builtin(3),
        };
        let mut columns = columns;
        let mut status = status;
        if id == 0 {
            columns[0].flags.mark = true;
            columns[1].flags.group_digits = true;
        }
        status[0].flags.right_align = true;
        Self {
            columns,
            status,
            full_screen,
            align_extensions: id != 2 && id != 4,
            align_folder_extensions: false,
            folders_upper_case: false,
            files_lower_case: false,
            upper_to_lower_case: false,
        }
    }

    pub fn layout(&self, width: usize) -> PanelLayout {
        let mut cols: Vec<_> = self
            .columns
            .iter()
            .copied()
            .filter(|c| c.width != ColumnWidth::Hidden)
            .collect();
        if cols.is_empty() {
            cols.push(PanelColumn {
                kind: Col::Name,
                width: ColumnWidth::Auto,
                flags: ColumnFlags::default(),
            });
        }
        let width = width.max(1);
        let mut sizes: Vec<usize> = cols
            .iter()
            .map(|c| match c.width {
                ColumnWidth::Fixed(n) => n,
                ColumnWidth::Auto => default_width(c.kind),
                ColumnWidth::Percent(_) => 0,
                ColumnWidth::Hidden => 0,
            })
            .collect();
        let gaps = cols.len().saturating_sub(1);
        let fixed: usize = sizes.iter().sum();
        let extra = width.saturating_sub(fixed + gaps);
        let percent_total: usize = cols
            .iter()
            .filter_map(|c| {
                if let ColumnWidth::Percent(n) = c.width {
                    Some(n)
                } else {
                    None
                }
            })
            .sum();
        let auto_count = cols
            .iter()
            .filter(|c| c.width == ColumnWidth::Auto && default_width(c.kind) == 0)
            .count();
        let percent_space = if percent_total > 100 || auto_count == 0 {
            extra
        } else {
            extra * percent_total / 100
        };
        for (i, col) in cols.iter().enumerate() {
            if let ColumnWidth::Percent(n) = col.width {
                sizes[i] = (percent_space * n / percent_total.max(1)).max(1);
            }
        }
        let taken: usize = sizes.iter().sum();
        let remainder = width.saturating_sub(taken + gaps);
        let mut remaining_auto = auto_count;
        let mut remaining_space = remainder;
        for (i, col) in cols.iter().enumerate() {
            if col.width == ColumnWidth::Auto && sizes[i] == 0 {
                sizes[i] = (remaining_space / remaining_auto.max(1)).max(1);
                remaining_space = remaining_space.saturating_sub(sizes[i]);
                remaining_auto -= 1;
            }
        }
        while sizes.len() > 1 && sizes.iter().sum::<usize>() + sizes.len() - 1 > width {
            let last = sizes.len() - 1;
            let before = sizes[..last].iter().sum::<usize>() + last;
            if before < width {
                sizes[last] = width - before;
                break;
            }
            sizes.pop();
            cols.pop();
        }
        if sizes.len() == 1 {
            sizes[0] = sizes[0].min(width);
        }
        let mut out = Vec::new();
        let mut flags = Vec::new();
        let mut x = 0;
        for (col, size) in cols.iter().zip(sizes) {
            out.push((col.kind, x, size));
            flags.push(col.flags);
            x += size + 1;
        }
        let mut columns_per_stripe = out.len().max(1);
        for stride in 1..=out.len() / 2 {
            if out.len() % stride == 0
                && out
                    .iter()
                    .enumerate()
                    .all(|(i, c)| c.0 == out[i % stride].0)
            {
                columns_per_stripe = stride;
                break;
            }
        }
        PanelLayout {
            stripes: out.len().max(1) / columns_per_stripe,
            columns_per_stripe,
            columns: out,
            flags,
        }
    }
}

fn default_width(col: Col) -> usize {
    match col {
        Col::Size | Col::Alloc | Col::Attr => 6,
        Col::Date => 8,
        Col::Time => 5,
        Col::Write | Col::Create | Col::Access => 14,
        Col::Links => 3,
        _ => 0,
    }
}

fn parse_columns(titles: &str, widths: &str) -> Vec<PanelColumn> {
    let widths: Vec<_> = widths.split(',').collect();
    let mut cols = Vec::new();
    for (i, title) in titles.split(',').enumerate() {
        let title = title.trim();
        let kind = match title {
            s if s.starts_with('N') => Col::Name,
            s if s.starts_with('S') => Col::Size,
            s if s.starts_with('P') => Col::Alloc,
            "D" => Col::Date,
            "T" => Col::Time,
            s if s.starts_with("DM") => Col::Write,
            s if s.starts_with("DC") => Col::Create,
            s if s.starts_with("DA") => Col::Access,
            "A" => Col::Attr,
            "Z" => Col::Desc,
            s if s.starts_with('O') => Col::Owner,
            "LN" => Col::Links,
            s if s.starts_with('X') => Col::Extension,
            _ => continue,
        };
        let raw = widths.get(i).copied().unwrap_or("").trim();
        let width = if let Some(n) = raw.strip_suffix('%').and_then(|s| s.parse::<usize>().ok()) {
            ColumnWidth::Percent(n.min(10000))
        } else if let Ok(n) = raw.parse::<i64>() {
            if n < 0 {
                ColumnWidth::Hidden
            } else if n == 0 {
                ColumnWidth::Auto
            } else {
                ColumnWidth::Fixed((n as usize).min(65535))
            }
        } else {
            ColumnWidth::Auto
        };
        let name_mods = title.strip_prefix('N').unwrap_or("");
        let size_mods = title.strip_prefix('S').unwrap_or("");
        let flags = ColumnFlags {
            mark: kind == Col::Name && name_mods.contains('M'),
            right_align: kind == Col::Name && (name_mods.contains('R') || name_mods.contains('F')),
            no_extension: kind == Col::Name && name_mods.contains('N'),
            group_digits: kind == Col::Size && size_mods.contains('C'),
        };
        cols.push(PanelColumn { kind, width, flags });
    }
    if cols.is_empty() {
        cols.push(PanelColumn {
            kind: Col::Name,
            width: ColumnWidth::Auto,
            flags: ColumnFlags::default(),
        });
    }
    cols
}

/// Ctrl+1 .. Ctrl+0 in Far order.
pub fn mode_from_digit(d: u8) -> u8 {
    match d {
        1 => 1,
        2 => 2,
        3 => 3,
        4 => 4,
        5 => 5,
        6 => 6,
        7 => 7,
        8 => 8,
        9 => 9,
        0 => 0,
        _ => 3,
    }
}

/// A stepped job can finish after a sort, reload, or panel swap.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(crate) struct SelectionItem {
    id: u64,
    index_hint: usize,
}

pub(crate) fn new_item_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Debug)]
pub struct Entry {
    id: u64,
    pub info: FileInfo,
    pub selected: bool,
    pub prev_selected: bool,
    pub description: String,
    pub is_up: bool,
    /// Path inside an archive, when this row comes from one.
    pub inner: Option<String>,
    /// The source controls which file operations can consume this item.
    pub source: ItemSource,
    /// Stable identity and optional opaque metadata supplied by a virtual provider.
    pub provider: Option<ProviderData>,
    /// Position in the provider's enumeration, before panel sorting.
    pub original_position: usize,
    pub sort_group: i32,
}

#[derive(Hash, PartialEq, Eq)]
enum RefreshKey {
    Provided(u64),
    File(ItemSource, PathBuf, Option<String>, String),
}

impl Entry {
    pub(crate) fn disk(info: FileInfo, original_position: usize, description: String) -> Self {
        Self {
            info,
            id: new_item_id(),
            selected: false,
            prev_selected: false,
            description,
            is_up: false,
            inner: None,
            source: ItemSource::Disk,
            provider: None,
            original_position,
            sort_group: DEFAULT_SORT_GROUP,
        }
    }

    fn refresh_key(&self) -> RefreshKey {
        if let Some(data) = &self.provider {
            return RefreshKey::Provided(data.key);
        }
        RefreshKey::File(self.source, self.info.path.clone(), self.inner.clone(), self.info.name.clone())
    }

    pub fn is_file_target(&self) -> bool {
        !self.is_up && self.source != ItemSource::Plugin
    }

    pub(crate) fn selection_item(&self) -> SelectionItem {
        SelectionItem {
            id: self.id,
            index_hint: self.original_position,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ItemSource {
    Parent,
    Disk,
    Archive,
    Temporary,
    Plugin,
}

#[derive(Clone, Debug)]
pub struct ListOpt {
    pub text_order: crate::platform::collation::TextOrder,
    pub sort: SortBy,
    pub reverse: bool,
    pub dirs_first: bool,
    pub selected_first: bool,
    pub group_sort: bool,
    pub sort_layers: Vec<Vec<SortLayer>>,
    pub allow_reverse_sort: bool,
    pub mask_groups: crate::filemasks::MaskGroups,
    pub sort_group_rules: Vec<FileFilterParams>,
    pub sort_folder_ext: bool,
    pub show_hidden: bool,
    pub treat_dot_files_as_hidden: bool,
    pub show_dots_in_root: bool,
    pub short_names: bool,
    pub filters: std::sync::Arc<crate::filefilter::PanelFilters>,
    pub filter_area: crate::filefilterparams::FilterArea,
    pub read_descriptions: bool,
    pub diz: DizSettings,
    /// Stored replacements for Far's ten predefined view modes.
    pub panel_modes: Vec<crate::config::PanelMode>,
}

impl Default for ListOpt {
    fn default() -> Self {
        Self {
            text_order: Default::default(),
            sort: SortBy::Name,
            reverse: false,
            dirs_first: true,
            selected_first: false,
            group_sort: false,
            sort_layers: SortBy::ALL.into_iter().map(default_sort_layers).collect(),
            allow_reverse_sort: true,
            sort_group_rules: Vec::new(),
            mask_groups: Default::default(),
            sort_folder_ext: false,
            show_hidden: false,
            treat_dot_files_as_hidden: false,
            show_dots_in_root: false,
            short_names: false,
            filters: Default::default(),
            filter_area: crate::filefilterparams::FilterArea::PanelLeft,
            read_descriptions: true,
            diz: DizSettings::default(),
            panel_modes: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct FileList {
    pub(crate) revision: u64,
    pub place: Place,
    pub entries: Vec<Entry>,
    pub view: Vec<usize>,
    pub cursor: usize,
    pub scroll: usize,
    pub column_scroll: usize,
    pub mode: u8,
    pub opt: ListOpt,
    pub filtered_extensions: std::collections::BTreeSet<String>,
    pub error: Option<String>,
    pub description_error: Option<String>,
    pub diz: DizList,
    previous_panel: Option<Box<FileList>>,
    shift_selection: Option<bool>,
    selection_order: std::vec::IntoIter<usize>,
    selection_start: bool,
    return_current_file: bool,
    last_selected: Option<usize>,
}

impl FileList {
    pub fn set_view_mode(&mut self, mode: u8) {
        self.mode = view_mode(mode).id;
    }

    pub fn panel_mode(&self) -> PanelModeSettings {
        let mut settings = PanelModeSettings::builtin(self.mode);
        if let Some(saved) = self.opt.panel_modes.get(self.mode as usize) {
            if !saved.column_titles.is_empty() {
                settings.columns = parse_columns(&saved.column_titles, &saved.column_widths);
            }
            if !saved.status_column_titles.is_empty() {
                settings.status =
                    parse_columns(&saved.status_column_titles, &saved.status_column_widths);
            }
            if saved.stored
                || !saved.column_titles.is_empty()
                || !saved.status_column_titles.is_empty()
            {
                settings.full_screen = saved.flags & 1 != 0;
                settings.align_extensions = saved.flags & 2 != 0;
                settings.align_folder_extensions = saved.flags & 4 != 0;
                settings.folders_upper_case = saved.flags & 8 != 0;
                settings.files_lower_case = saved.flags & 32 != 0;
                settings.upper_to_lower_case = saved.flags & 64 != 0;
            }
        }
        settings
    }

    pub fn is_column_displayed(&self, col: Col) -> bool {
        let mode = self.panel_mode();
        mode.columns
            .iter()
            .chain(&mode.status)
            .any(|c| c.kind == col)
    }

    pub fn columns_count(&self, width: usize) -> usize {
        self.panel_mode().layout(width).stripes
    }

    pub fn plain_string(&self, view_index: usize) -> Option<String> {
        let entry = self.entries.get(*self.view.get(view_index)?)?;
        Some(
            self.panel_mode()
                .columns
                .iter()
                .map(|c| {
                    if c.kind == Col::Name {
                        let name = entry.info.display_name(self.opt.short_names);
                        if c.flags.no_extension && !entry.info.is_dir {
                            name.rsplit_once('.')
                                .map(|(stem, _)| stem.to_string())
                                .unwrap_or(name)
                        } else {
                            name
                        }
                    } else {
                        self.column_text(entry, c, false)
                    }
                })
                .collect::<Vec<_>>()
                .join(""),
        )
    }
    pub fn is_diz_displayed(&self) -> bool {
        self.is_column_displayed(Col::Desc)
    }

    pub fn should_update_diz(&self) -> bool {
        dizlist::should_update_descriptions(&self.opt.diz, self.is_diz_displayed())
    }

    /// Re-read before editing so a disabled panel reader cannot overwrite an existing list.
    pub fn edit_description(
        &mut self,
        name: &str,
        short_name: &str,
        text: &str,
        confirm_read_only: impl FnOnce(&Path) -> bool,
    ) -> Result<FlushOutcome, String> {
        let Place::Dir(dir) = &self.place else {
            return Err("descriptions require a directory panel".into());
        };
        let mut diz = DizList::new();
        diz.read(dir, None, &self.opt.diz, true)
            .map_err(|err| format!("description: {err}"))?;
        if text.is_empty() {
            diz.erase(name, short_name);
        } else {
            diz.set(name, short_name, text, &self.opt.diz);
        }
        let outcome = diz
            .flush(dir, None, &self.opt.diz, confirm_read_only)
            .map_err(|err| format!("description: {err}"))?;
        if outcome == FlushOutcome::Saved {
            self.reload(None);
        }
        Ok(outcome)
    }

    pub fn open(place: Place, opt: ListOpt, mode: u8) -> Self {
        let mut list = Self {
            revision: 0,
            place,
            entries: Vec::new(),
            filtered_extensions: Default::default(),
            view: Vec::new(),
            cursor: 0,
            scroll: 0,
            column_scroll: 0,
            mode,
            opt,
            error: None,
            previous_panel: None,
            shift_selection: None,
            selection_order: Default::default(),
            selection_start: false,
            return_current_file: false,
            last_selected: None,
            description_error: None,
            diz: DizList::new(),
        };
        list.reload(None);
        list
    }

    /// Push a virtual panel and retain the previous cursor, marks, and display options.
    pub fn set_provider(&mut self, provider: Arc<dyn PanelProvider>) {
        let next = Self::open(Place::Provider(provider), self.opt.clone(), self.mode);
        let previous = std::mem::replace(self, next);
        self.previous_panel = Some(Box::new(previous));
    }

    #[cfg(target_os = "linux")]
    /// Mount a handle returned by the supplied plugin.
    ///
    /// # Safety
    /// The caller transfers exclusive ownership of a live panel handle from
    /// this module's OpenW entry point, including responsibility for ClosePanelW.
    pub unsafe fn open_native_panel(
        &mut self,
        plugin: std::rc::Rc<crate::platform::native_plugin::NativePlugin>,
        handle: std::ptr::NonNull<std::ffi::c_void>,
    ) -> Result<(), String> {
        let provider = crate::platform::native_panel::NativePanel::new(plugin, handle);
        self.mount_native_panel(provider)
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn mount_native_panel(&mut self, provider: crate::platform::native_panel::NativePanel) -> Result<(), String> {
        self.set_provider(Arc::new(provider));
        if let Some(error) = self.error.clone() {
            self.leave_provider();
            return Err(error);
        }
        Ok(())
    }
    pub fn leave_provider(&mut self) {
        if let Some(mut previous) = self.previous_panel.take() {
            previous.opt.filters = self.opt.filters.clone();
            previous.opt.filter_area = self.opt.filter_area;
            previous.rebuild_view();
            *self = *previous;
        }
    }

    pub(crate) fn startup_panel(&self) -> &Self {
        let mut panel = self;
        while let Some(previous) = panel.previous_panel.as_deref() {
            panel = previous;
        }
        panel
    }

    pub fn is_provider(&self) -> bool {
        matches!(self.place, Place::Provider(_))
    }

    pub fn reload(&mut self, keep_name: Option<&str>) {
        self.reload_with_selection(keep_name, true);
    }

    pub(crate) fn reload_with_selection(&mut self, keep_name: Option<&str>, keep_selection: bool) {
        self.revision = self.revision.wrapping_add(1);
        self.selection_order = Default::default();
        self.selection_start = false;
        self.return_current_file = false;
        self.last_selected = None;
        let mut previous: HashMap<_, VecDeque<_>> = HashMap::new();
        for entry in self.entries.iter().filter(|e| !e.is_up) {
            previous
                .entry(entry.refresh_key())
                .or_default()
                .push_back((entry.selected, entry.prev_selected, entry.id));
        }
        let current_key = self.current().and_then(|e| e.provider.as_ref()).map(|data| data.key);
        let current = keep_name
            .map(|s| s.to_string())
            .or_else(|| self.current().map(|e| e.info.name.clone()));
        let mut diz = DizList::new();
        let mut description_error = None;
        match load_entries(&self.place, &self.opt, &mut diz, &mut description_error) {
            Ok(entries) => {
                self.entries = entries;
                self.error = None;
            }
            Err(err) => {
                self.error = Some(err);
                if self.is_provider() {
                    // The last complete listing remains usable until a later refresh succeeds.
                    return;
                }
                self.entries = parent_for(&self.place, &self.opt).into_iter().collect();
            }
        }
        self.diz = diz;
        self.description_error = description_error;
        for ent in &mut self.entries {
            if let Some((selected, prev_selected, id)) = previous
                .get_mut(&ent.refresh_key())
                .and_then(VecDeque::pop_front)
            {
                if keep_selection {
                    ent.selected = selected;
                    ent.prev_selected = prev_selected;
                }
                ent.id = id;
            }
        }
        // The old view indexes the old entries; rebuild from an empty view after reload.
        self.view.clear();
        self.rebuild_view();
        if let Some(key) = current_key.filter(|_| keep_name.is_none()) {
            if let Some(position) = self.view.iter().position(|&i| {
                self.entries[i].provider.as_ref().is_some_and(|data| data.key == key)
            }) { self.cursor = position; }
        } else if let Some(name) = current {
            self.position_on(&name);
        }
        self.notify_provider_selection();
        self.clamp_cursor();
    }

    pub fn filter_is_enabled(&self) -> bool {
        self.opt.filters.is_enabled_on_panel(self.opt.filter_area)
    }

    /// Evaluate the stored row at a particular instant, independently of its display position.
    pub fn file_in_filter_at(&self, index: usize, now: SystemTime) -> bool {
        self.entries.get(index).is_some_and(|entry| {
            self.opt.filters.file_in_filter(
                &FilterFile::from_file_info(&entry.info), self.opt.filter_area, now
            )
        })
    }

    pub fn rebuild_view(&mut self) {
        self.rebuild_view_at(crate::platform::chrono::now());
    }

    pub fn rebuild_view_at(&mut self, now: SystemTime) {
        let current = self.current().map(|e| e.id);
        if self.opt.group_sort {
            for entry in &mut self.entries {
                entry.sort_group = if entry.is_up { DEFAULT_SORT_GROUP } else {
                    crate::hilight::get_group(&FilterFile::from_file_info(&entry.info), &self.opt.sort_group_rules, now)
                };
            }
        }
        let filtering = self.filter_is_enabled();
        let mut rejected_extensions = std::mem::take(&mut self.filtered_extensions);
        rejected_extensions.clear();
        let mut idxs: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(index, e)| {
                if e.is_up {
                    return true;
                }
                if should_hide_files_from_view(
                    self.opt.show_hidden,
                    self.opt.treat_dot_files_as_hidden,
                    &e.info.attributes,
                    &e.info.name,
                ) {
                    return false;
                }
                if filtering && !self.file_in_filter_at(*index, now) {
                    if !e.info.is_dir {
                        rejected_extensions.insert(crate::filefilter::extension(&e.info.name).to_owned());
                    }
                    return false;
                }
                true
            })
            .map(|(i, _)| i)
            .collect();
        self.filtered_extensions = rejected_extensions;
        let opt = self.opt.clone();
        let entries = &self.entries;
        idxs.sort_by(|&a, &b| compare_entries(&entries[a], &entries[b], &opt));
        self.view = idxs;
        if let Some(identity) = current {
            if let Some(position) = self.view.iter().position(|&i| {
                let e = &self.entries[i];
                e.id == identity
            }) { self.cursor = position; }
        }
        self.clamp_cursor();
    }

    pub fn apply_sort_mode(&mut self, mode: SortBy) {
        self.opt.sort = mode;
        self.rebuild_view();
    }

    pub fn set_sort_mode(&mut self, mode: SortBy, keep_order: bool) {
        if !keep_order {
            self.opt.reverse = if self.opt.sort == mode && self.opt.allow_reverse_sort {
                !self.opt.reverse
            } else {
                self.opt.sort_layers[mode as usize].first().map_or(false, |layer| layer.order == SortOrder::Descend)
            };
        }
        self.apply_sort_mode(mode);
    }

    pub fn change_sort_order(&mut self, reverse: bool) {
        self.opt.reverse = reverse;
        self.rebuild_view();
    }

    pub fn change_directories_first(&mut self, enabled: bool) {
        self.opt.dirs_first = enabled;
        self.rebuild_view();
    }

    pub fn set_selected_first_mode(&mut self, enabled: bool) {
        self.opt.selected_first = enabled;
        self.rebuild_view();
    }

    pub fn read_sort_groups(&mut self, db: &crate::configdb::ConfigDb) {
        self.opt.sort_group_rules = read_sort_group_rules(db);
        if let Ok(rows) = db.list_strings(crate::config::MASKS_KEY) {
            let groups = crate::filemasks::MaskGroups::from_rows(rows);
            for rule in &mut self.opt.sort_group_rules {
                rule.compile_mask(&groups);
            }
        }
        self.rebuild_view();
    }

    pub fn current(&self) -> Option<&Entry> {
        self.get_item(-1)
    }

    /// Far accepts either -1 or -2 for the current item. Other indices address visible rows.
    pub fn get_item(&self, index: isize) -> Option<&Entry> {
        let position = match index {
            -1 | -2 => self.cursor,
            _ => usize::try_from(index).ok()?,
        };
        self.entries.get(*self.view.get(position)?)
    }

    pub fn file_info_at(&self, position: usize) -> Option<&FileInfo> {
        self.entries.get(*self.view.get(position)?).map(|entry| &entry.info)
    }

    pub fn current_names(&self) -> Option<(&str, &str)> {
        let info = self.file_info_at(self.cursor)?;
        let short = if info.alt_name.is_empty() {
            &info.name
        } else {
            &info.alt_name
        };
        Some((&info.name, short))
    }

    pub fn current_base_names(&self) -> Option<(&str, &str)> {
        let names = self.current_names()?;
        if let Place::Archive { path, .. } = &self.place {
            let host = path.file_name()?.to_str()?;
            return Some((host, host));
        }
        Some(names)
    }

    pub fn current_mut(&mut self) -> Option<&mut Entry> {
        let i = *self.view.get(self.cursor)?;
        self.entries.get_mut(i)
    }

    pub fn len_view(&self) -> usize {
        self.view.len()
    }

    pub fn move_by(&mut self, delta: isize) {
        self.cursor = self.cursor.saturating_add_signed(delta).min(self.view.len().saturating_sub(1));
    }

    pub fn end_shift_selection(&mut self) {
        self.shift_selection = None;
    }

    pub fn move_selection(&mut self, delta: isize) {
        self.move_selection_range(delta, 1, false);
    }

    fn notify_provider_selection(&self) {
        if let Place::Provider(provider) = &self.place {
            let keys: Vec<_> = self.entries.iter().filter(|e| e.selected)
                .filter_map(|e| e.provider.as_ref().map(|data| data.key)).collect();
            provider.selection_changed(&keys);
        }
    }

    fn selection_changed(&mut self) {
        if self.opt.selected_first { self.rebuild_view(); }
        self.notify_provider_selection();
    }

    pub(crate) fn select_visible_by(&mut self, mut select: impl FnMut(&Entry) -> bool) {
        for &i in &self.view {
            let entry = &mut self.entries[i];
            if !entry.is_up { entry.selected = select(entry); }
        }
        self.selection_changed();
    }

    pub fn move_selection_range(&mut self, delta: isize, steps: usize, include_final: bool) {
        let Some(&index) = self.view.get(self.cursor) else { return; };
        if self.shift_selection.is_none() {
            let reference = if self.entries[index].is_up {
                self.view.get(self.cursor + 1).copied().unwrap_or(index)
            } else { index };
            self.shift_selection = Some(!self.entries[reference].selected);
        }
        let value = self.shift_selection.unwrap_or(false);
        for _ in 0..steps {
            let Some(&index) = self.view.get(self.cursor) else { break; };
            if !self.entries[index].is_up { self.entries[index].selected = value; }
            self.move_by(delta);
        }
        if include_final {
            if let Some(&index) = self.view.get(self.cursor) {
                if !self.entries[index].is_up { self.entries[index].selected = value; }
            }
        }
        self.selection_changed();
    }

    pub fn ensure_visible(&mut self, rows: usize) {
        self.clamp_cursor();
        if rows == 0 {
            return;
        }
        self.scroll = self.scroll.min(self.view.len().saturating_sub(rows));
        if self.cursor >= self.scroll.saturating_add(rows) {
            self.scroll = self.cursor + 1 - rows;
        }
    }

    pub fn page(&mut self, rows: usize, down: bool) {
        let step = isize::try_from(rows.saturating_sub(1)).unwrap_or(isize::MAX);
        self.scroll_by(if down { step } else { -step }, rows);
    }

    pub(crate) fn scroll_by(&mut self, delta: isize, rows: usize) {
        self.scroll = self.scroll.saturating_add_signed(delta);
        self.move_by(delta);
        self.ensure_visible(rows);
    }

    pub fn toggle_select(&mut self, _select_folders: bool) -> bool {
        let Some(ent) = self.current_mut() else {
            return false;
        };
        if ent.is_up {
            return false;
        }
        ent.selected = !ent.selected;
        self.selection_changed();
        true
    }

    pub fn insert_selection(&mut self) {
        let old = self.cursor;
        let at_end = old + 1 == self.view.len();
        let next = self.view.get(old + 1).copied();
        self.toggle_select(true);
        // Far moves in the old order, then sorts selected items to the front.
        // At the last row it restores the end position after that sort.
        if self.opt.selected_first && at_end && old > 0 && self.current().is_some_and(|e| e.selected) {
            self.cursor = self.view.len() - 1;
        } else if let Some(next) = next {
            if let Some(position) = self.view.iter().position(|&i| i == next) { self.cursor = position; }
        }
    }

    pub fn select_all(&mut self, select_folders: bool) {
        self.save_selection();
        for &index in &self.view {
            let ent = &mut self.entries[index];
            if !ent.is_up && (!ent.info.is_dir || select_folders) { ent.selected = true; }
        }
        self.selection_changed();
    }

    pub fn select_current_extension(&mut self, select: bool, select_folders: bool) {
        let Some(current) = self.current() else { return; };
        let extension = selection_parts(&current.info.name).1.filter(|ext| !ext.is_empty()).map(str::to_string);
        self.apply_selection(select, select_folders, |ent| {
            match (selection_parts(&ent.info.name).1.filter(|ext| !ext.is_empty()), extension.as_deref()) {
                (None, None) => true,
                (Some(ext), Some(want)) => same_selection_part(ext, want),
                _ => false,
            }
        });
    }

    pub fn select_current_basename(&mut self, select: bool, select_folders: bool) {
        let Some(current) = self.current() else { return; };
        let stem = selection_parts(&current.info.name).0.to_string();
        self.apply_selection(select, select_folders, |ent| same_selection_part(selection_parts(&ent.info.name).0, &stem));
    }

    pub fn save_selection(&mut self) {
        for ent in &mut self.entries { ent.prev_selected = ent.selected; }
    }

    pub fn restore_previous_selection(&mut self) {
        for ent in &mut self.entries {
            if !ent.is_up { std::mem::swap(&mut ent.selected, &mut ent.prev_selected); }
        }
        self.selection_changed();
    }

    pub fn clear_selection(&mut self) {
        for ent in &mut self.entries { ent.selected = false; }
        self.selection_changed();
    }

    pub fn real_selected_count(&self) -> usize {
        self.entries.iter().filter(|e| !e.is_up && e.selected).count()
    }

    pub fn selected_count(&self) -> usize {
        if self.use_current_selection() {
            return usize::from(self.current().is_some_and(|e| !e.is_up));
        }
        self.view.iter().filter(|&&i| self.entries[i].selected && !self.entries[i].is_up).count()
    }

    fn use_current_selection(&self) -> bool {
        self.return_current_file || self.real_selected_count() == 0
    }

    pub fn is_selected_name(&self, name: &str) -> bool {
        self.find_file(name, false).is_some_and(|position| {
            let entry = &self.entries[self.view[position]];
            !entry.is_up && (entry.selected || (position == self.cursor && self.real_selected_count() == 0))
        })
    }

    pub fn select_mask(&mut self, spec: &str, select: bool, select_folders: bool) -> bool {
        if !valid_selection_mask(spec) { return false; }
        let mut mask = FileMasks::new();
        if !mask.set_with_groups(spec, &self.opt.mask_groups) { return false; }
        self.apply_selection(select, select_folders, |ent| mask.matches(&ent.info.name, ent.info.is_dir));
        true
    }

    fn apply_selection(&mut self, select: bool, select_folders: bool, matches: impl Fn(&Entry) -> bool) {
        self.save_selection();
        for &index in &self.view {
            let ent = &mut self.entries[index];
            if ent.is_up {
                continue;
            }
            if ent.info.is_dir && !select_folders && select {
                continue;
            }
            if matches(ent) {
                ent.selected = select;
            }
        }
        self.selection_changed();
    }

    pub fn invert_selection(&mut self, select_folders: bool) {
        self.invert_selection_mode(select_folders, false);
    }

    pub fn invert_selection_mode(&mut self, select_folders: bool, all_dirs: bool) {
        self.save_selection();
        for &index in &self.view {
            let ent = &mut self.entries[index];
            if ent.is_up || (ent.info.is_dir && !select_folders && !all_dirs && !ent.selected) {
                continue;
            }
            ent.selected = !ent.selected;
        }
        self.selection_changed();
    }

    pub fn selected_snapshot(&self) -> Vec<String> {
        self.entries
            .iter()
            .filter(|e| e.selected)
            .map(|e| e.info.name.clone())
            .collect()
    }

    /// Freeze the traversal order. Selection changes to rows still ahead are live.
    pub fn reset_selection(&mut self, return_current_file: bool) {
        self.last_selected = None;
        self.selection_start = true;
        self.return_current_file = return_current_file;
        self.selection_order = self.view.clone().into_iter();
    }

    pub fn next_selected(&mut self) -> Option<&Entry> {
        let fallback = std::mem::take(&mut self.selection_start) && self.use_current_selection();
        let index = if fallback {
            self.selection_order = Default::default();
            *self.view.get(self.cursor)?
        } else {
            self.selection_order.find(|&i| self.entries[i].selected)?
        };
        self.last_selected = Some(index);
        self.entries.get(index)
    }

    pub fn last_selected_item(&self) -> Option<&Entry> {
        self.entries.get(self.last_selected?)
    }

    pub fn clear_last_get_selection(&mut self) {
        if let Some(i) = self.last_selected {
            self.clear_selected_index(i);
        }
    }

    fn clear_selected_index(&mut self, i: usize) {
        if self.entries[i].selected {
            self.entries[i].selected = false;
            self.selection_changed();
        }
    }

    pub(crate) fn clear_completed_item(&mut self, item: SelectionItem) -> bool {
        let index = if self.entries.get(item.index_hint).is_some_and(|e| e.id == item.id) {
            Some(item.index_hint)
        } else {
            self.entries.iter().position(|e| e.id == item.id)
        };
        if let Some(i) = index {
            self.clear_selected_index(i);
            return true;
        }
        false
    }

    pub fn job_targets(&mut self) -> Vec<Entry> {
        self.reset_selection(false);
        let mut targets = Vec::new();
        while let Some(entry) = self.next_selected() {
            if entry.is_file_target() {
                targets.push(entry.clone());
            }
        }
        targets
    }

    pub fn counts(&self) -> (usize, u64, usize, u64) {
        let mut files = 0usize;
        let mut bytes = 0u64;
        let mut sel_n = 0usize;
        let mut sel_b = 0u64;
        for &i in &self.view {
            let e = &self.entries[i];
            if e.is_up {
                continue;
            }
            files += 1;
            if !e.info.is_dir {
                bytes += e.info.size;
            }
            if e.selected {
                sel_n += 1;
                if !e.info.is_dir {
                    sel_b += e.info.size;
                }
            }
        }
        (files, bytes, sel_n, sel_b)
    }

    pub fn jump_prefix(&mut self, prefix: &str) -> bool {
        if prefix.is_empty() {
            return false;
        }
        let lower = prefix.to_ascii_lowercase();
        let start = self.cursor.saturating_add(1);
        let view = self.view.clone();
        for idx in view.iter().cycle().skip(start).take(view.len()) {
            let name = self.entries[*idx].info.name.to_ascii_lowercase();
            if name.starts_with(&lower) {
                self.cursor = view.iter().position(|i| i == idx).unwrap_or(0);
                return true;
            }
        }
        false
    }

    pub fn find_file(&self, name: &str, only_part_name: bool) -> Option<usize> {
        // Ordinal filename comparison maps one character at a time.
        fn upper(ch: char) -> char {
            let mut mapped = ch.to_uppercase();
            let first = mapped.next().unwrap_or(ch);
            if mapped.next().is_some() { ch } else { first }
        }
        let mut fallback = None;
        for (position, &index) in self.view.iter().enumerate() {
            let full = self.entries[index].info.name.as_str();
            let candidate = if only_part_name { crate::platform::path::point_to_name(full) } else { full };
            if candidate == name {
                return Some(position);
            }
            if fallback.is_none() && candidate.chars().map(upper).eq(name.chars().map(upper)) {
                fallback = Some(position);
            }
        }
        fallback
    }

    pub fn position_on(&mut self, name: &str) {
        if let Some(pos) = self.find_file(name, false) {
            self.cursor = pos;
        }
    }

    fn clamp_cursor(&mut self) {
        if self.view.is_empty() {
            self.cursor = 0;
            self.scroll = 0;
            return;
        }
        if self.cursor >= self.view.len() {
            self.cursor = self.view.len() - 1;
        }
        self.scroll = self.scroll.min(self.cursor);
    }

    pub fn cell_text(&self, entry: &Entry, col: Col) -> String {
        if entry.is_up && col != Col::Name {
            return if col == Col::Size {
                "UP--DIR".into()
            } else {
                String::new()
            };
        }
        match col {
            Col::Name => {
                let mut name = entry.info.display_name(self.opt.short_names);
                if entry.is_up {
                    name = "..".into();
                }
                if self.column_scroll > 0 && col == Col::Name {
                    let chars: Vec<char> = name.chars().skip(self.column_scroll).collect();
                    name = chars.into_iter().collect();
                }
                name
            }
            Col::Size => {
                if entry.info.is_dir {
                    if entry.info.is_symlink {
                        "LINK".into()
                    } else {
                        "DIR".into()
                    }
                } else {
                    entry.info.size.to_string()
                }
            }
            Col::Write => crate::platform::chrono::format_stamp(entry.info.written),
            Col::Date => crate::platform::chrono::format_date(entry.info.written),
            Col::Time => crate::platform::chrono::format_stamp(entry.info.written)
                .split_whitespace()
                .last()
                .unwrap_or("")
                .to_string(),
            Col::Create => crate::platform::chrono::format_stamp(entry.info.created),
            Col::Access => crate::platform::chrono::format_stamp(entry.info.accessed),
            Col::Alloc => {
                if entry.info.is_dir {
                    String::new()
                } else {
                    entry.info.allocation_size.to_string()
                }
            }
            Col::Attr => security::summary(&entry.info.attributes),
            Col::Owner => entry.info.attributes.owner.clone(),
            Col::Links => entry.info.attributes.nlink.to_string(),
            Col::Extension => entry
                .info
                .name
                .rsplit_once('.')
                .map(|(_, ext)| ext.to_string())
                .unwrap_or_default(),
            Col::Desc => entry.description.clone(),
        }
    }

    pub fn column_text(&self, entry: &Entry, col: &PanelColumn, show_mark: bool) -> String {
        let mut text = self.cell_text(entry, col.kind);
        if col.kind == Col::Name {
            if col.flags.no_extension && !entry.info.is_dir {
                if let Some((stem, _)) = text.rsplit_once('.') {
                    text = stem.to_string();
                }
            }
            if show_mark && col.flags.mark {
                text = format!("{} {text}", if entry.selected { '√' } else { ' ' });
            }
        } else if col.kind == Col::Size && col.flags.group_digits && !entry.info.is_dir {
            text = crate::interf::thousands(entry.info.size);
        }
        text
    }

    pub(crate) fn formatted_column_text(
        &self,
        entry: &Entry,
        col: &PanelColumn,
        width: usize,
        status: bool,
        settings: &PanelModeSettings,
    ) -> String {
        if col.kind != Col::Name {
            return self.column_text(entry, col, !status);
        }
        let mut text = self.column_text(entry, col, false);
        if !status {
            if entry.info.is_dir {
                if settings.folders_upper_case {
                    text = text.to_uppercase();
                }
            } else if settings.files_lower_case
                || (settings.upper_to_lower_case && !case_is_mixed(&text))
            {
                text = text.to_lowercase();
            }
        }
        let mark_width = if !status && col.flags.mark { 2 } else { 0 };
        let name_width = width.saturating_sub(mark_width);
        let align = if entry.info.is_dir {
            settings.align_folder_extensions
        } else {
            settings.align_extensions
        };
        if !status
            && align
            && !col.flags.right_align
            && UnicodeWidthStr::width(text.as_str()) <= name_width
        {
            if let Some((stem, ext)) = text.rsplit_once('.') {
                let extension = format!(".{ext}");
                if !stem.is_empty() && extension.len() > 1 && !extension.contains(' ') {
                    let stem_width = UnicodeWidthStr::width(stem);
                    let ext_width = UnicodeWidthStr::width(ext);
                    if stem_width + ext_width <= name_width {
                        let mut gap = name_width.saturating_sub(stem_width + ext_width.max(3));
                        if gap == 0 {
                            gap = name_width - stem_width - ext_width;
                        }
                        let after = name_width.saturating_sub(stem_width + gap + ext_width);
                        text = format!("{stem}{}{ext}{}", " ".repeat(gap), " ".repeat(after));
                    }
                }
            }
        }
        if mark_width != 0 {
            text = format!("{} {text}", if entry.selected { '√' } else { ' ' });
        }
        text
    }
}

fn case_is_mixed(name: &str) -> bool {
    name.chars().any(char::is_uppercase) && name.chars().any(char::is_lowercase)
}

pub(crate) fn valid_selection_mask(spec: &str) -> bool {
    if spec.trim().is_empty() { return false; }
    let mut bracket = false;
    let mut quote = false;
    for ch in spec.chars() {
        match ch {
            '"' => quote = !quote,
            '[' if !bracket => bracket = true,
            ']' if bracket => bracket = false,
            ']' => return false,
            _ => {}
        }
    }
    !bracket && !quote
}

fn selection_parts(name: &str) -> (&str, Option<&str>) {
    match name.rfind('.') {
        Some(i) => (&name[..i], Some(&name[i + 1..])),
        _ => (name, None),
    }
}

fn same_selection_part(a: &str, b: &str) -> bool {
    if fs::names_case_sensitive() { a == b } else { a.eq_ignore_ascii_case(b) }
}

fn load_entries(
    place: &Place,
    opt: &ListOpt,
    diz: &mut DizList,
    description_error: &mut Option<String>,
) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    match place {
        Place::Provider(panel) => return provider::entries(panel.as_ref()),
        Place::Dir(path) => {
            let listed = fs::read_directory(path).map_err(|e| e.to_string())?;
            if let Err(err) = diz.read(path, None, &opt.diz, opt.read_descriptions) {
                *description_error = Some(format!("description: {err}"));
            }
            for (position, info) in listed.into_iter().enumerate() {
                if info.name == "."
                    || info.name == ".."
                    || should_hide_files_from_view(
                        opt.show_hidden,
                        opt.treat_dot_files_as_hidden,
                        &info.attributes,
                        &info.name,
                    )
                {
                    continue;
                }
                let description = diz
                    .get(&info.name, &info.alt_name, info.size as i64)
                    .unwrap_or_default()
                    .to_string();
                entries.push(Entry::disk(info, position, description));
            }
        }
        Place::Archive { path, prefix } => {
            let members = archive::list(path, prefix).map_err(|e| e.to_string())?;
            for (position, member) in members.into_iter().enumerate() {
                let inner = if prefix.is_empty() {
                    member.name.clone()
                } else {
                    format!("{}/{}", prefix.trim_matches('/'), member.name)
                };
                let mut entry =
                    synthetic(&member.name, member.size, member.is_dir, Some(inner), path);
                entry.source = ItemSource::Archive;
                entry.original_position = position;
                entries.push(entry);
            }
        }
        Place::Temp { items, .. } => {
            for (position, item) in items.iter().enumerate() {
                match fs::metadata(item) {
                    Ok(info) => entries.push(Entry {
                        info,
                        id: new_item_id(),
                        selected: false,
                        prev_selected: false,
                        description: crate::platform::path::display(item),
                        is_up: false,
                        inner: None,
                        source: ItemSource::Temporary,
                        provider: None,
                        original_position: position,
                        sort_group: DEFAULT_SORT_GROUP,
                    }),
                    Err(_) => {
                        let mut entry = synthetic(
                            &item
                                .file_name()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_else(|| item.display().to_string()),
                            0,
                            false,
                            None,
                            item,
                        );
                        entry.source = ItemSource::Temporary;
                        entry.original_position = position;
                        entries.push(entry);
                    }
                }
            }
        }
    }
    if let Some(mut parent) = parent_for(place, opt) {
        parent.original_position = entries.len();
        entries.push(parent);
    }
    Ok(entries)
}

fn should_hide_files_from_view(
    show_hidden: bool,
    treat_dot_files_as_hidden: bool,
    attributes: &security::Attributes,
    name: &str,
) -> bool {
    !show_hidden
        && (attributes.hidden
            || attributes.system
            || (treat_dot_files_as_hidden && name.starts_with('.')))
}

fn parent_for(place: &Place, opt: &ListOpt) -> Option<Entry> {
    match place {
        Place::Dir(path) if crate::platform::path::is_root(path) && !opt.show_dots_in_root => None,
        _ => Some(up_entry()),
    }
}

fn synthetic(name: &str, size: u64, is_dir: bool, inner: Option<String>, path: &Path) -> Entry {
    Entry {
        info: FileInfo {
            name: name.to_string(),
            alt_name: String::new(),
            path: path.to_path_buf(),
            size,
            allocation_size: size,
            created: None,
            accessed: None,
            written: None,
            changed: None,
            stream_count: 0,
            streams_size: 0,
            attributes: security::Attributes {
                directory: is_dir,
                ..security::Attributes::default()
            },
            is_dir,
            is_symlink: false,
            link_target: None,
        },
        id: new_item_id(),
        selected: false,
        prev_selected: false,
        description: String::new(),
        is_up: false,
        inner,
        source: ItemSource::Temporary,
        provider: None,
        original_position: 0,
        sort_group: DEFAULT_SORT_GROUP,
    }
}

fn up_entry() -> Entry {
    Entry {
        info: FileInfo {
            name: "..".into(),
            alt_name: "..".into(),
            path: PathBuf::new(),
            size: 0,
            allocation_size: 0,
            created: None,
            accessed: None,
            written: None,
            changed: None,
            stream_count: 0,
            streams_size: 0,
            attributes: security::Attributes {
                directory: true,
                ..security::Attributes::default()
            },
            is_dir: true,
            is_symlink: false,
            link_target: None,
        },
        id: new_item_id(),
        selected: false,
        prev_selected: false,
        description: String::new(),
        is_up: true,
        inner: None,
        source: ItemSource::Parent,
        provider: None,
        original_position: 0,
        sort_group: DEFAULT_SORT_GROUP,
    }
}

pub fn read_sort_group_rules(db: &crate::configdb::ConfigDb) -> Vec<FileFilterParams> {
    let Some(root) = db.child_key(0, "SortGroups", false).ok().flatten() else { return Vec::new() };
    let children = db.list_children(root).unwrap_or_default();
    let mut rules = Vec::new();
    for (prefix, start) in [("UpperGroup", 0), ("LowerGroup", DEFAULT_SORT_GROUP + 1)] {
        let mut matches: Vec<_> = children.iter().filter_map(|(key, name)| name.strip_prefix(prefix)?.parse::<i32>().ok().map(|index| (index, *key))).collect();
        matches.sort_by_key(|&(index, _)| index);
        for (position, (_, key)) in matches.into_iter().enumerate() {
            let mut rule = FileFilterParams::load_from_config(db, key);
            rule.sort_group = start + position as i32;
            rules.push(rule);
        }
    }
    rules
}

fn compare_entries(a: &Entry, b: &Entry, opt: &ListOpt) -> Ordering {
    if a.is_up != b.is_up {
        return if a.is_up {
            Ordering::Less
        } else {
            Ordering::Greater
        };
    }
    if opt.dirs_first && a.info.is_dir != b.info.is_dir {
        return if a.info.is_dir {
            Ordering::Less
        } else {
            Ordering::Greater
        };
    }
    if opt.selected_first && a.selected != b.selected {
        return if a.selected {
            Ordering::Less
        } else {
            Ordering::Greater
        };
    }
    if opt.group_sort && matches!(opt.sort, SortBy::Name | SortBy::NameOnly | SortBy::Ext) && a.sort_group != b.sort_group {
        return a.sort_group.cmp(&b.sort_group);
    }
    for layer in &opt.sort_layers[opt.sort as usize] {
        let ord = compare_layer(a, b, layer.by, opt);
        if ord != Ordering::Equal {
            return if layer.by == opt.sort || layer.order == SortOrder::Keep {
                if opt.reverse { ord.reverse() } else { ord }
            } else if layer.order == SortOrder::Descend { ord.reverse() } else { ord };
        }
    }
    Ordering::Equal
}

fn compare_layer(a: &Entry, b: &Entry, by: SortBy, opt: &ListOpt) -> Ordering {
    let sort_folder_ext = opt.sort_folder_ext;
    let cmp_name = |a: &str, b: &str| opt.text_order.compare(a, b);
    match by {
        SortBy::Unsorted => a.original_position.cmp(&b.original_position),
        SortBy::Name => cmp_name(&a.info.name, &b.info.name),
        SortBy::NameOnly => cmp_name(name_only(&a.info.name, a.info.is_dir && !sort_folder_ext), name_only(&b.info.name, b.info.is_dir && !sort_folder_ext)),
        SortBy::Ext => cmp_name(ext_for(a, sort_folder_ext), ext_for(b, sort_folder_ext)),
        SortBy::Write => cmp_time(a.info.written, b.info.written),
        SortBy::Create => cmp_time(a.info.created, b.info.created),
        SortBy::Access => cmp_time(a.info.accessed, b.info.accessed),
        SortBy::Change => cmp_time(a.info.changed, b.info.changed),
        SortBy::Size => a.info.size.cmp(&b.info.size),
        SortBy::Allocation => a.info.allocation_size.cmp(&b.info.allocation_size),
        SortBy::Description => cmp_name(&a.description, &b.description),
        SortBy::Owner => cmp_name(&a.info.attributes.owner, &b.info.attributes.owner),
        SortBy::Links => a.info.attributes.nlink.cmp(&b.info.attributes.nlink),
        SortBy::Streams => a.info.stream_count.cmp(&b.info.stream_count),
        SortBy::StreamsSize => a.info.streams_size.cmp(&b.info.streams_size),
    }
}

fn name_only(name: &str, suppress_extension: bool) -> &str {
    if suppress_extension { return name; }
    match name.rfind('.') {
        Some(i) => &name[..i],
        _ => name,
    }
}

fn ext_for(e: &Entry, sort_folder_ext: bool) -> &str {
    if e.info.is_dir && !sort_folder_ext { return ""; }
    let name = &e.info.name;
    match name.rfind('.') { Some(i) => &name[i..], _ => "" }
}

fn cmp_time(a: Option<SystemTime>, b: Option<SystemTime>) -> Ordering {
    a.cmp(&b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_save_restore_swaps_per_panel_and_never_selects_parent() {
        let mut left = FileList::open(Place::Temp { title: "left".into(), items: vec![] }, ListOpt::default(), 3);
        left.entries = vec![up_entry(), dummy("a.txt", false, 1), dummy("dir", true, 0)];
        left.rebuild_view();
        left.position_on("..");
        assert!(!left.toggle_select(false));
        left.insert_selection();
        assert_eq!(left.current().unwrap().info.name, "dir");
        left.position_on("dir");
        assert!(left.toggle_select(false));
        assert_eq!(left.real_selected_count(), 1);
        left.select_mask("*.txt", true, false);
        assert_eq!(left.real_selected_count(), 2);
        left.restore_previous_selection();
        assert_eq!(left.selected_snapshot(), ["dir"]);
        left.restore_previous_selection();
        assert_eq!(left.real_selected_count(), 2);
        let right = FileList::open(Place::Temp { title: "right".into(), items: vec![] }, ListOpt::default(), 3);
        assert_eq!(right.real_selected_count(), 0);
        assert!(!left.entries[0].selected);
    }

    #[test]
    fn selection_modes_obey_directory_policy_and_invalid_mask_does_not_save() {
        let mut list = FileList::open(Place::Temp { title: "modes".into(), items: vec![] }, ListOpt::default(), 3);
        list.entries = vec![up_entry(), dummy("a.txt", false, 1), dummy("b.txt", false, 2), dummy("dir", true, 0)];
        list.rebuild_view();
        assert!(!list.select_mask("[broken", true, false));
        assert_eq!(list.real_selected_count(), 0);
        list.select_mask("*.txt", true, false);
        assert_eq!(list.real_selected_count(), 2);
        list.invert_selection(false);
        assert_eq!(list.real_selected_count(), 0);
        list.invert_selection(true);
        assert_eq!(list.real_selected_count(), 3);
        list.clear_selection();
        assert_eq!(list.real_selected_count(), 0);
        assert_eq!(list.selected_count(), 0);
        list.position_on("dir");
        assert_eq!(list.selected_count(), 1);
        assert!(list.is_selected_name("dir"));
        assert!(!list.is_selected_name("a.txt"));
        list.position_on("..");
        assert!(!list.is_selected_name(".."));
        assert_eq!(list.selected_count(), 0);
        list.position_on("dir");
        list.toggle_select(false);
        list.select_mask("*", false, false);
        assert_eq!(list.real_selected_count(), 0);
    }

    #[test]
    fn select_files_extension_and_basename_keys_match_current_name() {
        use crate::keys::{BaseKey, Input, Key};
        use crate::state::App;
        let scratch = Scratch::new("selection_names");
        for name in ["a.txt", "a.log", "b.txt", "other"] { fs::write_bytes(&scratch.0.join(name), b"x").unwrap(); }
        let mut app = App::fresh(scratch.0.clone(), scratch.0.clone());
        app.left.files.position_on("a.txt");
        let chord = |c, ctrl, alt| Key { base: BaseKey::Char(c), ctrl, alt, shift: false };
        crate::input::on_input(&mut app, Input::Key(chord('+', true, false)));
        let mut selected = app.left.files.selected_snapshot();
        selected.sort();
        assert_eq!(selected, ["a.txt", "b.txt"]);
        crate::input::on_input(&mut app, Input::Key(chord('-', true, false)));
        assert_eq!(app.left.files.real_selected_count(), 0);
        crate::input::on_input(&mut app, Input::Key(chord('+', false, true)));
        let mut selected = app.left.files.selected_snapshot();
        selected.sort();
        assert_eq!(selected, ["a.log", "a.txt"]);
        crate::input::on_input(&mut app, Input::Key(chord('-', false, true)));
        assert_eq!(app.left.files.real_selected_count(), 0);
    }

    #[test]
    fn page_position_repairs_stale_cursor_and_empty_views() {
        let scratch = Scratch::new("page_position");
        for name in ["aa", "bb", "cc"] {
            fs::write_bytes(&scratch.0.join(name), b"x").unwrap();
        }
        let mut list = FileList::open(Place::Dir(scratch.0.clone()), ListOpt::default(), 3);
        list.cursor = usize::MAX;
        list.scroll = usize::MAX;
        list.ensure_visible(2);
        assert_eq!((list.cursor, list.scroll), (3, 2));
        list.move_by(isize::MIN);
        assert_eq!(list.cursor, 0);
        list.move_by(isize::MAX);
        assert_eq!(list.cursor, 3);
        list.view.clear();
        list.ensure_visible(2);
        assert_eq!((list.cursor, list.scroll), (0, 0));
    }

    #[test]
    fn restore_selection_survives_reload_and_sort() {
        let scratch = Scratch::new("selection_reload");
        for name in ["a", "b"] { fs::write_bytes(&scratch.0.join(name), b"x").unwrap(); }
        let mut list = FileList::open(Place::Dir(scratch.0.clone()), ListOpt::default(), 3);
        list.select_mask("a", true, false);
        list.select_mask("b", true, false);
        list.reload(None);
        list.change_sort_order(true);
        list.restore_previous_selection();
        assert_eq!(list.selected_snapshot(), ["a"]);
        list.restore_previous_selection();
        assert_eq!(list.real_selected_count(), 2);
    }

    #[test]
    fn insert_selected_first_at_last_row_keeps_cursor_at_end() {
        let mut list = FileList::open(Place::Temp { title: "insert".into(), items: vec![] }, ListOpt::default(), 3);
        list.entries = vec![dummy("a", false, 1), dummy("z", false, 2)];
        list.rebuild_view();
        list.set_selected_first_mode(true);
        list.position_on("z");
        list.insert_selection();
        assert_eq!(list.current().unwrap().info.name, "a");
        assert_eq!(list.cursor, list.view.len() - 1);
        assert_eq!(list.real_selected_count(), 1);
    }

    #[test]
    fn insert_selected_first_moves_to_next_old_row() {
        let mut list = FileList::open(Place::Temp { title: "insert".into(), items: vec![] }, ListOpt::default(), 3);
        list.entries = vec![dummy("a", false, 1), dummy("b", false, 2), dummy("c", false, 3)];
        list.rebuild_view();
        list.set_selected_first_mode(true);
        list.position_on("a");
        list.insert_selection();
        assert_eq!(list.current().unwrap().info.name, "b");
        assert_eq!(list.real_selected_count(), 1);
    }

    #[test]
    fn process_key_numpad_insert_and_cancel_mask_keep_state() {
        use crate::keys::{BaseKey, Input, Key};
        use crate::state::App;
        let scratch = Scratch::new("selection_cancel");
        fs::write_bytes(&scratch.0.join("a.txt"), b"x").unwrap();
        let mut app = App::fresh(scratch.0.clone(), scratch.0.clone());
        app.left.files.position_on("a.txt");
        crate::input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Numpad0)));
        assert_eq!(app.left.files.real_selected_count(), 1);
        crate::input::on_input(&mut app, Input::Key(Key::char('-')));
        assert_eq!(app.modal.len(), 1);
        crate::input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Esc)));
        assert_eq!(app.modal.len(), 0);
        assert_eq!(app.left.files.real_selected_count(), 1);
        crate::input::on_input(&mut app, Input::Key(Key { base: BaseKey::Char('m'), ctrl: true, alt: false, shift: false }));
        assert_eq!(app.left.files.real_selected_count(), 0);
    }

    #[test]
    fn move_selection_shift_arrow_selects_range_with_parent_excluded() {
        use crate::keys::{BaseKey, Input, Key};
        use crate::state::App;
        let scratch = Scratch::new("selection_range");
        for name in ["a", "b", "c"] { fs::write_bytes(&scratch.0.join(name), b"x").unwrap(); }
        let mut app = App::fresh(scratch.0.clone(), scratch.0.clone());
        app.left.files.position_on("a");
        let shift_down = Key { base: BaseKey::Down, ctrl: false, alt: false, shift: true };
        crate::input::on_input(&mut app, Input::Key(shift_down));
        crate::input::on_input(&mut app, Input::Key(shift_down));
        assert_eq!(app.left.files.real_selected_count(), 2);
        assert_eq!(app.left.files.current().unwrap().info.name, "c");
        crate::input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Up)));
        crate::input::on_input(&mut app, Input::Key(shift_down));
        assert_eq!(app.left.files.real_selected_count(), 1);
        app.left.files.position_on("..");
        crate::input::on_input(&mut app, Input::Key(shift_down));
        assert!(!app.left.files.entries.iter().find(|e| e.is_up).unwrap().selected);
    }

    #[test]
    fn process_key_shift_end_selects_through_last_row() {
        use crate::keys::{BaseKey, Input, Key};
        use crate::state::App;
        let scratch = Scratch::new("selection_shift_end");
        for name in ["a", "b", "c"] { fs::write_bytes(&scratch.0.join(name), b"x").unwrap(); }
        let mut app = App::fresh(scratch.0.clone(), scratch.0.clone());
        app.left.files.position_on("a");
        crate::input::on_input(&mut app, Input::Key(Key { base: BaseKey::End, ctrl: false, alt: false, shift: true }));
        assert_eq!(app.left.files.real_selected_count(), 3);
        assert_eq!(app.left.files.current().unwrap().info.name, "c");
    }

    #[test]
    fn process_key_selection_variants_use_active_panel_and_restore_swaps() {
        use crate::keys::{BaseKey, Input, Key};
        use crate::state::{App, SideId};
        let scratch = Scratch::new("selection_keys");
        for name in ["a.txt", "b.txt", "c.log"] { fs::write_bytes(&scratch.0.join(name), b"x").unwrap(); }
        fs::create_dir(&scratch.0.join("dir")).unwrap();
        let mut app = App::fresh(scratch.0.clone(), scratch.0.clone());
        app.left.files.position_on("dir");
        crate::input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Insert)));
        assert!(app.left.files.entries.iter().find(|e| e.info.name == "dir").unwrap().selected);
        assert_eq!(app.right.files.real_selected_count(), 0);
        crate::input::on_input(&mut app, Input::Key(Key { base: BaseKey::Char('+'), ctrl: false, alt: false, shift: true }));
        assert_eq!(app.left.files.real_selected_count(), 4);
        crate::input::on_input(&mut app, Input::Key(Key { base: BaseKey::Char('-'), ctrl: false, alt: false, shift: true }));
        assert_eq!(app.left.files.real_selected_count(), 0);
        for _ in 0..2 { crate::input::on_input(&mut app, Input::Key(Key { base: BaseKey::Char('m'), ctrl: true, alt: false, shift: false })); }
        assert_eq!(app.left.files.real_selected_count(), 0);
        app.active = SideId::Right;
        app.right.files.position_on("a.txt");
        crate::input::on_input(&mut app, Input::Key(Key { base: BaseKey::Char('+'), ctrl: true, alt: false, shift: false }));
        assert_eq!(app.right.files.real_selected_count(), 2);
        crate::input::on_input(&mut app, Input::Key(Key { base: BaseKey::Char('*'), ctrl: true, alt: false, shift: false }));
        assert_eq!(app.right.files.real_selected_count(), 2);
        assert!(app.right.files.entries.iter().find(|e| e.info.name == "dir").unwrap().selected);
        crate::input::on_input(&mut app, Input::Key(Key { base: BaseKey::Char('*'), ctrl: false, alt: true, shift: false }));
        assert_eq!(app.right.files.real_selected_count(), 2);
        assert!(!app.right.files.entries.iter().find(|e| e.info.name == "dir").unwrap().selected);
        assert_eq!(app.left.files.real_selected_count(), 0);
    }

    #[test]
    fn select_files_basename_treats_brackets_in_current_name_literally() {
        use crate::keys::{BaseKey, Input, Key};
        use crate::state::App;
        let scratch = Scratch::new("selection_brackets");
        for name in ["a[1].txt", "a[1].log", "a1.txt", "a[2].txt"] { fs::write_bytes(&scratch.0.join(name), b"x").unwrap(); }
        let mut app = App::fresh(scratch.0.clone(), scratch.0.clone());
        app.left.files.position_on("a[1].txt");
        crate::input::on_input(&mut app, Input::Key(Key { base: BaseKey::Char('+'), ctrl: false, alt: true, shift: false }));
        let mut selected = app.left.files.selected_snapshot();
        selected.sort();
        assert_eq!(selected, ["a[1].log", "a[1].txt"]);
    }

    #[test]
    fn select_files_quoted_mask_form_submits_filename_with_space() {
        use crate::keys::{BaseKey, Input, Key};
        use crate::state::App;
        let scratch = Scratch::new("quoted_selection");
        for name in ["a b.txt", "a.txt"] { fs::write_bytes(&scratch.0.join(name), b"x").unwrap(); }
        let mut app = App::fresh(scratch.0.clone(), scratch.0.clone());
        crate::input::on_input(&mut app, Input::Key(Key::char('+')));
        assert_eq!(app.modal.len(), 1);
        crate::input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Home)));
        for _ in 0..3 { crate::input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Delete))); }
        crate::input::on_input(&mut app, Input::Paste("\"a b.txt\"".into()));
        crate::input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Enter)));
        assert!(app.modal.is_empty());
        assert_eq!(app.left.files.selected_snapshot(), ["a b.txt"]);
    }

    #[test]
    fn shift_release_starts_new_selection_polarity() {
        use crate::keys::{BaseKey, Input, Key};
        use crate::state::App;
        let scratch = Scratch::new("shift_release");
        for name in ["a", "b", "c"] { fs::write_bytes(&scratch.0.join(name), b"x").unwrap(); }
        let mut app = App::fresh(scratch.0.clone(), scratch.0.clone());
        app.left.files.position_on("b");
        let down = Key { base: BaseKey::Down, ctrl: false, alt: false, shift: true };
        let up = Key { base: BaseKey::Up, ctrl: false, alt: false, shift: true };
        let release = Key::plain(BaseKey::ModifierReleasedShift);
        for key in [down, release, up, release, down] { crate::input::on_input(&mut app, Input::Key(key)); }
        assert!(!app.left.files.entries.iter().find(|e| e.info.name == "b").unwrap().selected);
        assert!(app.left.files.entries.iter().find(|e| e.info.name == "c").unwrap().selected);
    }

    #[test]
    fn select_files_leading_dot_and_trailing_dot_use_far_name_ext() {
        let scratch = Scratch::new("dot_extension");
        for name in [".env", ".other", "plain", "name.", "other."] { fs::write_bytes(&scratch.0.join(name), b"x").unwrap(); }
        let mut list = FileList::open(Place::Dir(scratch.0.clone()), ListOpt::default(), 3);
        list.position_on(".env");
        list.select_current_extension(true, false);
        assert_eq!(list.selected_snapshot(), [".env"]);
        list.clear_selection();
        list.select_current_basename(true, false);
        let mut selected = list.selected_snapshot();
        selected.sort();
        assert_eq!(selected, [".env", ".other"]);
        list.clear_selection();
        list.position_on("name.");
        list.select_current_extension(true, false);
        let mut selected = list.selected_snapshot();
        selected.sort();
        assert_eq!(selected, ["name.", "other.", "plain"]);
    }

    #[test]
    fn builtin_modes_follow_far_panel_and_status_columns() {
        let expected = [
            vec![Col::Name, Col::Size, Col::Date],
            vec![Col::Name, Col::Name, Col::Name],
            vec![Col::Name, Col::Name],
            vec![Col::Name, Col::Size, Col::Date, Col::Time],
            vec![Col::Name, Col::Size],
            vec![
                Col::Name,
                Col::Size,
                Col::Alloc,
                Col::Write,
                Col::Create,
                Col::Access,
                Col::Attr,
            ],
            vec![Col::Name, Col::Desc],
            vec![Col::Name, Col::Size, Col::Desc],
            vec![Col::Name, Col::Size, Col::Owner],
            vec![Col::Name, Col::Size, Col::Links],
        ];
        for (id, kinds) in expected.into_iter().enumerate() {
            let mode = PanelModeSettings::builtin(id as u8);
            assert_eq!(
                mode.columns.iter().map(|c| c.kind).collect::<Vec<_>>(),
                kinds,
                "mode {id}"
            );
            assert_eq!(mode.full_screen, matches!(id, 5 | 7));
            assert_eq!(mode.status.first().map(|c| c.kind), Some(Col::Name));
        }
    }

    #[test]
    fn description_widths_and_narrow_panels_keep_columns_in_bounds() {
        let normal = PanelModeSettings::builtin(6).layout(78);
        let long = PanelModeSettings::builtin(7).layout(118);
        assert_eq!(normal.columns[0].2, 30);
        assert_eq!(normal.columns[1].2, 47);
        assert_eq!(long.columns[2].2, 77);
        assert!(long.columns[2].2 > normal.columns[1].2);
        assert_eq!(PanelModeSettings::builtin(1).layout(88).stripes, 3);
        assert_eq!(PanelModeSettings::builtin(2).layout(88).stripes, 2);
        assert_eq!(PanelModeSettings::builtin(3).layout(88).stripes, 1);
        let pair = PanelModeSettings {
            columns: vec![
                PanelColumn {
                    kind: Col::Name,
                    width: ColumnWidth::Auto,
                    flags: ColumnFlags::default(),
                },
                PanelColumn {
                    kind: Col::Size,
                    width: ColumnWidth::Fixed(6),
                    flags: ColumnFlags::default(),
                },
                PanelColumn {
                    kind: Col::Name,
                    width: ColumnWidth::Auto,
                    flags: ColumnFlags::default(),
                },
                PanelColumn {
                    kind: Col::Size,
                    width: ColumnWidth::Fixed(6),
                    flags: ColumnFlags::default(),
                },
            ],
            status: Vec::new(),
            full_screen: false,
            align_extensions: false,
            align_folder_extensions: false,
            folders_upper_case: false,
            files_lower_case: false,
            upper_to_lower_case: false,
        };
        assert_eq!(pair.layout(88).stripes, 2);
        assert_eq!(pair.layout(88).columns_per_stripe, 2);
        for id in 0..10 {
            for width in 1..8 {
                let layout = PanelModeSettings::builtin(id).layout(width);
                assert!(!layout.columns.is_empty());
                assert!(
                    layout.columns.iter().all(|(_, x, w)| x + w <= width),
                    "mode {id}, width {width}: {layout:?}"
                );
            }
        }
    }

    #[test]
    fn saved_predefined_mode_overrides_columns_without_losing_current_entry() {
        let scratch = Scratch::new("mode-override");
        fs::write_bytes(&scratch.0.join("alpha"), b"x").unwrap();
        fs::write_bytes(&scratch.0.join("beta"), b"y").unwrap();
        let mut opt = ListOpt::default();
        opt.panel_modes = vec![crate::config::PanelMode::default(); 10];
        opt.panel_modes[3].column_titles = "N,S,Z".into();
        opt.panel_modes[3].column_widths = "0,8,50%".into();
        opt.panel_modes[3].status_column_titles = "N,S".into();
        opt.panel_modes[3].status_column_widths = "0,6".into();
        opt.panel_modes[3].flags = 1;
        let mut list = FileList::open(Place::Dir(scratch.0.clone()), opt, 1);
        list.position_on("beta");
        list.current_mut().unwrap().selected = true;
        list.set_view_mode(3);
        assert_eq!(list.current().unwrap().info.name, "beta");
        assert!(list.current().unwrap().selected);
        let mode = list.panel_mode();
        assert_eq!(
            mode.columns.iter().map(|c| c.kind).collect::<Vec<_>>(),
            vec![Col::Name, Col::Size, Col::Desc]
        );
        assert_eq!(
            mode.status.iter().map(|c| c.kind).collect::<Vec<_>>(),
            vec![Col::Name, Col::Size]
        );
        assert!(mode.full_screen);
        assert!(list.is_column_displayed(Col::Desc));
        assert!(!list.is_column_displayed(Col::Owner));
        list.opt.panel_modes[3].status_column_titles = "O".into();
        assert!(list.is_column_displayed(Col::Owner));
        list.opt.panel_modes[3].column_widths = "0,-1,50%".into();
        let visible = list.panel_mode().layout(70);
        assert_eq!(
            visible.columns.iter().map(|c| c.0).collect::<Vec<_>>(),
            vec![Col::Name, Col::Desc]
        );
    }

    #[test]
    fn plain_string_uses_full_name_and_links_column_uses_link_count() {
        let scratch = Scratch::new("mode-plain");
        fs::write_bytes(&scratch.0.join("example.txt"), b"x").unwrap();
        let mut list = FileList::open(Place::Dir(scratch.0.clone()), ListOpt::default(), 9);
        list.position_on("example.txt");
        let entry = list.current_mut().unwrap();
        entry.info.attributes.nlink = 3;
        entry.info.link_target = Some("target".into());
        list.column_scroll = 4;
        let text = list.plain_string(list.cursor).unwrap();
        assert!(text.contains("example.txt"), "{text}");
        assert!(text.contains('3'), "{text}");
        assert!(!text.contains("target"), "{text}");
    }

    #[test]
    fn saved_name_and_size_flags_affect_plain_text() {
        let scratch = Scratch::new("mode-flags");
        fs::write_bytes(&scratch.0.join("example.txt"), &vec![b'x'; 12345]).unwrap();
        let mut opt = ListOpt::default();
        opt.panel_modes = vec![crate::config::PanelMode::default(); 10];
        opt.panel_modes[3].column_titles = "NN,SC".into();
        opt.panel_modes[3].column_widths = "0,10".into();
        let mut list = FileList::open(Place::Dir(scratch.0.clone()), opt, 3);
        list.position_on("example.txt");
        let text = list.plain_string(list.cursor).unwrap();
        assert_eq!(text, "example12 345");
    }

    #[test]
    fn builtin_and_saved_name_flags_follow_far_modes() {
        for id in [0, 1, 3, 5, 6, 7, 8, 9] {
            assert!(PanelModeSettings::builtin(id).align_extensions, "mode {id}");
        }
        for id in [2, 4] {
            assert!(
                !PanelModeSettings::builtin(id).align_extensions,
                "mode {id}"
            );
        }
        let scratch = Scratch::new("mode-flags");
        let mut list = FileList::open(Place::Dir(scratch.0.clone()), ListOpt::default(), 3);
        let file = synthetic("Mixed.TXT", 1, false, None, &scratch.0);
        let folder = synthetic("Folder.Test", 0, true, None, &scratch.0);
        list.mode = 3;
        let name = PanelColumn {
            kind: Col::Name,
            width: ColumnWidth::Fixed(16),
            flags: ColumnFlags::default(),
        };
        assert_eq!(
            list.formatted_column_text(&file, &name, 16, false, &list.panel_mode()),
            "Mixed        TXT"
        );
        list.mode = 1;
        assert_eq!(
            list.formatted_column_text(&file, &name, 16, false, &list.panel_mode()),
            "Mixed        TXT"
        );
        list.mode = 2;
        assert_eq!(
            list.formatted_column_text(&file, &name, 16, false, &list.panel_mode()),
            "Mixed.TXT"
        );
        list.mode = 4;
        assert_eq!(
            list.formatted_column_text(&file, &name, 16, false, &list.panel_mode()),
            "Mixed.TXT"
        );
        list.opt.panel_modes = vec![crate::config::PanelMode::default(); 10];
        list.opt.panel_modes[4] =
            crate::config::PanelMode::from_form(&[], &[false, true, true, true, true, true]);
        assert_eq!(
            list.formatted_column_text(&file, &name, 16, false, &list.panel_mode()),
            "mixed        txt"
        );
        assert_eq!(
            list.formatted_column_text(&folder, &name, 16, false, &list.panel_mode()),
            "FOLDER      TEST"
        );
        list.opt.panel_modes[4] =
            crate::config::PanelMode::from_form(&[], &[false, false, false, false, false, true]);
        let upper = synthetic("UPPER.TXT", 1, false, None, &scratch.0);
        assert_eq!(
            list.formatted_column_text(&upper, &name, 16, false, &list.panel_mode()),
            "upper.txt"
        );
        assert_eq!(
            list.formatted_column_text(&file, &name, 16, false, &list.panel_mode()),
            "Mixed.TXT"
        );
        list.mode = 3;
        list.opt.panel_modes[3] = crate::config::PanelMode::from_form(&[], &[]);
        assert_eq!(
            list.formatted_column_text(&file, &name, 16, false, &list.panel_mode()),
            "Mixed.TXT"
        );
    }

    #[test]
    fn aligned_short_extensions_use_the_last_cell_between_name_and_extension() {
        let scratch = Scratch::new("short-ext");
        let mut list = FileList::open(Place::Dir(scratch.0.clone()), ListOpt::default(), 3);
        let column = PanelColumn {
            kind: Col::Name,
            width: ColumnWidth::Auto,
            flags: ColumnFlags::default(),
        };
        for (name, width, expected) in [("a.ab", 4, "a ab"), ("a.b", 3, "a b")] {
            let entry = synthetic(name, 1, false, None, &scratch.0);
            assert_eq!(
                list.formatted_column_text(&entry, &column, width, false, &list.panel_mode()),
                expected
            );
        }
        list.mode = 2;
        let entry = synthetic("a.ab", 1, false, None, &scratch.0);
        assert_eq!(
            list.formatted_column_text(&entry, &column, 4, false, &list.panel_mode()),
            "a.ab"
        );
    }

    pub(super) struct Scratch(pub(super) PathBuf);

    impl Scratch {
        pub(super) fn new(label: &str) -> Self {
            let stamp = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = crate::platform::env::temp_dir().join(format!("rc-c1-{label}-{stamp}"));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            fs::remove_tree(&self.0).unwrap();
        }
    }

    #[test]
    fn ordered_diz_load_and_decode_error_preserve_directory_rows() {
        let scratch = Scratch::new("diz-model");
        fs::write_bytes(&scratch.0.join("note.txt"), b"abc").unwrap();
        fs::write_bytes(&scratch.0.join("descript.ion"), b"note.txt 3 first\n note continued\n").unwrap();
        let mut opt = ListOpt::default();
        opt.diz.ansi_by_default = true;
        let mut list = FileList::open(Place::Dir(scratch.0.clone()), opt, 7);
        assert_eq!(list.entries.iter().find(|e| e.info.name == "note.txt").unwrap().description, "first");
        assert_eq!(list.diz.lines("note.txt", "").unwrap().len(), 2);
        assert!(list.description_error.is_none());

        fs::write_bytes(&scratch.0.join("descript.ion"), b"\xff\xff\n").unwrap();
        list.reload(None);
        assert!(list.entries.iter().any(|e| e.info.name == "note.txt"));
        assert!(list.description_error.as_deref().is_some_and(|s| s.contains("description")));
        assert!(list.error.is_none());
    }

    #[test]
    fn description_edit_round_trips_and_respects_update_policy() {
        let scratch = Scratch::new("diz-edit");
        fs::write_bytes(&scratch.0.join("note.txt"), b"abc").unwrap();
        let mut opt = ListOpt::default();
        opt.diz.ansi_by_default = true;
        opt.diz.update_mode = 1;
        let mut list = FileList::open(Place::Dir(scratch.0.clone()), opt, 3);
        assert!(!list.should_update_diz());
        list.mode = 7;
        assert!(list.should_update_diz());
        let result = list.edit_description("note.txt", "", "new", |_| false).unwrap();
        assert_eq!(result, FlushOutcome::Saved);
        assert_eq!(list.entries.iter().find(|e| e.info.name == "note.txt").unwrap().description, "new");
        assert!(fs::read_bytes(&scratch.0.join("Descript.ion")).unwrap().ends_with(b"new\r\n"));
    }

    #[test]
    fn edit_with_panel_read_disabled_preserves_other_descriptions() {
        let scratch = Scratch::new("diz-disabled-edit");
        fs::write_bytes(&scratch.0.join("a.txt"), b"a").unwrap();
        fs::write_bytes(&scratch.0.join("b.txt"), b"b").unwrap();
        fs::write_bytes(&scratch.0.join("Descript.ion"), b"a.txt old\r\nb.txt keep\r\n").unwrap();
        let mut opt = ListOpt::default();
        opt.read_descriptions = false;
        opt.diz.ansi_by_default = true;
        let mut list = FileList::open(Place::Dir(scratch.0.clone()), opt, 3);
        assert!(list.diz.diz_name().is_none());
        assert_eq!(list.edit_description("a.txt", "", "new", |_| false).unwrap(), FlushOutcome::Saved);
        let bytes = fs::read_bytes(&scratch.0.join("Descript.ion")).unwrap();
        assert!(bytes.windows(b"b.txt keep".len()).any(|w| w == b"b.txt keep"));
    }

    #[test]
    fn read_file_names_keeps_dotfile_when_dot_treatment_is_off() {
        let scratch = Scratch::new("dot");
        fs::write_bytes(&scratch.0.join("a"), b"a").unwrap();
        fs::write_bytes(&scratch.0.join(".dot"), b"dot").unwrap();
        let list = FileList::open(Place::Dir(scratch.0.clone()), ListOpt::default(), 3);
        let names: Vec<_> = list
            .view
            .iter()
            .map(|&i| list.entries[i].info.name.as_str())
            .collect();
        assert!(names.contains(&".dot"), "{names:?}");
        assert_eq!(names.first(), Some(&".."));
        assert_eq!(names.iter().filter(|&&name| name == "..").count(), 1);
        let parent = list.current().unwrap();
        assert!(parent.is_up && parent.info.is_dir);
        assert_eq!(parent.info.alt_name, "..");
        assert_eq!(parent.source, ItemSource::Parent);
    }

    #[test]
    fn should_hide_files_from_view_uses_dot_setting_independently() {
        let scratch = Scratch::new("hidden");
        fs::write_bytes(&scratch.0.join(".dot"), b"dot").unwrap();
        fs::write_bytes(&scratch.0.join("plain"), b"plain").unwrap();
        let mut opt = ListOpt {
            show_hidden: false,
            ..ListOpt::default()
        };
        opt.treat_dot_files_as_hidden = true;
        let hidden = FileList::open(Place::Dir(scratch.0.clone()), opt.clone(), 3);
        assert!(!hidden.entries.iter().any(|e| e.info.name == ".dot"));
        opt.show_hidden = true;
        let shown = FileList::open(Place::Dir(scratch.0.clone()), opt, 3);
        assert!(shown.entries.iter().any(|e| e.info.name == ".dot"));

        let mut attributes = security::Attributes {
            hidden: true,
            ..security::Attributes::default()
        };
        assert!(should_hide_files_from_view(
            false,
            false,
            &attributes,
            "plain"
        ));
        attributes.hidden = false;
        attributes.system = true;
        assert!(should_hide_files_from_view(
            false,
            false,
            &attributes,
            "plain"
        ));
        assert!(!should_hide_files_from_view(
            true,
            true,
            &attributes,
            "plain"
        ));
    }

    #[test]
    fn fill_parent_point_obeys_root_setting() {
        let root = crate::platform::path::root_of(Path::new("/tmp"));
        let list = FileList::open(Place::Dir(root), ListOpt::default(), 3);
        assert!(!list.entries.iter().any(|e| e.is_up));
        let opt = ListOpt {
            show_dots_in_root: true,
            ..ListOpt::default()
        };
        let root = crate::platform::path::root_of(Path::new("/tmp"));
        let shown = FileList::open(Place::Dir(root), opt, 3);
        assert_eq!(shown.entries.iter().filter(|e| e.is_up).count(), 1);
        assert_eq!(shown.current().map(|e| e.info.name.as_str()), Some(".."));
    }

    #[test]
    fn read_file_names_preserves_symlink_identity() {
        let scratch = Scratch::new("link");
        fs::write_bytes(&scratch.0.join("target"), b"body").unwrap();
        fs::create_dir(&scratch.0.join("subdir")).unwrap();
        fs::symlink(Path::new("target"), &scratch.0.join("link"), false).unwrap();
        let list = FileList::open(Place::Dir(scratch.0.clone()), ListOpt::default(), 3);
        let link = list.entries.iter().find(|e| e.info.name == "link").unwrap();
        assert!(link.info.is_symlink);
        assert_eq!(link.info.link_target.as_deref(), Some("target"));
        assert!(list
            .entries
            .iter()
            .any(|e| e.info.name == "subdir" && e.info.is_dir));
    }

    #[test]
    fn read_file_names_records_provider_enumeration_position() {
        let scratch = Scratch::new("order");
        fs::write_bytes(&scratch.0.join("z"), b"z").unwrap();
        fs::write_bytes(&scratch.0.join("a"), b"a").unwrap();
        let enumerated = fs::read_directory(&scratch.0).unwrap();
        let list = FileList::open(Place::Dir(scratch.0.clone()), ListOpt::default(), 3);
        for (position, info) in enumerated.iter().enumerate() {
            let entry = list
                .entries
                .iter()
                .find(|e| e.info.name == info.name)
                .unwrap();
            assert_eq!(entry.original_position, position);
            assert_eq!(entry.source, ItemSource::Disk);
        }
        let parent = list
            .entries
            .iter()
            .find(|e| e.source == ItemSource::Parent)
            .unwrap();
        assert_eq!(parent.original_position, enumerated.len());
    }

    #[test]
    fn update_keeps_current_and_selected_item_after_same_name_replacement() {
        let scratch = Scratch::new("refresh");
        fs::write_bytes(&scratch.0.join("a"), b"before").unwrap();
        fs::write_bytes(&scratch.0.join("b"), b"b").unwrap();
        let mut list = FileList::open(Place::Dir(scratch.0.clone()), ListOpt::default(), 3);
        list.position_on("a");
        list.current_mut().unwrap().selected = true;
        fs::remove_file(&scratch.0.join("a")).unwrap();
        fs::write_bytes(&scratch.0.join("a"), b"after replacement").unwrap();
        list.reload(None);
        let current = list.current().unwrap();
        assert_eq!(current.info.name, "a");
        assert!(current.selected);
        assert_eq!(current.info.size, b"after replacement".len() as u64);
        assert!(list.cursor < list.len_view());
    }

    #[test]
    fn move_selection_does_not_select_every_duplicate_item() {
        let scratch = Scratch::new("duplicates");
        let path = scratch.0.join("same");
        fs::write_bytes(&path, b"body").unwrap();
        let place = Place::Temp {
            title: "results".into(),
            items: vec![path.clone(), path],
        };
        let mut list = FileList::open(place, ListOpt::default(), 3);
        list.entries.iter_mut().find(|e| !e.is_up).unwrap().selected = true;
        list.reload(None);
        assert_eq!(list.entries.iter().filter(|e| e.selected).count(), 1);
    }

    #[test]
    fn update_read_error_keeps_a_valid_parent_and_cursor() {
        let scratch = Scratch::new("missing");
        let missing = scratch.0.join("gone");
        let mut list = FileList::open(Place::Dir(missing.clone()), ListOpt::default(), 3);
        assert!(list.error.is_some());
        assert_eq!(list.current().map(|e| e.info.name.as_str()), Some(".."));
        assert!(list.cursor < list.len_view());
        fs::create_dir(&missing).unwrap();
        fs::write_bytes(&missing.join("now"), b"ready").unwrap();
        list.reload(None);
        assert!(list.error.is_none());
        assert!(list.entries.iter().any(|e| e.info.name == "now"));
        assert!(list.cursor < list.len_view());
    }

    pub(super) fn dummy(name: &str, dir: bool, size: u64) -> Entry {
        let mut e = synthetic(name, size, dir, None, Path::new(name));
        e.info.written = Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(size));
        e
    }

    #[test]
    fn dirs_and_dotdot_stay_first() {
        let mut entries = vec![dummy("b.txt", false, 2), up_entry(), dummy("a", true, 0)];
        let opt = ListOpt {
            sort: SortBy::Name,
            dirs_first: true,
            ..ListOpt::default()
        };
        entries.sort_by(|a, b| compare_entries(a, b, &opt));
        assert!(entries[0].is_up);
        assert!(entries[1].info.is_dir);
        assert_eq!(entries[2].info.name, "b.txt");
    }

    #[test]
    fn sort_file_list_uses_default_size_direction_and_name_tie() {
        let mut list = FileList::open(Place::Temp { title: "sort".into(), items: vec![] }, ListOpt::default(), 3);
        list.entries = vec![dummy("z", false, 1), dummy("c", false, 4), dummy("a", false, 4), up_entry()];
        for (position, entry) in list.entries.iter_mut().enumerate() { entry.original_position = position; }
        list.rebuild_view();
        list.position_on("z");
        list.set_sort_mode(SortBy::Size, false);
        let names: Vec<_> = list.view.iter().map(|&i| list.entries[i].info.name.as_str()).collect();
        assert_eq!(names, ["..", "a", "c", "z"]);
        assert_eq!(list.current().unwrap().info.name, "z");
    }

    #[test]
    fn unsorted_restores_provider_order_after_reverse_and_selection() {
        let mut list = FileList::open(Place::Temp { title: "sort".into(), items: vec![] }, ListOpt::default(), 3);
        list.entries = vec![dummy("z", false, 1), dummy("a", false, 2), dummy("m", false, 3), up_entry()];
        for (position, entry) in list.entries.iter_mut().enumerate() { entry.original_position = position; }
        list.rebuild_view();
        list.set_sort_mode(SortBy::Name, true);
        list.change_sort_order(true);
        list.set_sort_mode(SortBy::Unsorted, false);
        let names: Vec<_> = list.view.iter().map(|&i| list.entries[i].info.name.as_str()).collect();
        assert_eq!(names, ["..", "z", "a", "m"]);
    }

    #[test]
    fn read_sort_groups_uses_saved_upper_and_lower_predicates() {
        use crate::configdb::{ConfigDb, StoredValue};
        let scratch = Scratch::new("groups");
        let db = ConfigDb::open_at(&scratch.0.join("groups.db")).unwrap();
        let root = db.child_key(0, "SortGroups", true).unwrap().unwrap();
        let upper = db.child_key(root, "UpperGroup0", true).unwrap().unwrap();
        db.set_value(upper, "Mask", &StoredValue::Text("z*".into())).unwrap();
        db.set_value(upper, "UseMask", &StoredValue::Integer(1)).unwrap();
        let lower = db.child_key(root, "LowerGroup0", true).unwrap().unwrap();
        db.set_value(lower, "Mask", &StoredValue::Text("a*".into())).unwrap();
        db.set_value(lower, "UseMask", &StoredValue::Integer(1)).unwrap();
        let mut list = FileList::open(Place::Temp { title: "groups".into(), items: vec![] }, ListOpt::default(), 3);
        list.entries = vec![dummy("a.txt", false, 3), dummy("m.txt", false, 2), dummy("z.txt", false, 1)];
        for (position, entry) in list.entries.iter_mut().enumerate() { entry.original_position = position; }
        list.opt.group_sort = true;
        list.read_sort_groups(&db);
        let names: Vec<_> = list.view.iter().map(|&i| list.entries[i].info.name.as_str()).collect();
        assert_eq!(names, ["z.txt", "m.txt", "a.txt"]);
        list.set_sort_mode(SortBy::Size, false);
        let names: Vec<_> = list.view.iter().map(|&i| list.entries[i].info.name.as_str()).collect();
        assert_eq!(names, ["a.txt", "m.txt", "z.txt"]);
    }

    #[test]
    fn select_sort_mode_menu_and_shortcut_affect_active_panel_only() {
        use crate::keys::{BaseKey, Input, Key};
        use crate::state::{App, SideId};
        use crate::widgets::Done;
        let scratch = Scratch::new("menu");
        let mut app = App::fresh(scratch.0.clone(), scratch.0.clone());
        app.active = SideId::Right;
        let menu = crate::menus::sort_menu(&app);
        assert!(menu.items.iter().any(|item| item.id == "description"));
        crate::actions::on_done(&mut app, Done::Pick { menu: "sort".into(), item: "allocation".into() });
        assert_eq!(app.right.files.opt.sort, SortBy::Allocation);
        assert!(app.right.files.opt.reverse);
        assert_eq!(app.left.files.opt.sort, SortBy::Name);
        crate::input::on_input(&mut app, Input::Key(Key { base: BaseKey::F(10), ctrl: true, alt: false, shift: false }));
        assert_eq!(app.right.files.opt.sort, SortBy::Description);
        assert_eq!(app.left.files.opt.sort, SortBy::Name);
    }

    #[test]
    fn selected_first_reorders_after_toggle_without_losing_cursor() {
        let mut list = FileList::open(Place::Temp { title: "sort".into(), items: vec![] }, ListOpt::default(), 3);
        list.entries = vec![dummy("a", false, 1), dummy("z", false, 2)];
        for (position, entry) in list.entries.iter_mut().enumerate() { entry.original_position = position; }
        list.rebuild_view();
        list.set_selected_first_mode(true);
        list.position_on("z");
        assert!(list.toggle_select(false));
        assert_eq!(list.entries[list.view[0]].info.name, "z");
        assert_eq!(list.current().unwrap().info.name, "z");
    }

    #[test]
    fn sort_switches_change_only_the_active_panel() {
        use crate::state::{App, SideId};
        use crate::widgets::Done;
        let scratch = Scratch::new("switches");
        let mut app = App::fresh(scratch.0.clone(), scratch.0.clone());
        app.active = SideId::Right;
        for item in ["dirs", "selected", "groups"] {
            crate::actions::on_done(&mut app, Done::Pick { menu: "sort".into(), item: item.into() });
        }
        assert!(!app.right.files.opt.dirs_first);
        assert!(app.right.files.opt.selected_first);
        assert!(app.right.files.opt.group_sort);
        assert!(app.left.files.opt.dirs_first);
        assert!(!app.left.files.opt.selected_first);
        assert!(!app.left.files.opt.group_sort);
    }

    #[test]
    fn sort_file_list_compares_subsecond_times_and_nulls() {
        let mut list = FileList::open(Place::Temp { title: "sort".into(), items: vec![] }, ListOpt::default(), 3);
        let mut early = dummy("a", false, 0);
        let mut late = dummy("z", false, 0);
        early.info.written = Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(10));
        late.info.written = Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(900));
        let mut null = dummy("m", false, 0);
        null.info.written = None;
        list.entries = vec![early, null, late];
        for (position, entry) in list.entries.iter_mut().enumerate() { entry.original_position = position; }
        list.set_sort_mode(SortBy::Write, false);
        let names: Vec<_> = list.view.iter().map(|&i| list.entries[i].info.name.as_str()).collect();
        assert_eq!(names, ["z", "a", "m"]);
    }

    #[test]
    fn sort_layers_survive_database_reopen_and_drive_ties() {
        use crate::config::{Config, SortLayer, SortOrder};
        use crate::configdb::ConfigDb;
        let scratch = Scratch::new("layers");
        let path = scratch.0.join("layers.db");
        let mut config = Config::default();
        config.sort_layers[SortBy::Size as usize] = vec![
            SortLayer { by: SortBy::Size, order: SortOrder::Descend },
            SortLayer { by: SortBy::Name, order: SortOrder::Descend },
            SortLayer { by: SortBy::Unsorted, order: SortOrder::Ascend },
        ];
        {
            let db = ConfigDb::open_at(&path).unwrap();
            config.write_sort_layers(&db).unwrap();
        }
        let db = ConfigDb::open_at(&path).unwrap();
        assert_eq!(db.get_string("Panel.SortLayers", "6").as_deref(), Some("S6:O3 S1:O3 S0:O2"));
        let mut loaded = Config::default();
        loaded.read_sort_layers(&db);
        let mut opt = ListOpt::default();
        opt.sort_layers = loaded.sort_layers;
        opt.sort = SortBy::Size;
        opt.reverse = true;
        let mut a = dummy("a", false, 4);
        let mut z = dummy("z", false, 4);
        a.original_position = 0;
        z.original_position = 1;
        assert_eq!(compare_entries(&z, &a, &opt), Ordering::Less);
    }

    #[test]
    fn panel_sort_switches_survive_database_reopen_independently() {
        use crate::config::Config;
        use crate::configdb::ConfigDb;
        let scratch = Scratch::new("panel-state");
        let path = scratch.0.join("state.db");
        let mut config = Config::default();
        config.left_sort = SortBy::Write;
        config.left_reverse = true;
        config.left_sort_flags = (false, true, true);
        config.right_sort = SortBy::NameOnly;
        config.right_sort_flags = (true, false, false);
        {
            let db = ConfigDb::open_at(&path).unwrap();
            config.write_panel_sort_state(&db).unwrap();
        }
        let db = ConfigDb::open_at(&path).unwrap();
        let mut loaded = Config::default();
        loaded.read_panel_sort_state(&db);
        assert_eq!((loaded.left_sort, loaded.left_reverse, loaded.left_sort_flags), (SortBy::Write, true, (false, true, true)));
        assert_eq!((loaded.right_sort, loaded.right_reverse, loaded.right_sort_flags), (SortBy::NameOnly, false, (true, false, false)));
    }

    #[test]
    fn profile_sorting_uses_numeric_runs_and_case_on_both_panel_sides() {
        let mut config = crate::config::Config::default();
        config.system.collation = 0;
        config.system.digits_as_numbers = true;
        config.system.case_sensitive = false;
        for left in [true, false] {
            let mut files = FileList::open(Place::Temp { title: "Sort".into(), items: vec![] },
                crate::state::list_opt(&config, left), 3);
            files.entries = ["Z", "a", "f2", "f02", "f100000000000000000000", "f10"]
                .into_iter().enumerate().map(|(i, name)| {
                    let mut entry = dummy(name, false, 1);
                    entry.original_position = i;
                    entry
                }).collect();
            files.rebuild_view();
            let ordered: Vec<_> = files.view.iter().map(|&i| files.entries[i].info.name.as_str()).collect();
            assert_eq!(ordered, ["a", "f02", "f2", "f10", "f100000000000000000000", "Z"]);
        }
    }

    #[test]
    fn sort_file_list_reverses_primary_twice_but_keeps_tie_layer_and_case() {
        let mut list = FileList::open(Place::Temp { title: "sort".into(), items: vec![] }, ListOpt::default(), 3);
        list.entries = vec![dummy("a", false, 2), dummy("Z", false, 2), dummy("b", false, 1)];
        for (position, entry) in list.entries.iter_mut().enumerate() { entry.original_position = position; }
        list.set_sort_mode(SortBy::Size, false);
        assert_eq!(list.view.iter().map(|&i| list.entries[i].info.name.as_str()).collect::<Vec<_>>(), ["Z", "a", "b"]);
        list.set_sort_mode(SortBy::Size, false);
        assert_eq!(list.view.iter().map(|&i| list.entries[i].info.name.as_str()).collect::<Vec<_>>(), ["b", "Z", "a"]);
        list.set_sort_mode(SortBy::Size, false);
        assert_eq!(list.view.iter().map(|&i| list.entries[i].info.name.as_str()).collect::<Vec<_>>(), ["Z", "a", "b"]);
    }

    #[test]
    fn all_builtin_sort_modes_compare_their_own_metadata() {
        for mode in SortBy::ALL {
            let mut a = synthetic("a.z", 0, false, None, Path::new("a.z"));
            let mut z = synthetic("z.a", 0, false, None, Path::new("z.a"));
            a.original_position = 0;
            z.original_position = 1;
            let early = Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1));
            let late = Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(2));
            match mode {
                SortBy::Name | SortBy::NameOnly => { z.info.name = "a!x.a".into(); }
                SortBy::Write => { a.info.written = early; z.info.written = late; }
                SortBy::Create => { a.info.created = early; z.info.created = late; }
                SortBy::Access => { a.info.accessed = early; z.info.accessed = late; }
                SortBy::Change => { a.info.changed = early; z.info.changed = late; }
                SortBy::Size => { a.info.size = 1; z.info.size = 2; }
                SortBy::Allocation => { a.info.allocation_size = 1; z.info.allocation_size = 2; }
                SortBy::Links => { a.info.attributes.nlink = 1; z.info.attributes.nlink = 2; }
                SortBy::Streams => { a.info.stream_count = 1; z.info.stream_count = 2; }
                SortBy::StreamsSize => { a.info.streams_size = 1; z.info.streams_size = 2; }
                SortBy::Description => { a.description = "zeta".into(); z.description = "alpha".into(); }
                SortBy::Owner => { a.info.attributes.owner = "zoe".into(); z.info.attributes.owner = "alice".into(); }
                _ => {}
            }
            let mut list = FileList::open(Place::Temp { title: "modes".into(), items: vec![] }, ListOpt::default(), 3);
            list.entries = vec![a, z];
            list.opt.sort = if mode == SortBy::Name { SortBy::Unsorted } else { SortBy::Name };
            list.set_sort_mode(mode, false);
            let first = list.entries[list.view[0]].info.name.as_str();
            let z_name = if matches!(mode, SortBy::Name | SortBy::NameOnly) { "a!x.a" } else { "z.a" };
            let expected = if matches!(mode, SortBy::Name | SortBy::Ext | SortBy::Description | SortBy::Owner) || mode.default_descending() { z_name } else { "a.z" };
            assert_eq!(first, expected, "{mode:?}");
        }
    }

    #[test]
    fn linux_stream_metadata_is_zero_and_change_time_is_platform_derived() {
        let scratch = Scratch::new("metadata");
        let path = scratch.0.join("item");
        fs::write_bytes(&path, b"body").unwrap();
        let info = fs::metadata(&path).unwrap();
        assert_eq!((info.stream_count, info.streams_size), (0, 0));
        assert!(info.changed.is_some());
        let mut list = FileList::open(Place::Dir(scratch.0.clone()), ListOpt::default(), 3);
        list.set_sort_mode(SortBy::Streams, false);
        assert_eq!(list.current().unwrap().info.name, "..");
    }

    #[test]
    fn unsorted_reloads_temporary_items_in_provider_order() {
        let scratch = Scratch::new("reload-sort");
        let paths = ["z", "a", "m"].map(|name| scratch.0.join(name));
        for path in &paths { fs::write_bytes(path, b"body").unwrap(); }
        let mut list = FileList::open(Place::Temp { title: "result".into(), items: paths.to_vec() }, ListOpt::default(), 3);
        list.set_sort_mode(SortBy::Size, false);
        list.set_sort_mode(SortBy::Name, false);
        list.position_on("a");
        list.reload(None);
        list.set_sort_mode(SortBy::Unsorted, false);
        assert_eq!(list.view.iter().map(|&i| list.entries[i].info.name.as_str()).collect::<Vec<_>>(), ["..", "z", "a", "m"]);
        assert_eq!(list.current().unwrap().info.name, "a");
    }

    #[test]
    fn reload_after_shrink_does_not_follow_old_view_indexes() {
        let scratch = Scratch::new("shrink");
        for name in ["a", "b", "c"] { fs::write_bytes(&scratch.0.join(name), b"x").unwrap(); }
        let mut list = FileList::open(Place::Dir(scratch.0.clone()), ListOpt::default(), 3);
        let name = list.entries.iter().enumerate().filter(|(_, e)| !e.is_up).max_by_key(|(i, _)| *i).unwrap().1.info.name.clone();
        list.position_on(&name);
        for name in ["a", "b", "c"] { fs::remove_file(&scratch.0.join(name)).unwrap(); }
        list.reload(None);
        assert_eq!(list.current().unwrap().info.name, "..");
        assert_eq!(list.len_view(), 1);
    }

    #[test]
    fn reload_removed_current_keeps_neighbour_at_previous_position() {
        let scratch = Scratch::new("removed-current");
        for name in ["a", "b", "c"] { fs::write_bytes(&scratch.0.join(name), b"x").unwrap(); }
        let mut list = FileList::open(Place::Dir(scratch.0.clone()), ListOpt::default(), 3);
        list.position_on("b");
        assert_eq!(list.cursor, 2);
        fs::remove_file(&scratch.0.join("b")).unwrap();
        list.reload(None);
        assert_eq!(list.current().unwrap().info.name, "c");
        assert_eq!(list.cursor, 2);
    }

    #[test]
    fn reload_read_error_does_not_follow_old_view_indexes() {
        let scratch = Scratch::new("read-error-sort");
        let folder = scratch.0.join("folder");
        fs::create_dir(&folder).unwrap();
        for name in ["a", "b", "c"] { fs::write_bytes(&folder.join(name), b"x").unwrap(); }
        let mut list = FileList::open(Place::Dir(folder.clone()), ListOpt::default(), 3);
        let name = list.entries.iter().enumerate().filter(|(_, e)| !e.is_up).max_by_key(|(i, _)| *i).unwrap().1.info.name.clone();
        list.position_on(&name);
        fs::remove_tree(&folder).unwrap();
        list.reload(None);
        assert!(list.error.is_some());
        assert_eq!(list.current().unwrap().info.name, "..");
    }

    #[test]
    fn extension_sort_honors_folder_flag_and_dotfile_boundary() {
        let mut opt = ListOpt { sort: SortBy::Ext, dirs_first: false, ..ListOpt::default() };
        let dir_a = dummy("z.a", true, 0);
        let dir_z = dummy("a.z", true, 0);
        assert_eq!(compare_entries(&dir_a, &dir_z, &opt), Ordering::Greater);
        opt.sort_folder_ext = true;
        assert_eq!(compare_entries(&dir_a, &dir_z, &opt), Ordering::Less);
        let dot = dummy(".foo", false, 0);
        let normal = dummy("a.bar", false, 0);
        assert_eq!(compare_entries(&dot, &normal, &opt), Ordering::Greater);
        assert_eq!(name_only(".foo", false), "");
    }

    #[test]
    fn saved_sort_folder_extension_flag_reaches_list_options() {
        use crate::config::{Config, PanelSettings};
        use crate::configdb::ConfigDb;
        let scratch = Scratch::new("folder-ext-setting");
        let db = ConfigDb::open_at(&scratch.0.join("sort.db")).unwrap();
        db.set_bool("Panel", "SortFolderExt", true).unwrap();
        let mut config = Config::default();
        config.panel = PanelSettings::load(&db);
        assert!(crate::state::list_opt(&config, true).sort_folder_ext);
    }

    #[test]
    fn saved_sort_group_absolute_date_keeps_fractional_nt_ticks() {
        use crate::configdb::{ConfigDb, StoredValue};
        let scratch = Scratch::new("group-date");
        let db = ConfigDb::open_at(&scratch.0.join("group.db")).unwrap();
        let root = db.child_key(0, "SortGroups", true).unwrap().unwrap();
        let upper = db.child_key(root, "UpperGroup0", true).unwrap().unwrap();
        db.set_value(upper, "Mask", &StoredValue::Text("*".into())).unwrap();
        db.set_value(upper, "UseDate", &StoredValue::Integer(1)).unwrap();
        let ticks = (11_644_473_600i64 + 10) * 10_000_000 + 9_000_000;
        db.set_value(upper, "DateTimeAfter", &StoredValue::Integer(ticks)).unwrap();
        let mut early = dummy("a", false, 0);
        early.info.written = Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(10_100));
        let mut late = dummy("z", false, 0);
        late.info.written = Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(10_950));
        let mut list = FileList::open(Place::Temp { title: "dates".into(), items: vec![] }, ListOpt::default(), 3);
        list.entries = vec![early, late];
        list.opt.group_sort = true;
        list.read_sort_groups(&db);
        assert_eq!(list.entries[list.view[0]].info.name, "z");
    }

    #[test]
    fn sort_precedence_keeps_parent_directory_selection_and_groups_in_order() {
        let mut selected_lower = dummy("z-lower", false, 0);
        selected_lower.selected = true;
        selected_lower.sort_group = DEFAULT_SORT_GROUP + 1;
        let mut upper = dummy("a-upper", false, 0);
        upper.sort_group = 0;
        let normal = dummy("b-normal", false, 0);
        let directory = dummy("z-dir", true, 0);
        let mut entries = vec![normal, upper, selected_lower, directory, up_entry()];
        let opt = ListOpt { selected_first: true, group_sort: true, ..ListOpt::default() };
        entries.sort_by(|a, b| compare_entries(a, b, &opt));
        assert_eq!(entries.iter().map(|e| e.info.name.as_str()).collect::<Vec<_>>(), ["..", "z-dir", "z-lower", "a-upper", "b-normal"]);
    }

    #[test]
    fn repeated_mode_respects_allow_reverse_and_keep_tie_layer() {
        use crate::config::{SortLayer, SortOrder};
        let mut list = FileList::open(Place::Temp { title: "layers".into(), items: vec![] }, ListOpt::default(), 3);
        list.entries = vec![dummy("a", false, 1), dummy("z", false, 1)];
        for (i, entry) in list.entries.iter_mut().enumerate() { entry.original_position = i; }
        list.opt.allow_reverse_sort = false;
        list.set_sort_mode(SortBy::Size, false);
        list.set_sort_mode(SortBy::Size, false);
        assert!(list.opt.reverse);
        list.opt.sort_layers[SortBy::Size as usize] = vec![
            SortLayer { by: SortBy::Size, order: SortOrder::Descend },
            SortLayer { by: SortBy::Name, order: SortOrder::Keep },
        ];
        list.change_sort_order(false);
        assert_eq!(list.entries[list.view[0]].info.name, "a");
        list.change_sort_order(true);
        assert_eq!(list.entries[list.view[0]].info.name, "z");
    }
}

#[cfg(test)]
mod selection_tests;

#[cfg(test)]
mod provider_tests;
