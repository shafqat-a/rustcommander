//! Application state: two panels, a screen stack, modals, and the command line.
//! Far's `FilePanels` plus the window manager, without any host API calls except
//! through [`crate::platform`] and [`crate::filelist`].

use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::archive;
use crate::config::{Config, SortBy};
use crate::editor::Editor;
use crate::filelist::{self, FileList, ListOpt, Place};
use crate::findfile::FindSession;
use crate::helptext::{Help, Topic};
use crate::keys::KeyGroup;
use crate::platform::{self, fs, process::ProcessInfo};
use crate::tree::TreePanel;
use crate::viewer::Viewer;
use crate::widgets::Modal;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideId {
    Left,
    Right,
}

#[derive(Clone, Debug)]
pub struct PendingDescription {
    pub side: SideId,
    pub dir: PathBuf,
    pub entries: std::collections::VecDeque<crate::filelist::Entry>,
    pub text: Option<String>,
}

impl SideId {
    pub fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelView {
    Files,
    Info,
    Tree,
    Quick,
    Procs,
}

#[derive(Clone, Debug)]
pub struct ProcList {
    pub rows: Vec<ProcessInfo>,
    pub cursor: usize,
    pub scroll: usize,
}

impl ProcList {
    pub fn load() -> Self {
        Self {
            rows: platform::process::list(),
            cursor: 0,
            scroll: 0,
        }
    }
    pub fn current(&self) -> Option<&ProcessInfo> {
        self.rows.get(self.cursor)
    }
    pub fn move_by(&mut self, delta: isize) {
        if self.rows.is_empty() {
            return;
        }
        let n = self.rows.len() as isize;
        self.cursor = (self.cursor as isize + delta).clamp(0, n - 1) as usize;
    }
}

#[derive(Clone, Debug)]
pub struct Side {
    pub files: FileList,
    pub view: PanelView,
    pub visible: bool,
    pub info_scroll: usize,
    pub quick_scroll: usize,
    pub tree: TreePanel,
    pub procs: ProcList,
}

impl Side {
    pub fn open(path: PathBuf, opt: ListOpt, mode: u8) -> Self {
        let tree = TreePanel::from_root(&path);
        Self {
            files: FileList::open(Place::Dir(path), opt, mode),
            view: PanelView::Files,
            visible: true,
            info_scroll: 0,
            quick_scroll: 0,
            tree,
            procs: ProcList {
                rows: Vec::new(),
                cursor: 0,
                scroll: 0,
            },
        }
    }
}

#[derive(Clone, Debug)]
pub enum Screen {
    Viewer(Viewer),
    Editor(Editor),
    Help(Help),
    Find(FindSession),
}

impl Screen {
    pub fn title(&self) -> String {
        match self {
            Self::Viewer(v) => format!("View: {}", v.title()),
            Self::Editor(e) => format!("Edit: {}", e.title()),
            Self::Help(_) => "Help".into(),
            Self::Find(f) => format!("Find ({})", f.hits.len()),
        }
    }
}

#[derive(Clone, Debug)]
pub struct CmdLine {
    pub text: String,
    pub cursor: usize,
    history_pos: Option<usize>,
    history_draft: String,
}

impl CmdLine {
    pub fn new() -> Self {
        Self {
            text: String::new(),
            cursor: 0,
            history_pos: None,
            history_draft: String::new(),
        }
    }
    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
        self.history_pos = None;
        self.history_draft.clear();
    }
    pub fn step_history(&mut self, entries: &[String], older: bool) {
        if entries.is_empty() {
            return;
        }
        self.history_pos = match (self.history_pos, older) {
            (None, true) => {
                self.history_draft.clone_from(&self.text);
                Some(0)
            }
            (None, false) => return,
            (Some(pos), true) => Some((pos + 1).min(entries.len() - 1)),
            (Some(pos), false) => pos.checked_sub(1),
        };
        if let Some(line) = self.history_pos.and_then(|pos| entries.get(pos)) {
            self.text.clone_from(line);
        } else {
            self.text = std::mem::take(&mut self.history_draft);
        }
        self.cursor = self.text.chars().count();
    }
    pub fn insert(&mut self, s: &str) {
        let i = byte_at(&self.text, self.cursor);
        self.text.insert_str(i, s);
        self.cursor += s.chars().count();
    }
    pub fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let c = self.cursor - 1;
        let s = byte_at(&self.text, c);
        let e = byte_at(&self.text, c + 1);
        self.text.replace_range(s..e, "");
        self.cursor = c;
    }
    pub fn delete(&mut self) {
        if self.cursor >= self.text.chars().count() {
            return;
        }
        let s = byte_at(&self.text, self.cursor);
        let e = byte_at(&self.text, self.cursor + 1);
        self.text.replace_range(s..e, "");
    }
    /// Far Edit uses punctuation boundaries and the transition out of a blank run.
    pub fn move_word(&mut self, forward: bool, dividers: &str) {
        let chars: Vec<_> = self.text.chars().collect();
        let divides = |c| c == '\0' || dividers.contains(c);
        let at_boundary = |i: usize| {
            let prev = chars[i - 1];
            let next = chars[i];
            if !next.is_whitespace() && prev.is_whitespace() {
                return true;
            }
            if forward {
                divides(next) && !divides(prev)
            } else {
                !next.is_whitespace() && !divides(next) && divides(prev)
            }
        };
        self.cursor = if forward {
            (self.cursor.saturating_add(1)..chars.len()).find(|&i| at_boundary(i))
                .unwrap_or(chars.len())
        } else {
            (1..self.cursor.min(chars.len())).rev().find(|&i| at_boundary(i)).unwrap_or(0)
        };
    }
    pub fn left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }
    pub fn right(&mut self) {
        if self.cursor < self.text.chars().count() {
            self.cursor += 1;
        }
    }
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

