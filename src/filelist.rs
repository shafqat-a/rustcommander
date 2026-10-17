//! File panel model. Mirrors Far's `filelist`: directory, archive, or temporary listing,
//! with sort, filter, selection, and view mode. Drawing lives elsewhere.

use std::cmp::Ordering;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::archive;
use crate::config::SortBy;
use crate::filemasks::{is_archive_name, is_exec_name, Mask};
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
    pub description: String,
    pub is_up: bool,
    /// Path inside an archive, when this row comes from one.
    pub inner: Option<String>,
    /// The provider of this item; a future plugin provider can use the same panel model.
    pub source: ItemSource,
    /// Position in the provider's enumeration, before panel sorting.
    pub original_position: usize,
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
        };
        list.reload(None);
        list
    }

    pub fn reload(&mut self, keep_name: Option<&str>) {
        let mut previous: HashMap<_, VecDeque<bool>> = HashMap::new();
        for entry in self.entries.iter().filter(|e| !e.is_up) {
            previous
                .entry((
                    entry.info.name.clone(),
                    entry.source,
                    entry.info.path.clone(),
                    entry.inner.clone(),
                ))
                .or_default()
                .push_back(entry.selected);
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
            if let Some(selected) = previous
                .get_mut(&(
                    ent.info.name.clone(),
                    ent.source,
                    ent.info.path.clone(),
                    ent.inner.clone(),
                ))
                .and_then(VecDeque::pop_front)
            {
                ent.selected = selected;
            }
        }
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
        self.clamp_cursor();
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

    pub fn toggle_select(&mut self, select_folders: bool) -> bool {
        let Some(ent) = self.current_mut() else {
            return false;
        };
        if ent.is_up {
            return false;
        }
        if ent.info.is_dir && !select_folders {
            return false;
        }
        ent.selected = !ent.selected;
        true
    }

    pub fn select_mask(&mut self, spec: &str, select: bool, select_folders: bool) {
        let mask = Mask::new(spec);
        for ent in &mut self.entries {
            if ent.is_up {
                continue;
            }
            if ent.info.is_dir && !select_folders {
                continue;
            }
            if mask.matches(&ent.info.name, ent.info.is_dir) {
                ent.selected = select;
            }
        }
    }

    pub fn invert_selection(&mut self, select_folders: bool) {
        for ent in &mut self.entries {
            if ent.is_up || (ent.info.is_dir && !select_folders) {
                continue;
            }
            ent.selected = !ent.selected;
        }
    }

    pub fn selected_snapshot(&self) -> Vec<String> {
        self.entries
            .iter()
            .filter(|e| e.selected)
            .map(|e| e.info.name.clone())
            .collect()
    }

    pub fn restore_selection(&mut self, names: &[String]) {
        for ent in &mut self.entries {
            ent.selected = names.iter().any(|n| n == &ent.info.name);
        }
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
                    description,
                    is_up: false,
                    inner: None,
                    source: ItemSource::Disk,
                    original_position: position,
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
                        description: crate::platform::path::display(item),
                        is_up: false,
                        inner: None,
                        source: ItemSource::Temporary,
                        original_position: position,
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
            attributes: security::Attributes {
                directory: is_dir,
                ..security::Attributes::default()
            },
            is_dir,
            is_symlink: false,
            link_target: None,
        },
        selected: false,
        description: String::new(),
        is_up: false,
        inner,
        source: ItemSource::Temporary,
        original_position: 0,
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
            attributes: security::Attributes {
                directory: true,
                ..security::Attributes::default()
            },
            is_dir: true,
            is_symlink: false,
            link_target: None,
        },
        selected: false,
        description: String::new(),
        is_up: true,
        inner: None,
        source: ItemSource::Parent,
        original_position: 0,
    }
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
    if opt.group_sort {
        let ga = group_rank(a);
        let gb = group_rank(b);
        if ga != gb {
            return ga.cmp(&gb);
        }
    }
    if opt.sort == SortBy::Unsorted {
        return Ordering::Equal;
    }
    let ord = match opt.sort {
        SortBy::Name => cmp_name(&a.info.name, &b.info.name),
        SortBy::Ext => cmp_name(&ext_of(&a.info.name), &ext_of(&b.info.name))
            .then_with(|| cmp_name(&a.info.name, &b.info.name)),
        SortBy::Write => cmp_time(a.info.written, b.info.written),
        SortBy::Create => cmp_time(a.info.created, b.info.created),
        SortBy::Access => cmp_time(a.info.accessed, b.info.accessed),
        SortBy::Size => a.info.size.cmp(&b.info.size),
        SortBy::Owner => cmp_name(&a.info.attributes.owner, &b.info.attributes.owner),
        SortBy::Unsorted => Ordering::Equal,
    };
    if opt.reverse {
        ord.reverse()
    } else {
        ord
    }
}

fn group_rank(e: &Entry) -> u8 {
    if e.info.is_dir {
        0
    } else if e.info.attributes.is_executable() || is_exec_name(&e.info.name) {
        1
    } else if is_archive_name(&e.info.name) {
        2
    } else {
        3
    }
}

fn ext_of(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 => name[i + 1..].to_string(),
        _ => String::new(),
    }
}

fn cmp_name(a: &str, b: &str) -> Ordering {
    if fs::names_case_sensitive() {
        a.cmp(b)
    } else {
        a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase())
    }
}

fn cmp_time(a: Option<SystemTime>, b: Option<SystemTime>) -> Ordering {
    crate::platform::chrono::epoch_secs(a).cmp(&crate::platform::chrono::epoch_secs(b))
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
}
