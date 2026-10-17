//! File panel model. Mirrors Far's `filelist`: directory, archive, or temporary listing,
//! with sort, filter, selection, and view mode. Drawing lives elsewhere.

use std::cmp::Ordering;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::archive;
use crate::config::{default_sort_layers, SortBy, SortLayer, SortOrder};
use crate::filemasks::{FileMasks, Mask};
use crate::filefilterparams::{FileFilterParams, FilterFile, FilterDates, DateType, DEFAULT_SORT_GROUP};
use crate::platform::fs::{self, FileInfo};
use crate::platform::security;

#[derive(Clone, Debug)]
pub enum Place {
    Dir(PathBuf),
    Archive { path: PathBuf, prefix: String },
    Temp { title: String, items: Vec<PathBuf> },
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
    Write,
    Create,
    Access,
    Alloc,
    Attr,
    Owner,
    Links,
    Desc,
}

impl Col {
    pub fn header(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Size => "Size",
            Self::Write => "Write",
            Self::Create => "Created",
            Self::Access => "Accessed",
            Self::Alloc => "Alloc",
            Self::Attr => "Attr",
            Self::Owner => "Owner",
            Self::Links => "Links",
            Self::Desc => "Description",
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
            columns: &[Col::Name, Col::Size, Col::Write],
            name_columns: 1,
        },
        1 => ViewMode {
            id: 1,
            title: "Brief",
            columns: &[Col::Name],
            name_columns: 3,
        },
        2 => ViewMode {
            id: 2,
            title: "Medium",
            columns: &[Col::Name],
            name_columns: 2,
        },
        3 => ViewMode {
            id: 3,
            title: "Full",
            columns: &[Col::Name, Col::Size, Col::Write],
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
            columns: &[Col::Name, Col::Desc],
            name_columns: 1,
        },
        8 => ViewMode {
            id: 8,
            title: "Owners",
            columns: &[Col::Name, Col::Owner],
            name_columns: 1,
        },
        9 => ViewMode {
            id: 9,
            title: "Links",
            columns: &[Col::Name, Col::Links],
            name_columns: 1,
        },
        _ => view_mode(3),
    }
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

#[derive(Clone, Debug)]
pub struct Entry {
    pub info: FileInfo,
    pub selected: bool,
    pub prev_selected: bool,
    pub description: String,
    pub is_up: bool,
    /// Path inside an archive, when this row comes from one.
    pub inner: Option<String>,
    /// The provider of this item; a future plugin provider can use the same panel model.
    pub source: ItemSource,
    /// Position in the provider's enumeration, before panel sorting.
    pub original_position: usize,
    pub sort_group: i32,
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
    pub sort: SortBy,
    pub reverse: bool,
    pub dirs_first: bool,
    pub selected_first: bool,
    pub group_sort: bool,
    pub sort_layers: Vec<Vec<SortLayer>>,
    pub allow_reverse_sort: bool,
    pub sort_group_rules: Vec<FileFilterParams>,
    pub sort_folder_ext: bool,
    pub show_hidden: bool,
    pub treat_dot_files_as_hidden: bool,
    pub show_dots_in_root: bool,
    pub short_names: bool,
    pub filter: String,
    pub read_descriptions: bool,
    /// Far `Descriptions` / `ListNames`. Tried in order when descriptions are read.
    pub description_names: String,
}