fn byte_at(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(i, _)| i)
        .unwrap_or(s.len())
}

#[derive(Clone, Debug)]
pub struct ShellCmd {
    pub line: String,
    pub cwd: PathBuf,
}

#[derive(Clone, Debug)]
pub struct App {
    pub config: Config,
    pub left: Side,
    pub right: Side,
    pub active: SideId,
    pub split: u16,
    pub gap: u16,
    pub cmdline: CmdLine,
    pub modal: Vec<Modal>,
    pub screens: Vec<Screen>,
    pub job: Option<crate::jobs::Job>,
    pub shell: Option<ShellCmd>,
    pub fast: String,
    pub group: KeyGroup,
    pub quit: bool,
    pub last_menu: Option<String>,
    pub pending_description: Option<PendingDescription>,
    pub(crate) pending_job_descriptions: Option<(crate::dizlist::jobs::DescriptionUpdates, PathBuf)>,
    pub complete: Vec<String>,
    pub complete_at: usize,
    pub cols: u16,
    pub rows: u16,
    pub temp_items: Vec<PathBuf>,
    pub booted: Instant,
}

impl App {
    pub fn boot() -> Self {
        let config = Config::load();
        let cwd = platform::env::current_dir();
        let home = platform::env::home();
        let left_path = config.left_path.clone().unwrap_or(cwd);
        let right_path = config.right_path.clone().unwrap_or(home);
        Self::from_config(config, left_path, right_path)
    }

    /// Panels rooted at the given directories, ignoring the saved setup. Used by tests.
    pub fn fresh(left: PathBuf, right: PathBuf) -> Self {
        Self::from_config(Config::default(), left, right)
    }

    fn from_config(config: Config, left_path: PathBuf, right_path: PathBuf) -> Self {
        let left_opt = list_opt(&config, true);
        let right_opt = list_opt(&config, false);
        Self {
            split: config.split.clamp(15, 85),
            left: Side::open(left_path, left_opt, config.left_mode),
            right: Side::open(right_path, right_opt, config.right_mode),
            active: SideId::Left,
            gap: 0,
            cmdline: CmdLine::new(),
            modal: Vec::new(),
            screens: Vec::new(),
            job: None,
            shell: None,
            fast: String::new(),
            group: KeyGroup::Main,
            quit: false,
            last_menu: None,
            pending_description: None,
            pending_job_descriptions: None,
            complete: Vec::new(),
            complete_at: 0,
            cols: 80,
            rows: 25,
            temp_items: Vec::new(),
            config,
            booted: Instant::now(),
        }
    }

    pub fn side(&self, id: SideId) -> &Side {
        match id {
            SideId::Left => &self.left,
            SideId::Right => &self.right,
        }
    }
    pub fn side_mut(&mut self, id: SideId) -> &mut Side {
        match id {
            SideId::Left => &mut self.left,
            SideId::Right => &mut self.right,
        }
    }
    pub fn set_panel_provider(
        &mut self,
        side: SideId,
        provider: std::sync::Arc<dyn filelist::provider::PanelProvider>,
    ) {
        let panel = self.side_mut(side);
        panel.files.set_provider(provider);
        panel.view = PanelView::Files;
    }

    pub fn active_side(&self) -> &Side {
        self.side(self.active)
    }
    pub fn active_side_mut(&mut self) -> &mut Side {
        let id = self.active;
        self.side_mut(id)
    }
    pub fn passive_side_mut(&mut self) -> &mut Side {
        let id = self.active.other();
        self.side_mut(id)
    }

