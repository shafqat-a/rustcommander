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

#[derive(Clone, Debug, Default)]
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
    pub auxiliary: crate::auxpanel::PanelContent,
    pub visible_before_hide: bool,
    pub tree: TreePanel,
    pub procs: ProcList,
}

impl Side {
    pub(crate) fn change_view(&mut self, view: PanelView) {
        if self.view == view {
            return;
        }
        match self.view {
            PanelView::Tree => self.tree = TreePanel::default(),
            PanelView::Info | PanelView::Quick => self.auxiliary = Default::default(),
            PanelView::Procs => self.procs = Default::default(),
            PanelView::Files => {
                if matches!(&self.files.place,Place::Provider(p) if p.veto_close()) { return; }
            }
        }
        self.view = view;
    }

    pub(crate) fn restore_files(&mut self) {
        if self.view != PanelView::Files {
            self.change_view(PanelView::Files);
            self.files.reload(None);
            self.visible = true;
        }
    }

    fn displayed_directory(&self) -> Option<PathBuf> {
        if self.view == PanelView::Tree {
            self.tree.current().map(|row| row.path.clone())
        } else {
            fs_dir(&self.files)
        }
    }

    pub fn open(path: PathBuf, opt: ListOpt, mode: u8) -> Self {
        let tree = TreePanel::default();
        Self {
            files: FileList::open(Place::Dir(path), opt, mode),
            view: PanelView::Files,
            visible: true,
            auxiliary: Default::default(),
            visible_before_hide: false,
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

pub use crate::cmdline::CmdLine;

#[derive(Clone, Debug)]
pub struct ShellCmd {
    program: Option<PathBuf>,
    pub(crate) batch: Vec<(std::ops::Range<usize>, Option<(SideId, crate::filelist::SelectionItem)>)>,
    pub(crate) lists: Vec<std::sync::Arc<crate::platform::command_list::CommandList>>,
    pub line: String,
    pub cwd: PathBuf,
}

impl ShellCmd {
    pub(crate) fn new(line: String, cwd: PathBuf) -> Self {
        Self {
            line,
            cwd,
            program: None,
            batch: Vec::new(),
            lists: Vec::new(),
        }
    }

    pub(crate) fn program(path: PathBuf, cwd: PathBuf) -> Self {
        let mut command = Self::new(path.display().to_string(), cwd);
        command.program = Some(path);
        command
    }

    pub fn execute(&self, app: &mut App) -> std::io::Result<i32> {
        let stack_top = app.directory_stack.last().cloned();
        if let Some(path) = &self.program {
            return crate::platform::process::run_program_with_stack(
                path,
                &self.cwd,
                stack_top.as_deref(),
            );
        }
        let run = |line: &str| {
            crate::platform::process::run_with_directory_stack(
                line,
                &self.cwd,
                stack_top.as_deref(),
            )
        };
        if self.batch.is_empty() {
            return run(&self.line);
        }
        let mut status = 0;
        for (range, mark) in &self.batch {
            status = run(&self.line[range.clone()])?;
            if status == 130 {
                break;
            }
            if let Some((side, item)) = mark {
                app.side_mut(*side).files.clear_completed_item(*item);
            }
        }
        Ok(status)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct CurrentTransferSource {
    pub entry: crate::filelist::Entry,
    pub identity: crate::platform::fs_move::Source,
    pub side: SideId,
}

/// Far's History::AddToHistory bit positions.
#[derive(Clone, Copy)]
pub(crate) enum HistoryKind {
    Command = 0,
    Folder = 1,
    View = 2,
    Dialog = 3,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MacroInput {
    pub history_mask: u8,
    pub skip_plugin_keys: bool,
}

#[derive(Clone, Debug)]
pub struct App {
    pub(crate) macro_input: MacroInput,
    #[cfg(target_os = "linux")]
    pub(crate) macro_recording: Option<crate::platform::native_macro::recording::Recording>,
    #[cfg(target_os = "linux")]
    pub(crate) native_plugins: Vec<std::rc::Rc<crate::platform::native_plugin::NativePlugin>>,
    #[cfg(target_os="linux")]
    pub(crate) archive_probes:Option<std::rc::Rc<crate::platform::native_analysis::Probes>>,
    pub config: Config,
    /// An embedded host can supply its volume boundaries instead of the system mount table.
    pub tree_mount_roots: Option<Vec<PathBuf>>,
    /// Optional profile cache directory for embedded hosts.
    pub tree_cache_dir: Option<PathBuf>,
    pub(crate) tree_writes: crate::tree::Writes,
    pub left: Side,
    pub right: Side,
    pub active: SideId,
    pub cmdline: CmdLine,
    pub directory_stack: Vec<PathBuf>,
    pub modal: Vec<Modal>,
    pub screens: crate::manager::ScreenManager,
    pub job: Option<crate::jobs::Job>,
    pub(crate) info_view_wrap: Option<bool>,
    pub(crate) quick_view_wrap: Option<bool>,
    pub(crate) current_transfer: Option<CurrentTransferSource>,
    pub(crate) pending_delete: Option<(Vec<crate::filelist::Entry>, crate::jobs::DeleteJob)>,
    pub(crate) pending_tree_target: Option<crate::tree::OperationTarget>,
    pub shell: Option<ShellCmd>,
    pub(crate) last_find: Option<crate::findfile::FindQuery>,
    pub(crate) last_apply_command: String,
    video_maximized:bool,
    video_request:Option<bool>,
    pub fast: String,
    pub(crate) grabber:Option<crate::grabber::Grabber>,
    pub group: KeyGroup,
    pub(crate) pressed_message: Option<(String, usize)>,
    pub(crate) file_scroll: Option<crate::input::file_scroll::Capture>,
    pub(crate) file_mouse_mark: Option<(SideId, bool)>,
    pub(crate) pressed_keybar: Option<(crate::keys::MouseButton, crate::keys::Key)>,
    pub quit: bool,
    pub last_menu: Option<String>,
    pub(crate) pending_links: Option<crate::links::Pending>,
    pub(crate) pending_editor_path: Option<(PathBuf, Option<crate::encoding::Encoding>)>,
    pub(crate) pending_mkdir: Option<crate::mkdir::Pending>,
    #[cfg(target_os = "linux")]
    pub(crate) pending_attributes: Option<crate::file_attributes::Pending>,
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
        let app = Self::from_config(config, left_path, right_path);
        #[cfg(target_os = "linux")]
        let app = {
            let mut app = app;
            app.native_plugins = platform::plugin_discovery::discover(app.config.plugins_manager.scan_symlinks);
            platform::native_macro::load(&app);
            app
        };
        app
    }

    /// Panels rooted at the given directories, ignoring the saved setup. Used by tests.
    pub fn fresh(left: PathBuf, right: PathBuf) -> Self {
        Self::from_config(Config::default(), left, right)
    }

    fn from_config(config: Config, left_path: PathBuf, right_path: PathBuf) -> Self {
        let left_opt = list_opt(&config, true);
        let right_opt = list_opt(&config, false);
        Self {
            macro_input: MacroInput::default(),
            #[cfg(target_os = "linux")]
            macro_recording: None,
            #[cfg(target_os = "linux")]
            native_plugins: Vec::new(),
            #[cfg(target_os="linux")]
            archive_probes:None,
            tree_mount_roots: None,
            tree_cache_dir: None,
            tree_writes: Default::default(),
            left: Side::open(left_path, left_opt, config.left_mode),
            right: Side::open(right_path, right_opt, config.right_mode),
            active: SideId::Left,
            cmdline: CmdLine::new(),
            directory_stack: Vec::new(),
            modal: Vec::new(),
            screens: Default::default(),
            job: None,
            info_view_wrap: None,
            quick_view_wrap: None,
            current_transfer: None,
            pending_tree_target: None,
            pending_delete: None,
            shell: None,
            last_find: None,
            last_apply_command: String::new(),
            video_maximized:false,
            video_request:None,
            fast: String::new(),
            grabber:None,
            group: KeyGroup::Main,
            file_mouse_mark: None,
            file_scroll: None,
            pressed_keybar: None,
            pressed_message: None,
            quit: false,
            last_menu: None,
            #[cfg(target_os = "linux")]
            pending_attributes: None,
            pending_description: None,
            pending_links: None,
            pending_editor_path: None,
            pending_mkdir: None,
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
        panel.change_view(PanelView::Files);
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

    pub fn focus_other_panel(&mut self) {
        let other = self.active.other();
        if self.side(other).visible {
            self.active = other;
            self.fast.clear();
        }
    }

    pub fn toggle_panel(&mut self, id: SideId) {
        self.side_mut(id).visible = !self.side(id).visible;
        if self.side(id).visible && !self.side(id.other()).visible {
            self.active = id;
        } else if !self.side(id).visible && self.side(id.other()).visible {
            self.active = id.other();
        }
    }

    pub fn toggle_panels(&mut self) {
        if self.left.visible || self.right.visible {
            for side in [&mut self.left, &mut self.right] {
                side.visible_before_hide = side.visible;
                side.visible = false;
            }
        } else {
            let show_both = !self.left.visible_before_hide && !self.right.visible_before_hide;
            for side in [&mut self.left, &mut self.right] {
                side.visible = show_both || side.visible_before_hide;
            }
            if !self.active_side().visible {
                self.focus_other_panel();
            }
        }
    }

    pub fn width_decrement(&self, cols: u16) -> i32 {
        let center = i32::from(cols.div_ceil(2));
        let decrement = self.config.width_decrement.unwrap_or_else(|| {
            // Older setup documents store the divider as a percentage.
            let percent = i32::from(self.config.split.clamp(15, 85));
            center - (i32::from(cols) * percent + 50) / 100
        });
        Self::clamp_width(cols, decrement)
    }

    fn clamp_width(cols: u16, decrement: i32) -> i32 {
        let limit = i32::from((cols.saturating_sub(1) / 2).saturating_sub(10));
        decrement.clamp(-limit, limit)
    }

    pub fn resize_width(&mut self, delta: i32) {
        let width = Self::clamp_width(self.cols, self.width_decrement(self.cols) + delta);
        self.config.width_decrement = Some(width);
    }

    pub fn resize_height(&mut self, shrink: bool, active_only: bool) {
        let max = self.rows.saturating_sub(8);
        for id in [SideId::Left, SideId::Right] {
            if !active_only || self.active == id {
                let h = &mut self.config.height_decrements[id as usize];
                *h = if shrink { h.saturating_add(1).min(max) } else { h.saturating_sub(1) };
            }
        }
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
        self.config.dirs_first = left.opt.dirs_first;
        self.config.select_on_top = left.opt.selected_first;
        self.config.sort_groups = left.opt.group_sort;
        self.config.left_sort_flags = (left.opt.dirs_first, left.opt.selected_first, left.opt.group_sort);
        self.config.right_sort_flags = (right.opt.dirs_first, right.opt.selected_first, right.opt.group_sort);
    }

    pub fn save(&mut self) -> Result<(), String> {
        #[cfg(target_os="linux")]
        platform::native_macro::save(self);
        self.sync_config_from_panels();
        self.config.save()
    }

    pub fn refresh_both(&mut self) {
        self.left.files.reload(None);
        self.right.files.reload(None);
    }

    pub(crate) fn history_allowed(&self, kind: HistoryKind) -> bool {
        self.macro_input.history_mask & (1 << kind as u8) == 0
    }
    pub(crate) fn plugin_keys_allowed(&self) -> bool {
        #[cfg(target_os="linux")]
        if self.macro_recording.as_ref().is_some_and(|r| r.skips_plugin_keys()) {
            return false;
        }
        !self.macro_input.skip_plugin_keys
    }
    pub fn push_folder_history(&mut self, path: PathBuf) {
        if !self.history_allowed(HistoryKind::Folder) {
            return;
        }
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
                #[cfg(target_os="linux")]
                if !entry.info.is_dir && !fs::is_executable(&entry.info) &&
                    crate::plugin_menu::analyse_file(self,&entry.info.path) {return Activate::Navigated;}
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
            Place::Provider(p) => {
                #[cfg(target_os="linux")]
                if !entry.info.is_dir && crate::plugin_menu::analyse_archive_member(self, &entry) {
                    return Activate::Navigated;
                }
                if entry.info.is_dir && p.set_directory(&entry.info.name,entry.provider.as_ref().map(|data|data.key)) {
                    self.active_side_mut().files.reload(None);
                    Activate::Navigated
                } else { Activate::None }
            }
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

    /// Position the panels behind an open document, retaining marks on an already open directory.
    pub(crate) fn go_to_file(&mut self, path: &std::path::Path) {
        let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else { return };
        if dir.as_os_str().is_empty() || !fs::is_directory(dir) { return; }
        let shows_dir = |panel: &Side| matches!(&panel.files.place, Place::Dir(p) if p == dir)
            && panel.view == PanelView::Files;
        if !shows_dir(self.active_side()) {
            if shows_dir(self.side(self.active.other())) && self.side(self.active.other()).visible {
                self.focus_other_panel();
            } else {
                self.enter_dir(dir.to_owned());
            }
        }
        let files = &mut self.active_side_mut().files;
        let position = |files: &FileList| files.view.iter().position(|&index|
            !files.entries[index].is_up && files.entries[index].info.path.file_name() == Some(name));
        if let Some(row) = position(files) {
            files.cursor = row;
        } else {
            // A newly saved document may have appeared since this panel was read.
            files.reload(None);
            if let Some(row) = position(files) { files.cursor = row; }
        }
        crate::input::ensure_active_file_visible(self);
    }

    pub fn enter_dir(&mut self, path: PathBuf) {
        self.change_dir(path, true);
    }

    pub(crate) fn change_dir(&mut self, path: PathBuf, remember: bool) {
        if self.active_side().view == PanelView::Tree {
            if crate::tree::set_cur_dir(self, self.active, &path) && remember {
                self.push_folder_history(path);
            }
            return;
        }
        if !fs::is_dir(&path) { return; }
        if remember { self.push_folder_history(path.clone()); }
        let side = self.active_side_mut();
        let opt = side.files.opt.clone();
        let mode = side.files.mode;
        side.files = FileList::open(Place::Dir(path.clone()), opt, mode);
        side.change_view(PanelView::Files);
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
            Place::Provider(p) => {
                if p.has_parent_directory() {
                    if p.set_directory("..",None) { self.active_side_mut().files.reload(None); }
                } else if !p.veto_close() { self.active_side_mut().files.leave_provider(); }
            }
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
        self.set_panel_sort(self.active, sort);
    }

    pub fn set_panel_sort(&mut self, id: SideId, sort: SortBy) {
        let allow = self.config.panel.reverse_sort;
        let side = self.side_mut(id);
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

    pub(crate) fn command_directory(&self) -> PathBuf {
        if self.active_side().view == PanelView::Tree {
            if let Some(path) = &self.active_side().tree.command_dir_override {
                return path.clone();
            }
        }
        self.work_dir()
    }

    pub(crate) fn toggle_video(&mut self) {
        self.video_maximized=!self.video_maximized;
        self.video_request=Some(self.video_maximized);
    }
    pub fn take_video_request(&mut self)->Option<bool>{self.video_request.take()}

    pub fn terminal_title(&self) -> String {
        let side = self.active_side();
        if self.screens.last().is_none() && side.view == PanelView::Quick {
            let name = side.auxiliary.screen_name();
            let title = crate::lang::msg("MQuickViewTitle");
            return if name.is_empty() { format!("{{{title}}}") } else { format!("{{{name} - {title}}}") };
        }
        format!("rustcommander - {}", platform::path::display(&self.work_dir()))
    }

    pub fn work_dir(&self) -> PathBuf {
        self.active_side().displayed_directory()
            .or_else(|| self.side(self.active.other()).displayed_directory())
            .unwrap_or_else(platform::env::current_dir)
    }

    pub fn other_dir(&self) -> PathBuf {
        self.side(self.active.other()).displayed_directory().unwrap_or_else(|| self.work_dir())
    }

    pub fn remember_view(&mut self, path: &Path) {
        if !self.history_allowed(HistoryKind::View) {
            return;
        }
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
        text_order: config.system.text_order(),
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
        mask_groups: config.mask_groups.clone(),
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
    screen_topic(screens.last())
}

pub fn screen_topic(screen: Option<&Screen>) -> Topic {
    match screen {
        Some(Screen::Viewer(_)) => Topic::Viewer,
        Some(Screen::Editor(_)) => Topic::Editor,
        Some(Screen::Find(_)) => Topic::Find,
        Some(Screen::Help(_)) => Topic::Main,
        None => Topic::Main,
    }
}