impl Default for ListOpt {
    fn default() -> Self {
        Self {
            sort: SortBy::Name,
            reverse: false,
            dirs_first: true,
            selected_first: false,
            group_sort: false,
            sort_layers: SortBy::ALL.into_iter().map(default_sort_layers).collect(),
            allow_reverse_sort: true,
            sort_group_rules: Vec::new(),
            sort_folder_ext: false,
            show_hidden: false,
            treat_dot_files_as_hidden: false,
            show_dots_in_root: false,
            short_names: false,
            filter: String::new(),
            read_descriptions: true,
            description_names: crate::config::DEFAULT_LIST_NAMES.to_string(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct FileList {
    pub place: Place,
    pub entries: Vec<Entry>,
    pub view: Vec<usize>,
    pub cursor: usize,
    pub scroll: usize,
    pub column_scroll: usize,
    pub mode: u8,
    pub opt: ListOpt,
    pub error: Option<String>,
    shift_selection: Option<bool>,
}

impl FileList {
    pub fn open(place: Place, opt: ListOpt, mode: u8) -> Self {
        let mut list = Self {
            place,
            entries: Vec::new(),
            view: Vec::new(),
            cursor: 0,
            scroll: 0,
            column_scroll: 0,
            mode,
            opt,
            error: None,
            shift_selection: None,
        };
        list.reload(None);
        list
    }

    pub fn reload(&mut self, keep_name: Option<&str>) {
        let mut previous: HashMap<_, VecDeque<(bool, bool)>> = HashMap::new();
        for entry in self.entries.iter().filter(|e| !e.is_up) {
            previous
                .entry((
                    entry.info.name.clone(),
                    entry.source,
                    entry.info.path.clone(),
                    entry.inner.clone(),
                ))
                .or_default()
                .push_back((entry.selected, entry.prev_selected));
        }
        let current = keep_name
            .map(|s| s.to_string())
            .or_else(|| self.current().map(|e| e.info.name.clone()));
        match load_entries(&self.place, &self.opt) {
            Ok(entries) => {
                self.entries = entries;
                self.error = None;
            }
            Err(err) => {
                self.error = Some(err);
                self.entries = parent_for(&self.place, &self.opt).into_iter().collect();
            }
        }
        for ent in &mut self.entries {
            if let Some((selected, prev_selected)) = previous
                .get_mut(&(
                    ent.info.name.clone(),
                    ent.source,
                    ent.info.path.clone(),
                    ent.inner.clone(),
                ))
                .and_then(VecDeque::pop_front)
            {
                ent.selected = selected;
                ent.prev_selected = prev_selected;
            }
        }
        // The old view indexes the old entries; rebuild from an empty view after reload.
        self.view.clear();
        self.rebuild_view();
        if let Some(name) = current {
            if let Some(pos) = self
                .view
                .iter()
                .position(|&i| self.entries[i].info.name == name)
            {
                self.cursor = pos;
            }
        }
        self.clamp_cursor();
    }

    pub fn rebuild_view(&mut self) {
        let current = self.current().map(|e| (e.source, e.info.path.clone(), e.inner.clone(), e.original_position));
        if self.opt.group_sort {
            let now = crate::platform::chrono::now();
            for entry in &mut self.entries {
                entry.sort_group = self.opt.sort_group_rules.iter().find(|rule| !entry.is_up && rule.file_in_filter(&FilterFile::from_file_info(&entry.info), now)).map_or(DEFAULT_SORT_GROUP, |rule| rule.sort_group);
            }
        }
        let mask = Mask::new(&self.opt.filter);
        let mut idxs: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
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
                mask.matches(&e.info.name, e.info.is_dir)
            })
            .map(|(i, _)| i)
            .collect();
        let opt = self.opt.clone();
        let entries = &self.entries;
        idxs.sort_by(|&a, &b| compare_entries(&entries[a], &entries[b], &opt));
        self.view = idxs;
        if let Some(identity) = current {
            if let Some(position) = self.view.iter().position(|&i| {
                let e = &self.entries[i];
                (e.source, e.info.path.clone(), e.inner.clone(), e.original_position) == identity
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
        self.rebuild_view();
    }

    pub fn current(&self) -> Option<&Entry> {
        self.view.get(self.cursor).map(|&i| &self.entries[i])
    }

    pub fn current_mut(&mut self) -> Option<&mut Entry> {
        let i = *self.view.get(self.cursor)?;
        self.entries.get_mut(i)
    }

    pub fn len_view(&self) -> usize {
        self.view.len()
    }

    pub fn move_by(&mut self, delta: isize) {
        if self.view.is_empty() {
            return;
        }
        let n = self.view.len() as isize;
        let mut c = self.cursor as isize + delta;
        if c < 0 {
            c = 0;
        }
        if c >= n {
            c = n - 1;
        }
        self.cursor = c as usize;
    }

    pub fn end_shift_selection(&mut self) {
        self.shift_selection = None;
    }

    pub fn move_selection(&mut self, delta: isize) {
        self.move_selection_range(delta, 1, false);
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
        if self.opt.selected_first { self.rebuild_view(); }
    }

    pub fn ensure_visible(&mut self, rows: usize) {
        if rows == 0 {
            return;
        }
        if self.cursor < self.scroll {
            self.scroll = self.cursor;
        } else if self.cursor >= self.scroll + rows {
            self.scroll = self.cursor + 1 - rows;
        }
    }

    pub fn page(&mut self, rows: usize, down: bool) {
        let step = rows.max(1) as isize;
        self.move_by(if down { step } else { -step });
    }

    pub fn toggle_select(&mut self, _select_folders: bool) -> bool {
        let Some(ent) = self.current_mut() else {
            return false;
        };
        if ent.is_up {
            return false;
        }
        ent.selected = !ent.selected;
        if self.opt.selected_first { self.rebuild_view(); }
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
        for ent in &mut self.entries {
            if !ent.is_up && (!ent.info.is_dir || select_folders) { ent.selected = true; }
        }
        if self.opt.selected_first { self.rebuild_view(); }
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
        if self.opt.selected_first { self.rebuild_view(); }
    }

    pub fn clear_selection(&mut self) {
        for ent in &mut self.entries { ent.selected = false; }
        if self.opt.selected_first { self.rebuild_view(); }
    }

    pub fn real_selected_count(&self) -> usize {
        self.entries.iter().filter(|e| !e.is_up && e.selected).count()
    }

    pub fn selected_count(&self) -> usize {
        let count = self.real_selected_count();
        if count == 0 { usize::from(self.current().is_some_and(|e| !e.is_up)) } else { count }
    }

    pub fn is_selected_name(&self, name: &str) -> bool {
        self.entries.iter().any(|e| !e.is_up && e.info.name == name &&
            (e.selected || (self.real_selected_count() == 0 && self.current().is_some_and(|c| std::ptr::eq(c, e)))))
    }

    pub fn select_mask(&mut self, spec: &str, select: bool, select_folders: bool) -> bool {
        if !valid_selection_mask(spec) { return false; }
        let mut mask = FileMasks::new();
        if !mask.set(spec) { return false; }
        self.apply_selection(select, select_folders, |ent| mask.matches(&ent.info.name, ent.info.is_dir));
        true
    }

    fn apply_selection(&mut self, select: bool, select_folders: bool, matches: impl Fn(&Entry) -> bool) {
        self.save_selection();
        for ent in &mut self.entries {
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
        if self.opt.selected_first { self.rebuild_view(); }
    }

    pub fn invert_selection(&mut self, select_folders: bool) {
        self.invert_selection_mode(select_folders, false);
    }

    pub fn invert_selection_mode(&mut self, select_folders: bool, all_dirs: bool) {
        self.save_selection();
        for ent in &mut self.entries {
            if ent.is_up || (ent.info.is_dir && !select_folders && !all_dirs && !ent.selected) {
                continue;
            }
            ent.selected = !ent.selected;
        }
        if self.opt.selected_first { self.rebuild_view(); }
    }

    pub fn selected_snapshot(&self) -> Vec<String> {
        self.entries
            .iter()
            .filter(|e| e.selected)
            .map(|e| e.info.name.clone())
            .collect()
    }

    pub fn targets(&self) -> Vec<Entry> {
        let selected: Vec<Entry> = self
            .entries
            .iter()
            .filter(|e| e.selected && !e.is_up)
            .cloned()
            .collect();
        if !selected.is_empty() {
            return selected;
        }
        self.current()
            .filter(|e| !e.is_up)
            .cloned()
            .into_iter()
            .collect()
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

    pub fn position_on(&mut self, name: &str) {
        if let Some(pos) = self
            .view
            .iter()
            .position(|&i| self.entries[i].info.name == name)
        {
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
            Col::Links => {
                if let Some(t) = &entry.info.link_target {
                    t.clone()
                } else {
                    entry.info.attributes.nlink.to_string()
                }
            }
            Col::Desc => entry.description.clone(),
        }
    }
}

fn valid_selection_mask(spec: &str) -> bool {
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

fn load_entries(place: &Place, opt: &ListOpt) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    match place {
        Place::Dir(path) => {
            let listed = fs::read_directory(path).map_err(|e| e.to_string())?;
            let descriptions = if opt.read_descriptions {
                load_descriptions(path, &opt.description_names)
            } else {
                std::collections::HashMap::new()
            };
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
                let description = descriptions.get(&info.name).cloned().unwrap_or_default();
                entries.push(Entry {
                    info,
                    selected: false,
                    prev_selected: false,
                    description,
                    is_up: false,
                    inner: None,
                    source: ItemSource::Disk,
                    original_position: position,
                    sort_group: DEFAULT_SORT_GROUP,
                });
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
                        selected: false,
                        prev_selected: false,
                        description: crate::platform::path::display(item),
                        is_up: false,
                        inner: None,
                        source: ItemSource::Temporary,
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
        selected: false,
        prev_selected: false,
        description: String::new(),
        is_up: false,
        inner,
        source: ItemSource::Temporary,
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
        selected: false,
        prev_selected: false,
        description: String::new(),
        is_up: true,
        inner: None,
        source: ItemSource::Parent,
        original_position: 0,
        sort_group: DEFAULT_SORT_GROUP,
    }
}

pub fn read_sort_group_rules(db: &crate::configdb::ConfigDb) -> Vec<FileFilterParams> {
    use crate::configdb::StoredValue;
    let Some(root) = db.child_key(0, "SortGroups", false).ok().flatten() else { return Vec::new() };
    let children = db.list_children(root).unwrap_or_default();
    let value_i = |key, name| match db.get_value(key, name) { Some(StoredValue::Integer(value)) => value, _ => 0 };
    let value_s = |key, name| match db.get_value(key, name) { Some(StoredValue::Text(value)) => value, _ => String::new() };
    let mut rules = Vec::new();
    for (prefix, start) in [("UpperGroup", 0), ("LowerGroup", DEFAULT_SORT_GROUP + 1)] {
        let mut matches: Vec<_> = children.iter().filter_map(|(key, name)| name.strip_prefix(prefix)?.parse::<i32>().ok().map(|index| (index, *key))).collect();
        matches.sort_by_key(|&(index, _)| index);
        for (position, (_, key)) in matches.into_iter().enumerate() {
            let mut rule = FileFilterParams::default();
            rule.sort_group = start + position as i32;
            rule.title = value_s(key, "Title");
            rule.set_mask(value_i(key, "UseMask") != 0 || db.get_value(key, "UseMask").is_none(), &value_s(key, "Mask"));
            rule.set_size(value_i(key, "UseSize") != 0, &value_s(key, "SizeAboveS"), &value_s(key, "SizeBelowS"));
            rule.set_hard_links(value_i(key, "UseHardLinks") != 0, value_i(key, "HardLinksAbove") as u32, value_i(key, "HardLinksBelow") as u32);
            rule.set_attr(value_i(key, "UseAttr") != 0, value_i(key, "AttrSet") as u32, value_i(key, "AttrClear") as u32);
            if value_i(key, "UseDate") != 0 {
                let kind = match value_i(key, "DateType") { 1 => DateType::Created, 2 => DateType::Opened, 3 => DateType::Changed, _ => DateType::Modified };
                let after = value_i(key, "DateTimeAfter").max(0) as u64;
                let before = value_i(key, "DateTimeBefore").max(0) as u64;
                let dates = if value_i(key, "DateRelative") != 0 {
                    FilterDates::Relative { after: Some(std::time::Duration::from_nanos(after.saturating_mul(100))), before: Some(std::time::Duration::from_nanos(before.saturating_mul(100))) }
                } else {
                    let convert = |ticks: u64| {
                        let secs = (ticks / 10_000_000).checked_sub(11_644_473_600)?;
                        let nanos = ((ticks % 10_000_000) * 100) as u32;
                        SystemTime::UNIX_EPOCH.checked_add(std::time::Duration::new(secs, nanos))
                    };
                    FilterDates::Absolute { after: convert(after), before: convert(before) }
                };
                rule.set_date(true, kind, dates);
            }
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
        let ord = compare_layer(a, b, layer.by, opt.sort_folder_ext);
        if ord != Ordering::Equal {
            return if layer.by == opt.sort || layer.order == SortOrder::Keep {
                if opt.reverse { ord.reverse() } else { ord }
            } else if layer.order == SortOrder::Descend { ord.reverse() } else { ord };
        }
    }
    Ordering::Equal
}

fn compare_layer(a: &Entry, b: &Entry, by: SortBy, sort_folder_ext: bool) -> Ordering {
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

fn cmp_name(a: &str, b: &str) -> Ordering {
    if fs::names_case_sensitive() {
        a.cmp(b)
    } else {
        a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase())
    }
}

fn cmp_time(a: Option<SystemTime>, b: Option<SystemTime>) -> Ordering {
    a.cmp(&b)
}

/// Comma and semicolon. Empty tokens are skipped. Quotes are kept.
fn description_list_tokens(list: &str) -> impl Iterator<Item = &str> {
    list.split([',', ';']).filter(|token| !token.is_empty())
}

fn load_descriptions(dir: &Path, list_names: &str) -> std::collections::HashMap<String, String> {
    for name in description_list_tokens(list_names) {
        let path = dir.join(name);
        if fs::exists(&path) {
            return read_description_file(&path);
        }
    }
    std::collections::HashMap::new()
}

fn read_description_file(path: &Path) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let text = match fs::read_bytes(path) {
        Ok(b) => String::from_utf8_lossy(&b).to_string(),
        Err(_) => return map,
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('"') {
            if let Some(end) = rest.find('"') {
                let name = rest[..end].to_string();
                let desc = rest[end + 1..].trim().to_string();
                map.insert(name, desc);
            }
        } else if let Some((name, desc)) = line.split_once([' ', '\t']) {
            map.insert(name.to_string(), desc.trim().to_string());
        }
    }
    map
}

pub fn save_description(
    dir: &Path,
    list_names: &str,
    name: &str,
    description: &str,
) -> Result<(), String> {
    let Some(file_name) = description_list_tokens(list_names).next() else {
        return Err("no description list name".into());
    };
    let path = dir.join(file_name);
    let mut map = read_description_file(&path);
    if description.is_empty() {
        map.remove(name);
    } else {
        map.insert(name.to_string(), description.to_string());
    }
    let mut text = String::new();
    for (n, d) in map {
        if n.contains(' ') {
            text.push_str(&format!("\"{n}\" {d}\n"));
        } else {
            text.push_str(&format!("{n} {d}\n"));
        }
    }
    fs::write_bytes(&path, text.as_bytes()).map_err(|e| e.to_string())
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

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(label: &str) -> Self {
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

    fn dummy(name: &str, dir: bool, size: u64) -> Entry {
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