    pub fn sync_config_from_panels(&mut self) {
        let left = self.left.files.startup_panel();
        let right = self.right.files.startup_panel();
        self.config.left_path = fs_dir(left);
        self.config.right_path = fs_dir(right);
        self.config.left_mode = left.mode;
        self.config.right_mode = right.mode;
        self.config.left_sort = left.opt.sort;
        self.config.right_sort = right.opt.sort;
        self.config.left_reverse = left.opt.reverse;
        self.config.right_reverse = right.opt.reverse;
        self.config.left_hidden = left.opt.show_hidden;
        self.config.right_hidden = right.opt.show_hidden;
        self.config.panel.show_hidden = self.config.left_hidden;
        self.config.split = self.split;
        self.config.dirs_first = left.opt.dirs_first;
        self.config.select_on_top = left.opt.selected_first;
        self.config.sort_groups = left.opt.group_sort;
        self.config.left_sort_flags = (left.opt.dirs_first, left.opt.selected_first, left.opt.group_sort);
        self.config.right_sort_flags = (right.opt.dirs_first, right.opt.selected_first, right.opt.group_sort);
    }

    pub fn save(&mut self) -> Result<(), String> {
        self.sync_config_from_panels();
        self.config.save()
    }

    pub fn refresh_both(&mut self) {
        self.left.files.reload(None);
        self.right.files.reload(None);
    }

    pub fn push_folder_history(&mut self, path: PathBuf) {
        Config::push_path(&mut self.config.history_folder, path, 64);
    }

    /// Enter the current row: directory, archive, parent, or a signal that the caller should run the file.
    pub fn activate_current(&mut self) -> Activate {
        let side_id = self.active;
        let select_folders = self.config.select_folders;
        let _ = select_folders;
        let place = self.side(side_id).files.place.clone();
        let entry = self.side(side_id).files.current().cloned();
        let Some(entry) = entry else {
            return Activate::None;
        };
        if entry.is_up {
            self.go_parent();
            return Activate::Navigated;
        }
        match place {
            Place::Dir(dir) => {
                if entry.info.is_dir {
                    let next = if entry.info.is_symlink {
                        platform::path::parse_user(
                            &dir,
                            entry
                                .info
                                .link_target
                                .as_deref()
                                .unwrap_or(&entry.info.name),
                        )
                    } else {
                        dir.join(&entry.info.name)
                    };
                    self.enter_dir(next);
                    Activate::Navigated
                } else if archive::kind_of(&entry.info.path).is_some()
                    && !fs::is_executable(&entry.info)
                {
                    let name = entry.info.name.clone();
                    let path = entry.info.path.clone();
                    let side = self.active_side_mut();
                    let opt = side.files.opt.clone();
                    let mode = side.files.mode;
                    side.files = FileList::open(
                        Place::Archive {
                            path,
                            prefix: String::new(),
                        },
                        opt,
                        mode,
                    );
                    side.files.position_on(&name);
                    Activate::Navigated
                } else {
                    Activate::RunFile(entry)
                }
            }
            Place::Archive { path, prefix } => {
                if entry.info.is_dir {
                    let next = if prefix.is_empty() {
                        entry.info.name.clone()
                    } else {
                        format!("{}/{}", prefix.trim_matches('/'), entry.info.name)
                    };
                    let side = self.active_side_mut();
                    let opt = side.files.opt.clone();
                    let mode = side.files.mode;
                    side.files = FileList::open(Place::Archive { path, prefix: next }, opt, mode);
                    Activate::Navigated
                } else {
                    Activate::RunFile(entry)
                }
            }
            Place::Provider(_) => Activate::None,
            Place::Temp { .. } => {
                if entry.info.is_dir && fs::exists(&entry.info.path) {
                    self.enter_dir(entry.info.path.clone());
                    Activate::Navigated
                } else {
                    Activate::RunFile(entry)
                }
            }
        }
    }

    pub fn enter_dir(&mut self, path: PathBuf) {
        let path = if fs::is_dir(&path) { path } else { return };
        self.push_folder_history(path.clone());
        let side = self.active_side_mut();
        let opt = side.files.opt.clone();
        let mode = side.files.mode;
        side.files = FileList::open(Place::Dir(path.clone()), opt, mode);
        side.view = PanelView::Files;
        side.tree = TreePanel::from_root(&path);
        let _ = platform::env::set_current_dir(&path);
    }

    pub fn go_parent(&mut self) {
        let place = self.active_side().files.place.clone();
        match place {
            Place::Dir(path) => {
                if let Some(parent) = platform::path::parent(&path) {
                    let name = path
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default();
                    self.enter_dir(parent);
                    self.active_side_mut().files.position_on(&name);
                }
            }
            Place::Archive { path, prefix } => {
                if prefix.is_empty() {
                    let name = path
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default();
                    if let Some(parent) = path.parent() {
                        self.enter_dir(parent.to_path_buf());
                        self.active_side_mut().files.position_on(&name);
                    }
                } else {
                    let trimmed = prefix.trim_matches('/');
                    let parent_prefix = match trimmed.rfind('/') {
                        Some(i) => trimmed[..i].to_string(),
                        None => String::new(),
                    };
                    let leaf = trimmed.rsplit('/').next().unwrap_or("").to_string();
                    let side = self.active_side_mut();
                    let opt = side.files.opt.clone();
                    let mode = side.files.mode;
                    side.files = FileList::open(
                        Place::Archive {
                            path,
                            prefix: parent_prefix,
                        },
                        opt,
                        mode,
                    );
                    side.files.position_on(&leaf);
                }
            }
            Place::Provider(_) => self.active_side_mut().files.leave_provider(),
            Place::Temp { .. } => {
                self.restore_dir_from_history();
            }
        }
    }

    pub fn go_root(&mut self) {
        if let Some(dir) = fs_dir(&self.active_side().files) {
            let root = platform::path::root_of(&dir);
            self.enter_dir(root);
        }
    }

    fn restore_dir_from_history(&mut self) {
        if let Some(path) = self.config.history_folder.first().cloned() {
            self.enter_dir(path);
        }
    }

    pub fn set_sort(&mut self, sort: SortBy) {
        let allow = self.config.panel.reverse_sort;
        let side = self.active_side_mut();
        side.files.opt.allow_reverse_sort = allow;
        side.files.set_sort_mode(sort, false);
    }

    pub fn apply_shared_flags(&mut self) {
        let desc = self.config.read_descriptions;
        let diz = self.config.diz.clone();
        for side in [&mut self.left, &mut self.right] {
            side.files.opt.read_descriptions = desc;
            side.files.opt.diz = diz.clone();
            side.files.reload(None);
        }
    }

    pub fn work_dir(&self) -> PathBuf {
        fs_dir(&self.active_side().files)
            .or_else(|| fs_dir(&self.side(self.active.other()).files))
            .unwrap_or_else(platform::env::current_dir)
    }

    pub fn other_dir(&self) -> PathBuf {
        fs_dir(&self.side(self.active.other()).files).unwrap_or_else(|| self.work_dir())
    }

    pub fn remember_view(&mut self, path: &Path) {
        Config::push_path(&mut self.config.history_view, path.to_path_buf(), 64);
    }
}

pub fn fs_dir(list: &FileList) -> Option<PathBuf> {
    match &list.place {
        Place::Dir(p) => Some(p.clone()),
        Place::Archive { path, .. } => path.parent().map(|p| p.to_path_buf()),
        Place::Temp { .. } | Place::Provider(_) => None,
    }
}

pub fn list_opt(config: &Config, left: bool) -> ListOpt {
    ListOpt {
        sort: if left {
            config.left_sort
        } else {
            config.right_sort
        },
        reverse: if left {
            config.left_reverse
        } else {
            config.right_reverse
        },
        dirs_first: if left { config.left_sort_flags.0 } else { config.right_sort_flags.0 },
        selected_first: if left { config.left_sort_flags.1 } else { config.right_sort_flags.1 },
        group_sort: if left { config.left_sort_flags.2 } else { config.right_sort_flags.2 },
        sort_layers: config.sort_layers.clone(),
        allow_reverse_sort: config.panel.reverse_sort,
        sort_group_rules: config.sort_group_rules.clone(),
        sort_folder_ext: config.panel.sort_folder_ext,
        show_hidden: if left {
            config.left_hidden
        } else {
            config.right_hidden
        },
        treat_dot_files_as_hidden: config.panel.treat_dot_files_as_hidden,
        show_dots_in_root: config.panel.show_dots_in_root,
        short_names: false,
        filter_area: if left { crate::filefilterparams::FilterArea::PanelLeft } else { crate::filefilterparams::FilterArea::PanelRight },
        filters: config.panel_filters.clone(),
        read_descriptions: config.read_descriptions,
        panel_modes: config.panel_modes.clone(),
        diz: config.diz.clone(),
    }
}

pub enum Activate {
    None,
    Navigated,
    RunFile(filelist::Entry),
}

pub fn topic_for_screen(screens: &[Screen]) -> Topic {
    match screens.last() {
        Some(Screen::Viewer(_)) => Topic::Viewer,
        Some(Screen::Editor(_)) => Topic::Editor,
        Some(Screen::Find(_)) => Topic::Find,
        Some(Screen::Help(_)) => Topic::Main,
        None => Topic::Main,
    }
}
