//! Saved setup. Values live in `far.db`. `config.json` is imported once.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::palette;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    pub left_path: Option<PathBuf>,
    pub right_path: Option<PathBuf>,
    pub left_mode: u8,
    pub right_mode: u8,
    pub left_sort: SortBy,
    pub right_sort: SortBy,
    pub left_reverse: bool,
    pub right_reverse: bool,
    #[serde(skip, default = "default_all_sort_layers")]
    pub sort_layers: Vec<Vec<SortLayer>>,
    #[serde(skip)]
    pub mask_groups: crate::filemasks::MaskGroups,
    #[serde(skip)]
    pub sort_group_rules: Vec<crate::filefilterparams::FileFilterParams>,
    #[serde(skip, default = "default_panel_sort_flags")]
    pub left_sort_flags: (bool, bool, bool),
    #[serde(skip, default = "default_panel_sort_flags")]
    pub right_sort_flags: (bool, bool, bool),
    pub left_hidden: bool,
    pub right_hidden: bool,
    pub split: u16,
    #[serde(default)]
    pub width_decrement: Option<i32>,
    #[serde(default)]
    pub height_decrements: [u16; 2],
    #[serde(default)]
    pub fullscreen_help: bool,
    #[serde(skip, default = "default_help_url_rule")]
    pub help_url_rule: i64,
    pub show_clock: bool,
    pub show_keybar: bool,
    pub use_mouse: bool,
    pub confirm_quit: bool,
    pub confirm_delete: bool,
    pub confirm_overwrite: bool,
    pub use_trash: bool,
    pub select_folders: bool,
    pub dirs_first: bool,
    pub select_on_top: bool,
    pub sort_groups: bool,
    pub quote_names: bool,
    pub tab_complete: bool,
    pub viewer_wrap: bool,
    pub editor_tab: usize,
    pub editor_backup: bool,
    pub read_descriptions: bool,
    pub color_scheme: String,
    /// Foreground and background from a stored `Panel.Text` row. Missing keeps the scheme.
    #[serde(skip)]
    pub panel_text: Option<(u8, u8)>,
    pub auto_save: bool,
    /// Far `System` and `System.Sort` rows. Not part of the scaffold JSON document.
    #[serde(skip)]
    pub system: SystemSettings,
    /// Far panel rows. Not part of the scaffold JSON document.
    #[serde(skip)]
    pub panel: PanelSettings,
    /// Far tree rows. Not part of the scaffold JSON document.
    #[serde(skip)]
    pub tree: TreeSettings,
    #[serde(skip)]
    pub(crate) find_file: crate::findfile::Preferences,
    /// Far interface rows. Not part of the scaffold JSON document.
    #[serde(skip)]
    pub interface: InterfaceSettings,
    /// Far `Language` rows. Not part of the scaffold JSON document.
    #[serde(skip)]
    pub language: LanguageSettings,
    #[serde(skip)]
    pub keybar_labels: crate::keys::keybar::CustomLabels,
    /// Far plugin manager rows. Not part of the scaffold JSON document.
    #[serde(skip)]
    pub plugins_manager: PluginsManagerSettings,
    /// Far `Dialog` rows. Not part of the scaffold JSON document.
    #[serde(skip)]
    pub dialog: DialogSettings,
    /// Far `VMenu` rows. Not part of the scaffold JSON document.
    #[serde(skip)]
    pub vmenu: VMenuSettings,
    /// Far `Cmdline` and `System.Executor` rows. Not part of the scaffold JSON document.
    #[serde(skip)]
    pub cmdline: CmdlineSettings,
    /// Far `Interface.Completion` rows. Not part of the scaffold JSON document.
    #[serde(skip)]
    pub autocomplete: AutoCompleteSettings,
    /// Far `Panel.Info` rows. Not part of the scaffold JSON document.
    #[serde(skip)]
    pub info_panel: InfoPanelSettings,
    /// Far `Confirmations` rows. Not part of the scaffold JSON document.
    #[serde(skip)]
    pub confirmations: ConfirmationSettings,
    /// Far `Descriptions` rows. Not part of the scaffold JSON document.
    #[serde(skip)]
    pub diz: DizSettings,
    /// Far `Viewer` rows. Not part of the scaffold JSON document.
    #[serde(skip)]
    pub viewer: ViewerSettings,
    /// Far `Editor` rows. Not part of the scaffold JSON document.
    /// `editor_backup` stays on this struct and is not `CreateBackups`.
    #[serde(skip)]
    pub editor: EditorSettings,
    /// Stored panel mode overrides loaded from far.db.
    #[serde(skip)]
    pub panel_modes: Vec<PanelMode>,
    #[serde(skip)]
    pub panel_filters: std::sync::Arc<crate::filefilter::PanelFilters>,
    pub highlights: Vec<HighlightRule>,
    /// Upper/lower sort groups, then last highlight groups. The GroupN editor
    /// only owns the preceding list; these rows retain their original store.
    #[serde(skip)]
    pub(crate) trailing_highlights: Vec<HighlightRule>,
    pub associations: Vec<Association>,
    pub user_menu: Vec<UserItem>,
    #[serde(default)]
    pub multi_make_dir: bool,
    #[serde(default)]
    pub multi_copy: bool,
    #[serde(skip)]
    pub(crate) pending_copy_history: Option<String>,
    #[serde(default)]
    pub new_folder_history: [String; 2],
    #[serde(skip)]
    pub(crate) new_folder_history_dirty: [bool; 2],
    #[serde(skip)]
    pub(crate) live_history_db: Option<PathBuf>,
    #[serde(default, skip_serializing)]
    pub history_cmd: Vec<String>,
    #[serde(skip)]
    inactive_command_history: Vec<String>,
    #[serde(skip)]
    pub(crate) command_metadata: Vec<crate::command_history::Record>,
    #[serde(skip)]
    inactive_command_metadata: Vec<crate::command_history::Record>,
    #[serde(skip, default = "crate::configdb::history_ticks")]
    history_started: i64,
    #[serde(skip)]
    own_command_times: std::collections::HashSet<i64>,
    pub history_folder: Vec<PathBuf>,
    pub history_view: Vec<PathBuf>,
    pub shortcuts: Vec<Option<PathBuf>>,
    pub plugin_temp: bool,
    pub plugin_proc: bool,
    pub plugin_hello: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortBy {
    Unsorted,
    Name,
    Ext,
    Write,
    Create,
    Access,
    Size,
    Description,
    Owner,
    Allocation,
    Links,
    Streams,
    StreamsSize,
    NameOnly,
    Change,
}

impl SortBy {
    pub fn title(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Ext => "Extension",
            Self::Write => "Write time",
            Self::Create => "Creation time",
            Self::Access => "Access time",
            Self::Size => "Size",
            Self::Unsorted => "Unsorted",
            Self::Description => "Description",
            Self::Owner => "Owner",
            Self::Allocation => "Allocated size",
            Self::Links => "Hard-link count",
            Self::Streams => "Stream count",
            Self::StreamsSize => "Streams size",
            Self::NameOnly => "Name only",
            Self::Change => "Change time",
        }
    }

    pub const ALL: [Self; 15] = [Self::Unsorted, Self::Name, Self::Ext, Self::Write, Self::Create, Self::Access, Self::Size, Self::Description, Self::Owner, Self::Allocation, Self::Links, Self::Streams, Self::StreamsSize, Self::NameOnly, Self::Change];

    pub fn default_descending(self) -> bool {
        matches!(self, Self::Write | Self::Create | Self::Access | Self::Size | Self::Allocation | Self::Links | Self::Streams | Self::StreamsSize | Self::Change)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortOrder { Keep, Ascend, Descend }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SortLayer { pub by: SortBy, pub order: SortOrder }

pub fn default_sort_layers(mode: SortBy) -> Vec<SortLayer> {
    use SortBy::*;
    use SortOrder::*;
    let first = SortLayer { by: mode, order: if mode.default_descending() { Descend } else { Ascend } };
    let mut result = vec![first];
    match mode {
        Ext => result.push(SortLayer { by: NameOnly, order: Ascend }),
        NameOnly => result.push(SortLayer { by: Ext, order: Ascend }),
        Unsorted | Name => {},
        _ => result.push(SortLayer { by: Name, order: Ascend }),
    }
    if mode != Unsorted { result.push(SortLayer { by: Unsorted, order: Ascend }); }
    result
}

fn default_all_sort_layers() -> Vec<Vec<SortLayer>> { SortBy::ALL.into_iter().map(default_sort_layers).collect() }
fn default_panel_sort_flags() -> (bool, bool, bool) { (true, false, false) }

/// One file-highlight rule. `fg` is the normal-color foreground.
/// Mark and continue-processing are not part of the JSON document.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HighlightRule {
    #[serde(skip)]
    pub title: String,
    pub mask: String,
    pub fg: u8,
    #[serde(skip)]
    pub mark: String,
    #[serde(skip)]
    pub continue_processing: bool,
    #[serde(skip)]
    pub colors: crate::filefilterparams::HighlightColors,
    #[serde(skip, default = "highlight_mask_enabled")]
    pub mask_used: bool,
    #[serde(skip)]
    pub attr_used: bool,
    #[serde(skip)]
    pub attr_set: u32,
    #[serde(skip)]
    pub attr_clear: u32,
    #[serde(skip)]
    pub size_used: bool,
    #[serde(skip)]
    pub size_above: String,
    #[serde(skip)]
    pub size_below: String,
    #[serde(skip)]
    pub date_used: bool,
    #[serde(skip)]
    pub date_type: crate::filefilterparams::DateType,
    #[serde(skip)]
    pub dates: crate::filefilterparams::FilterDates,
    #[serde(skip)]
    pub hard_links_used: bool,
    #[serde(skip)]
    pub hard_links_above: u32,
    #[serde(skip)]
    pub hard_links_below: u32,
    #[serde(skip, default = "highlight_legacy_fg")]
    pub(crate) legacy_fg: bool,
    #[serde(skip)]
    pub(crate) raw_colors: [Option<Vec<u8>>; 8],
    #[serde(skip)]
    pub(crate) loaded_colors: crate::filefilterparams::HighlightColors,
}

fn highlight_mask_enabled() -> bool { true }
fn highlight_legacy_fg() -> bool { true }

impl Default for HighlightRule {
    fn default() -> Self {
        Self { title: String::new(), mask: String::new(), fg: 0, mark: String::new(), continue_processing: false,
            colors: Default::default(), mask_used: true, attr_used: false, attr_set: 0,
            attr_clear: 0, size_used: false, size_above: String::new(), size_below: String::new(),
            date_used: false, date_type: crate::filefilterparams::DateType::Modified,
            dates: Default::default(), hard_links_used: false, hard_links_above: 0,
            hard_links_below: 0, legacy_fg: true, raw_colors: std::array::from_fn(|_| None),
            loaded_colors: Default::default() }
    }
}

impl HighlightRule {
    pub fn filter_params(&self) -> crate::filefilterparams::FileFilterParams {
        self.filter_params_with_groups(&crate::filemasks::MaskGroups::default())
    }
    pub(crate) fn filter_params_with_groups(&self, groups: &crate::filemasks::MaskGroups) -> crate::filefilterparams::FileFilterParams {
        let mut params = crate::filefilterparams::FileFilterParams::default();
        params.title = self.title.clone();
        params.mask = self.mask.clone();
        params.mask_used = self.mask_used;
        params.compile_mask(groups);
        params.set_size(self.size_used, &self.size_above, &self.size_below);
        params.set_date(self.date_used, self.date_type, self.dates);
        params.set_attr(self.attr_used, self.attr_set, self.attr_clear);
        params.set_hard_links(self.hard_links_used, self.hard_links_above, self.hard_links_below);
        params.continue_processing = self.continue_processing;
        params
    }

    fn from_filter(params: crate::filefilterparams::FileFilterParams) -> Self {
        Self { title: params.title, mask: params.mask, mask_used: params.mask_used, date_used: params.date_used,
            date_type: params.date_type, dates: params.dates, size_used: params.size_used,
            size_above: params.size_above, size_below: params.size_below,
            hard_links_used: params.hard_links_used, hard_links_above: params.hard_links_above,
            hard_links_below: params.hard_links_below, attr_used: params.attr_used,
            attr_set: params.attr_set, attr_clear: params.attr_clear, ..Self::default() }
    }
    /// Edits are mask, mark, and a decimal foreground. The check is `ContinueProcessing`.
    /// A foreground outside 0..=15 clamps. A short slice leaves the rest empty.
    pub(crate) fn from_form(texts: &[String], checks: &[bool]) -> Self {
        let text = |index: usize| texts.get(index).cloned().unwrap_or_default();
        let fg = text(2).trim().parse::<i64>().unwrap_or(0);
        let mut rule = Self {
            mask: text(0),
            mark: text(1),
            fg: clamp_color_index(fg),
            continue_processing: checks.first().copied().unwrap_or(false),
            ..Self::default()
        };
        rule.colors.states[0].file.foreground = Some(rule.fg as u32);
        rule.colors.mark = rule.mark.clone();
        rule.colors.inherit_mark = rule.mark.is_empty();
        rule
    }

    pub(crate) fn apply_form(&mut self, texts: &[String], checks: &[bool]) {
        let changed = Self::from_form(texts, checks);
        self.mask = changed.mask;
        if self.mark != changed.mark {
            self.mark = changed.mark;
            self.colors.mark = self.mark.clone();
            self.colors.inherit_mark = self.mark.is_empty();
        }
        if self.fg != changed.fg {
            self.fg = changed.fg;
            self.colors.states[0].file.foreground = Some(self.fg as u32);
            self.colors.states[0].file.flags |= 1;
        }
        self.continue_processing = changed.continue_processing;
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Association {
    #[serde(skip)]
    pub(crate) db_id: Option<i64>,
    pub mask: String,
    pub command: String,
    pub alternate_execute: String,
    pub view: String,
    pub alternate_view: String,
    pub edit: String,
    pub alternate_edit: String,
    pub description: String,
    pub disabled: [bool; 6],
}
impl Association {
    pub(crate) fn commands(&self) -> [&str; 6] {
        [&self.command, &self.alternate_execute, &self.view, &self.alternate_view, &self.edit, &self.alternate_edit]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UserItem {
    pub label: String,
    pub command: String,
}

/// Far `NKeySystem` (`System`).
pub(crate) const SYSTEM_KEY: &str = "System";
/// Far `NKeySystemSort` (`System.Sort`).
pub(crate) const SYSTEM_SORT_KEY: &str = "System.Sort";
/// Far `NKeyPanel` (`Panel`).
pub(crate) const PANEL_KEY: &str = "Panel";
/// Far `NKeyPanelLayout` (`Panel.Layout`).
pub(crate) const PANEL_LAYOUT_KEY: &str = "Panel.Layout";
/// Far `NKeyInterface` (`Interface`).
pub(crate) const INTERFACE_KEY: &str = "Interface";
/// Far `NKeyScreen` (`Screen`).
pub(crate) const SCREEN_KEY: &str = "Screen";
/// Far `NKeyPanelTree` (`Panel.Tree`).
pub(crate) const PANEL_TREE_KEY: &str = "Panel.Tree";
/// Far `NKeyLanguage` (`Language`).
pub(crate) const LANGUAGE_KEY: &str = "Language";
/// Far `NKeyPluginConfirmations` (`PluginConfirmations`).
pub(crate) const PLUGIN_CONFIRMATIONS_KEY: &str = "PluginConfirmations";
/// Far `NKeyConfirmations` (`Confirmations`).
pub(crate) const CONFIRMATIONS_KEY: &str = "Confirmations";
/// Far `NKeyDialog` (`Dialog`).
pub(crate) const DIALOG_KEY: &str = "Dialog";
/// A checked dialog mouse box. Far stores `0xFFFF`, not `1`.
pub(crate) const DIALOG_MOUSE_ON: i64 = 0xFFFF;
/// Far `NKeyVMenu` (`VMenu`).
pub(crate) const VMENU_KEY: &str = "VMenu";
/// Far `VMENUCLICK_IGNORE`.
pub(crate) const VMENU_CLICK_IGNORE: i64 = 0;
/// Far `VMENUCLICK_CANCEL`.
pub(crate) const VMENU_CLICK_CANCEL: i64 = 1;
/// Far `VMENUCLICK_APPLY`.
pub(crate) const VMENU_CLICK_APPLY: i64 = 2;
/// Far `NKeyCmdline` (`Cmdline`).
pub(crate) const CMDLINE_KEY: &str = "Cmdline";
/// Far `NKeySystemExecutor` (`System.Executor`).
pub(crate) const SYSTEM_EXECUTOR_KEY: &str = "System.Executor";
/// Far `NKeyInterfaceCompletion` (`Interface.Completion`).
pub(crate) const INTERFACE_COMPLETION_KEY: &str = "Interface.Completion";
/// Far `NKeyPanelInfo` (`Panel.Info`).
pub(crate) const PANEL_INFO_KEY: &str = "Panel.Info";
/// Far `NKeyDescriptions` (`Descriptions`).
pub(crate) const DESCRIPTIONS_KEY: &str = "Descriptions";
/// Far `NKeyViewer` (`Viewer`).
pub(crate) const VIEWER_KEY: &str = "Viewer";
/// Far `NKeyEditor` (`Editor`).
pub(crate) const EDITOR_KEY: &str = "Editor";
/// Options → Code pages, in menu order. `65001` is shown as UTF-8.
/// Linux ANSI is also UTF-8, so it is not a second row. OEM is not listed.
pub(crate) const CODE_PAGES: &[(i64, &str)] = &[
    (65001, "UTF-8"),
    (437, "437"),
    (850, "850"),
    (866, "866"),
    (1251, "1251"),
    (1252, "1252"),
    (20866, "20866"),
];

fn code_page_listed(page: i64) -> bool {
    CODE_PAGES.iter().any(|(id, _)| *id == page)
}

/// Far `EXPAND_NOTABS`. First `ExpandTabs` combo item. Not index 0 of a renumbered list.
pub(crate) const EXPAND_NOTABS: i64 = 0;
/// Far `EXPAND_NEWTABS`. Second combo item. The stored value is 2, not 1.
pub(crate) const EXPAND_NEWTABS: i64 = 2;
/// Far `EXPAND_ALLTABS`. Third combo item. The stored value is 1, not 2.
pub(crate) const EXPAND_ALLTABS: i64 = 1;
/// `ReadOnlyLock` bit 0. Dialog check `MEditLockROFileModification`.
pub(crate) const READ_ONLY_LOCK_MODIFY: i64 = 1;
/// `ReadOnlyLock` bit 1. Dialog check `MEditWarningBeforeOpenROFile`.
pub(crate) const READ_ONLY_LOCK_WARN: i64 = 2;
/// Far default `ListNames`.
pub(crate) const DEFAULT_LIST_NAMES: &str = "Descript.ion,Files.bbs";
/// Far default `System` / `FolderInfo`. The C++ field is `strFolderInfoFiles`.
pub(crate) const DEFAULT_FOLDER_INFO_FILES: &str =
    "DirInfo,File_Id.diz,Descript.ion,ReadMe.*,Read.Me";
/// Far `DIZ_NOT_UPDATE`.
pub(crate) const DIZ_NOT_UPDATE: i64 = 0;
/// Far `DIZ_UPDATE_IF_DISPLAYED`. The dialog default.
pub(crate) const DIZ_UPDATE_IF_DISPLAYED: i64 = 1;
/// Far `DIZ_UPDATE_ALWAYS`.
pub(crate) const DIZ_UPDATE_ALWAYS: i64 = 2;
/// Win32 `ComputerNamePhysicalNetBIOS`. Far's default computer-name format.
pub(crate) const COMPUTER_NAME_PHYSICAL_NETBIOS: i64 = 4;
/// Win32 `NameUnknown`. Far's default user-name format.
pub(crate) const USER_NAME_UNKNOWN: i64 = 0;
/// Stored name when `Language` / `Main` or `Help` is missing.
pub(crate) const DEFAULT_LANGUAGE: &str = "English";

/// Interface languages in `farlang.templ.m4` file order.
/// The stored name is the English identifier. The label is the native description.
pub(crate) const LANGUAGES: &[(&str, &str)] = &[
    ("Russian", "Русский"),
    ("English", "English"),
    ("Czech", "Čeština"),
    ("German", "Deutsch"),
    ("Hungarian", "Magyar"),
    ("Polish", "Polski"),
    ("Spanish", "Español"),
    ("Slovak", "Slovenčina"),
    ("Italian", "Italiano"),
    ("Ukrainian", "Українська"),
    ("Belarusian", "Беларуская"),
    ("Lithuanian", "Lietuvių"),
    ("Portuguese", "Português"),
];

/// `old/far/elevation.hpp`: modify is bit 0, read is bit 1, privileges is bit 31.
pub(crate) const ELEVATION_MODIFY: i64 = 1;
pub(crate) const ELEVATION_READ: i64 = 1 << 1;
pub(crate) const ELEVATION_USE_PRIVILEGES: i64 = 1_i64 << 31;

/// Rows behind Options → System settings. Bools are 0 or 1. Integers are SQLite integers.
#[derive(Clone, Debug)]
pub struct SystemSettings {
    pub delete_to_recycle_bin: bool,
    pub use_system_copy: bool,
    pub copy_opened: bool,
    pub scan_junction: bool,
    pub save_history: bool,
    pub(crate) isolate_command_history: bool,
    pub save_folders_history: bool,
    pub save_view_history: bool,
    pub use_registered_types: bool,
    pub update_environment: bool,
    pub elevation_mode: i64,
    pub auto_save_setup: bool,
    /// `System` / `FolderInfo`. Not `strFolderInfoFiles` or `FolderInfoFiles`.
    pub folder_info_files: String,
    pub collation: i64,
    pub digits_as_numbers: bool,
    pub case_sensitive: bool,
}

impl Default for SystemSettings {
    fn default() -> Self {
        Self {
            delete_to_recycle_bin: true,
            use_system_copy: true,
            copy_opened: true,
            scan_junction: true,
            save_history: true,
            isolate_command_history: false,
            save_folders_history: true,
            save_view_history: true,
            use_registered_types: true,
            update_environment: false,
            elevation_mode: -1,
            auto_save_setup: false,
            folder_info_files: DEFAULT_FOLDER_INFO_FILES.to_string(),
            collation: 2,
            digits_as_numbers: false,
            case_sensitive: false,
        }
    }
}

impl SystemSettings {
    pub(crate) fn text_order(&self) -> crate::platform::collation::TextOrder {
        crate::platform::collation::TextOrder::new(self.collation, self.digits_as_numbers, self.case_sensitive)
    }

    pub fn load(db: &crate::configdb::ConfigDb) -> Self {
        Self {
            delete_to_recycle_bin: db.get_bool(SYSTEM_KEY, "DeleteToRecycleBin", true),
            use_system_copy: db.get_bool(SYSTEM_KEY, "UseSystemCopy", true),
            copy_opened: db.get_bool(SYSTEM_KEY, "CopyOpened", true),
            scan_junction: db.get_bool(SYSTEM_KEY, "ScanJunction", true),
            save_history: db.get_bool(SYSTEM_KEY, "SaveHistory", true),
            isolate_command_history: db.get_i64(SYSTEM_KEY, "SaveHistory", 1) == 2,
            save_folders_history: db.get_bool(SYSTEM_KEY, "SaveFoldersHistory", true),
            save_view_history: db.get_bool(SYSTEM_KEY, "SaveViewHistory", true),
            use_registered_types: db.get_bool(SYSTEM_KEY, "UseRegisteredTypes", true),
            update_environment: db.get_bool(SYSTEM_KEY, "UpdateEnvironment", false),
            elevation_mode: db.get_i64(SYSTEM_KEY, "ElevationMode", -1),
            auto_save_setup: db.get_bool(SYSTEM_KEY, "AutoSaveSetup", false),
            folder_info_files: db
                .get_string(SYSTEM_KEY, "FolderInfo")
                .unwrap_or_else(|| DEFAULT_FOLDER_INFO_FILES.to_string()),
            collation: db.get_i64(SYSTEM_SORT_KEY, "Collation", 2),
            digits_as_numbers: db.get_bool(SYSTEM_SORT_KEY, "DigitsAsNumbers", false),
            case_sensitive: db.get_bool(SYSTEM_SORT_KEY, "CaseSensitive", false),
        }
    }

    pub fn save(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        self.save_dialog(db)?;
        db.set_string(SYSTEM_KEY, "FolderInfo", &self.folder_info_files)
    }

    pub(crate) fn save_dialog(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        db.set_bool(SYSTEM_KEY, "DeleteToRecycleBin", self.delete_to_recycle_bin)?;
        db.set_bool(SYSTEM_KEY, "UseSystemCopy", self.use_system_copy)?;
        db.set_bool(SYSTEM_KEY, "CopyOpened", self.copy_opened)?;
        db.set_bool(SYSTEM_KEY, "ScanJunction", self.scan_junction)?;
        db.set_i64(SYSTEM_KEY, "SaveHistory", if self.save_history && self.isolate_command_history { 2 } else { i64::from(self.save_history) })?;
        db.set_bool(SYSTEM_KEY, "SaveFoldersHistory", self.save_folders_history)?;
        db.set_bool(SYSTEM_KEY, "SaveViewHistory", self.save_view_history)?;
        db.set_bool(SYSTEM_KEY, "UseRegisteredTypes", self.use_registered_types)?;
        db.set_bool(SYSTEM_KEY, "UpdateEnvironment", self.update_environment)?;
        db.set_i64(SYSTEM_KEY, "ElevationMode", self.elevation_mode)?;
        db.set_bool(SYSTEM_KEY, "AutoSaveSetup", self.auto_save_setup)?;
        db.set_i64(SYSTEM_SORT_KEY, "Collation", self.collation)?;
        db.set_bool(SYSTEM_SORT_KEY, "DigitsAsNumbers", self.digits_as_numbers)?;
        db.set_bool(SYSTEM_SORT_KEY, "CaseSensitive", self.case_sensitive)?;
        Ok(())
    }

    /// `-1` is Far's untouched sentinel. A changed box stores only the three flag bits.
    pub(crate) fn elevation_after(
        previous: i64,
        modify: bool,
        read: bool,
        privileges: bool,
    ) -> i64 {
        let unchanged = modify == elevation_on(previous, ELEVATION_MODIFY)
            && read == elevation_on(previous, ELEVATION_READ)
            && privileges == elevation_on(previous, ELEVATION_USE_PRIVILEGES);
        if previous == -1 && unchanged {
            return -1;
        }
        let mut mode = 0i64;
        if modify {
            mode |= ELEVATION_MODIFY;
        }
        if read {
            mode |= ELEVATION_READ;
        }
        if privileges {
            mode |= ELEVATION_USE_PRIVILEGES;
        }
        mode
    }

    pub(crate) fn apply_dialog(&mut self, checks: &[bool], collation: usize) {
        let pick = |index: usize, current: bool| checks.get(index).copied().unwrap_or(current);
        self.delete_to_recycle_bin = pick(0, self.delete_to_recycle_bin);
        self.use_system_copy = pick(1, self.use_system_copy);
        self.copy_opened = pick(2, self.copy_opened);
        self.scan_junction = pick(3, self.scan_junction);
        self.save_history = pick(4, self.save_history);
        self.save_folders_history = pick(5, self.save_folders_history);
        self.save_view_history = pick(6, self.save_view_history);
        self.use_registered_types = pick(7, self.use_registered_types);
        self.update_environment = pick(8, self.update_environment);
        let modify = pick(9, elevation_on(self.elevation_mode, ELEVATION_MODIFY));
        let read = pick(10, elevation_on(self.elevation_mode, ELEVATION_READ));
        let privileges = pick(
            11,
            elevation_on(self.elevation_mode, ELEVATION_USE_PRIVILEGES),
        );
        self.elevation_mode = Self::elevation_after(self.elevation_mode, modify, read, privileges);
        self.collation = collation.min(2) as i64;
        self.digits_as_numbers = pick(12, self.digits_as_numbers);
        self.case_sensitive = pick(13, self.case_sensitive);
        self.auto_save_setup = pick(14, self.auto_save_setup);
    }

    /// The folder-info edit. An empty string is stored. No texts keeps the current value.
    pub(crate) fn apply_folder_info(&mut self, texts: &[String]) {
        if let Some(text) = texts.first() {
            self.folder_info_files = text.clone();
        }
    }
}

pub(crate) fn elevation_on(mode: i64, bit: i64) -> bool {
    mode & bit != 0
}

/// Rows behind Options → Panel settings.
/// Bools are 0 or 1. `AutoUpdateLimit` is an integer; 0 means off.
#[derive(Clone, Debug)]
pub struct PanelSettings {
    pub show_bytes: bool,
    pub show_hidden: bool,
    pub treat_dot_files_as_hidden: bool,
    pub highlight: bool,
    pub select_folders: bool,
    pub right_click_select: bool,
    pub sort_folder_ext: bool,
    pub reverse_sort: bool,
    pub auto_update_limit: i64,
    pub auto_update_remote_drive: bool,
    pub column_titles: bool,
    pub status_line: bool,
    pub detailed_junction: bool,
    pub total_info: bool,
    pub free_info: bool,
    pub scrollbar: bool,
    pub screens_number: bool,
    pub sort_mode: bool,
    pub show_dots_in_root: bool,
}

impl Default for PanelSettings {
    fn default() -> Self {
        Self {
            show_bytes: false,
            show_hidden: true,
            treat_dot_files_as_hidden: false,
            highlight: true,
            select_folders: false,
            right_click_select: false,
            sort_folder_ext: false,
            reverse_sort: true,
            auto_update_limit: 0,
            auto_update_remote_drive: true,
            column_titles: true,
            status_line: true,
            detailed_junction: false,
            total_info: true,
            free_info: false,
            scrollbar: false,
            screens_number: true,
            sort_mode: true,
            show_dots_in_root: false,
        }
    }
}

impl PanelSettings {
    pub fn load(db: &crate::configdb::ConfigDb) -> Self {
        Self {
            show_bytes: db.get_bool(PANEL_KEY, "ShowBytes", false),
            show_hidden: db.get_bool(PANEL_KEY, "ShowHidden", true),
            treat_dot_files_as_hidden: db.get_bool(PANEL_KEY, "TreatDotFilesAsHidden", false),
            highlight: db.get_bool(PANEL_KEY, "Highlight", true),
            select_folders: db.get_bool(PANEL_KEY, "SelectFolders", false),
            right_click_select: db.get_bool(PANEL_KEY, "RightClickSelect", false),
            sort_folder_ext: db.get_bool(PANEL_KEY, "SortFolderExt", false),
            reverse_sort: db.get_bool(PANEL_KEY, "ReverseSort", true),
            auto_update_limit: db.get_i64(PANEL_KEY, "AutoUpdateLimit", 0),
            auto_update_remote_drive: db.get_bool(SYSTEM_KEY, "AutoUpdateRemoteDrive", true),
            column_titles: db.get_bool(PANEL_LAYOUT_KEY, "ColumnTitles", true),
            status_line: db.get_bool(PANEL_LAYOUT_KEY, "StatusLine", true),
            detailed_junction: db.get_bool(PANEL_LAYOUT_KEY, "DetailedJunction", false),
            total_info: db.get_bool(PANEL_LAYOUT_KEY, "TotalInfo", true),
            free_info: db.get_bool(PANEL_LAYOUT_KEY, "FreeInfo", false),
            scrollbar: db.get_bool(PANEL_LAYOUT_KEY, "Scrollbar", false),
            screens_number: db.get_bool(PANEL_LAYOUT_KEY, "ScreensNumber", true),
            sort_mode: db.get_bool(PANEL_LAYOUT_KEY, "SortMode", true),
            show_dots_in_root: db.get_bool(INTERFACE_KEY, "ShowDotsInRoot", false),
        }
    }

    pub fn save(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        db.set_bool(PANEL_KEY, "ShowBytes", self.show_bytes)?;
        db.set_bool(PANEL_KEY, "ShowHidden", self.show_hidden)?;
        db.set_bool(PANEL_KEY, "TreatDotFilesAsHidden", self.treat_dot_files_as_hidden)?;
        db.set_bool(PANEL_KEY, "Highlight", self.highlight)?;
        db.set_bool(PANEL_KEY, "SelectFolders", self.select_folders)?;
        db.set_bool(PANEL_KEY, "RightClickSelect", self.right_click_select)?;
        db.set_bool(PANEL_KEY, "SortFolderExt", self.sort_folder_ext)?;
        db.set_bool(PANEL_KEY, "ReverseSort", self.reverse_sort)?;
        db.set_i64(PANEL_KEY, "AutoUpdateLimit", self.auto_update_limit)?;
        db.set_bool(
            SYSTEM_KEY,
            "AutoUpdateRemoteDrive",
            self.auto_update_remote_drive,
        )?;
        db.set_bool(PANEL_LAYOUT_KEY, "ColumnTitles", self.column_titles)?;
        db.set_bool(PANEL_LAYOUT_KEY, "StatusLine", self.status_line)?;
        db.set_bool(PANEL_LAYOUT_KEY, "DetailedJunction", self.detailed_junction)?;
        db.set_bool(PANEL_LAYOUT_KEY, "TotalInfo", self.total_info)?;
        db.set_bool(PANEL_LAYOUT_KEY, "FreeInfo", self.free_info)?;
        db.set_bool(PANEL_LAYOUT_KEY, "Scrollbar", self.scrollbar)?;
        db.set_bool(PANEL_LAYOUT_KEY, "ScreensNumber", self.screens_number)?;
        db.set_bool(PANEL_LAYOUT_KEY, "SortMode", self.sort_mode)?;
        db.set_bool(INTERFACE_KEY, "ShowDotsInRoot", self.show_dots_in_root)?;
        Ok(())
    }

    /// Checks follow `Form::checks`, which skips the limit caption. The edit is `texts[0]`.
    /// A clear limit checkbox stores 0 and ignores the edit.
    pub(crate) fn apply_form(&mut self, texts: &[String], checks: &[bool]) {
        let pick = |index: usize, current: bool| checks.get(index).copied().unwrap_or(current);
        self.show_hidden = pick(0, self.show_hidden);
        self.highlight = pick(1, self.highlight);
        self.select_folders = pick(2, self.select_folders);
        self.right_click_select = pick(3, self.right_click_select);
        self.sort_folder_ext = pick(4, self.sort_folder_ext);
        self.reverse_sort = pick(5, self.reverse_sort);
        if !pick(6, self.auto_update_limit != 0) {
            self.auto_update_limit = 0;
        } else {
            self.auto_update_limit = texts
                .first()
                .and_then(|text| text.trim().parse::<i64>().ok())
                .unwrap_or(0);
        }
        self.auto_update_remote_drive = pick(7, self.auto_update_remote_drive);
        self.column_titles = pick(8, self.column_titles);
        self.status_line = pick(9, self.status_line);
        self.detailed_junction = pick(10, self.detailed_junction);
        self.total_info = pick(11, self.total_info);
        self.free_info = pick(12, self.free_info);
        self.scrollbar = pick(13, self.scrollbar);
        self.screens_number = pick(14, self.screens_number);
        self.sort_mode = pick(15, self.sort_mode);
        self.show_dots_in_root = pick(16, self.show_dots_in_root);
    }
}

/// Rows behind Options → Tree settings.
/// `AutoChangeFolder` is 0 or 1. `MinTreeCount` is an integer.
#[derive(Clone, Debug)]
pub struct TreeSettings {
    pub turn_off_completely: bool,
    pub auto_change_folder: bool,
    pub min_tree_count: i64,
}

impl Default for TreeSettings {
    fn default() -> Self {
        Self {
            turn_off_completely: true,
            auto_change_folder: false,
            min_tree_count: 4,
        }
    }
}

impl TreeSettings {
    pub fn load(db: &crate::configdb::ConfigDb) -> Self {
        Self {
            turn_off_completely: db.get_bool(PANEL_TREE_KEY, "TurnOffCompletely", true),
            auto_change_folder: db.get_bool(PANEL_TREE_KEY, "AutoChangeFolder", false),
            min_tree_count: db.get_i64(PANEL_TREE_KEY, "MinTreeCount", 4),
        }
    }

    pub fn save(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        db.set_bool(PANEL_TREE_KEY, "AutoChangeFolder", self.auto_change_folder)?;
        db.set_i64(PANEL_TREE_KEY, "MinTreeCount", self.min_tree_count)?;
        Ok(())
    }

    /// The checkbox is `checks[0]`. The edit is `texts[0]`. A non-integer min count stores 0.
    pub(crate) fn apply_form(&mut self, texts: &[String], checks: &[bool]) {
        if let Some(value) = checks.first() {
            self.auto_change_folder = *value;
        }
        self.min_tree_count = texts
            .first()
            .and_then(|text| text.trim().parse::<i64>().ok())
            .unwrap_or(0);
    }
}

/// Rows behind Options → Interface settings.
/// Bools are 0 or 1. `ScreenSaverTime`, `CopyTimeRule`, and `IconIndex` are integers.
/// A checked copy-time box stores 3. A clear box stores 0.
#[derive(Clone, Debug)]
pub struct InterfaceSettings {
    pub clock: bool,
    pub mouse: bool,
    pub key_bar: bool,
    pub show_menu_bar: bool,
    pub screen_saver: bool,
    pub screen_saver_time: i64,
    pub copy_show_total: bool,
    pub copy_time_rule: i64,
    pub del_show_total: bool,
    pub ctrl_pg_up: bool,
    pub virtual_terminal_rendering: bool,
    pub full_width_aware_rendering: bool,
    pub clear_type: bool,
    pub set_icon: bool,
    pub icon_index: i64,
    pub set_admin_icon: bool,
    pub title_addons: String,
}

impl Default for InterfaceSettings {
    fn default() -> Self {
        Self {
            clock: true,
            mouse: true,
            key_bar: true,
            show_menu_bar: false,
            screen_saver: false,
            screen_saver_time: 5,
            copy_show_total: true,
            copy_time_rule: 3,
            del_show_total: false,
            ctrl_pg_up: true,
            virtual_terminal_rendering: false,
            full_width_aware_rendering: false,
            clear_type: true,
            set_icon: false,
            icon_index: 0,
            set_admin_icon: true,
            title_addons: "%Ver %Platform %Admin".to_string(),
        }
    }
}

impl InterfaceSettings {
    pub fn load(db: &crate::configdb::ConfigDb) -> Self {
        Self {
            clock: db.get_bool(SCREEN_KEY, "Clock", true),
            mouse: db.get_bool(INTERFACE_KEY, "Mouse", true),
            key_bar: db.get_bool(SCREEN_KEY, "KeyBar", true),
            show_menu_bar: db.get_bool(INTERFACE_KEY, "ShowMenuBar", false),
            screen_saver: db.get_bool(SCREEN_KEY, "ScreenSaver", false),
            screen_saver_time: db.get_i64(SCREEN_KEY, "ScreenSaverTime", 5),
            copy_show_total: db.get_bool(INTERFACE_KEY, "CopyShowTotal", true),
            copy_time_rule: db.get_i64(SYSTEM_KEY, "CopyTimeRule", 3),
            del_show_total: db.get_bool(INTERFACE_KEY, "DelShowTotal", false),
            ctrl_pg_up: db.get_bool(INTERFACE_KEY, "CtrlPgUp", true),
            virtual_terminal_rendering: db.get_bool(
                INTERFACE_KEY,
                "VirtualTerminalRendering",
                false,
            ),
            full_width_aware_rendering: db.get_bool(
                INTERFACE_KEY,
                "FullWidthAwareRendering",
                false,
            ),
            clear_type: db.get_bool(INTERFACE_KEY, "ClearType", true),
            set_icon: db.get_bool(INTERFACE_KEY, "SetIcon", false),
            icon_index: db.get_i64(INTERFACE_KEY, "IconIndex", 0),
            set_admin_icon: db.get_bool(INTERFACE_KEY, "SetAdminIcon", true),
            title_addons: db
                .get_string(INTERFACE_KEY, "TitleAddons")
                .unwrap_or_else(|| "%Ver %Platform %Admin".to_string()),
        }
    }

    pub fn save(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        db.set_bool(SCREEN_KEY, "Clock", self.clock)?;
        db.set_bool(INTERFACE_KEY, "Mouse", self.mouse)?;
        db.set_bool(SCREEN_KEY, "KeyBar", self.key_bar)?;
        db.set_bool(INTERFACE_KEY, "ShowMenuBar", self.show_menu_bar)?;
        db.set_bool(SCREEN_KEY, "ScreenSaver", self.screen_saver)?;
        db.set_i64(SCREEN_KEY, "ScreenSaverTime", self.screen_saver_time)?;
        db.set_bool(INTERFACE_KEY, "CopyShowTotal", self.copy_show_total)?;
        db.set_i64(SYSTEM_KEY, "CopyTimeRule", self.copy_time_rule)?;
        db.set_bool(INTERFACE_KEY, "DelShowTotal", self.del_show_total)?;
        db.set_bool(INTERFACE_KEY, "CtrlPgUp", self.ctrl_pg_up)?;
        db.set_bool(
            INTERFACE_KEY,
            "VirtualTerminalRendering",
            self.virtual_terminal_rendering,
        )?;
        db.set_bool(
            INTERFACE_KEY,
            "FullWidthAwareRendering",
            self.full_width_aware_rendering,
        )?;
        db.set_bool(INTERFACE_KEY, "ClearType", self.clear_type)?;
        db.set_bool(INTERFACE_KEY, "SetIcon", self.set_icon)?;
        db.set_i64(INTERFACE_KEY, "IconIndex", self.icon_index)?;
        db.set_bool(INTERFACE_KEY, "SetAdminIcon", self.set_admin_icon)?;
        db.set_string(INTERFACE_KEY, "TitleAddons", &self.title_addons)?;
        Ok(())
    }

    /// Checks follow `Form::checks`, which skips captions.
    /// Edits are saver time, icon index, then title addons.
    /// Clearing the saver box does not change the time. A checked copy-time box stores 3.
    pub(crate) fn apply_form(&mut self, texts: &[String], checks: &[bool]) {
        let pick = |index: usize, current: bool| checks.get(index).copied().unwrap_or(current);
        let number = |index: usize| {
            texts
                .get(index)
                .and_then(|text| text.trim().parse::<i64>().ok())
                .unwrap_or(0)
        };
        self.clock = pick(0, self.clock);
        self.mouse = pick(1, self.mouse);
        self.key_bar = pick(2, self.key_bar);
        self.show_menu_bar = pick(3, self.show_menu_bar);
        self.screen_saver = pick(4, self.screen_saver);
        self.screen_saver_time = number(0);
        self.copy_show_total = pick(5, self.copy_show_total);
        self.copy_time_rule = if pick(6, self.copy_time_rule != 0) {
            3
        } else {
            0
        };
        self.del_show_total = pick(7, self.del_show_total);
        self.ctrl_pg_up = pick(8, self.ctrl_pg_up);
        self.virtual_terminal_rendering = pick(9, self.virtual_terminal_rendering);
        self.full_width_aware_rendering = pick(10, self.full_width_aware_rendering);
        self.clear_type = pick(11, self.clear_type);
        self.set_icon = pick(12, self.set_icon);
        self.icon_index = number(1);
        self.set_admin_icon = pick(13, self.set_admin_icon);
        if let Some(text) = texts.get(2) {
            self.title_addons = text.clone();
        }
    }
}

/// Far `Language` / `Main` and `Language` / `Help`.
/// A menu choice stores the English language name, not the native description.
#[derive(Clone, Debug)]
pub struct LanguageSettings {
    pub main: String,
    pub help: String,
}

impl Default for LanguageSettings {
    fn default() -> Self {
        Self {
            main: DEFAULT_LANGUAGE.to_string(),
            help: DEFAULT_LANGUAGE.to_string(),
        }
    }
}

impl LanguageSettings {
    pub fn load(db: &crate::configdb::ConfigDb) -> Self {
        let stored = |name: &str| {
            db.get_string(LANGUAGE_KEY, name)
                .unwrap_or_else(|| DEFAULT_LANGUAGE.to_string())
        };
        Self {
            main: stored("Main"),
            help: stored("Help"),
        }
    }

    pub fn save(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        db.set_string(LANGUAGE_KEY, "Main", &self.main)?;
        db.set_string(LANGUAGE_KEY, "Help", &self.help)?;
        Ok(())
    }

    /// One choice sets both languages. An unknown name is left unchanged.
    pub(crate) fn choose(&mut self, name: &str) -> bool {
        if !LANGUAGES.iter().any(|(id, _)| *id == name) {
            return false;
        }
        self.main = name.to_string();
        self.help = name.to_string();
        true
    }
}

/// Far `System` loader flags and `PluginConfirmations`. Bools are 0 or 1.
#[derive(Clone, Debug)]
pub struct PluginsManagerSettings {
    pub oem_plugins_support: bool,
    pub scan_symlinks: bool,
    pub open_file_plugin: bool,
    pub standard_association: bool,
    pub even_if_only_one_plugin: bool,
    pub set_find_list: bool,
    pub prefix: bool,
}

impl Default for PluginsManagerSettings {
    fn default() -> Self {
        Self {
            oem_plugins_support: true,
            scan_symlinks: true,
            open_file_plugin: false,
            standard_association: false,
            even_if_only_one_plugin: false,
            set_find_list: false,
            prefix: false,
        }
    }
}

impl PluginsManagerSettings {
    pub fn load(db: &crate::configdb::ConfigDb) -> Self {
        Self {
            oem_plugins_support: db.get_bool(SYSTEM_KEY, "OEMPluginsSupport", true),
            scan_symlinks: db.get_bool(SYSTEM_KEY, "ScanSymlinks", true),
            open_file_plugin: db.get_bool(PLUGIN_CONFIRMATIONS_KEY, "OpenFilePlugin", false),
            standard_association: db.get_bool(
                PLUGIN_CONFIRMATIONS_KEY,
                "StandardAssociation",
                false,
            ),
            even_if_only_one_plugin: db.get_bool(
                PLUGIN_CONFIRMATIONS_KEY,
                "EvenIfOnlyOnePlugin",
                false,
            ),
            set_find_list: db.get_bool(PLUGIN_CONFIRMATIONS_KEY, "SetFindList", false),
            prefix: db.get_bool(PLUGIN_CONFIRMATIONS_KEY, "Prefix", false),
        }
    }

    pub fn save(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        db.set_bool(SYSTEM_KEY, "OEMPluginsSupport", self.oem_plugins_support)?;
        db.set_bool(SYSTEM_KEY, "ScanSymlinks", self.scan_symlinks)?;
        db.set_bool(
            PLUGIN_CONFIRMATIONS_KEY,
            "OpenFilePlugin",
            self.open_file_plugin,
        )?;
        db.set_bool(
            PLUGIN_CONFIRMATIONS_KEY,
            "StandardAssociation",
            self.standard_association,
        )?;
        db.set_bool(
            PLUGIN_CONFIRMATIONS_KEY,
            "EvenIfOnlyOnePlugin",
            self.even_if_only_one_plugin,
        )?;
        db.set_bool(PLUGIN_CONFIRMATIONS_KEY, "SetFindList", self.set_find_list)?;
        db.set_bool(PLUGIN_CONFIRMATIONS_KEY, "Prefix", self.prefix)?;
        Ok(())
    }

    /// Checks follow `Form::checks`, which skips the confirmation caption.
    pub(crate) fn apply_form(&mut self, _texts: &[String], checks: &[bool]) {
        let pick = |index: usize, current: bool| checks.get(index).copied().unwrap_or(current);
        self.oem_plugins_support = pick(0, self.oem_plugins_support);
        self.scan_symlinks = pick(1, self.scan_symlinks);
        self.open_file_plugin = pick(2, self.open_file_plugin);
        self.standard_association = pick(3, self.standard_association);
        self.even_if_only_one_plugin = pick(4, self.even_if_only_one_plugin);
        self.set_find_list = pick(5, self.set_find_list);
        self.prefix = pick(6, self.prefix);
    }
}

/// Far `Dialog` rows behind Options → Dialog settings.
/// Bools are 0 or 1. `MouseButton` is an integer: a checked box is `0xFFFF`, a clear box is 0.
#[derive(Clone, Debug)]
pub struct DialogSettings {
    pub edit_history: bool,
    pub edit_block: bool,
    pub del_removes_blocks: bool,
    pub auto_complete: bool,
    pub eulbs_clear: bool,
    pub mouse_button: i64,
}

impl Default for DialogSettings {
    fn default() -> Self {
        Self {
            edit_history: true,
            edit_block: false,
            del_removes_blocks: true,
            auto_complete: true,
            eulbs_clear: false,
            mouse_button: DIALOG_MOUSE_ON,
        }
    }
}

impl DialogSettings {
    pub fn load(db: &crate::configdb::ConfigDb) -> Self {
        Self {
            edit_history: db.get_bool(DIALOG_KEY, "EditHistory", true),
            edit_block: db.get_bool(DIALOG_KEY, "EditBlock", false),
            del_removes_blocks: db.get_bool(DIALOG_KEY, "DelRemovesBlocks", true),
            auto_complete: db.get_bool(DIALOG_KEY, "AutoComplete", true),
            eulbs_clear: db.get_bool(DIALOG_KEY, "EULBsClear", false),
            mouse_button: db.get_i64(DIALOG_KEY, "MouseButton", DIALOG_MOUSE_ON),
        }
    }

    pub fn save(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        db.set_bool(DIALOG_KEY, "EditHistory", self.edit_history)?;
        db.set_bool(DIALOG_KEY, "EditBlock", self.edit_block)?;
        db.set_bool(DIALOG_KEY, "DelRemovesBlocks", self.del_removes_blocks)?;
        db.set_bool(DIALOG_KEY, "AutoComplete", self.auto_complete)?;
        db.set_bool(DIALOG_KEY, "EULBsClear", self.eulbs_clear)?;
        db.set_i64(DIALOG_KEY, "MouseButton", self.mouse_button)?;
        Ok(())
    }

    /// Checks follow `Form::checks` in dialog order.
    /// A checked mouse box stores `0xFFFF`. A clear box stores 0.
    pub(crate) fn apply_form(&mut self, _texts: &[String], checks: &[bool]) {
        let pick = |index: usize, current: bool| checks.get(index).copied().unwrap_or(current);
        self.edit_history = pick(0, self.edit_history);
        self.edit_block = pick(1, self.edit_block);
        self.del_removes_blocks = pick(2, self.del_removes_blocks);
        self.auto_complete = pick(3, self.auto_complete);
        self.eulbs_clear = pick(4, self.eulbs_clear);
        self.mouse_button = if pick(5, self.mouse_button != 0) {
            DIALOG_MOUSE_ON
        } else {
            0
        };
    }
}

/// Far `VMenu` rows behind Options → Menu settings.
/// Click actions are integers: ignore is 0, cancel is 1, apply is 2.
#[derive(Clone, Debug)]
pub struct VMenuSettings {
    pub l_btn_click: i64,
    pub r_btn_click: i64,
    pub m_btn_click: i64,
}

impl Default for VMenuSettings {
    fn default() -> Self {
        Self {
            l_btn_click: VMENU_CLICK_CANCEL,
            r_btn_click: VMENU_CLICK_CANCEL,
            m_btn_click: VMENU_CLICK_APPLY,
        }
    }
}

impl VMenuSettings {
    pub fn load(db: &crate::configdb::ConfigDb) -> Self {
        Self {
            l_btn_click: db.get_i64(VMENU_KEY, "LBtnClick", VMENU_CLICK_CANCEL),
            r_btn_click: db.get_i64(VMENU_KEY, "RBtnClick", VMENU_CLICK_CANCEL),
            m_btn_click: db.get_i64(VMENU_KEY, "MBtnClick", VMENU_CLICK_APPLY),
        }
    }

    pub fn save(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        db.set_i64(VMENU_KEY, "LBtnClick", self.l_btn_click)?;
        db.set_i64(VMENU_KEY, "RBtnClick", self.r_btn_click)?;
        db.set_i64(VMENU_KEY, "MBtnClick", self.m_btn_click)?;
        Ok(())
    }

    /// Combo values follow dialog order: left, right, middle.
    pub(crate) fn apply_form(&mut self, combos: &[i64]) {
        let pick = |index: usize, current: i64| combos.get(index).copied().unwrap_or(current);
        self.l_btn_click = pick(0, self.l_btn_click);
        self.r_btn_click = pick(1, self.r_btn_click);
        self.m_btn_click = pick(2, self.m_btn_click);
    }
}

/// Far command-line rows. The home path is `System.Executor` / `~`.
/// Storing it does not change the process working directory.
#[derive(Clone, Debug)]
pub struct CmdlineSettings {
    pub word_dividers: String,
    pub edit_block: bool,
    pub del_removes_blocks: bool,
    pub auto_complete: bool,
    pub use_prompt_format: bool,
    pub prompt_format: String,
    pub use_home_dir: bool,
    pub home_dir: String,
}

pub(crate) const DEFAULT_WORD_DIVIDERS: &str = r#"~!%^&*()+|{}:"<>?`-=\[];',./"#;

impl Default for CmdlineSettings {
    fn default() -> Self {
        Self {
            word_dividers: DEFAULT_WORD_DIVIDERS.into(),
            edit_block: false,
            del_removes_blocks: true,
            auto_complete: true,
            use_prompt_format: false,
            prompt_format: "$p$g".to_string(),
            use_home_dir: true,
            home_dir: "%FARHOME%".to_string(),
        }
    }
}

impl CmdlineSettings {
    pub fn load(db: &crate::configdb::ConfigDb) -> Self {
        Self {
            word_dividers: db.get_string("System", "WordDiv")
                .or_else(|| db.get_string("Editor", "WordDiv"))
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| DEFAULT_WORD_DIVIDERS.into()),
            edit_block: db.get_bool(CMDLINE_KEY, "EditBlock", false),
            del_removes_blocks: db.get_bool(CMDLINE_KEY, "DelRemovesBlocks", true),
            auto_complete: db.get_bool(CMDLINE_KEY, "AutoComplete", true),
            use_prompt_format: db.get_bool(CMDLINE_KEY, "UsePromptFormat", false),
            prompt_format: db
                .get_string(CMDLINE_KEY, "PromptFormat")
                .unwrap_or_else(|| "$p$g".to_string()),
            use_home_dir: db.get_bool(SYSTEM_EXECUTOR_KEY, "UseHomeDir", true),
            home_dir: db
                .get_string(SYSTEM_EXECUTOR_KEY, "~")
                .unwrap_or_else(|| "%FARHOME%".to_string()),
        }
    }

    pub fn save(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        db.set_bool(CMDLINE_KEY, "EditBlock", self.edit_block)?;
        db.set_bool(CMDLINE_KEY, "DelRemovesBlocks", self.del_removes_blocks)?;
        db.set_bool(CMDLINE_KEY, "AutoComplete", self.auto_complete)?;
        db.set_bool(CMDLINE_KEY, "UsePromptFormat", self.use_prompt_format)?;
        db.set_string(CMDLINE_KEY, "PromptFormat", &self.prompt_format)?;
        db.set_bool(SYSTEM_EXECUTOR_KEY, "UseHomeDir", self.use_home_dir)?;
        db.set_string(SYSTEM_EXECUTOR_KEY, "~", &self.home_dir)?;
        Ok(())
    }

    /// Checks follow dialog order. Edits are the prompt format, then the home directory.
    pub(crate) fn apply_form(&mut self, texts: &[String], checks: &[bool]) {
        let pick = |index: usize, current: bool| checks.get(index).copied().unwrap_or(current);
        self.edit_block = pick(0, self.edit_block);
        self.del_removes_blocks = pick(1, self.del_removes_blocks);
        self.auto_complete = pick(2, self.auto_complete);
        self.use_prompt_format = pick(3, self.use_prompt_format);
        if let Some(text) = texts.first() {
            self.prompt_format = text.clone();
        }
        self.use_home_dir = pick(4, self.use_home_dir);
        if let Some(text) = texts.get(1) {
            self.home_dir = text.clone();
        }
    }

    /// A clear `UsePromptFormat` is `platform::path::prompt`. A set flag expands `PromptFormat`.
    pub fn prompt(&self, path: &Path) -> String {
        self.formatted_prompt(path, 0).0
    }

    pub(crate) fn formatted_prompt(&self, path: &Path, stack_depth: usize) -> (String, usize) {
        if self.use_prompt_format {
            crate::platform::path::format_prompt(path, &self.prompt_format, stack_depth)
        } else {
            (crate::platform::path::prompt(path), 50)
        }
    }
}

/// Far `Interface.Completion` rows behind Options → AutoComplete settings.
/// The stored append name is `Append`, not `AppendCompletion`.
/// `ModalList` is stored even when `ShowList` is clear.
#[derive(Clone, Debug)]
pub struct AutoCompleteSettings {
    pub show_list: bool,
    pub modal_list: bool,
    pub append: bool,
}

impl Default for AutoCompleteSettings {
    fn default() -> Self {
        Self {
            show_list: true,
            modal_list: false,
            append: false,
        }
    }
}

impl AutoCompleteSettings {
    pub fn load(db: &crate::configdb::ConfigDb) -> Self {
        Self {
            show_list: db.get_bool(INTERFACE_COMPLETION_KEY, "ShowList", true),
            modal_list: db.get_bool(INTERFACE_COMPLETION_KEY, "ModalList", false),
            append: db.get_bool(INTERFACE_COMPLETION_KEY, "Append", false),
        }
    }

    pub fn save(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        db.set_bool(INTERFACE_COMPLETION_KEY, "ShowList", self.show_list)?;
        db.set_bool(INTERFACE_COMPLETION_KEY, "ModalList", self.modal_list)?;
        db.set_bool(INTERFACE_COMPLETION_KEY, "Append", self.append)?;
        Ok(())
    }

    /// Checks follow dialog order: ShowList, ModalList, Append.
    /// A disabled ModalList is still written.
    pub(crate) fn apply_form(&mut self, checks: &[bool]) {
        let pick = |index: usize, current: bool| checks.get(index).copied().unwrap_or(current);
        self.show_list = pick(0, self.show_list);
        self.modal_list = pick(1, self.modal_list);
        self.append = pick(2, self.append);
    }
}

/// Far `Panel.Info` rows behind Options → Info panel settings.
/// Computer-name values are Win32 `COMPUTER_NAME_FORMAT` (0 through 7).
/// User-name values are Win32 `EXTENDED_NAME_FORMAT` and are not contiguous.
#[derive(Clone, Debug)]
pub struct InfoPanelSettings {
    pub sections: String,
    pub show_power_status: bool,
    pub show_cd_info: bool,
    pub computer_name_format: i64,
    pub user_name_format: i64,
}

impl Default for InfoPanelSettings {
    fn default() -> Self {
        Self {
            sections: String::new(),
            show_power_status: false,
            show_cd_info: true,
            computer_name_format: COMPUTER_NAME_PHYSICAL_NETBIOS,
            user_name_format: USER_NAME_UNKNOWN,
        }
    }
}

impl InfoPanelSettings {
    pub fn load(db: &crate::configdb::ConfigDb) -> Self {
        Self {
            sections: db.get_string(SYSTEM_KEY, "ShowStatusInfo").unwrap_or_default(),
            show_power_status: db.get_bool(PANEL_INFO_KEY, "ShowPowerStatus", false),
            show_cd_info: db.get_bool(PANEL_INFO_KEY, "ShowCDInfo", true),
            computer_name_format: db.get_i64(
                PANEL_INFO_KEY,
                "InfoComputerNameFormat",
                COMPUTER_NAME_PHYSICAL_NETBIOS,
            ),
            user_name_format: db.get_i64(PANEL_INFO_KEY, "InfoUserNameFormat", USER_NAME_UNKNOWN),
        }
    }

    pub fn save(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        db.set_string(SYSTEM_KEY, "ShowStatusInfo", &self.sections)?;
        db.set_bool(PANEL_INFO_KEY, "ShowPowerStatus", self.show_power_status)?;
        db.set_bool(PANEL_INFO_KEY, "ShowCDInfo", self.show_cd_info)?;
        db.set_i64(
            PANEL_INFO_KEY,
            "InfoComputerNameFormat",
            self.computer_name_format,
        )?;
        db.set_i64(PANEL_INFO_KEY, "InfoUserNameFormat", self.user_name_format)?;
        Ok(())
    }

    /// Checks are power status, then CD info. Combos are computer name, then user name.
    pub(crate) fn apply_form(&mut self, checks: &[bool], combos: &[i64]) {
        let pick_bool = |index: usize, current: bool| checks.get(index).copied().unwrap_or(current);
        let pick = |index: usize, current: i64| combos.get(index).copied().unwrap_or(current);
        self.show_power_status = pick_bool(0, self.show_power_status);
        self.show_cd_info = pick_bool(1, self.show_cd_info);
        self.computer_name_format = pick(0, self.computer_name_format);
        self.user_name_format = pick(1, self.user_name_format);
    }
}

/// Far `Confirmations` rows behind Options → Confirmations.
/// Bools are 0 or 1. Every box defaults to true. `move_files` is stored as `Move`.
#[derive(Clone, Debug)]
pub struct ConfirmationSettings {
    pub copy: bool,
    pub move_files: bool,
    pub ro: bool,
    pub drag: bool,
    pub delete: bool,
    pub delete_folder: bool,
    pub esc: bool,
    pub remove_connection: bool,
    pub remove_subst: bool,
    pub detach_vhd: bool,
    pub remove_hot_plug: bool,
    pub allow_reedit: bool,
    pub history_clear: bool,
    pub exit: bool,
}

impl Default for ConfirmationSettings {
    fn default() -> Self {
        Self {
            copy: true,
            move_files: true,
            ro: true,
            drag: true,
            delete: true,
            delete_folder: true,
            esc: true,
            remove_connection: true,
            remove_subst: true,
            detach_vhd: true,
            remove_hot_plug: true,
            allow_reedit: true,
            history_clear: true,
            exit: true,
        }
    }
}

impl ConfirmationSettings {
    pub fn load(db: &crate::configdb::ConfigDb) -> Self {
        let on = |name: &str| db.get_bool(CONFIRMATIONS_KEY, name, true);
        Self {
            copy: on("Copy"),
            move_files: on("Move"),
            ro: on("RO"),
            drag: on("Drag"),
            delete: on("Delete"),
            delete_folder: on("DeleteFolder"),
            esc: on("Esc"),
            remove_connection: on("RemoveConnection"),
            remove_subst: on("RemoveSUBST"),
            detach_vhd: on("DetachVHD"),
            remove_hot_plug: on("RemoveHotPlug"),
            allow_reedit: on("AllowReedit"),
            history_clear: on("HistoryClear"),
            exit: on("Exit"),
        }
    }

    pub fn save(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        db.set_bool(CONFIRMATIONS_KEY, "Copy", self.copy)?;
        db.set_bool(CONFIRMATIONS_KEY, "Move", self.move_files)?;
        db.set_bool(CONFIRMATIONS_KEY, "RO", self.ro)?;
        db.set_bool(CONFIRMATIONS_KEY, "Drag", self.drag)?;
        db.set_bool(CONFIRMATIONS_KEY, "Delete", self.delete)?;
        db.set_bool(CONFIRMATIONS_KEY, "DeleteFolder", self.delete_folder)?;
        db.set_bool(CONFIRMATIONS_KEY, "Esc", self.esc)?;
        db.set_bool(
            CONFIRMATIONS_KEY,
            "RemoveConnection",
            self.remove_connection,
        )?;
        db.set_bool(CONFIRMATIONS_KEY, "RemoveSUBST", self.remove_subst)?;
        db.set_bool(CONFIRMATIONS_KEY, "DetachVHD", self.detach_vhd)?;
        db.set_bool(CONFIRMATIONS_KEY, "RemoveHotPlug", self.remove_hot_plug)?;
        db.set_bool(CONFIRMATIONS_KEY, "AllowReedit", self.allow_reedit)?;
        db.set_bool(CONFIRMATIONS_KEY, "HistoryClear", self.history_clear)?;
        db.set_bool(CONFIRMATIONS_KEY, "Exit", self.exit)?;
        Ok(())
    }

    /// Checks follow dialog order. Index 2 is `RO`, not overwrite.
    /// Index 4 is `Delete`. Index 13 is `Exit`. A missing check keeps its current value.
    pub(crate) fn apply_form(&mut self, checks: &[bool]) {
        let pick = |index: usize, current: bool| checks.get(index).copied().unwrap_or(current);
        self.copy = pick(0, self.copy);
        self.move_files = pick(1, self.move_files);
        self.ro = pick(2, self.ro);
        self.drag = pick(3, self.drag);
        self.delete = pick(4, self.delete);
        self.delete_folder = pick(5, self.delete_folder);
        self.esc = pick(6, self.esc);
        self.remove_connection = pick(7, self.remove_connection);
        self.remove_subst = pick(8, self.remove_subst);
        self.detach_vhd = pick(9, self.detach_vhd);
        self.remove_hot_plug = pick(10, self.remove_hot_plug);
        self.allow_reedit = pick(11, self.allow_reedit);
        self.history_clear = pick(12, self.history_clear);
        self.exit = pick(13, self.exit);
    }
}

/// Far `Descriptions` rows behind Options → File descriptions.
/// `ValidateConversion` is not on this dialog and is not stored.
/// `UpdateMode` is `0` not update, `1` if displayed, `2` always. The default is `1`.
#[derive(Clone, Debug)]
pub struct DizSettings {
    pub list_names: String,
    pub set_hidden: bool,
    pub ro_update: bool,
    pub start_pos: i64,
    pub update_mode: i64,
    pub ansi_by_default: bool,
    pub save_in_utf: bool,
}

impl Default for DizSettings {
    fn default() -> Self {
        Self {
            list_names: DEFAULT_LIST_NAMES.to_string(),
            set_hidden: true,
            ro_update: false,
            start_pos: 0,
            update_mode: DIZ_UPDATE_IF_DISPLAYED,
            ansi_by_default: false,
            save_in_utf: false,
        }
    }
}

impl DizSettings {
    pub fn load(db: &crate::configdb::ConfigDb) -> Self {
        Self {
            list_names: db
                .get_string(DESCRIPTIONS_KEY, "ListNames")
                .unwrap_or_else(|| DEFAULT_LIST_NAMES.to_string()),
            set_hidden: db.get_bool(DESCRIPTIONS_KEY, "SetHidden", true),
            ro_update: db.get_bool(DESCRIPTIONS_KEY, "ROUpdate", false),
            start_pos: db.get_i64(DESCRIPTIONS_KEY, "StartPos", 0),
            update_mode: db.get_i64(DESCRIPTIONS_KEY, "UpdateMode", DIZ_UPDATE_IF_DISPLAYED),
            ansi_by_default: db.get_bool(DESCRIPTIONS_KEY, "AnsiByDefault", false),
            save_in_utf: db.get_bool(DESCRIPTIONS_KEY, "SaveInUTF", false),
        }
    }

    pub fn save(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        db.set_string(DESCRIPTIONS_KEY, "ListNames", &self.list_names)?;
        db.set_bool(DESCRIPTIONS_KEY, "SetHidden", self.set_hidden)?;
        db.set_bool(DESCRIPTIONS_KEY, "ROUpdate", self.ro_update)?;
        db.set_i64(DESCRIPTIONS_KEY, "StartPos", self.start_pos)?;
        db.set_i64(DESCRIPTIONS_KEY, "UpdateMode", self.update_mode)?;
        db.set_bool(DESCRIPTIONS_KEY, "AnsiByDefault", self.ansi_by_default)?;
        db.set_bool(DESCRIPTIONS_KEY, "SaveInUTF", self.save_in_utf)?;
        Ok(())
    }

    /// Edits are `ListNames`, then `StartPos` as decimal text.
    /// Checks are `SetHidden`, `ROUpdate`, `AnsiByDefault`, `SaveInUTF`.
    /// Index 0 is `SetHidden`, not `read_descriptions`.
    /// The selected update mode is stored by index. Missing values preserve the current field.
    pub(crate) fn apply_form(&mut self, texts: &[String], checks: &[bool], combos: &[i64]) {
        if let Some(text) = texts.first() {
            self.list_names = text.clone();
        }
        let pick = |index: usize, current: bool| checks.get(index).copied().unwrap_or(current);
        self.set_hidden = pick(0, self.set_hidden);
        self.ro_update = pick(1, self.ro_update);
        if let Some(text) = texts.get(1) {
            if let Ok(value) = text.trim().parse::<i64>() {
                self.start_pos = value;
            }
        }
        if let Some(mode) = combos.first() {
            self.update_mode = *mode;
        }
        self.ansi_by_default = pick(2, self.ansi_by_default);
        self.save_in_utf = pick(3, self.save_in_utf);
    }
}

/// Far `Viewer` rows behind Options → Viewer settings.
/// Bools are 0 or 1. `SavePos` is `SaveViewerPos`. `SaveCodepage` is `SaveViewerCodepage`.
/// `viewer_wrap` stays on [`Config`] and is not `Wrap` or `SaveViewerWrapMode`.
#[derive(Clone, Debug)]
pub struct ViewerSettings {
    pub use_external_viewer: bool,
    pub external_viewer_name: String,
    pub persistent_blocks: bool,
    pub tab_size: i64,
    pub show_arrows: bool,
    pub visible_0x00: bool,
    pub show_scrollbar: bool,
    pub save_pos: bool,
    pub save_codepage: bool,
    pub save_short_pos: bool,
    pub max_line_size: i64,
    pub save_view_mode: bool,
    pub save_wrap_mode: bool,
    pub detect_dump_mode: bool,
    pub auto_detect_code_page: bool,
    pub default_code_page: i64,
}

impl Default for ViewerSettings {
    fn default() -> Self {
        Self {
            use_external_viewer: false,
            external_viewer_name: String::new(),
            persistent_blocks: true,
            tab_size: 8,
            show_arrows: true,
            visible_0x00: false,
            show_scrollbar: false,
            save_pos: true,
            save_codepage: true,
            save_short_pos: true,
            max_line_size: 10000,
            save_view_mode: true,
            save_wrap_mode: false,
            detect_dump_mode: true,
            auto_detect_code_page: true,
            default_code_page: -1,
        }
    }
}

impl ViewerSettings {
    pub fn load(db: &crate::configdb::ConfigDb) -> Self {
        Self {
            use_external_viewer: db.get_bool(VIEWER_KEY, "UseExternalViewer", false),
            external_viewer_name: db
                .get_string(VIEWER_KEY, "ExternalViewerName")
                .unwrap_or_default(),
            persistent_blocks: db.get_bool(VIEWER_KEY, "PersistentBlocks", true),
            tab_size: db.get_i64(VIEWER_KEY, "TabSize", 8),
            show_arrows: db.get_bool(VIEWER_KEY, "ShowArrows", true),
            visible_0x00: db.get_bool(VIEWER_KEY, "Visible0x00", false),
            show_scrollbar: db.get_bool(VIEWER_KEY, "ShowScrollbar", false),
            save_pos: db.get_bool(VIEWER_KEY, "SaveViewerPos", true),
            save_codepage: db.get_bool(VIEWER_KEY, "SaveViewerCodepage", true),
            save_short_pos: db.get_bool(VIEWER_KEY, "SaveViewerShortPos", true),
            max_line_size: db.get_i64(VIEWER_KEY, "MaxLineSize", 10000),
            save_view_mode: db.get_bool(VIEWER_KEY, "SaveViewMode", true),
            save_wrap_mode: db.get_bool(VIEWER_KEY, "SaveViewerWrapMode", false),
            detect_dump_mode: db.get_bool(VIEWER_KEY, "DetectDumpMode", true),
            auto_detect_code_page: db.get_bool(VIEWER_KEY, "AutoDetectCodePage", true),
            default_code_page: db.get_i64(VIEWER_KEY, "DefaultCodePage", -1),
        }
    }

    pub fn save(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        db.set_bool(VIEWER_KEY, "UseExternalViewer", self.use_external_viewer)?;
        db.set_string(VIEWER_KEY, "ExternalViewerName", &self.external_viewer_name)?;
        db.set_bool(VIEWER_KEY, "PersistentBlocks", self.persistent_blocks)?;
        db.set_i64(VIEWER_KEY, "TabSize", self.tab_size)?;
        db.set_bool(VIEWER_KEY, "ShowArrows", self.show_arrows)?;
        db.set_bool(VIEWER_KEY, "Visible0x00", self.visible_0x00)?;
        db.set_bool(VIEWER_KEY, "ShowScrollbar", self.show_scrollbar)?;
        db.set_bool(VIEWER_KEY, "SaveViewerPos", self.save_pos)?;
        db.set_bool(VIEWER_KEY, "SaveViewerCodepage", self.save_codepage)?;
        db.set_bool(VIEWER_KEY, "SaveViewerShortPos", self.save_short_pos)?;
        db.set_i64(VIEWER_KEY, "MaxLineSize", self.max_line_size)?;
        db.set_bool(VIEWER_KEY, "SaveViewMode", self.save_view_mode)?;
        db.set_bool(VIEWER_KEY, "SaveViewerWrapMode", self.save_wrap_mode)?;
        db.set_bool(VIEWER_KEY, "DetectDumpMode", self.detect_dump_mode)?;
        db.set_bool(VIEWER_KEY, "AutoDetectCodePage", self.auto_detect_code_page)?;
        db.set_i64(VIEWER_KEY, "DefaultCodePage", self.default_code_page)?;
        Ok(())
    }

    /// Edits are the external command, `TabSize`, `MaxLineSize`, and `DefaultCodePage`.
    /// Checks skip labels and edits. Index 5 is `SavePos`. Index 6 is `SaveCodepage`.
    /// A `TabSize` outside 1..=512 becomes 8. A checked `SavePos` forces `SaveCodepage`.
    /// A missing or non-decimal edit keeps the current field. `MaxLineSize` is stored as written.
    pub(crate) fn apply_form(&mut self, texts: &[String], checks: &[bool]) {
        let pick = |index: usize, current: bool| checks.get(index).copied().unwrap_or(current);
        self.use_external_viewer = pick(0, self.use_external_viewer);
        if let Some(text) = texts.first() {
            self.external_viewer_name = text.clone();
        }
        self.persistent_blocks = pick(1, self.persistent_blocks);
        if let Some(text) = texts.get(1) {
            if let Ok(value) = text.trim().parse::<i64>() {
                self.tab_size = if (1..=512).contains(&value) { value } else { 8 };
            }
        }
        self.show_arrows = pick(2, self.show_arrows);
        self.visible_0x00 = pick(3, self.visible_0x00);
        self.show_scrollbar = pick(4, self.show_scrollbar);
        self.save_pos = pick(5, self.save_pos);
        self.save_codepage = pick(6, self.save_codepage);
        if self.save_pos {
            self.save_codepage = true;
        }
        self.save_short_pos = pick(7, self.save_short_pos);
        if let Some(text) = texts.get(2) {
            if let Ok(value) = text.trim().parse::<i64>() {
                self.max_line_size = value;
            }
        }
        self.save_view_mode = pick(8, self.save_view_mode);
        self.save_wrap_mode = pick(9, self.save_wrap_mode);
        self.detect_dump_mode = pick(10, self.detect_dump_mode);
        self.auto_detect_code_page = pick(11, self.auto_detect_code_page);
        if let Some(text) = texts.get(3) {
            if let Ok(value) = text.trim().parse::<i64>() {
                self.default_code_page = value;
            }
        }
    }
}

/// Far `Editor` rows behind Options → Editor settings.
/// Bools are 0 or 1. `SavePos` is `SaveEditorPos`. `SaveShortPos` is `SaveEditorShortPos`.
/// The dialog's `CursorBeyondEOL` is `EditorCursorBeyondEOL`.
/// `ReadOnlyLock` packs the lock check (bit 0) and the warn check (bit 1).
/// `editor_backup` stays on [`Config`] and is not `CreateBackups`.
#[derive(Clone, Debug)]
pub struct EditorSettings {
    pub use_external_editor: bool,
    pub external_editor_name: String,
    pub expand_tabs: i64,
    pub persistent_blocks: bool,
    pub del_removes_blocks: bool,
    pub auto_indent: bool,
    pub tab_size: i64,
    pub show_white_space: bool,
    pub cursor_beyond_eol: bool,
    pub search_sel_found: bool,
    pub search_cursor_at_end: bool,
    pub show_scroll_bar: bool,
    pub show_line_numbers: bool,
    pub save_pos: bool,
    pub save_short_pos: bool,
    pub edit_opened_for_write: bool,
    pub read_only_lock: i64,
    pub auto_detect_code_page: bool,
    pub default_code_page: i64,
}

impl Default for EditorSettings {
    fn default() -> Self {
        Self {
            use_external_editor: false,
            external_editor_name: String::new(),
            expand_tabs: EXPAND_NOTABS,
            persistent_blocks: false,
            del_removes_blocks: true,
            auto_indent: false,
            tab_size: 8,
            show_white_space: false,
            cursor_beyond_eol: true,
            search_sel_found: false,
            search_cursor_at_end: false,
            show_scroll_bar: false,
            show_line_numbers: false,
            save_pos: true,
            save_short_pos: true,
            edit_opened_for_write: true,
            read_only_lock: 0,
            auto_detect_code_page: true,
            default_code_page: -1,
        }
    }
}

impl EditorSettings {
    pub fn load(db: &crate::configdb::ConfigDb) -> Self {
        Self {
            use_external_editor: db.get_bool(EDITOR_KEY, "UseExternalEditor", false),
            external_editor_name: db
                .get_string(EDITOR_KEY, "ExternalEditorName")
                .unwrap_or_default(),
            expand_tabs: db.get_i64(EDITOR_KEY, "ExpandTabs", EXPAND_NOTABS),
            persistent_blocks: db.get_bool(EDITOR_KEY, "PersistentBlocks", false),
            del_removes_blocks: db.get_bool(EDITOR_KEY, "DelRemovesBlocks", true),
            auto_indent: db.get_bool(EDITOR_KEY, "AutoIndent", false),
            tab_size: db.get_i64(EDITOR_KEY, "TabSize", 8),
            show_white_space: db.get_bool(EDITOR_KEY, "ShowWhiteSpace", false),
            cursor_beyond_eol: db.get_bool(EDITOR_KEY, "EditorCursorBeyondEOL", true),
            search_sel_found: db.get_bool(EDITOR_KEY, "SearchSelFound", false),
            search_cursor_at_end: db.get_bool(EDITOR_KEY, "SearchCursorAtEnd", false),
            show_scroll_bar: db.get_bool(EDITOR_KEY, "ShowScrollBar", false),
            show_line_numbers: db.get_bool(EDITOR_KEY, "ShowLineNumbers", false),
            save_pos: db.get_bool(EDITOR_KEY, "SaveEditorPos", true),
            save_short_pos: db.get_bool(EDITOR_KEY, "SaveEditorShortPos", true),
            edit_opened_for_write: db.get_bool(EDITOR_KEY, "EditOpenedForWrite", true),
            read_only_lock: db.get_i64(EDITOR_KEY, "ReadOnlyLock", 0),
            auto_detect_code_page: db.get_bool(EDITOR_KEY, "AutoDetectCodePage", true),
            default_code_page: db.get_i64(EDITOR_KEY, "DefaultCodePage", -1),
        }
    }

    pub fn save(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        db.set_bool(EDITOR_KEY, "UseExternalEditor", self.use_external_editor)?;
        db.set_string(EDITOR_KEY, "ExternalEditorName", &self.external_editor_name)?;
        db.set_i64(EDITOR_KEY, "ExpandTabs", self.expand_tabs)?;
        db.set_bool(EDITOR_KEY, "PersistentBlocks", self.persistent_blocks)?;
        db.set_bool(EDITOR_KEY, "DelRemovesBlocks", self.del_removes_blocks)?;
        db.set_bool(EDITOR_KEY, "AutoIndent", self.auto_indent)?;
        db.set_i64(EDITOR_KEY, "TabSize", self.tab_size)?;
        db.set_bool(EDITOR_KEY, "ShowWhiteSpace", self.show_white_space)?;
        db.set_bool(EDITOR_KEY, "EditorCursorBeyondEOL", self.cursor_beyond_eol)?;
        db.set_bool(EDITOR_KEY, "SearchSelFound", self.search_sel_found)?;
        db.set_bool(EDITOR_KEY, "SearchCursorAtEnd", self.search_cursor_at_end)?;
        db.set_bool(EDITOR_KEY, "ShowScrollBar", self.show_scroll_bar)?;
        db.set_bool(EDITOR_KEY, "ShowLineNumbers", self.show_line_numbers)?;
        db.set_bool(EDITOR_KEY, "SaveEditorPos", self.save_pos)?;
        db.set_bool(EDITOR_KEY, "SaveEditorShortPos", self.save_short_pos)?;
        db.set_bool(EDITOR_KEY, "EditOpenedForWrite", self.edit_opened_for_write)?;
        db.set_i64(EDITOR_KEY, "ReadOnlyLock", self.read_only_lock)?;
        db.set_bool(EDITOR_KEY, "AutoDetectCodePage", self.auto_detect_code_page)?;
        db.set_i64(EDITOR_KEY, "DefaultCodePage", self.default_code_page)?;
        Ok(())
    }

    /// Edits are the external command, `TabSize`, and `DefaultCodePage`.
    /// Checks skip labels, edits, and the `ExpandTabs` combo.
    /// Index 3 is `AutoIndent`. Index 13 is `ReadOnlyLock` bit 0. Index 14 is bit 1.
    /// A `TabSize` outside 1..=512 becomes 8. A missing or non-decimal edit keeps the current field.
    /// The combo is stored as its value. Bits of `ReadOnlyLock` other than 0 and 1 stay.
    pub(crate) fn apply_form(&mut self, texts: &[String], checks: &[bool], combos: &[i64]) {
        let pick = |index: usize, current: bool| checks.get(index).copied().unwrap_or(current);
        self.use_external_editor = pick(0, self.use_external_editor);
        if let Some(text) = texts.first() {
            self.external_editor_name = text.clone();
        }
        if let Some(mode) = combos.first() {
            self.expand_tabs = *mode;
        }
        self.persistent_blocks = pick(1, self.persistent_blocks);
        self.del_removes_blocks = pick(2, self.del_removes_blocks);
        self.auto_indent = pick(3, self.auto_indent);
        if let Some(text) = texts.get(1) {
            if let Ok(value) = text.trim().parse::<i64>() {
                self.tab_size = if (1..=512).contains(&value) { value } else { 8 };
            }
        }
        self.show_white_space = pick(4, self.show_white_space);
        self.cursor_beyond_eol = pick(5, self.cursor_beyond_eol);
        self.search_sel_found = pick(6, self.search_sel_found);
        self.search_cursor_at_end = pick(7, self.search_cursor_at_end);
        self.show_scroll_bar = pick(8, self.show_scroll_bar);
        self.show_line_numbers = pick(9, self.show_line_numbers);
        self.save_pos = pick(10, self.save_pos);
        self.save_short_pos = pick(11, self.save_short_pos);
        self.edit_opened_for_write = pick(12, self.edit_opened_for_write);
        let modify = pick(13, read_only_on(self.read_only_lock, READ_ONLY_LOCK_MODIFY));
        let warn = pick(14, read_only_on(self.read_only_lock, READ_ONLY_LOCK_WARN));
        self.read_only_lock = set_read_only_bit(self.read_only_lock, READ_ONLY_LOCK_MODIFY, modify);
        self.read_only_lock = set_read_only_bit(self.read_only_lock, READ_ONLY_LOCK_WARN, warn);
        self.auto_detect_code_page = pick(15, self.auto_detect_code_page);
        if let Some(text) = texts.get(2) {
            if let Ok(value) = text.trim().parse::<i64>() {
                self.default_code_page = value;
            }
        }
    }
}

/// `ExpandTabs` combo, in dialog order. Values are 0, 2, 1. Do not renumber them.
pub(crate) fn expand_tabs_items() -> Vec<(i64, String)> {
    vec![
        (
            EXPAND_NOTABS,
            crate::lang::msg("MEditConfigDoNotExpandTabs"),
        ),
        (EXPAND_NEWTABS, crate::lang::msg("MEditConfigExpandTabs")),
        (
            EXPAND_ALLTABS,
            crate::lang::msg("MEditConfigConvertAllTabsToSpaces"),
        ),
    ]
}

pub(crate) fn read_only_on(lock: i64, bit: i64) -> bool {
    lock & bit != 0
}

fn clamp_color_index(value: i64) -> u8 {
    value.clamp(0, 15) as u8
}

const COLOR_SCHEME_KEY: &str = "Colors";
const COLOR_SCHEME_NAME: &str = "Scheme";
const SORT_LAYERS_KEY: &str = "Panel.SortLayers";

impl Config {
    pub(crate) fn reload_mask_groups(&mut self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        self.mask_groups = crate::filemasks::MaskGroups::from_rows(db.list_strings(MASKS_KEY)?);
        let filters = std::sync::Arc::make_mut(&mut self.panel_filters);
        for rule in filters.rules.iter_mut().chain(&mut filters.extensions)
            .chain(std::iter::once(&mut filters.folders)).chain(&mut self.sort_group_rules) {
            rule.compile_mask(&self.mask_groups);
        }
        Ok(())
    }

    pub fn read_panel_sort_state(&mut self, db: &crate::configdb::ConfigDb) {
        for (key, sort, reverse, flags) in [
            ("Panel.Left", &mut self.left_sort, &mut self.left_reverse, &mut self.left_sort_flags),
            ("Panel.Right", &mut self.right_sort, &mut self.right_reverse, &mut self.right_sort_flags),
        ] {
            let index = db.get_i64(key, "SortMode", *sort as i64);
            if let Some(mode) = SortBy::ALL.get(index as usize) { *sort = *mode; }
            *reverse = db.get_bool(key, "ReverseSortOrder", *reverse);
            flags.0 = db.get_bool(key, "DirectoriesFirst", flags.0);
            flags.1 = db.get_bool(key, "SelectedFirst", flags.1);
            flags.2 = db.get_bool(key, "SortGroups", flags.2);
        }
    }

    pub fn write_panel_sort_state(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        for (key, sort, reverse, flags) in [
            ("Panel.Left", self.left_sort, self.left_reverse, self.left_sort_flags),
            ("Panel.Right", self.right_sort, self.right_reverse, self.right_sort_flags),
        ] {
            db.set_i64(key, "SortMode", sort as i64)?;
            db.set_bool(key, "ReverseSortOrder", reverse)?;
            db.set_bool(key, "DirectoriesFirst", flags.0)?;
            db.set_bool(key, "SelectedFirst", flags.1)?;
            db.set_bool(key, "SortGroups", flags.2)?;
        }
        Ok(())
    }

    pub fn read_sort_layers(&mut self, db: &crate::configdb::ConfigDb) {
        for (index, layers) in self.sort_layers.iter_mut().enumerate() {
            let Some(text) = db.get_string(SORT_LAYERS_KEY, &index.to_string()) else { continue };
            let parsed: Vec<_> = text.split_whitespace().filter_map(|token| {
                let (sort, order) = token.split_once(":O")?;
                let mode = SortBy::ALL.get(sort.strip_prefix('S')?.parse::<usize>().ok()?)?;
                let order = match order.parse::<u8>().ok()? { 1 => SortOrder::Keep, 2 => SortOrder::Ascend, 3 => SortOrder::Descend, _ => return None };
                Some(SortLayer { by: *mode, order })
            }).collect();
            if !parsed.is_empty() { *layers = parsed; }
        }
    }

    pub fn write_sort_layers(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        for (index, layers) in self.sort_layers.iter().enumerate() {
            let default = default_sort_layers(SortBy::ALL[index]);
            if *layers == default { db.delete_string(SORT_LAYERS_KEY, &index.to_string())?; continue; }
            let text = layers.iter().map(|layer| format!("S{}:O{}", layer.by as usize, match layer.order { SortOrder::Keep => 1, SortOrder::Ascend => 2, SortOrder::Descend => 3 })).collect::<Vec<_>>().join(" ");
            db.set_string(SORT_LAYERS_KEY, &index.to_string(), &text)?;
        }
        Ok(())
    }
}

fn set_read_only_bit(lock: i64, bit: i64, on: bool) -> i64 {
    if on {
        lock | bit
    } else {
        lock & !bit
    }
}

/// `0` and `1` are stored bools. `-1` means the row is missing.
fn interface_row_stored(db: &crate::configdb::ConfigDb, key: &str, name: &str) -> bool {
    db.get_i64(key, name, -1) != -1
}

fn default_help_url_rule() -> i64 { 1 }

impl Default for Config {
    fn default() -> Self {
        Self {
            left_path: None,
            right_path: None,
            left_mode: 3,
            right_mode: 3,
            left_sort: SortBy::Name,
            right_sort: SortBy::Name,
            left_reverse: false,
            right_reverse: false,
            sort_layers: SortBy::ALL.into_iter().map(default_sort_layers).collect(),
            sort_group_rules: Vec::new(),
            mask_groups: Default::default(),
            left_sort_flags: (true, false, false),
            right_sort_flags: (true, false, false),
            left_hidden: false,
            right_hidden: false,
            split: 50,
            width_decrement: None,
            height_decrements: [0; 2],
            fullscreen_help: false,
            help_url_rule: default_help_url_rule(),
            show_clock: true,
            show_keybar: true,
            use_mouse: true,
            confirm_quit: true,
            confirm_delete: true,
            confirm_overwrite: true,
            use_trash: true,
            select_folders: false,
            dirs_first: true,
            select_on_top: false,
            sort_groups: false,
            quote_names: true,
            tab_complete: true,
            viewer_wrap: false,
            editor_tab: 8,
            editor_backup: false,
            read_descriptions: true,
            color_scheme: "default".to_string(),
            panel_text: None,
            auto_save: false,
            system: SystemSettings::default(),
            panel: PanelSettings::default(),
            tree: TreeSettings::default(),
            find_file: Default::default(),
            interface: InterfaceSettings::default(),
            language: LanguageSettings::default(),
            keybar_labels: Default::default(),
            plugins_manager: PluginsManagerSettings::default(),
            dialog: DialogSettings::default(),
            vmenu: VMenuSettings::default(),
            cmdline: CmdlineSettings::default(),
            autocomplete: AutoCompleteSettings::default(),
            info_panel: InfoPanelSettings::default(),
            confirmations: ConfirmationSettings::default(),
            diz: DizSettings::default(),
            viewer: ViewerSettings::default(),
            editor: EditorSettings::default(),
            panel_modes: Vec::new(),
            panel_filters: Default::default(),
            highlights: default_highlights(),
            trailing_highlights: Vec::new(),
            associations: Vec::new(),
            user_menu: default_user_menu(),
            multi_make_dir: false,
            multi_copy: false,
            pending_copy_history: None,
            new_folder_history: Default::default(),
            new_folder_history_dirty: [false; 2],
            live_history_db: None,
            history_cmd: Vec::new(),
            inactive_command_history: Vec::new(),
            command_metadata: Vec::new(),
            inactive_command_metadata: Vec::new(),
            history_started: crate::configdb::history_ticks(),
            own_command_times: Default::default(),
            history_folder: Vec::new(),
            history_view: Vec::new(),
            shortcuts: vec![None; 10],
            plugin_temp: true,
            plugin_proc: true,
            plugin_hello: true,
        }
    }
}

fn default_highlights() -> Vec<HighlightRule> {
    use crate::filefilterparams::attribute;
    [
        ("Hidden", "", attribute::HIDDEN, 3, 8),
        ("System", "", attribute::SYSTEM, 3, 8),
        ("Directory", "", attribute::DIRECTORY, 15, 15),
        ("", "<exec>", 0, 10, 10),
        ("", "<arc>", 0, 13, 13),
        ("", "<temp>", 0, 6, 6),
    ].into_iter().map(|(title, mask, attr, fg, cursor)| {
        let mut rule = HighlightRule {
            title: title.into(), mask: mask.into(), mask_used: !mask.is_empty(),
            attr_used: attr != 0, attr_set: attr, fg,
            ..HighlightRule::default()
        };
        for (state, color) in [(0, fg), (2, cursor)] {
            rule.colors.states[state].file.foreground = Some(u32::from(color));
            rule.colors.states[state].file.flags = 1 | 4;
        }
        rule
    }).collect()
}

fn default_user_menu() -> Vec<UserItem> {
    vec![
        UserItem {
            label: "&Shell here".into(),
            command: String::new(),
        },
        UserItem {
            label: "&Print file name".into(),
            command: "echo !.!".into(),
        },
    ]
}

fn document_from_path(path: &Path) -> Option<(String, Config)> {
    let bytes = crate::platform::fs::read_bytes(path).ok()?;
    let text = String::from_utf8(bytes).ok()?;
    let cfg = serde_json::from_str::<Config>(&text).ok()?;
    Some((text, cfg))
}

fn load_with(db: Option<&crate::configdb::ConfigDb>, path: &Path) -> Config {
    let mut cfg = load_document(db, path);
    cfg.left_sort_flags = (cfg.dirs_first, cfg.select_on_top, cfg.sort_groups);
    cfg.right_sort_flags = cfg.left_sort_flags;
    if let Some(db) = db {
        if let Ok(associations) = db.associations(&cfg.associations) { cfg.associations = associations; }
        cfg.read_system(db);
        let migrated = db.migrate_command_history();
        if !cfg.system.save_history {
            cfg.history_cmd.clear();
        } else if migrated.is_ok() {
            if let Ok(names) = db.command_history() {
                cfg.history_cmd = names;
            }
        }
        cfg.read_mkdir(db);
        cfg.multi_copy = db.get_bool("System", "MultiCopy", false);
        cfg.read_panel(db);
        cfg.help_url_rule = db.get_i64("Help","ActivateURL",cfg.help_url_rule);
        cfg.fullscreen_help = db.get_bool("Layout","FullscreenHelp",cfg.fullscreen_help);
        if let Some(value) = db.get_optional_i64("Layout", "WidthDecrement") {
            cfg.width_decrement = Some(value.clamp(i32::MIN as i64, i32::MAX as i64) as i32);
        }
        for (height, name) in cfg.height_decrements.iter_mut()
            .zip(["LeftHeightDecrement", "RightHeightDecrement"])
        {
            *height = db.get_i64("Layout", name, i64::from(*height))
                .clamp(0, u16::MAX as i64) as u16;
        }
        cfg.panel_filters = crate::filefilter::PanelFilters::load(db).unwrap_or_default().into();
        cfg.read_sort_layers(db);
        cfg.read_panel_sort_state(db);
        cfg.sort_group_rules = crate::filelist::read_sort_group_rules(db);
        cfg.read_tree(db);
        cfg.find_file.scope = usize::try_from(db.get_i64("System","FileSearchMode",4)).ok().filter(|n| *n < crate::findfile::SCOPES.len()).unwrap_or(4);
        cfg.find_file.folders = db.get_bool("System","FindFolders",true);
        cfg.find_file.links = db.get_bool("System","FindSymLinks",true);
        cfg.read_interface(db);
        cfg.read_language(db);
        cfg.read_plugins_manager(db);
        cfg.read_dialog(db);
        cfg.read_vmenu(db);
        cfg.read_cmdline(db);
        cfg.read_autocomplete(db);
        cfg.read_info_panel(db);
        cfg.read_confirmations(db);
        cfg.read_diz(db);
        cfg.read_viewer(db);
        cfg.read_editor(db);
        cfg.panel_modes = (0..10).map(|id| load_panel_mode(db, PanelModeSlot::Predefined(id))).collect();
        cfg.read_color_scheme(db);
        cfg.read_panel_color(db);
        if let Ok(Some(rules)) = load_highlights(db) {
            cfg.highlights = rules;
        }
        for (root, prefix) in [
            ("SortGroups", "UpperGroup"), ("SortGroups", "LowerGroup"), (HIGHLIGHT_KEY, "LastGroup"),
        ] {
            if let Ok(Some(rules)) = load_highlight_groups(db, root, prefix) {
                cfg.trailing_highlights.extend(rules);
            }
        }
        ensure_default_mask_groups(db);
        let _ = cfg.reload_mask_groups(db);
    } else {
        // No far.db: keep the dialog aligned with the fields the app already uses.
        cfg.system.delete_to_recycle_bin = cfg.use_trash;
        cfg.system.auto_save_setup = cfg.auto_save;
        cfg.panel.select_folders = cfg.select_folders;
        cfg.interface.clock = cfg.show_clock;
        cfg.interface.key_bar = cfg.show_keybar;
        cfg.interface.mouse = cfg.use_mouse;
        cfg.confirmations.delete = cfg.confirm_delete;
        cfg.confirmations.exit = cfg.confirm_quit;
    }
    cfg
}

fn load_document(db: Option<&crate::configdb::ConfigDb>, path: &Path) -> Config {
    let Some(db) = db else {
        return document_from_path(path)
            .map(|(_, cfg)| cfg)
            .unwrap_or_default();
    };
    let _ = db.import_scaffold_json(path);
    if let Some(text) = db.get_string(
        crate::configdb::SCAFFOLD_KEY,
        crate::configdb::DOCUMENT_NAME,
    ) {
        if let Ok(cfg) = serde_json::from_str::<Config>(&text) {
            return cfg;
        }
    }
    if let Some((text, cfg)) = document_from_path(path) {
        // Even an older, partial scaffold document may contain saved commands.
        // Import it before the fallback document replaces that row.
        if db.migrate_command_history().is_ok() {
            let _ = db.set_string(
                crate::configdb::SCAFFOLD_KEY, crate::configdb::DOCUMENT_NAME, &text,
            );
        }
        return cfg;
    }
    Config::default()
}

/// Keep unrelated keys from other scaffold versions. Command history in a
/// standalone JSON backup can only come from that file, never the live list.
fn setup_document(cfg: &Config, previous: Option<String>, keep_disk_history: bool) -> Result<String, String> {
    let mut document = serde_json::to_value(cfg).map_err(|err| err.to_string())?;
    if let Some(serde_json::Value::Object(old)) = previous.as_deref().and_then(|s| serde_json::from_str(s).ok()) {
        let fields = document.as_object_mut().expect("config serializes as an object");
        for (key, value) in old {
            if key != "history_cmd" || keep_disk_history {
                fields.entry(key).or_insert(value);
            }
        }
    }
    serde_json::to_string_pretty(&document).map_err(|err| err.to_string())
}

fn save_with(
    db: Option<&crate::configdb::ConfigDb>,
    path: &Path,
    cfg: &Config,
) -> Result<(), String> {
    let previous = if let Some(db) = db {
        // Retry any failed migration before overwriting the legacy list.
        db.migrate_command_history().map_err(|err| err.to_string())?;
        db.get_string(crate::configdb::SCAFFOLD_KEY, crate::configdb::DOCUMENT_NAME)
    } else {
        match crate::platform::fs::read_bytes(path) {
            Ok(bytes) => String::from_utf8(bytes).ok(),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => return Err(err.to_string()),
        }
    };
    let text = setup_document(cfg, previous, db.is_none())?;
    if let Some(db) = db {
        let imported = db
            .get_string(crate::configdb::IMPORT_KEY, crate::configdb::IMPORT_NAME)
            .as_deref()
            == Some(crate::configdb::IMPORT_MARKER);
        db.set_string(
            crate::configdb::SCAFFOLD_KEY,
            crate::configdb::DOCUMENT_NAME,
            &text,
        )
        .map_err(|err| err.to_string())?;
        cfg.write_system(db).map_err(|err| err.to_string())?;
        db.set_bool("System", "MultiCopy", cfg.multi_copy).map_err(|err|err.to_string())?;
        if let Some(name) = cfg.pending_copy_history.as_ref().filter(|_|cfg.dialog.edit_history) {
            db.save_dialog_history("Copy",name).map_err(|err|err.to_string())?;
        }
        cfg.write_mkdir(db).map_err(|err| err.to_string())?;
        cfg.write_panel(db).map_err(|err| err.to_string())?;
        db.set_i64("Help","ActivateURL",cfg.help_url_rule).map_err(|e| e.to_string())?;
        db.set_bool("Layout","FullscreenHelp",cfg.fullscreen_help).map_err(|e| e.to_string())?;
        if let Some(decrement) = cfg.width_decrement {
            db.set_i64("Layout", "WidthDecrement", i64::from(decrement)).map_err(|e| e.to_string())?;
        }
        for (height, name) in cfg.height_decrements.iter().zip(["LeftHeightDecrement", "RightHeightDecrement"]) {
            db.set_i64("Layout", name, i64::from(*height)).map_err(|e| e.to_string())?;
        }
        cfg.write_sort_layers(db).map_err(|err| err.to_string())?;
        cfg.write_panel_sort_state(db).map_err(|err| err.to_string())?;
        cfg.write_tree(db).map_err(|err| err.to_string())?;
        db.set_i64("System","FileSearchMode",cfg.find_file.scope as i64).map_err(|e|e.to_string())?;
        db.set_bool("System","FindFolders",cfg.find_file.folders).map_err(|e|e.to_string())?;
        db.set_bool("System","FindSymLinks",cfg.find_file.links).map_err(|e|e.to_string())?;
        cfg.write_interface(db).map_err(|err| err.to_string())?;
        cfg.write_language(db).map_err(|err| err.to_string())?;
        cfg.write_plugins_manager(db)
            .map_err(|err| err.to_string())?;
        cfg.write_dialog(db).map_err(|err| err.to_string())?;
        cfg.write_vmenu(db).map_err(|err| err.to_string())?;
        cfg.write_cmdline(db).map_err(|err| err.to_string())?;
        cfg.write_autocomplete(db).map_err(|err| err.to_string())?;
        cfg.write_info_panel(db).map_err(|err| err.to_string())?;
        cfg.write_confirmations(db).map_err(|err| err.to_string())?;
        cfg.write_diz(db).map_err(|err| err.to_string())?;
        cfg.write_viewer(db).map_err(|err| err.to_string())?;
        cfg.write_editor(db).map_err(|err| err.to_string())?;
        if cfg.panel_filters.dirty { cfg.panel_filters.save(db).map_err(|err| err.to_string())?; }
        save_highlights(db, &cfg.highlights).map_err(|err| err.to_string())?;
        cfg.write_colors(db).map_err(|err| err.to_string())?;
        if imported {
            return Ok(());
        }
    }
    crate::platform::fs::write_bytes(path, text.as_bytes()).map_err(|err| err.to_string())
}

impl Config {
    pub fn load() -> Self {
        let path = crate::platform::env::config_file();
        match crate::configdb::ConfigDb::open() {
            Ok(db) => {
                let mut config = load_with(Some(&db), &path);
                config.live_history_db = Some(crate::platform::env::config_dir().join("far.db"));
                config
            }
            Err(_) => load_with(None, &path),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let path = crate::platform::env::config_file();
        match crate::configdb::ConfigDb::open() {
            Ok(db) => save_with(Some(&db), &path, self),
            Err(_) => {
                crate::platform::env::ensure_dirs();
                save_with(None, &path, self)
            }
        }
    }

    pub fn palette(&self) -> palette::Palette {
        let mut pal = palette::scheme(&self.color_scheme);
        if let Some((fg, bg)) = self.panel_text {
            pal.panel = palette::s(fg, bg);
        }
        pal
    }

    /// A known scheme is `Colors` / `Scheme`. A set panel color is the `Panel.Text` blob.
    /// This does not write `Scaffold` / `color_scheme`.
    pub(crate) fn write_colors(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        if crate::colors::is_scheme(&self.color_scheme) {
            db.set_string(COLOR_SCHEME_KEY, COLOR_SCHEME_NAME, &self.color_scheme)?;
        }
        if let Some((fg, bg)) = self.panel_text {
            db.set_color("Panel.Text", &palette::index_color(fg, bg))?;
        }
        Ok(())
    }

    /// A stored scheme replaces the document. A missing row keeps the document value.
    /// This is not `Scaffold` / `color_scheme`, which is the one-time import snapshot.
    pub(crate) fn read_color_scheme(&mut self, db: &crate::configdb::ConfigDb) {
        let Some(scheme) = db.get_string(COLOR_SCHEME_KEY, COLOR_SCHEME_NAME) else {
            return;
        };
        if crate::colors::is_scheme(&scheme) {
            self.color_scheme = scheme;
        }
    }

    /// A missing `Panel.Text` row leaves the scheme's panel colors in place.
    pub(crate) fn read_panel_color(&mut self, db: &crate::configdb::ConfigDb) {
        self.panel_text = db
            .get_color("Panel.Text")
            .as_deref()
            .and_then(palette::color_indexes);
    }

    /// Indexes outside 0..=15 clamp. `Panel.Text` also updates [`Self::palette`].
    pub(crate) fn set_color_index(
        &mut self,
        db: &crate::configdb::ConfigDb,
        name: &str,
        fg: i64,
        bg: i64,
    ) -> std::io::Result<()> {
        let fg = clamp_color_index(fg);
        let bg = clamp_color_index(bg);
        db.set_color(name, &palette::index_color(fg, bg))?;
        if name == "Panel.Text" {
            self.panel_text = Some((fg, bg));
        }
        Ok(())
    }

    /// Stores the scheme, then writes a row for every palette field that scheme draws.
    pub(crate) fn choose_color_scheme(
        &mut self,
        db: &crate::configdb::ConfigDb,
        scheme: &str,
    ) -> std::io::Result<()> {
        if !crate::colors::is_scheme(scheme) {
            return Ok(());
        }
        db.set_string(COLOR_SCHEME_KEY, COLOR_SCHEME_NAME, scheme)?;
        self.color_scheme = scheme.to_string();
        let pal = palette::scheme(scheme);
        let mut failed = Ok(());
        for (name, fg, bg) in palette::drawn_rows(&pal) {
            if let Err(err) = self.set_color_index(db, name, i64::from(fg), i64::from(bg)) {
                failed = Err(err);
            }
        }
        failed
    }

    fn read_mkdir(&mut self, db: &crate::configdb::ConfigDb) {
        self.multi_make_dir = db.get_bool("System", "MultiMakeDir", self.multi_make_dir);
        for (i, key) in ["NewFolder", "NewFolderLinkTarget"].iter().enumerate() {
            if let Some(last) = db.last_dialog_history(key) {
                self.new_folder_history[i] = last;
            }
        }
    }

    fn write_mkdir(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        db.set_bool("System", "MultiMakeDir", self.multi_make_dir)?;
        for (i, key) in ["NewFolder", "NewFolderLinkTarget"].iter().enumerate() {
            if self.new_folder_history_dirty[i] && self.dialog.edit_history {
                db.save_dialog_history(key, &self.new_folder_history[i])?;
            }
        }
        Ok(())
    }

    /// `use_trash` follows `DeleteToRecycleBin`. `auto_save` follows `AutoSaveSetup`.
    pub(crate) fn read_system(&mut self, db: &crate::configdb::ConfigDb) {
        self.system = SystemSettings::load(db);
        self.use_trash = self.system.delete_to_recycle_bin;
        self.auto_save = self.system.auto_save_setup;
    }

    pub(crate) fn write_system(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        let mut system = self.system.clone();
        system.delete_to_recycle_bin = self.use_trash;
        system.auto_save_setup = self.auto_save;
        system.save(db)
    }

    /// `select_folders` follows `SelectFolders`. Both panels follow `ShowHidden`.
    pub(crate) fn read_panel(&mut self, db: &crate::configdb::ConfigDb) {
        self.panel = PanelSettings::load(db);
        self.select_folders = self.panel.select_folders;
        self.left_hidden = self.panel.show_hidden;
        self.right_hidden = self.panel.show_hidden;
    }

    /// `ShowHidden` is the left panel's flag after `sync_config_from_panels`.
    pub(crate) fn write_panel(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        let mut panel = self.panel.clone();
        panel.select_folders = self.select_folders;
        panel.show_hidden = self.left_hidden;
        panel.save(db)
    }

    pub(crate) fn read_tree(&mut self, db: &crate::configdb::ConfigDb) {
        self.tree = TreeSettings::load(db);
    }

    pub(crate) fn write_tree(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        self.tree.save(db)
    }

    /// Stored `Clock`, `KeyBar`, and `Mouse` replace the live flags.
    /// A missing row keeps the scaffold flag and copies it into the dialog.
    pub(crate) fn read_interface(&mut self, db: &crate::configdb::ConfigDb) {
        self.interface = InterfaceSettings::load(db);
        if interface_row_stored(db, SCREEN_KEY, "Clock") {
            self.show_clock = self.interface.clock;
        } else {
            self.interface.clock = self.show_clock;
        }
        if interface_row_stored(db, SCREEN_KEY, "KeyBar") {
            self.show_keybar = self.interface.key_bar;
        } else {
            self.interface.key_bar = self.show_keybar;
        }
        if interface_row_stored(db, INTERFACE_KEY, "Mouse") {
            self.use_mouse = self.interface.mouse;
        } else {
            self.interface.mouse = self.use_mouse;
        }
    }

    /// `Clock`, `KeyBar`, and `Mouse` are written from the live flags.
    pub(crate) fn write_interface(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        let mut interface = self.interface.clone();
        interface.clock = self.show_clock;
        interface.key_bar = self.show_keybar;
        interface.mouse = self.use_mouse;
        interface.save(db)
    }

    pub(crate) fn read_language(&mut self, db: &crate::configdb::ConfigDb) {
        self.language = LanguageSettings::load(db);
        self.keybar_labels = crate::keys::keybar::CustomLabels::load(db, &self.language.main);
    }

    pub(crate) fn write_language(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        self.language.save(db)
    }

    pub(crate) fn read_plugins_manager(&mut self, db: &crate::configdb::ConfigDb) {
        self.plugins_manager = PluginsManagerSettings::load(db);
    }

    pub(crate) fn write_plugins_manager(
        &self,
        db: &crate::configdb::ConfigDb,
    ) -> std::io::Result<()> {
        self.plugins_manager.save(db)
    }

    pub(crate) fn read_dialog(&mut self, db: &crate::configdb::ConfigDb) {
        self.dialog = DialogSettings::load(db);
    }

    pub(crate) fn write_dialog(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        self.dialog.save(db)
    }

    pub(crate) fn read_vmenu(&mut self, db: &crate::configdb::ConfigDb) {
        self.vmenu = VMenuSettings::load(db);
    }

    pub(crate) fn write_vmenu(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        self.vmenu.save(db)
    }

    pub(crate) fn read_cmdline(&mut self, db: &crate::configdb::ConfigDb) {
        self.cmdline = CmdlineSettings::load(db);
    }

    pub(crate) fn write_cmdline(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        self.cmdline.save(db)
    }

    pub(crate) fn read_autocomplete(&mut self, db: &crate::configdb::ConfigDb) {
        self.autocomplete = AutoCompleteSettings::load(db);
    }

    pub(crate) fn write_autocomplete(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        self.autocomplete.save(db)
    }

    pub(crate) fn read_info_panel(&mut self, db: &crate::configdb::ConfigDb) {
        self.info_panel = InfoPanelSettings::load(db);
    }

    pub(crate) fn write_info_panel(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        self.info_panel.save(db)
    }

    /// `Delete` and `Exit` replace `confirm_delete` and `confirm_quit`.
    /// A missing row is true, including when the JSON document said false.
    pub(crate) fn read_confirmations(&mut self, db: &crate::configdb::ConfigDb) {
        self.confirmations = ConfirmationSettings::load(db);
        self.confirm_delete = self.confirmations.delete;
        self.confirm_quit = self.confirmations.exit;
    }

    pub(crate) fn write_confirmations(
        &self,
        db: &crate::configdb::ConfigDb,
    ) -> std::io::Result<()> {
        self.confirmations.save(db)
    }

    /// Dialog OK. `checks[2]` is `RO` and does not change `confirm_overwrite`.
    pub(crate) fn apply_confirmations(&mut self, checks: &[bool]) {
        self.confirmations.apply_form(checks);
        self.confirm_delete = self.confirmations.delete;
        self.confirm_quit = self.confirmations.exit;
    }

    pub(crate) fn read_diz(&mut self, db: &crate::configdb::ConfigDb) {
        self.diz = DizSettings::load(db);
    }

    pub(crate) fn write_diz(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        self.diz.save(db)
    }

    /// `viewer_wrap` is the scaffold wrap flag. This does not read or write it.
    pub(crate) fn read_viewer(&mut self, db: &crate::configdb::ConfigDb) {
        self.viewer = ViewerSettings::load(db);
    }

    /// `SaveViewerWrapMode` is stored. It does not write `viewer_wrap` or `Wrap`.
    pub(crate) fn write_viewer(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        self.viewer.save(db)
    }

    /// `editor_backup` is the scaffold backup flag. This does not read or write it.
    pub(crate) fn read_editor(&mut self, db: &crate::configdb::ConfigDb) {
        self.editor = EditorSettings::load(db);
    }

    /// Dialog rows only. This does not write `editor_backup`, `CreateBackups`, or `editor_tab`.
    pub(crate) fn write_editor(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        self.editor.save(db)
    }

    /// Menu check. A page that is not in [`CODE_PAGES`] is not a row.
    /// The viewer page wins when both stored pages are in the list.
    pub(crate) fn selected_code_page(&self) -> Option<i64> {
        let viewer = self.viewer.default_code_page;
        if code_page_listed(viewer) {
            return Some(viewer);
        }
        let editor = self.editor.default_code_page;
        if code_page_listed(editor) {
            Some(editor)
        } else {
            None
        }
    }

    /// One listed page sets both `DefaultCodePage` fields. Text such as `UTF-8` is refused.
    pub(crate) fn choose_code_page(&mut self, id: &str) -> bool {
        let Ok(page) = id.parse::<i64>() else {
            return false;
        };
        if !code_page_listed(page) {
            return false;
        }
        self.viewer.default_code_page = page;
        self.editor.default_code_page = page;
        true
    }

    /// Writes only `DefaultCodePage` on `Viewer` and `Editor`. Other rows stay.
    pub(crate) fn write_default_code_pages(
        &self,
        db: &crate::configdb::ConfigDb,
    ) -> std::io::Result<()> {
        db.set_i64(VIEWER_KEY, "DefaultCodePage", self.viewer.default_code_page)?;
        db.set_i64(EDITOR_KEY, "DefaultCodePage", self.editor.default_code_page)?;
        Ok(())
    }

    pub(crate) fn visible_command_time(&self, isolated: bool, time: i64) -> bool {
        !isolated || time < self.history_started || self.own_command_times.contains(&time)
    }

    pub(crate) fn remember_command(&mut self, line: &str, cwd: &Path) -> std::io::Result<()> {
        if line.trim().is_empty() { return Ok(()); }
        self.history_cmd.retain(|previous| !previous.eq_ignore_ascii_case(line));
        self.history_cmd.insert(0, line.to_owned());
        self.history_cmd.truncate(crate::configdb::command_history::LIMIT);
        let locked = self.command_metadata.iter().any(|r| r.name.eq_ignore_ascii_case(line) && r.locked);
        self.command_metadata.retain(|r| !r.name.eq_ignore_ascii_case(line) && self.history_cmd.contains(&r.name));
        self.command_metadata.push(crate::command_history::Record {
            name: line.to_owned(), directory: crate::platform::path::display(cwd), locked, ..Default::default()
        });
        if self.system.save_history {
            if let Some(path) = &self.live_history_db {
                let time = crate::configdb::ConfigDb::open_at(path)?.add_command(line, &crate::platform::path::display(cwd))?;
                if self.system.isolate_command_history { self.own_command_times.insert(time); }
            }
        }
        Ok(())
    }

    pub(crate) fn switch_command_history(&mut self, persisted: Option<Vec<String>>) {
        std::mem::swap(&mut self.command_metadata, &mut self.inactive_command_metadata);
        std::mem::swap(&mut self.history_cmd, &mut self.inactive_command_history);
        if let Some(names) = persisted { self.history_cmd = names; }
    }

    pub fn push_history(list: &mut Vec<String>, value: String, cap: usize) {
        if value.trim().is_empty() {
            return;
        }
        list.retain(|v| v != &value);
        list.insert(0, value);
        list.truncate(cap);
    }

    pub fn push_path(list: &mut Vec<PathBuf>, value: PathBuf, cap: usize) {
        list.retain(|v| v != &value);
        list.insert(0, value);
        list.truncate(cap);
    }
}

pub(crate) const MASKS_KEY: &str = "Masks";
pub(crate) const MASK_GROUP_ARC: &str = "*.zip,*.rar,*.[7bgxl]z,*.[bg]zip,*.tar,*.t[agbxl]z,*.z,*.ar[cj],*.r[0-9][0-9],*.a[0-9][0-9],*.bz2,*.cab,*.jar,*.lha,*.lzh,*.ha,*.ac[bei],*.pa[ck],*.rk,*.cpio,*.rpm,*.zoo,*.hqx,*.sit,*.ice,*.uc2,*.ain,*.imp,*.777,*.ufa,*.boa,*.bs[2a],*.sea,*.[ah]pk,*.ddi,*.x2,*.rkv,*.[lw]sz,*.h[ay]p,*.lim,*.sqz,*.chz,*.aa[br],*.zst";
pub(crate) const MASK_GROUP_TEMP: &str = "*.bak,*.tmp";
pub(crate) const MASK_GROUP_EXEC: &str = "*.exe,*.cmd,*.bat,*.com,%PATHEXT%";

pub(crate) fn insert_mask_group(
    db: &crate::configdb::ConfigDb,
    name: &str,
    masks: &str,
) -> std::io::Result<()> {
    db.set_string(MASKS_KEY, name, masks)
}

pub(crate) fn delete_mask_group(db: &crate::configdb::ConfigDb, name: &str) -> std::io::Result<()> {
    db.delete_string(MASKS_KEY, name)
}

/// Ctrl+R. Rewrites `arc`, `temp`, and `exec`. Other names stay.
pub(crate) fn restore_mask_groups(db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
    db.set_string(MASKS_KEY, "arc", MASK_GROUP_ARC)?;
    db.set_string(MASKS_KEY, "temp", MASK_GROUP_TEMP)?;
    db.set_string(MASKS_KEY, "exec", MASK_GROUP_EXEC)?;
    Ok(())
}

fn ensure_default_mask_groups(db: &crate::configdb::ConfigDb) {
    let Ok(rows) = db.list_strings(MASKS_KEY) else {
        return;
    };
    if rows.is_empty() {
        let _ = restore_mask_groups(db);
    }
}

const PANEL_MODES_KEY: &str = "panelmodes";
const CUSTOM_MODES_KEY: &str = "CustomModes";
const MODE_VALUE_NAMES: [&str; 5] = [
    "Name",
    "ColumnTitles",
    "ColumnWidths",
    "StatusColumnTitles",
    "StatusColumnWidths",
];
/// Checkbox order. Bit 4 is unused, so files-lower is 32 and upper-to-lower is 64.
const MODE_FLAG_BITS: [i64; 6] = [1, 2, 4, 8, 32, 64];

/// One Far panel view mode. A missing row is empty, not a built-in column layout.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PanelMode {
    pub name: String,
    pub column_titles: String,
    pub column_widths: String,
    pub status_column_titles: String,
    pub status_column_widths: String,
    pub flags: i64,
    pub(crate) stored: bool,
}

/// `Predefined` is the Far mode id (`3` is Full). `Custom` is the index under `CustomModes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelModeSlot {
    Predefined(u8),
    Custom(usize),
}

impl PanelMode {
    /// Edits are name, column types, widths, status types, status widths.
    /// Checks follow the six flag boxes. A short slice keeps the remaining fields empty.
    pub(crate) fn from_form(texts: &[String], checks: &[bool]) -> Self {
        let text = |index: usize| texts.get(index).cloned().unwrap_or_default();
        let mut flags = 0i64;
        for (index, bit) in MODE_FLAG_BITS.iter().copied().enumerate() {
            if checks.get(index).copied().unwrap_or(false) {
                flags |= bit;
            }
        }
        Self {
            name: text(0),
            column_titles: text(1),
            column_widths: text(2),
            status_column_titles: text(3),
            status_column_widths: text(4),
            flags,
            stored: true,
        }
    }

    pub(crate) fn checks(&self) -> [bool; 6] {
        MODE_FLAG_BITS.map(|bit| self.flags & bit != 0)
    }

    fn strings(&self) -> [&str; 5] {
        [
            &self.name,
            &self.column_titles,
            &self.column_widths,
            &self.status_column_titles,
            &self.status_column_widths,
        ]
    }
}

/// Display index of a built-in mode. Full (`3`) is index 2. Alternative (`0`) is index 9.
pub(crate) fn display_index(mode_id: u8) -> usize {
    match mode_id {
        0 => 9,
        1..=9 => mode_id as usize - 1,
        _ => 2,
    }
}

pub(crate) fn load_panel_mode(db: &crate::configdb::ConfigDb, slot: PanelModeSlot) -> PanelMode {
    let Ok(Some(key)) = mode_key(db, slot, false) else {
        return PanelMode::default();
    };
    read_mode(db, key)
}

pub(crate) fn save_panel_mode(
    db: &crate::configdb::ConfigDb,
    slot: PanelModeSlot,
    mode: &PanelMode,
) -> std::io::Result<()> {
    let Some(key) = mode_key(db, slot, true)? else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            "panel mode key was not created",
        ));
    };
    write_mode(db, key, mode)
}

/// Custom modes only. A predefined slot, including Brief, is left untouched.
pub(crate) fn delete_panel_mode(
    db: &crate::configdb::ConfigDb,
    slot: PanelModeSlot,
) -> std::io::Result<bool> {
    let PanelModeSlot::Custom(index) = slot else {
        return Ok(false);
    };
    let mut modes = custom_modes(db)?;
    if index >= modes.len() {
        return Ok(false);
    }
    let Some(root) = db.child_key(0, PANEL_MODES_KEY, false)? else {
        return Ok(false);
    };
    let Some(custom) = db.child_key(root, CUSTOM_MODES_KEY, false)? else {
        return Ok(false);
    };
    modes.remove(index);
    if modes.is_empty() {
        db.delete_key(custom)?;
        return Ok(true);
    }
    for (i, mode) in modes.iter().enumerate() {
        let Some(key) = db.child_key(custom, &i.to_string(), true)? else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                "custom mode key was not created",
            ));
        };
        write_mode(db, key, mode)?;
    }
    if let Some(tail) = db.child_key(custom, &modes.len().to_string(), false)? {
        db.delete_key(tail)?;
    }
    Ok(true)
}

pub(crate) fn custom_modes(db: &crate::configdb::ConfigDb) -> std::io::Result<Vec<PanelMode>> {
    let Some(root) = db.child_key(0, PANEL_MODES_KEY, false)? else {
        return Ok(Vec::new());
    };
    let Some(custom) = db.child_key(root, CUSTOM_MODES_KEY, false)? else {
        return Ok(Vec::new());
    };
    let mut modes = Vec::new();
    let mut index = 0usize;
    loop {
        let Some(key) = db.child_key(custom, &index.to_string(), false)? else {
            break;
        };
        modes.push(read_mode(db, key));
        index += 1;
    }
    Ok(modes)
}

fn mode_key(
    db: &crate::configdb::ConfigDb,
    slot: PanelModeSlot,
    create: bool,
) -> std::io::Result<Option<i64>> {
    let Some(root) = db.child_key(0, PANEL_MODES_KEY, create)? else {
        return Ok(None);
    };
    match slot {
        PanelModeSlot::Predefined(id) => db.child_key(root, &id.to_string(), create),
        PanelModeSlot::Custom(index) => {
            let Some(custom) = db.child_key(root, CUSTOM_MODES_KEY, create)? else {
                return Ok(None);
            };
            db.child_key(custom, &index.to_string(), create)
        }
    }
}

fn read_mode(db: &crate::configdb::ConfigDb, key: i64) -> PanelMode {
    let text = |name: &str| match db.get_value(key, name) {
        Some(crate::configdb::StoredValue::Text(text)) => text,
        _ => String::new(),
    };
    let flags = match db.get_value(key, "Flags") {
        Some(crate::configdb::StoredValue::Integer(value)) => value,
        _ => 0,
    };
    PanelMode {
        name: text("Name"),
        column_titles: text("ColumnTitles"),
        column_widths: text("ColumnWidths"),
        status_column_titles: text("StatusColumnTitles"),
        status_column_widths: text("StatusColumnWidths"),
        flags,
        stored: true,
    }
}

fn write_mode(db: &crate::configdb::ConfigDb, key: i64, mode: &PanelMode) -> std::io::Result<()> {
    for (name, value) in MODE_VALUE_NAMES.iter().copied().zip(mode.strings()) {
        db.set_value(
            key,
            name,
            &crate::configdb::StoredValue::Text(value.to_string()),
        )?;
    }
    db.set_value(
        key,
        "Flags",
        &crate::configdb::StoredValue::Integer(mode.flags),
    )
}

const HIGHLIGHT_KEY: &str = "Highlight";
const HIGHLIGHT_COLOR_NAMES: [&str; 8] = [
    "NormalColor",
    "SelectedColor",
    "CursorColor",
    "SelectedCursorColor",
    "MarkCharNormalColor",
    "MarkCharSelectedColor",
    "MarkCharCursorColor",
    "MarkCharSelectedCursorColor",
];

/// `None` when the `Highlight` key is absent, so boot keeps the current rules.
/// Children named `GroupN` replace those rules, ordered by `N`, holes included.
pub(crate) fn load_highlights(
    db: &crate::configdb::ConfigDb,
) -> std::io::Result<Option<Vec<HighlightRule>>> {
    load_highlight_groups(db, HIGHLIGHT_KEY, "Group")
}

fn load_highlight_groups(
    db: &crate::configdb::ConfigDb, root_name: &str, prefix: &str,
) -> std::io::Result<Option<Vec<HighlightRule>>> {
    let Some(root) = db.child_key(0, root_name, false)? else {
        return Ok(None);
    };
    let mut indexed = Vec::new();
    for (id, name) in db.list_children(root)? {
        if let Some(index) = group_index(&name, prefix) {
            indexed.push((index, id));
        }
    }
    indexed.sort_by_key(|(index, _)| *index);
    let mut rules = Vec::with_capacity(indexed.len());
    for (_, id) in indexed {
        rules.push(read_highlight(db, id));
    }
    Ok(Some(rules))
}

/// Rewrite `Highlight` / `Group0..` with no holes. Does not create sort groups.
pub(crate) fn save_highlights(
    db: &crate::configdb::ConfigDb,
    rules: &[HighlightRule],
) -> std::io::Result<()> {
    let Some(root) = db.child_key(0, HIGHLIGHT_KEY, true)? else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            "highlight key was not created",
        ));
    };
    let previous = db.list_children(root)?;
    for (index, rule) in rules.iter().enumerate() {
        let Some(key) = db.child_key(root, &format!("Group{index}"), true)? else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                "highlight group was not created",
            ));
        };
        write_highlight(db, key, rule)?;
    }
    for (id, name) in previous {
        if group_index(&name, "Group").is_some_and(|index| index >= rules.len()) {
            db.delete_key(id)?;
        }
    }
    Ok(())
}

fn group_index(name: &str, prefix: &str) -> Option<usize> {
    let rest = name.strip_prefix(prefix)?;
    if rest.is_empty() || !rest.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    rest.parse().ok()
}

fn read_highlight(db: &crate::configdb::ConfigDb, key: i64) -> HighlightRule {
    let params = crate::filefilterparams::FileFilterParams::load_from_config(db, key);
    let mut rule = HighlightRule::from_filter(params);
    let fg = db
        .get_blob(key, "NormalColor")
        .as_deref()
        .and_then(palette::color_indexes)
        .map(|(fg, _)| fg)
        .unwrap_or(0);
    let continue_processing = matches!(
        db.get_value(key, "ContinueProcessing"),
        Some(crate::configdb::StoredValue::Integer(value)) if value != 0
    );
    rule.fg = fg;
    rule.mark = match db.get_value(key, "Mark") {
        Some(crate::configdb::StoredValue::Text(mark)) => mark,
        _ => match db.get_value(key, "MarkChar") {
            Some(crate::configdb::StoredValue::Integer(value)) => {
                char::from_u32(value as u32 & 0xffff).filter(|&ch| ch != '\0')
                    .into_iter().collect()
            }
            _ => String::new(),
        },
    };
    rule.continue_processing = continue_processing;
    rule.legacy_fg = false;
    rule.colors.mark = rule.mark.clone();
    let mark_char = match db.get_value(key, "MarkChar") {
        Some(crate::configdb::StoredValue::Integer(value)) => Some(value as u32),
        _ => None,
    };
    rule.colors.inherit_mark = mark_char.is_none_or(|value| (value >> 16) & 0xff == 0xff);
    for (index, name) in HIGHLIGHT_COLOR_NAMES.iter().enumerate() {
        if let Some(blob) = db.get_blob(key, name) {
            let color = read_rule_color(&blob);
            if index < 4 { rule.colors.states[index].file = color; }
            else { rule.colors.states[index - 4].mark = color; }
            rule.raw_colors[index] = Some(blob);
        }
    }
    rule.loaded_colors = rule.colors.clone();
    rule
}

fn write_highlight(
    db: &crate::configdb::ConfigDb,
    key: i64,
    rule: &HighlightRule,
) -> std::io::Result<()> {
    let text = |name: &str, value: &str| {
        db.set_value(
            key,
            name,
            &crate::configdb::StoredValue::Text(value.to_string()),
        )
    };
    let int = |name: &str, value: i64| {
        db.set_value(key, name, &crate::configdb::StoredValue::Integer(value))
    };
    rule.filter_params().save_to_config(db, key)?;
    text("Mark", &rule.mark)?;
    let mark_char = rule.mark.chars().next().map(|ch| ch as u32 as i64).unwrap_or(0);
    let inherit_mark = rule.colors.inherit_mark
        && (rule.mark.is_empty() || !rule.colors.mark.is_empty());
    int("MarkChar", mark_char | if inherit_mark { 0xff0000 } else { 0 })?;
    int(
        "ContinueProcessing",
        if rule.continue_processing { 1 } else { 0 },
    )?;
    let fg = rule.fg.min(15);
    for (index, name) in HIGHLIGHT_COLOR_NAMES.iter().copied().enumerate() {
        let color = if index < 4 { rule.colors.states[index].file }
            else { rule.colors.states[index - 4].mark };
        let loaded_color = if index < 4 { rule.loaded_colors.states[index].file }
            else { rule.loaded_colors.states[index - 4].mark };
        if color == loaded_color {
            if let Some(raw) = &rule.raw_colors[index] {
                db.set_blob(key, name, raw)?;
                continue;
            }
        }
        let blob = if index == 0 && color == crate::filefilterparams::RuleColor::default() && rule.legacy_fg {
            palette::index_color(fg, 1)
        } else { write_rule_color(color) };
        db.set_blob(key, name, &blob)?;
    }
    Ok(())
}

fn read_rule_color(blob: &[u8]) -> crate::filefilterparams::RuleColor {
    use crate::filefilterparams::RuleColor;
    if blob.len() < 24 { return RuleColor::default(); }
    let flags = u64::from_le_bytes(blob[..8].try_into().unwrap());
    let channel = |start| {
        let value = u32::from_le_bytes(blob[start..start + 4].try_into().unwrap());
        (value >> 24 != 0).then_some(value)
    };
    let foreground = channel(8);
    let background = channel(12);
    if foreground == Some(0xff00_0000) && background == Some(0xff00_0000) {
        return RuleColor { foreground: None, background: None,
            underline: channel(16), flags, defined: true };
    }
    RuleColor { foreground, background, underline: channel(16), flags, defined: true }
}

fn write_rule_color(color: crate::filefilterparams::RuleColor) -> [u8; 24] {
    if color == crate::filefilterparams::RuleColor::default() {
        return palette::index_color(0, 0);
    }
    let mut blob = [0u8; 24];
    let inferred_flags = (color.foreground.is_some_and(|value| value <= 0xff) as u64)
        | ((color.background.is_some_and(|value| value <= 0xff) as u64) << 1)
        | ((color.underline.is_some_and(|value| value <= 0xff) as u64) << 3);
    blob[..8].copy_from_slice(&(if color.flags == 0 { inferred_flags } else { color.flags }).to_le_bytes());
    for (offset, value) in [(8, color.foreground), (12, color.background), (16, color.underline)] {
        if let Some(value) = value {
            blob[offset..offset + 4].copy_from_slice(&(if value <= 0xff { value | 0xff00_0000 } else { value }).to_le_bytes());
        }
    }
    blob
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{
        delete_mask_group, insert_mask_group, load_with, restore_mask_groups, save_with,
        COLOR_SCHEME_KEY, COLOR_SCHEME_NAME, AutoCompleteSettings, CmdlineSettings, Config,
        ConfirmationSettings, DialogSettings,
        DizSettings, EditorSettings, InfoPanelSettings, InterfaceSettings, LanguageSettings,
        PanelSettings, PluginsManagerSettings, SystemSettings, TreeSettings, VMenuSettings,
        ViewerSettings,
    };
    use crate::configdb::{
        ConfigDb, StoredValue, DOCUMENT_NAME, IMPORT_KEY, IMPORT_MARKER, IMPORT_NAME, SCAFFOLD_KEY,
    };

    // Normalize dialog controls for the existing settings-schema assertions.
    fn option_fields(dialog: &crate::dialog::Dialog) -> crate::widgets::Form {
        use crate::dialog::Control;
        use crate::widgets::{Button, Field, Form};
        let mut fields = Vec::new();
        let mut buttons = Vec::new();
        let mut button = 0;
        for (id, item) in dialog.items() {
            let label = item.label.clone();
            fields.push(match &item.control {
                Control::Label => Field::Label(label),
                Control::Edit(edit) => Field::Edit {
                    value: edit.text.clone(),
                    cursor: edit.cursor,
                },
                Control::Checkbox(value) => Field::Check {
                    label,
                    value: *value,
                    disabled: !dialog.enabled(id),
                },
                Control::Combo(choice) => Field::Combo {
                    label,
                    value: choice.value_at(choice.selected),
                    items: choice
                        .items
                        .iter()
                        .enumerate()
                        .map(|(i, s)| (choice.value_at(i), s.clone()))
                        .collect(),
                },
                Control::Separator if !label.is_empty() => Field::Label(label),
                Control::Separator | Control::User(_) => continue,
                Control::Button(_) => {
                    if dialog.default_button() == Some(id) {
                        button = buttons.len();
                    }
                    buttons.push(Button { label });
                    continue;
                }
                control => panic!("unexpected settings control {control:?}"),
            });
        }
        Form {
            id: dialog.id.clone(),
            title: dialog.title.clone(),
            warn: false,
            width: dialog.width,
            fields,
            buttons,
            focus: 0,
            button,
        }
    }

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(label: &str) -> Self {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0);
            let dir = crate::platform::env::temp_dir().join(format!("rc-config-{label}-{stamp}"));
            crate::platform::fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = crate::platform::fs::remove_tree(&self.0);
        }
    }

    #[test]
    fn layout_rows_override_legacy_split_and_round_trip() {
        let scratch = Scratch::new("panel-layout");
        let path = scratch.0.join("config.json");
        let db = ConfigDb::open_at(&scratch.0.join("far.db")).unwrap();
        db.set_i64("Layout", "WidthDecrement", -1).unwrap();
        db.set_i64("Layout", "LeftHeightDecrement", 2).unwrap();
        let mut cfg = load_with(Some(&db), &path);
        assert_eq!(cfg.width_decrement, Some(-1));
        assert_eq!(cfg.height_decrements, [2, 0]);
        cfg.width_decrement = Some(4);
        cfg.height_decrements = [5, 3];
        save_with(Some(&db), &path, &cfg).unwrap();
        assert_eq!(db.get_i64("Layout", "WidthDecrement", 0), 4);
        assert_eq!(db.get_i64("Layout", "LeftHeightDecrement", 0), 5);
        assert_eq!(db.get_i64("Layout", "RightHeightDecrement", 0), 3);
    }

    fn sample() -> Config {
        let mut cfg = Config::default();
        cfg.color_scheme = "from-file".into();
        cfg.show_clock = false;
        cfg
    }

    #[test]
    fn config_load_passes_saved_predefined_mode_to_file_list() {
        let scratch = Scratch::new("mode-render");
        let db = ConfigDb::open_at(&scratch.0.join("far.db")).unwrap();
        let mut saved = super::PanelMode::default();
        saved.column_titles = "N,S,Z".into();
        saved.column_widths = "0,6,50%".into();
        saved.status_column_titles = "N,S".into();
        saved.status_column_widths = "0,6".into();
        super::save_panel_mode(&db, super::PanelModeSlot::Predefined(3), &saved).unwrap();
        let cfg = load_with(Some(&db), &scratch.0.join("config.json"));
        let opt = crate::state::list_opt(&cfg, true);
        let list = crate::filelist::FileList::open(crate::filelist::Place::Temp { title: "test".into(), items: Vec::new() }, opt, 3);
        assert_eq!(list.panel_mode().columns.iter().map(|c| c.kind).collect::<Vec<_>>(), vec![crate::filelist::Col::Name, crate::filelist::Col::Size, crate::filelist::Col::Desc]);
    }

    #[test]
    fn saved_empty_mode_can_clear_builtin_fullscreen_flag() {
        let scratch = Scratch::new("mode-flags");
        let db = ConfigDb::open_at(&scratch.0.join("far.db")).unwrap();
        super::save_panel_mode(&db, super::PanelModeSlot::Predefined(5), &super::PanelMode::default()).unwrap();
        let cfg = load_with(Some(&db), &scratch.0.join("config.json"));
        let list = crate::filelist::FileList::open(crate::filelist::Place::Temp { title: "test".into(), items: Vec::new() }, crate::state::list_opt(&cfg, true), 5);
        assert!(!list.panel_mode().full_screen);
    }

    #[test]
    fn load_imports_file_then_prefers_scaffold_document() {
        let scratch = Scratch::new("load");
        let db = ConfigDb::open_at(&scratch.0.join("far.db")).unwrap();
        let path = scratch.0.join("config.json");
        let text = serde_json::to_string_pretty(&sample()).unwrap();
        crate::platform::fs::write_bytes(&path, text.as_bytes()).unwrap();

        let loaded = load_with(Some(&db), &path);
        assert_eq!(loaded.color_scheme, "from-file");
        assert!(!loaded.show_clock);
        assert_eq!(
            db.get_string(SCAFFOLD_KEY, DOCUMENT_NAME).as_deref(),
            Some(text.as_str())
        );
        assert_eq!(
            db.get_string(SCAFFOLD_KEY, "color_scheme").as_deref(),
            Some("from-file")
        );
        assert_eq!(
            db.get_string(SCAFFOLD_KEY, "show_clock").as_deref(),
            Some("false")
        );
        assert_eq!(
            db.get_string(SCAFFOLD_KEY, "left_mode").as_deref(),
            Some("3")
        );
        assert_eq!(db.get_string(SCAFFOLD_KEY, "left_path"), None);
        assert_eq!(db.get_string(SCAFFOLD_KEY, "highlights"), None);
        assert_eq!(
            db.get_string(IMPORT_KEY, IMPORT_NAME).as_deref(),
            Some(IMPORT_MARKER)
        );

        let mut stored = loaded;
        stored.color_scheme = "from-db".into();
        db.set_string(
            SCAFFOLD_KEY,
            DOCUMENT_NAME,
            &serde_json::to_string_pretty(&stored).unwrap(),
        )
        .unwrap();
        let mut rewritten = sample();
        rewritten.color_scheme = "file-again".into();
        crate::platform::fs::write_bytes(
            &path,
            serde_json::to_string_pretty(&rewritten).unwrap().as_bytes(),
        )
        .unwrap();

        let loaded = load_with(Some(&db), &path);
        assert_eq!(loaded.color_scheme, "from-db");
        assert_eq!(
            db.get_string(SCAFFOLD_KEY, "color_scheme").as_deref(),
            Some("from-file")
        );
    }

    #[test]
    fn invalid_scaffold_document_falls_back_to_the_json_file() {
        let scratch = Scratch::new("repair");
        let db = ConfigDb::open_at(&scratch.0.join("far.db")).unwrap();
        let path = scratch.0.join("config.json");
        let text = serde_json::to_string_pretty(&sample()).unwrap();
        crate::platform::fs::write_bytes(&path, text.as_bytes()).unwrap();
        assert_eq!(load_with(Some(&db), &path).color_scheme, "from-file");

        db.set_string(SCAFFOLD_KEY, DOCUMENT_NAME, "not-json")
            .unwrap();
        let loaded = load_with(Some(&db), &path);
        assert_eq!(loaded.color_scheme, "from-file");
        assert_eq!(
            db.get_string(SCAFFOLD_KEY, DOCUMENT_NAME).as_deref(),
            Some(text.as_str())
        );
    }

    #[test]
    fn save_skips_json_after_the_import_marker() {
        let scratch = Scratch::new("save");
        let db = ConfigDb::open_at(&scratch.0.join("far.db")).unwrap();
        let path = scratch.0.join("config.json");
        let text = serde_json::to_string_pretty(&sample()).unwrap();
        crate::platform::fs::write_bytes(&path, text.as_bytes()).unwrap();
        let mut cfg = load_with(Some(&db), &path);
        let before = crate::platform::fs::read_bytes(&path).unwrap();

        cfg.show_clock = true;
        save_with(Some(&db), &path, &cfg).unwrap();
        assert_eq!(crate::platform::fs::read_bytes(&path).unwrap(), before);
        let stored = db.get_string(SCAFFOLD_KEY, DOCUMENT_NAME).unwrap();
        let parsed: Config = serde_json::from_str(&stored).unwrap();
        assert!(parsed.show_clock);
        assert_eq!(parsed.color_scheme, "from-file");

        crate::platform::fs::remove_file(&path).unwrap();
        save_with(Some(&db), &path, &cfg).unwrap();
        assert!(!crate::platform::fs::exists(&path));
    }

    #[test]
    fn save_still_writes_json_before_the_marker() {
        let scratch = Scratch::new("pre");
        let db = ConfigDb::open_at(&scratch.0.join("far.db")).unwrap();
        let path = scratch.0.join("config.json");
        let mut cfg = Config::default();
        cfg.color_scheme = "both".into();
        save_with(Some(&db), &path, &cfg).unwrap();
        assert_eq!(db.get_string(IMPORT_KEY, IMPORT_NAME), None);
        let stored = db.get_string(SCAFFOLD_KEY, DOCUMENT_NAME).unwrap();
        assert!(stored.contains("both"));
        let file = String::from_utf8(crate::platform::fs::read_bytes(&path).unwrap()).unwrap();
        assert_eq!(file, stored);
    }

    #[test]
    fn save_setup() {
        let scratch = Scratch::new("setup");
        let path = scratch.0.join("far.db");
        let json = scratch.0.join("config.json");
        let mut cfg = Config::default();
        cfg.use_trash = false;
        cfg.color_scheme = "black".into();
        cfg.panel_text = Some((11, 4));
        cfg.highlights = vec![super::HighlightRule {
            mask: "*.log".into(),
            fg: 10,
            ..super::HighlightRule::default()
        }];
        {
            let db = ConfigDb::open_at(&path).unwrap();
            save_with(Some(&db), &json, &cfg).unwrap();
        }
        let db = ConfigDb::open_at(&path).unwrap();
        assert!(
            !db.get_bool("System", "DeleteToRecycleBin", true),
            "DeleteToRecycleBin follows use_trash"
        );
        assert_eq!(
            db.get_string(COLOR_SCHEME_KEY, COLOR_SCHEME_NAME).as_deref(),
            Some("black")
        );
        assert_eq!(
            db.get_string(SCAFFOLD_KEY, "color_scheme"),
            None,
            "the live scheme is Colors/Scheme, not the import snapshot"
        );
        assert_eq!(
            db.get_color("Panel.Text").as_deref(),
            Some(crate::palette::index_color(11, 4).as_slice())
        );
        let root = db
            .child_key(0, "Highlight", false)
            .unwrap()
            .expect("Highlight");
        let group = db
            .child_key(root, "Group0", false)
            .unwrap()
            .expect("Group0");
        assert_eq!(
            db.get_value(group, "Mask"),
            Some(StoredValue::Text("*.log".into()))
        );
        db.set_string(IMPORT_KEY, IMPORT_NAME, IMPORT_MARKER)
            .unwrap();
        let missing = scratch.0.join("not-yet.json");
        save_with(Some(&db), &missing, &cfg).unwrap();
        assert!(
            !crate::platform::fs::exists(&missing),
            "an imported database must not create config.json"
        );
    }

    #[test]
    fn missing_database_keeps_json_read_and_write() {
        let scratch = Scratch::new("json");
        let path = scratch.0.join("config.json");
        let mut cfg = Config::default();
        cfg.color_scheme = "disk".into();
        save_with(None, &path, &cfg).unwrap();
        assert_eq!(load_with(None, &path).color_scheme, "disk");
        assert_eq!(
            load_with(None, &scratch.0.join("missing.json")).color_scheme,
            Config::default().color_scheme
        );
    }

    #[test]
    fn missing_json_does_not_mark_the_database_imported() {
        let scratch = Scratch::new("empty");
        let db = ConfigDb::open_at(&scratch.0.join("far.db")).unwrap();
        let loaded = load_with(Some(&db), &scratch.0.join("config.json"));
        assert_eq!(loaded.color_scheme, Config::default().color_scheme);
        assert_eq!(db.get_string(IMPORT_KEY, IMPORT_NAME), None);
        assert_eq!(db.get_string(SCAFFOLD_KEY, DOCUMENT_NAME), None);
    }

    #[test]
    fn legacy_command_history_migrates_once_atomically_and_preserves_backup_and_locks() {
        let scratch = Scratch::new("command-migration");
        let path = scratch.0.join("config.json");
        let database = scratch.0.join("far.db");
        let db = ConfigDb::open_at(&database).unwrap();
        let inspect = rusqlite::Connection::open(&database).unwrap();
        let mut doc = serde_json::to_value(Config::default()).unwrap();
        doc["history_cmd"] = serde_json::json!(["Seed", "recent", "RECENT", "older"]);
        doc["foreign"] = serde_json::json!({"preserve":true});
        let original = doc.to_string();
        std::fs::write(&path, &original).unwrap();
        db.set_string(SCAFFOLD_KEY, DOCUMENT_NAME, &original).unwrap();
        inspect.execute_batch("INSERT INTO history VALUES
          (1,0,'',0,1,'seed',500,'','','/native'),
          (2,3,'NewFolder',0,0,'older',501,'','',''),
          (3,0,'different-key',0,0,'older',502,'','',''),
          (4,0,'',1,1,'older',503,'guid','file','data');
          CREATE TRIGGER injected BEFORE INSERT ON history WHEN NEW.name='older'
          BEGIN SELECT RAISE(ABORT,'fixture failure'); END;").unwrap();
        assert!(db.migrate_command_history().is_err());
        assert_eq!(db.command_history().unwrap(),["seed"]);
        assert_eq!(db.get_string(SCAFFOLD_KEY,DOCUMENT_NAME).unwrap(), original);
        inspect.execute_batch("DROP TRIGGER injected").unwrap();
        let loaded = load_with(Some(&db), &path);
        assert_eq!(loaded.history_cmd, ["seed","recent","older"]);
        let migrated: serde_json::Value = serde_json::from_str(&db.get_string(SCAFFOLD_KEY,DOCUMENT_NAME).unwrap()).unwrap();
        assert!(migrated.get("history_cmd").is_none());
        assert_eq!(migrated["foreign"],doc["foreign"]);
        save_with(Some(&db), &path, &loaded).unwrap();
        let after_save: serde_json::Value = serde_json::from_str(&db.get_string(SCAFFOLD_KEY,DOCUMENT_NAME).unwrap()).unwrap();
        assert_eq!(after_save["foreign"],doc["foreign"],"autosave must retain other scaffold fields");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        db.add_command("SEED","/updated").unwrap();
        let (lock, data, ticks): (i64,String,i64) = inspect.query_row(
            "SELECT lock,data,time FROM history WHERE name='SEED'",[],|r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
        assert_eq!((lock,data),(1,"/updated".into()));
        assert!(ticks>116_444_736_000_000_000);
        assert_eq!(inspect.query_row("SELECT COUNT(*) FROM history WHERE id IN (2,3,4)",[],|r|r.get::<_,i64>(0)).unwrap(),3);
        inspect.execute("DELETE FROM history WHERE kind=0 AND key='' AND type=0 AND name='older'",[]).unwrap();
        db.set_string(SCAFFOLD_KEY,DOCUMENT_NAME,&original).unwrap();
        db.migrate_command_history().unwrap();
        assert_eq!(db.command_history().unwrap(),["SEED","recent"]);
    }

    #[test]
    fn third_command_history_state_filters_other_process_writes_but_keeps_previous_sessions() {
        let scratch = Scratch::new("history-shared-profile");
        let path = scratch.0.join("far.db");
        let db = ConfigDb::open_at(&path).unwrap();
        db.set_i64("System", "SaveHistory", 2).unwrap();
        db.add_command("already present", "/before").unwrap();
        let mut app = crate::App::fresh(scratch.0.clone(), scratch.0.clone());
        app.config = load_with(Some(&db), &scratch.0.join("config.json"));
        app.config.live_history_db = Some(path);
        db.add_command("other instance", "/outside").unwrap();
        app.config.remember_command("this instance", &scratch.0).unwrap();
        crate::actions::run_menu(&mut app, "history");
        assert_eq!(app.config.history_cmd, ["this instance", "already present"]);
        crate::actions::run_menu(&mut app, "opt.system");
        crate::input::on_input(&mut app, crate::keys::Input::Key(crate::keys::Key::plain(crate::keys::BaseKey::Enter)));
        assert_eq!(db.get_i64("System", "SaveHistory", 0), 2);
        assert_eq!(load_with(Some(&db), &scratch.0.join("config.json")).history_cmd.len(), 3);
    }

    #[test]
    fn save_history_switches_isolated_lists_and_setup_never_serializes_private_commands() {
        use crate::keys::{Input, Key, BaseKey};
        let scratch=Scratch::new("command-toggle");
        let file=scratch.0.join("far.db"); let path=scratch.0.join("config.json");
        let db=ConfigDb::open_at(&file).unwrap();
        db.add_command("saved","/original").unwrap();
        let mut app=crate::App::fresh(scratch.0.clone(),scratch.0.clone());
        app.config=load_with(Some(&db), &path);
        app.config.live_history_db=Some(file);
        fn toggle(app: &mut crate::App) {
            crate::actions::run_menu(app,"opt.system");
            for _ in 0..4 { crate::input::on_input(app, Input::Key(Key::plain(BaseKey::Tab))); }
            for key in [BaseKey::Char(if app.config.system.save_history { '-' } else { '+' }),BaseKey::Enter] { crate::input::on_input(app, Input::Key(Key::plain(key))); }
        }
        assert_eq!(app.config.history_cmd,["saved"]);
        toggle(&mut app);
        assert!(!app.config.system.save_history);
        assert!(app.config.history_cmd.is_empty());
        app.cmdline.text="private fixture".into(); crate::actions::execute_cmdline(&mut app);
        assert_eq!(app.config.history_cmd,["private fixture"]);
        assert_eq!(db.command_history().unwrap(),["saved"]);
        save_with(Some(&db),&path,&app.config).unwrap();
        assert!(!db.get_string(SCAFFOLD_KEY,DOCUMENT_NAME).unwrap().contains("private fixture"));
        assert!(!std::fs::read_to_string(&path).unwrap().contains("private fixture"));
        assert!(load_with(Some(&db),&path).history_cmd.is_empty());
        toggle(&mut app);
        assert!(app.config.system.save_history);
        assert_eq!(app.config.history_cmd,["saved"]);
        toggle(&mut app); assert_eq!(app.config.history_cmd,["private fixture"]);
        toggle(&mut app); assert_eq!(load_with(Some(&db), &path).history_cmd,["saved"]);
    }

    #[test]
    fn standalone_setup_save_keeps_pre_migration_disk_history_and_excludes_session_commands() {
        let scratch=Scratch::new("command-fallback");
        let path=scratch.0.join("config.json");
        let mut doc=serde_json::to_value(Config::default()).unwrap();
        doc["history_cmd"]=serde_json::json!(["previously saved"]);
        std::fs::write(&path,doc.to_string()).unwrap();
        let mut cfg=load_with(None,&path);
        cfg.system.save_history=false;
        cfg.remember_command("private fixture",&scratch.0).unwrap();
        save_with(None,&path,&cfg).unwrap();
        let saved:serde_json::Value=serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(saved["history_cmd"],doc["history_cmd"]);
        assert!(!saved.to_string().contains("private fixture"));
    }

    #[test]
    fn submitted_command_uses_far_history_even_without_setup_autosave() {
        let scratch = Scratch::new("submitted-command");
        let file = scratch.0.join("far.db");
        let _ = ConfigDb::open_at(&file).unwrap();
        let mut app = crate::App::fresh(scratch.0.clone(), scratch.0.clone());
        app.config.live_history_db = Some(file.clone());
        app.cmdline.text = "echo first".into();
        crate::actions::execute_cmdline(&mut app);
        let db = rusqlite::Connection::open(file).unwrap();
        let row: Option<(String,String)> = rusqlite::OptionalExtension::optional(db.query_row(
            "SELECT name,data FROM history WHERE kind=0 AND key='' AND type=0 AND guid='' AND file=''", [],
            |r| Ok((r.get(0)?,r.get(1)?))
        )).unwrap();
        assert_eq!(row,Some(("echo first".into(),scratch.0.display().to_string())));
    }

    #[test]
    fn system_settings() {
        let scratch = Scratch::new("system");
        let path = scratch.0.join("far.db");
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let mut settings = SystemSettings::default();
            settings.delete_to_recycle_bin = false;
            settings.collation = 2;
            settings.case_sensitive = true;
            settings.save(&db).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert!(
                !db.get_bool("System", "DeleteToRecycleBin", true),
                "DeleteToRecycleBin must be stored, not the default"
            );
            assert_eq!(db.get_i64("System.Sort", "Collation", 0), 2);
            assert_eq!(
                db.get_string("System.Sort", "Collation"),
                None,
                "collation is an integer, not the text linguistic"
            );
            assert!(
                db.get_bool("System.Sort", "CaseSensitive", false),
                "a non-default sort flag must round-trip"
            );
            let loaded = SystemSettings::load(&db);
            assert!(!loaded.delete_to_recycle_bin);
            assert_eq!(loaded.collation, 2);
            assert!(loaded.case_sensitive);
            assert!(loaded.use_system_copy);
            assert!(!loaded.digits_as_numbers);
            assert_eq!(loaded.elevation_mode, -1);

            let mut cfg = Config::default();
            cfg.use_trash = true;
            cfg.auto_save = true;
            cfg.read_system(&db);
            assert!(!cfg.use_trash);
            assert!(!cfg.auto_save);
        }

        let empty = ConfigDb::open_at(&scratch.0.join("empty.db")).unwrap();
        let mut cfg = Config::default();
        cfg.use_trash = false;
        cfg.auto_save = true;
        cfg.read_system(&empty);
        assert!(cfg.use_trash);
        assert!(!cfg.auto_save);
        cfg.use_trash = false;
        cfg.auto_save = true;
        cfg.write_system(&empty).unwrap();
        assert!(!empty.get_bool("System", "DeleteToRecycleBin", true));
        assert!(empty.get_bool("System", "AutoSaveSetup", false));

        assert_eq!(SystemSettings::elevation_after(-1, true, true, true), -1);
        assert_eq!(
            SystemSettings::elevation_after(-1, true, false, true),
            1 | (1i64 << 31)
        );
        assert_ne!(SystemSettings::elevation_after(-1, false, true, false), -1);

        let mut app = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
        crate::actions::run_menu(&mut app, "opt.system");
        assert!(
            app.modal
                .iter()
                .all(|modal| !matches!(modal, crate::widgets::Modal::Ask(ask) if ask.id == "info")),
            "opt.system must not push an info message"
        );
        use crate::dialog::Control;
        let Some(crate::widgets::Modal::Dialog(dialog)) = app.modal.last() else {
            panic!("System settings must use the shared dialog");
        };
        assert_eq!(dialog.id, "opt.system");
        assert_eq!(dialog.title, crate::lang::msg("MConfigSystemTitle"));
        let rows: Vec<_> = dialog.items().filter_map(|(_, item)| {
            if let Control::Checkbox(checked) | Control::ThreeStateCheckbox(Some(checked)) = item.control {
                Some((item.label.clone(), checked, item.indent))
            } else { None }
        }).collect();
        let expected = [
            ("MConfigRecycleBin", true, 0), ("MConfigSystemCopy", true, 0),
            ("MConfigCopySharing", true, 0), ("MConfigScanJunction", true, 0),
            ("MConfigSaveHistory", true, 0), ("MConfigSaveFoldersHistory", true, 0),
            ("MConfigSaveViewHistory", true, 0), ("MConfigRegisteredTypes", true, 0),
            ("MConfigUpdateEnvironment", false, 0), ("MConfigElevationModify", true, 4),
            ("MConfigElevationRead", true, 4), ("MConfigElevationUsePrivileges", true, 4),
            ("MConfigSortingDigitsAsNumbers", false, 4), ("MConfigSortingCase", false, 4),
            ("MConfigAutoSave", false, 0),
        ];
        assert_eq!(rows, expected.map(|(id,value,indent)| (crate::lang::msg(id), value, indent)));
        assert!(dialog.items().any(|(_, item)| item.label == crate::lang::msg("MConfigElevation") && matches!(item.control, Control::Label)));
        assert!(dialog.items().any(|(_, item)| item.label == crate::lang::msg("MConfigSortingCollation") &&
            matches!(&item.control, Control::Combo(c) if c.selected == 2 && c.items == [
                "MConfigSortingOrdinal", "MConfigSortingInvariant", "MConfigSortingLinguistic"].map(crate::lang::msg))));
        let unsupported = std::io::ErrorKind::Unsupported;
        assert_eq!(
            crate::platform::use_registered_types().unwrap_err().kind(),
            unsupported
        );
        assert_eq!(
            crate::platform::update_environment().unwrap_err().kind(),
            unsupported
        );
        assert_eq!(crate::platform::elevate(1).unwrap_err().kind(), unsupported);
    }

    #[test]
    fn options_commands_open_item_dialogs_and_cancel_each_draft() {
        use crate::keys::{BaseKey, Input, Key};
        let scratch = Scratch::new("option-dialogs");
        let mut app = crate::App::fresh(scratch.0.clone(), scratch.0.clone());
        for id in [
            "opt.panel",
            "opt.tree",
            "opt.interface",
            "opt.plugcfg",
            "opt.plugman",
            "opt.vmenu",
            "opt.cmdline",
            "opt.info",
            "opt.confirm",
            "opt.folderinfo",
            "opt.viewer",
            "opt.editor",
        ] {
            let before = serde_json::to_value(&app.config).unwrap();
            crate::actions::run_menu(&mut app, id);
            assert!(
                matches!(app.modal.last(), Some(crate::widgets::Modal::Dialog(d)) if d.id == id),
                "{id}"
            );
            for base in [BaseKey::Char(' '), BaseKey::Esc] {
                crate::input::on_input(&mut app, Input::Key(Key::plain(base)));
            }
            // Space opens a combo dropdown. The first Escape closes that dropdown.
            if !app.modal.is_empty() {
                crate::input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Esc)));
            }
            assert!(app.modal.is_empty(), "{id}");
            assert_eq!(serde_json::to_value(&app.config).unwrap(), before, "{id}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn options_dialog_enter_applies_values_and_reopens_profile() {
        use crate::keys::{BaseKey, Input, Key};
        const CHILD: &str = "RC_TEST_OPTIONS_DIALOG_PROFILE";
        if std::env::var_os(CHILD).is_none() {
            let profile = Scratch::new("options-accept");
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "config::tests::options_dialog_enter_applies_values_and_reopens_profile",
                ])
                .env(CHILD, "1")
                .env("XDG_CONFIG_HOME", &profile.0)
                .env("XDG_CACHE_HOME", &profile.0)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stdout)
            );
            return;
        }
        let scratch = Scratch::new("options-panel");
        let mut app = crate::App::fresh(scratch.0.clone(), scratch.0.clone());
        let key =
            |app: &mut crate::App, base| crate::input::on_input(app, Input::Key(Key::plain(base)));
        crate::actions::run_menu(&mut app, "opt.vmenu");
        key(&mut app, BaseKey::Right);
        key(&mut app, BaseKey::Enter);
        assert!(app.modal.is_empty());
        assert_eq!(app.config.vmenu.l_btn_click, 2);
        app.config.info_panel.user_name_format = 999;
        crate::actions::run_menu(&mut app, "opt.info");
        key(&mut app, BaseKey::Char(' '));
        key(&mut app, BaseKey::Enter);
        assert!(app.modal.is_empty());
        crate::actions::run_menu(&mut app, "opt.folderinfo");
        for c in "notes.txt".chars() {
            key(&mut app, BaseKey::Char(c));
        }
        key(&mut app, BaseKey::Enter);
        crate::actions::run_menu(&mut app, "opt.colors");
        key(&mut app, BaseKey::Enter);
        key(&mut app, BaseKey::Enter);
        assert!(matches!(app.modal.last(), Some(crate::widgets::Modal::Dialog(dialog)) if dialog.id == "colors.edit:Panel.Text"));
        key(&mut app, BaseKey::Char('9'));
        key(&mut app, BaseKey::Tab);
        key(&mut app, BaseKey::Char('4'));
        key(&mut app, BaseKey::Enter);
        let db = ConfigDb::open().unwrap();
        let persisted = load_with(Some(&db), &scratch.0.join("missing.json"));
        assert_eq!(persisted.palette().panel, crate::palette::s(9, 4));
        assert_eq!(persisted.vmenu.l_btn_click, 2);
        assert_eq!(
            persisted.info_panel.show_power_status,
            app.config.info_panel.show_power_status
        );
        assert_eq!(persisted.info_panel.user_name_format, 999);
        assert_eq!(persisted.system.folder_info_files, "notes.txt");
    }

    #[test]
    fn panel_settings() {
        let scratch = Scratch::new("panel");
        let path = scratch.0.join("far.db");
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let mut settings = PanelSettings::default();
            settings.show_hidden = false;
            settings.treat_dot_files_as_hidden = true;
            settings.highlight = false;
            settings.select_folders = true;
            settings.auto_update_limit = 0;
            settings.auto_update_remote_drive = false;
            settings.column_titles = false;
            settings.screens_number = false;
            settings.show_dots_in_root = true;
            settings.save(&db).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert_eq!(
                db.get_i64("Panel", "AutoUpdateLimit", -1),
                0,
                "AutoUpdateLimit = 0 stays off after reopen"
            );
            assert_eq!(
                db.get_string("Panel", "AutoUpdateLimit"),
                None,
                "the limit is an integer, not text"
            );
            assert!(
                !db.get_bool("Panel", "ShowHidden", true),
                "ShowHidden must round-trip a value that is not the default"
            );
            assert_eq!(db.get_string("Panel", "ShowHidden"), None);
            assert!(db.get_bool("Panel", "TreatDotFilesAsHidden", false));
            assert!(!db.get_bool("Panel", "Highlight", true));
            assert!(db.get_bool("Panel", "SelectFolders", false));
            assert!(!db.get_bool("Panel", "RightClickSelect", true));
            assert!(!db.get_bool("Panel", "SortFolderExt", true));
            assert!(db.get_bool("Panel", "ReverseSort", false));
            assert!(!db.get_bool("System", "AutoUpdateRemoteDrive", true));
            assert!(!db.get_bool("Panel.Layout", "ColumnTitles", true));
            assert!(db.get_bool("Panel.Layout", "StatusLine", false));
            assert!(!db.get_bool("Panel.Layout", "DetailedJunction", true));
            assert!(db.get_bool("Panel.Layout", "TotalInfo", false));
            assert!(!db.get_bool("Panel.Layout", "FreeInfo", true));
            assert!(!db.get_bool("Panel.Layout", "Scrollbar", true));
            assert!(!db.get_bool("Panel.Layout", "ScreensNumber", true));
            assert!(db.get_bool("Panel.Layout", "SortMode", false));
            assert!(db.get_bool("Interface", "ShowDotsInRoot", false));
            let loaded = PanelSettings::load(&db);
            assert_eq!(loaded.auto_update_limit, 0);
            assert!(!loaded.show_hidden);
            assert!(loaded.treat_dot_files_as_hidden);
            assert!(loaded.select_folders);
            assert!(!loaded.highlight);
            assert!(!loaded.auto_update_remote_drive);
            assert!(!loaded.column_titles);
            assert!(!loaded.screens_number);
            assert!(loaded.show_dots_in_root);
            assert!(loaded.reverse_sort);
            assert!(!loaded.free_info);

            let mut cfg = Config::default();
            cfg.select_folders = false;
            cfg.read_panel(&db);
            assert!(cfg.select_folders);
            assert!(!cfg.panel.show_hidden);
            let list = crate::state::list_opt(&cfg, true);
            assert!(list.treat_dot_files_as_hidden);
            assert!(list.show_dots_in_root);
        }

        let empty = ConfigDb::open_at(&scratch.0.join("empty.db")).unwrap();
        let mut cfg = Config::default();
        assert!(
            !cfg.select_folders,
            "Far's default replaces the scaffold true"
        );
        cfg.select_folders = true;
        cfg.read_panel(&empty);
        assert!(!cfg.select_folders);
        assert!(cfg.panel.show_hidden);
        assert_eq!(cfg.panel.auto_update_limit, 0);
        cfg.select_folders = true;
        cfg.write_panel(&empty).unwrap();
        assert!(empty.get_bool("Panel", "SelectFolders", false));
        assert_eq!(empty.get_i64("Panel", "AutoUpdateLimit", -1), 0);

        let boot = ConfigDb::open_at(&scratch.0.join("boot.db")).unwrap();
        let mut hidden_off = PanelSettings::default();
        hidden_off.show_hidden = false;
        hidden_off.save(&boot).unwrap();
        let json_path = scratch.0.join("boot.json");
        let mut shown = Config::default();
        shown.left_hidden = true;
        shown.right_hidden = true;
        save_with(None, &json_path, &shown).unwrap();
        let booted = load_with(Some(&boot), &json_path);
        assert!(
            !booted.left_hidden,
            "ShowHidden false hides the left panel after load_with"
        );
        assert!(
            !booted.right_hidden,
            "ShowHidden false hides the right panel after load_with"
        );
        assert!(!booted.panel.show_hidden);
        let mut toggled = booted;
        toggled.panel.show_hidden = true;
        toggled.left_hidden = false;
        toggled.right_hidden = true;
        toggled.write_panel(&boot).unwrap();
        assert!(
            !boot.get_bool("Panel", "ShowHidden", true),
            "ShowHidden is stored from left_hidden, not the stale dialog value"
        );

        let mut limit = PanelSettings::default();
        limit.auto_update_limit = 9;
        limit.show_hidden = true;
        let off = panel_checks(false);
        limit.apply_form(&["88".into()], &off);
        assert!(
            !limit.show_hidden,
            "a non-default ShowHidden must come from the form"
        );
        assert_eq!(
            limit.auto_update_limit, 0,
            "a clear limit checkbox stores 0 and ignores the edit"
        );
        limit.save(&empty).unwrap();
        assert_eq!(empty.get_i64("Panel", "AutoUpdateLimit", -1), 0);
        assert!(!empty.get_bool("Panel", "ShowHidden", true));

        let mut on = off.clone();
        on[6] = true;
        limit.apply_form(&["40".into()], &on);
        assert_eq!(limit.auto_update_limit, 40);
        limit.apply_form(&["nope".into()], &on);
        assert_eq!(limit.auto_update_limit, 0);
        limit.apply_form(&["  15 ".into()], &on);
        assert_eq!(limit.auto_update_limit, 15);
        limit.save(&empty).unwrap();
        let reopened = ConfigDb::open_at(&scratch.0.join("empty.db")).unwrap();
        assert_eq!(reopened.get_i64("Panel", "AutoUpdateLimit", 0), 15);
        limit.apply_form(&["15".into()], &off);
        limit.save(&reopened).unwrap();
        assert_eq!(
            ConfigDb::open_at(&scratch.0.join("empty.db"))
                .unwrap()
                .get_i64("Panel", "AutoUpdateLimit", -1),
            0
        );

        let mut app = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
        crate::actions::run_menu(&mut app, "opt.panel");
        assert!(
            app.modal
                .iter()
                .all(|modal| !matches!(modal, crate::widgets::Modal::Ask(ask) if ask.id == "info")),
            "opt.panel must not push an info message"
        );
        let form = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(dialog)) => &option_fields(dialog),
            other => panic!("opt.panel must push a form, got {other:?}"),
        };
        assert_eq!(form.id, "opt.panel");
        assert_eq!(form.title, crate::lang::msg("MConfigPanelTitle"));
        for id in [
            "MConfigHidden",
            "MConfigHighlight",
            "MConfigSelectFolders",
            "MConfigRightClickSelect",
            "MConfigSortFolderExt",
            "MConfigAllowReverseSort",
            "MConfigAutoUpdateLimit",
            "MConfigAutoUpdateRemoteDrive",
            "MConfigShowColumns",
            "MConfigShowStatus",
            "MConfigDetailedJunction",
            "MConfigShowTotal",
            "MConfigShowFree",
            "MConfigShowScrollbar",
            "MConfigShowScreensNumber",
            "MConfigShowSortMode",
            "MConfigShowDotsInRoot",
        ] {
            let text = crate::lang::msg(id);
            assert!(
                form.fields.iter().any(|field| {
                    matches!(field, crate::widgets::Field::Check { label, .. } if label == &text)
                }),
                "missing checkbox {id}"
            );
        }
        assert!(form.fields.iter().any(|field| {
            matches!(field, crate::widgets::Field::Label(text) if text == &crate::lang::msg("MConfigAutoUpdateLimit2"))
        }));
        assert!(form.fields.iter().any(|field| {
            matches!(field, crate::widgets::Field::Check { label, value: true, .. } if label == &crate::lang::msg("MConfigHidden"))
        }));
        assert!(form.fields.iter().any(|field| {
            matches!(field, crate::widgets::Field::Check { label, value: false, .. } if label == &crate::lang::msg("MConfigSelectFolders"))
        }));
        assert!(form.fields.iter().any(|field| {
            matches!(field, crate::widgets::Field::Check { label, value: false, .. } if label == &crate::lang::msg("MConfigAutoUpdateLimit"))
        }));
        assert!(form.fields.iter().any(|field| {
            matches!(field, crate::widgets::Field::Edit { value, .. } if value == "0")
        }));
        for label in [
            "&Directories first",
            "Selected files &first",
            "Sort &groups",
            "Show &hidden files",
        ] {
            assert!(
                form.fields.iter().all(|field| {
                    !matches!(field, crate::widgets::Field::Check { label: text, .. } if text == label)
                }),
                "panel settings no longer edits {label}"
            );
        }

        app.left.files.opt.show_hidden = true;
        app.right.files.opt.show_hidden = true;
        app.config.left_hidden = true;
        app.config.right_hidden = true;
        app.config.panel.show_hidden = false;
        app.config.panel.select_folders = true;
        app.config.dirs_first = true;
        app.config.select_on_top = true;
        app.config.sort_groups = true;
        crate::actions::apply_panel_flags(&mut app);
        assert!(!app.left.files.opt.show_hidden);
        assert!(!app.right.files.opt.show_hidden);
        assert!(!app.config.left_hidden);
        assert!(!app.config.right_hidden);
        assert!(app.config.select_folders);
        assert!(app.config.dirs_first);
        assert!(app.config.select_on_top);
        assert!(app.config.sort_groups);
    }

    #[test]
    fn tree_settings() {
        let scratch = Scratch::new("tree");
        let path = scratch.0.join("far.db");
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let settings = TreeSettings {
                auto_change_folder: true,
                min_tree_count: 7,
                ..Default::default()
            };
            settings.save(&db).unwrap();
            let TreeSettings {
                auto_change_folder,
                min_tree_count,
                ..
            } = settings;
            assert!(auto_change_folder);
            assert_eq!(min_tree_count, 7);
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert!(
                db.get_bool("Panel.Tree", "AutoChangeFolder", false),
                "AutoChangeFolder must be stored, not the default"
            );
            assert_eq!(
                db.get_string("Panel.Tree", "AutoChangeFolder"),
                None,
                "AutoChangeFolder is an integer, not text"
            );
            assert_eq!(
                db.get_i64("Panel.Tree", "MinTreeCount", 4),
                7,
                "MinTreeCount must round-trip a value that is not the default"
            );
            assert_eq!(
                db.get_string("Panel.Tree", "MinTreeCount"),
                None,
                "MinTreeCount is an integer, not text"
            );
            for name in [
                "LocalDisk",
                "LocalDiskTemplate",
                "CDDisk",
                "CDDiskTemplate",
                "SaveLocalPath",
                "NetDisk",
                "NetPath",
                "RemovableDisk",
                "ExceptPath",
                "TurnOffCompletely",
                "TreeFileAttr",
            ] {
                assert_eq!(
                    db.get_string("Panel.Tree", name),
                    None,
                    "tree settings must not store {name}"
                );
                assert_eq!(
                    db.get_i64("Panel.Tree", name, -1),
                    -1,
                    "tree settings must not store {name}"
                );
            }
            let loaded = TreeSettings::load(&db);
            let TreeSettings {
                auto_change_folder,
                min_tree_count,
                ..
            } = loaded;
            assert!(auto_change_folder);
            assert_eq!(min_tree_count, 7);

            let mut cfg = Config::default();
            cfg.read_tree(&db);
            assert!(cfg.tree.auto_change_folder);
            assert_eq!(cfg.tree.min_tree_count, 7);
        }

        let empty = ConfigDb::open_at(&scratch.0.join("empty.db")).unwrap();
        let defaults = TreeSettings::load(&empty);
        assert!(!defaults.auto_change_folder);
        assert_eq!(defaults.min_tree_count, 4);

        let mut parsed = TreeSettings::default();
        parsed.apply_form(&["nope".into()], &[true]);
        assert!(parsed.auto_change_folder);
        assert_eq!(parsed.min_tree_count, 0, "a non-integer min count stores 0");
        parsed.save(&empty).unwrap();
        assert!(empty.get_bool("Panel.Tree", "AutoChangeFolder", false));
        assert_eq!(empty.get_i64("Panel.Tree", "MinTreeCount", 4), 0);

        parsed.apply_form(&["  12 ".into()], &[false]);
        assert!(!parsed.auto_change_folder);
        assert_eq!(parsed.min_tree_count, 12);
        parsed.save(&empty).unwrap();
        let reopened = ConfigDb::open_at(&scratch.0.join("empty.db")).unwrap();
        assert!(!reopened.get_bool("Panel.Tree", "AutoChangeFolder", true));
        assert_eq!(reopened.get_i64("Panel.Tree", "MinTreeCount", 4), 12);

        let json_path = scratch.0.join("boot.json");
        save_with(None, &json_path, &Config::default()).unwrap();
        let booted = load_with(Some(&reopened), &json_path);
        assert!(
            !booted.tree.auto_change_folder,
            "AutoChangeFolder false survives load_with"
        );
        assert_eq!(booted.tree.min_tree_count, 12);

        let mut app = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
        app.config.tree.auto_change_folder = true;
        app.config.tree.min_tree_count = 7;
        crate::actions::run_menu(&mut app, "opt.tree");
        assert!(
            app.modal
                .iter()
                .all(|modal| !matches!(modal, crate::widgets::Modal::Ask(ask) if ask.id == "info")),
            "opt.tree must not push an info message"
        );
        let form = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(dialog)) => &option_fields(dialog),
            other => panic!("opt.tree must push a form, got {other:?}"),
        };
        assert_eq!(form.id, "opt.tree");
        assert_eq!(form.title, crate::lang::msg("MConfigTreeTitle"));
        assert_eq!(
            form.fields
                .iter()
                .filter(|field| matches!(field, crate::widgets::Field::Check { .. }))
                .count(),
            1,
            "tree settings has one checkbox"
        );
        assert_eq!(
            form.fields
                .iter()
                .filter(|field| matches!(field, crate::widgets::Field::Edit { .. }))
                .count(),
            1,
            "tree settings has one edit"
        );
        assert!(form.fields.iter().any(|field| {
            matches!(field, crate::widgets::Field::Check { label, value: true, .. }
                if label == &crate::lang::msg("MConfigTreeAutoChange"))
        }));
        assert!(form.fields.iter().any(|field| {
            matches!(field, crate::widgets::Field::Label(text)
                if text == &crate::lang::msg("MConfigTreeLabelMinFolder"))
        }));
        assert!(form.fields.iter().any(|field| {
            matches!(field, crate::widgets::Field::Edit { value, .. } if value == "7")
        }));
        let shown = form
            .fields
            .iter()
            .map(|field| match field {
                crate::widgets::Field::Label(text) => text.clone(),
                crate::widgets::Field::Edit { value, .. } => value.clone(),
                crate::widgets::Field::Check { label, .. } => label.clone(),
                crate::widgets::Field::Combo { label, .. } => label.clone(),
            })
            .collect::<Vec<_>>()
            .join("\n");
        for banned in ["CDDisk", "LocalDisk", "SaveLocalPath"] {
            assert!(
                !form.title.contains(banned) && !shown.contains(banned),
                "tree settings must not contain {banned}"
            );
        }

        crate::actions::on_done(
            &mut app,
            crate::widgets::Done::Form {
                id: "opt.tree".into(),
                texts: vec!["3".into()],
                checks: vec![false],
                combos: Vec::new(),
                button: 1,
            },
        );
        assert!(app.config.tree.auto_change_folder, "Cancel writes nothing");
        assert_eq!(app.config.tree.min_tree_count, 7);
    }

    #[test]
    fn interface_settings() {
        let scratch = Scratch::new("interface");
        let path = scratch.0.join("far.db");
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let mut settings = InterfaceSettings::default();
            settings.clock = false;
            settings.mouse = false;
            settings.key_bar = false;
            settings.show_menu_bar = true;
            settings.screen_saver = true;
            settings.screen_saver_time = 12;
            settings.copy_show_total = false;
            settings.copy_time_rule = 3;
            settings.del_show_total = true;
            settings.ctrl_pg_up = false;
            settings.virtual_terminal_rendering = true;
            settings.full_width_aware_rendering = true;
            settings.clear_type = false;
            settings.set_icon = true;
            settings.icon_index = 4;
            settings.set_admin_icon = false;
            settings.title_addons = "rc".into();
            settings.save(&db).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert!(
                !db.get_bool("Screen", "Clock", true),
                "Clock must be stored, not the default"
            );
            assert_eq!(db.get_string("Screen", "Clock"), None);
            assert_eq!(db.get_i64("Interface", "Clock", -1), -1);
            assert!(
                !db.get_bool("Interface", "Mouse", true),
                "Mouse must be stored, not the default"
            );
            assert_eq!(db.get_i64("Screen", "Mouse", -1), -1);
            assert!(
                !db.get_bool("Screen", "KeyBar", true),
                "KeyBar must round-trip a value that is not the default"
            );
            assert_eq!(db.get_string("Screen", "KeyBar"), None);
            assert_eq!(db.get_i64("Screen", "ShowKeyBar", -1), -1);
            assert_eq!(db.get_i64("Interface", "KeyBar", -1), -1);
            assert!(db.get_bool("Interface", "ShowMenuBar", false));
            assert!(db.get_bool("Screen", "ScreenSaver", false));
            assert_eq!(
                db.get_i64("Screen", "ScreenSaverTime", 5),
                12,
                "ScreenSaverTime must round-trip a value other than 5"
            );
            assert_eq!(db.get_string("Screen", "ScreenSaverTime"), None);
            assert!(!db.get_bool("Interface", "CopyShowTotal", true));
            assert_eq!(db.get_i64("System", "CopyTimeRule", 0), 3);
            assert_eq!(db.get_string("System", "CopyTimeRule"), None);
            assert!(db.get_bool("Interface", "DelShowTotal", false));
            assert_eq!(
                db.get_i64("Interface", "ShowTotal", -1),
                -1,
                "delete ShowTotal is DelShowTotal, not ShowTotal"
            );
            assert_eq!(db.get_i64("Panel.Layout", "TotalInfo", -1), -1);
            assert!(!db.get_bool("Interface", "CtrlPgUp", true));
            assert_eq!(db.get_i64("Interface", "PgUpChangeDisk", -1), -1);
            assert!(db.get_bool("Interface", "VirtualTerminalRendering", false));
            assert!(db.get_bool("Interface", "FullWidthAwareRendering", false));
            assert!(!db.get_bool("Interface", "ClearType", true));
            assert!(db.get_bool("Interface", "SetIcon", false));
            assert_eq!(db.get_i64("Interface", "IconIndex", 0), 4);
            assert_eq!(db.get_string("Interface", "IconIndex"), None);
            assert!(!db.get_bool("Interface", "SetAdminIcon", true));
            assert_eq!(
                db.get_string("Interface", "TitleAddons").as_deref(),
                Some("rc")
            );
            assert_eq!(db.get_string("Interface", "strTitleAddons"), None);
            assert_eq!(db.get_i64("Interface", "ShowDotsInRoot", -1), -1);

            let loaded = InterfaceSettings::load(&db);
            assert!(!loaded.clock);
            assert!(!loaded.mouse);
            assert!(!loaded.key_bar);
            assert!(loaded.show_menu_bar);
            assert!(loaded.screen_saver);
            assert_eq!(loaded.screen_saver_time, 12);
            assert!(!loaded.copy_show_total);
            assert_eq!(loaded.copy_time_rule, 3);
            assert!(loaded.del_show_total);
            assert!(!loaded.ctrl_pg_up);
            assert!(loaded.virtual_terminal_rendering);
            assert!(loaded.full_width_aware_rendering);
            assert!(!loaded.clear_type);
            assert!(loaded.set_icon);
            assert_eq!(loaded.icon_index, 4);
            assert!(!loaded.set_admin_icon);
            assert_eq!(loaded.title_addons, "rc");

            let mut cfg = Config::default();
            cfg.show_clock = true;
            cfg.show_keybar = true;
            cfg.use_mouse = true;
            cfg.read_interface(&db);
            assert!(!cfg.show_clock, "Clock false sets the live flag");
            assert!(!cfg.show_keybar, "KeyBar false sets the live flag");
            assert!(!cfg.use_mouse, "Mouse false sets the live flag");
        }

        let empty = ConfigDb::open_at(&scratch.0.join("empty.db")).unwrap();
        let defaults = InterfaceSettings::load(&empty);
        assert!(defaults.clock);
        assert!(defaults.mouse);
        assert!(defaults.key_bar);
        assert!(!defaults.show_menu_bar);
        assert!(!defaults.screen_saver);
        assert_eq!(defaults.screen_saver_time, 5);
        assert!(defaults.copy_show_total);
        assert_eq!(defaults.copy_time_rule, 3);
        assert!(!defaults.del_show_total);
        assert!(defaults.ctrl_pg_up);
        assert!(!defaults.virtual_terminal_rendering);
        assert!(!defaults.full_width_aware_rendering);
        assert!(defaults.clear_type);
        assert!(!defaults.set_icon);
        assert_eq!(defaults.icon_index, 0);
        assert!(defaults.set_admin_icon);
        assert_eq!(defaults.title_addons, "%Ver %Platform %Admin");

        let mut cfg = Config::default();
        cfg.show_clock = false;
        cfg.show_keybar = false;
        cfg.use_mouse = false;
        cfg.read_interface(&empty);
        assert!(
            !cfg.show_clock,
            "a missing Clock row keeps the scaffold flag"
        );
        assert!(!cfg.show_keybar);
        assert!(!cfg.use_mouse);
        assert!(!cfg.interface.clock);
        assert!(!cfg.interface.key_bar);
        assert!(!cfg.interface.mouse);

        cfg.show_clock = true;
        cfg.show_keybar = false;
        cfg.use_mouse = true;
        cfg.interface.clock = false;
        cfg.interface.key_bar = true;
        cfg.interface.mouse = false;
        cfg.interface.screen_saver_time = 12;
        cfg.write_interface(&empty).unwrap();
        assert!(
            empty.get_bool("Screen", "Clock", false),
            "Clock is stored from the live flag"
        );
        assert!(
            !empty.get_bool("Screen", "KeyBar", true),
            "KeyBar is stored from the live flag"
        );
        assert!(
            empty.get_bool("Interface", "Mouse", false),
            "Mouse is stored from the live flag"
        );
        assert_eq!(empty.get_i64("Screen", "ScreenSaverTime", 5), 12);

        let mut rule = InterfaceSettings::default();
        rule.copy_time_rule = 7;
        rule.screen_saver = true;
        rule.screen_saver_time = 9;
        let mut on = interface_checks(true);
        rule.apply_form(&["  12 ".into(), "  4 ".into(), "addon".into()], &on);
        assert_eq!(
            rule.copy_time_rule, 3,
            "a checked copy-time box is stored as 3"
        );
        assert_eq!(rule.screen_saver_time, 12);
        assert_eq!(rule.icon_index, 4);
        assert_eq!(rule.title_addons, "addon");
        assert!(rule.screen_saver);
        rule.save(&empty).unwrap();
        assert_eq!(empty.get_i64("System", "CopyTimeRule", 0), 3);
        assert_eq!(empty.get_string("System", "CopyTimeRule"), None);

        on[6] = false;
        on[4] = false;
        rule.apply_form(&["12".into(), "4".into(), "addon".into()], &on);
        assert_eq!(
            rule.copy_time_rule, 0,
            "a clear copy-time box is stored as 0"
        );
        assert!(
            !rule.screen_saver,
            "clearing the saver box does not zero the time"
        );
        assert_eq!(rule.screen_saver_time, 12);
        rule.save(&empty).unwrap();
        assert_eq!(empty.get_i64("System", "CopyTimeRule", 3), 0);
        assert_eq!(empty.get_i64("Screen", "ScreenSaverTime", 5), 12);
        assert!(!empty.get_bool("Screen", "ScreenSaver", true));

        rule.apply_form(&["nope".into(), "nope".into(), "addon".into()], &on);
        assert_eq!(rule.screen_saver_time, 0);
        assert_eq!(rule.icon_index, 0);

        let json_path = scratch.0.join("boot.json");
        let mut shown = Config::default();
        shown.show_clock = true;
        shown.show_keybar = true;
        shown.use_mouse = true;
        save_with(None, &json_path, &shown).unwrap();
        let stored = ConfigDb::open_at(&path).unwrap();
        let booted = load_with(Some(&stored), &json_path);
        assert!(!booted.show_clock);
        assert!(!booted.show_keybar);
        assert!(!booted.use_mouse);
        assert_eq!(booted.interface.screen_saver_time, 12);

        let dir = scratch.0.join("files");
        crate::platform::fs::create_dir(&dir).unwrap();
        crate::platform::fs::write_bytes(&dir.join("hello.txt"), b"hi").unwrap();
        let mut app = crate::state::App::fresh(dir.clone(), dir.clone());
        app.left.files.mode = 4;
        app.right.files.mode = 4;
        let area = ratatui::layout::Rect::new(0, 0, 100, 30);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        crate::draw::render(&app, area, &mut buf);
        let text = buffer_text(&buf);
        assert!(text.contains("hello.txt"), "{text}");
        assert!(text.contains("Help"), "{text}");
        assert!(text.contains("UserMn"), "{text}");
        assert!(crate::draw::layout(&app, area).keybar.is_some());

        app.config.read_interface(&stored);
        assert!(
            !app.config.show_keybar,
            "ShowKeyBar false is applied through the setting"
        );
        let mut buf = ratatui::buffer::Buffer::empty(area);
        crate::draw::render(&app, area, &mut buf);
        let hidden = buffer_text(&buf);
        assert!(hidden.contains("hello.txt"), "{hidden}");
        assert!(
            crate::draw::layout(&app, area).keybar.is_none(),
            "ShowKeyBar false hides the key bar"
        );
        assert!(!hidden.contains("UserMn"), "{hidden}");

        let mut flipped = booted;
        flipped.show_keybar = true;
        flipped.interface.key_bar = false;
        save_with(Some(&stored), &json_path, &flipped).unwrap();
        assert!(
            stored.get_bool("Screen", "KeyBar", false),
            "after sync, KeyBar is written from the live flag"
        );

        let err = crate::platform::set_console_icon(4, true).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::Unsupported);
        assert!(crate::platform::set_console_icon(0, false).is_err());

        app.config.show_clock = false;
        app.config.use_mouse = false;
        app.config.show_keybar = false;
        app.config.interface.clock = true;
        app.config.interface.mouse = true;
        app.config.interface.key_bar = true;
        app.config.interface.show_menu_bar = true;
        app.config.interface.screen_saver = true;
        app.config.interface.screen_saver_time = 12;
        app.config.interface.copy_show_total = false;
        app.config.interface.copy_time_rule = 0;
        app.config.interface.del_show_total = true;
        app.config.interface.ctrl_pg_up = false;
        app.config.interface.virtual_terminal_rendering = true;
        app.config.interface.full_width_aware_rendering = true;
        app.config.interface.clear_type = false;
        app.config.interface.set_icon = true;
        app.config.interface.icon_index = 4;
        app.config.interface.set_admin_icon = false;
        app.config.interface.title_addons = "addon".into();
        crate::actions::run_menu(&mut app, "opt.interface");
        assert!(
            app.modal
                .iter()
                .all(|modal| !matches!(modal, crate::widgets::Modal::Ask(ask) if ask.id == "info")),
            "opt.interface must not push an info message"
        );
        let form = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(dialog)) => &option_fields(dialog),
            other => panic!("opt.interface must push a form, got {other:?}"),
        };
        assert_eq!(form.id, "opt.interface");
        assert_eq!(form.title, crate::lang::msg("MConfigInterfaceTitle"));
        let checks: Vec<(String, bool)> = form
            .fields
            .iter()
            .filter_map(|field| match field {
                crate::widgets::Field::Check { label, value, .. } => Some((label.clone(), *value)),
                _ => None,
            })
            .collect();
        assert_eq!(
            checks,
            vec![
                (crate::lang::msg("MConfigClock"), false),
                (crate::lang::msg("MConfigMouse"), false),
                (crate::lang::msg("MConfigKeyBar"), false),
                (crate::lang::msg("MConfigMenuBar"), true),
                (crate::lang::msg("MConfigSaver"), true),
                (crate::lang::msg("MConfigCopyTotal"), false),
                (crate::lang::msg("MConfigCopyTimeRule"), false),
                (crate::lang::msg("MConfigDeleteTotal"), true),
                (crate::lang::msg("MConfigPgUpChangeDisk"), false),
                (
                    crate::lang::msg("MConfigUseVirtualTerminalForRendering"),
                    true
                ),
                (crate::lang::msg("MConfigFullWidthAwareRendering"), true),
                (crate::lang::msg("MConfigClearType"), false),
                (crate::lang::msg("MConfigSetConsoleIcon"), true),
                (crate::lang::msg("MConfigSetAdminConsoleIcon"), false),
            ]
        );
        let edits: Vec<&str> = form
            .fields
            .iter()
            .filter_map(|field| match field {
                crate::widgets::Field::Edit { value, .. } => Some(value.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(edits, vec!["12", "4", "addon"]);
        let time_at = form
            .fields
            .iter()
            .position(
                |field| matches!(field, crate::widgets::Field::Edit { value, .. } if value == "12"),
            )
            .unwrap();
        assert!(matches!(
            form.fields.get(time_at + 1),
            Some(crate::widgets::Field::Label(text))
                if text == &crate::lang::msg("MConfigSaverMinutes")
        ));
        let icon_at = form
            .fields
            .iter()
            .position(
                |field| matches!(field, crate::widgets::Field::Edit { value, .. } if value == "4"),
            )
            .unwrap();
        assert!(matches!(
            form.fields.get(icon_at - 1),
            Some(crate::widgets::Field::Check { label, .. })
                if label == &crate::lang::msg("MConfigSetConsoleIcon")
        ));
        let title_at = form
            .fields
            .iter()
            .position(|field| {
                matches!(field, crate::widgets::Field::Edit { value, .. } if value == "addon")
            })
            .unwrap();
        assert!(matches!(
            form.fields.get(title_at - 1),
            Some(crate::widgets::Field::Label(text))
                if text == &crate::lang::msg("MConfigTitleAddons")
        ));
        for label in ["Show &clock", "Use &mouse"] {
            assert!(
                form.fields.iter().all(|field| {
                    !matches!(field, crate::widgets::Field::Check { label: text, .. } if text == label)
                }),
                "interface settings no longer uses {label}"
            );
        }

        crate::actions::on_done(
            &mut app,
            crate::widgets::Done::Form {
                id: "opt.interface".into(),
                texts: vec!["1".into(), "1".into(), "changed".into()],
                checks: interface_checks(true),
                combos: Vec::new(),
                button: 1,
            },
        );
        assert!(!app.config.show_clock, "Cancel writes nothing");
        assert!(!app.config.show_keybar);
        assert!(!app.config.use_mouse);
        assert_eq!(app.config.interface.screen_saver_time, 12);
        assert_eq!(app.config.interface.copy_time_rule, 0);
        assert_eq!(app.config.interface.title_addons, "addon");
    }

    #[test]
    fn language_choice() {
        let scratch = Scratch::new("language");
        let db = ConfigDb::open_at(&scratch.0.join("far.db")).unwrap();
        let loaded = LanguageSettings::load(&db);
        assert_eq!(loaded.main, "English");
        assert_eq!(loaded.help, "English");
        assert_eq!(db.get_string("Language", "Main"), None);
        assert_eq!(db.get_string("Language", "Help"), None);

        let mut app = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
        crate::actions::run_menu(&mut app, "opt.language");
        assert!(
            app.modal
                .iter()
                .all(|modal| !matches!(modal, crate::widgets::Modal::Ask(ask) if ask.id == "info")),
            "opt.language must not push an info message"
        );
        let menu = match app.modal.last_mut() {
            Some(crate::widgets::Modal::List(menu)) => menu,
            other => panic!("opt.language must push one menu, got {other:?}"),
        };
        assert_eq!(menu.id, "opt.language");
        assert_eq!(menu.title, crate::lang::msg("MLangTitle"));
        let labels: Vec<&str> = menu.items.iter().map(|item| item.label.as_str()).collect();
        assert!(
            labels.iter().any(|label| *label == "English"),
            "menu text must contain English, got {labels:?}"
        );
        assert!(
            labels.iter().any(|label| *label == "Русский"),
            "menu text must contain Русский, got {labels:?}"
        );
        assert_eq!(
            labels,
            [
                "Русский",
                "English",
                "Čeština",
                "Deutsch",
                "Magyar",
                "Polski",
                "Español",
                "Slovenčina",
                "Italiano",
                "Українська",
                "Беларуская",
                "Lietuvių",
                "Português",
            ]
        );
        assert_eq!(
            menu.items
                .iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>(),
            [
                "Russian",
                "English",
                "Czech",
                "German",
                "Hungarian",
                "Polish",
                "Spanish",
                "Slovak",
                "Italian",
                "Ukrainian",
                "Belarusian",
                "Lithuanian",
                "Portuguese",
            ]
        );
        assert!(
            menu.items
                .iter()
                .any(|item| item.id == "English" && item.checked),
            "the stored interface language starts selected"
        );

        let cancel = menu.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Esc));
        assert!(matches!(cancel, crate::widgets::WidgetOut::Cancel));
        assert_eq!(
            db.get_string("Language", "Main"),
            None,
            "Esc stores nothing"
        );
        assert_eq!(db.get_string("Language", "Help"), None);

        let russian = menu
            .items
            .iter()
            .position(|item| item.label == "Русский")
            .expect("Russian description");
        menu.cursor = russian;
        let picked = menu.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Enter));
        let item = match picked {
            crate::widgets::WidgetOut::Done(crate::widgets::Done::Pick { menu, item }) => {
                assert_eq!(menu, "opt.language");
                item
            }
            other => panic!("choosing a language must pick its menu id, got {other:?}"),
        };
        assert_eq!(item, "Russian");

        let mut chosen = LanguageSettings::load(&db);
        assert!(chosen.choose(&item));
        chosen.save(&db).unwrap();
        assert_eq!(
            db.get_string("Language", "Main").as_deref(),
            Some("Russian")
        );
        assert_eq!(
            db.get_string("Language", "Help").as_deref(),
            Some("Russian")
        );
        assert_eq!(crate::lang::msg("MYes"), "Yes");

        let again = LanguageSettings::load(&db);
        assert_eq!(again.main, "Russian");
        assert_eq!(again.help, "Russian");

        let json_path = scratch.0.join("boot.json");
        save_with(None, &json_path, &Config::default()).unwrap();
        let booted = load_with(Some(&db), &json_path);
        assert_eq!(booted.language.main, "Russian");
        assert_eq!(booted.language.help, "Russian");
        assert_eq!(crate::lang::msg("MYes"), "Yes");
    }

    #[test]
    fn plugins_manager() {
        let scratch = Scratch::new("plugman");
        let path = scratch.0.join("far.db");
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let defaults = PluginsManagerSettings::load(&db);
            assert!(defaults.oem_plugins_support);
            assert!(defaults.scan_symlinks);
            assert!(!defaults.open_file_plugin);
            assert!(!defaults.standard_association);
            assert!(!defaults.even_if_only_one_plugin);
            assert!(!defaults.set_find_list);
            assert!(!defaults.prefix);
            assert_eq!(db.get_i64("System", "OEMPluginsSupport", -1), -1);
            assert_eq!(db.get_i64("System", "ScanSymlinks", -1), -1);
            assert_eq!(db.get_i64("PluginConfirmations", "OpenFilePlugin", -1), -1);

            let mut settings = defaults;
            settings.oem_plugins_support = false;
            settings.scan_symlinks = false;
            settings.open_file_plugin = true;
            settings.standard_association = true;
            settings.even_if_only_one_plugin = true;
            settings.set_find_list = true;
            settings.prefix = true;
            settings.save(&db).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert!(
                !db.get_bool("System", "OEMPluginsSupport", true),
                "OEMPluginsSupport false must be stored, not the default"
            );
            assert_eq!(
                db.get_string("System", "OEMPluginsSupport"),
                None,
                "OEMPluginsSupport is an integer, not text"
            );
            assert!(
                !db.get_bool("System", "ScanSymlinks", true),
                "ScanSymlinks must round-trip a value that is not the default"
            );
            assert!(db.get_bool("PluginConfirmations", "OpenFilePlugin", false));
            assert!(db.get_bool("PluginConfirmations", "StandardAssociation", false));
            assert!(db.get_bool("PluginConfirmations", "EvenIfOnlyOnePlugin", false));
            assert!(db.get_bool("PluginConfirmations", "SetFindList", false));
            assert!(db.get_bool("PluginConfirmations", "Prefix", false));
            let loaded = PluginsManagerSettings::load(&db);
            assert!(!loaded.oem_plugins_support);
            assert!(!loaded.scan_symlinks);
            assert!(loaded.open_file_plugin);
            assert!(loaded.standard_association);
            assert!(loaded.even_if_only_one_plugin);
            assert!(loaded.set_find_list);
            assert!(loaded.prefix);

            let mut cfg = Config::default();
            assert!(cfg.plugin_temp);
            assert!(cfg.plugin_proc);
            assert!(cfg.plugin_hello);
            cfg.plugins_manager.oem_plugins_support = true;
            cfg.read_plugins_manager(&db);
            assert!(!cfg.plugins_manager.oem_plugins_support);
            assert!(!cfg.plugins_manager.scan_symlinks);
            assert!(cfg.plugin_temp);
            assert!(cfg.plugin_proc);
            assert!(cfg.plugin_hello);
        }

        let empty = ConfigDb::open_at(&scratch.0.join("empty.db")).unwrap();
        let mut cfg = Config::default();
        cfg.plugins_manager.oem_plugins_support = false;
        cfg.plugins_manager.scan_symlinks = false;
        cfg.plugin_temp = false;
        cfg.write_plugins_manager(&empty).unwrap();
        assert!(!empty.get_bool("System", "OEMPluginsSupport", true));
        assert!(!empty.get_bool("System", "ScanSymlinks", true));
        assert!(!empty.get_bool("PluginConfirmations", "OpenFilePlugin", false));
        assert!(!cfg.plugin_temp);

        let mut mapped = PluginsManagerSettings::default();
        mapped.apply_form(&[], &[false, false, true, true, true, true, true]);
        assert!(!mapped.oem_plugins_support);
        assert!(!mapped.scan_symlinks);
        assert!(mapped.open_file_plugin);
        assert!(mapped.standard_association);
        assert!(mapped.even_if_only_one_plugin);
        assert!(mapped.set_find_list);
        assert!(mapped.prefix);

        let json_path = scratch.0.join("boot.json");
        let mut shown = Config::default();
        shown.plugins_manager.oem_plugins_support = false;
        shown.plugins_manager.scan_symlinks = false;
        shown.plugin_temp = true;
        shown.plugin_proc = false;
        shown.plugin_hello = true;
        save_with(Some(&empty), &json_path, &shown).unwrap();
        let booted = load_with(Some(&empty), &json_path);
        assert!(!booted.plugins_manager.oem_plugins_support);
        assert!(!booted.plugins_manager.scan_symlinks);
        assert!(booted.plugin_temp);
        assert!(!booted.plugin_proc);
        assert!(booted.plugin_hello);

        let err = crate::platform::apply_oem_plugins().unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::Unsupported);
        assert!(crate::platform::apply_oem_plugins().is_err());

        let mut app = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
        assert!(app.config.plugin_temp);
        assert!(app.config.plugin_proc);
        assert!(app.config.plugin_hello);
        crate::actions::run_menu(&mut app, "opt.plugman");
        assert!(
            app.modal
                .iter()
                .all(|modal| !matches!(modal, crate::widgets::Modal::Ask(ask) if ask.id == "info")),
            "opt.plugman must not push an info message"
        );
        let form = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(dialog)) => &option_fields(dialog),
            other => panic!("opt.plugman must push a form, got {other:?}"),
        };
        assert_eq!(form.id, "opt.plugman");
        assert_eq!(form.title, crate::lang::msg("MPluginsManagerSettingsTitle"));
        let checks: Vec<(String, bool)> = form
            .fields
            .iter()
            .filter_map(|field| match field {
                crate::widgets::Field::Check { label, value, .. } => Some((label.clone(), *value)),
                _ => None,
            })
            .collect();
        assert_eq!(
            checks,
            vec![
                (crate::lang::msg("MPluginsManagerOEMPluginsSupport"), true),
                (crate::lang::msg("MPluginsManagerScanSymlinks"), true),
                (crate::lang::msg("MPluginsManagerOFP"), false),
                (crate::lang::msg("MPluginsManagerStdAssoc"), false),
                (crate::lang::msg("MPluginsManagerEvenOne"), false),
                (crate::lang::msg("MPluginsManagerSFL"), false),
                (crate::lang::msg("MPluginsManagerPF"), false),
            ]
        );
        let pos = |text: &str| {
            form.fields
                .iter()
                .position(|field| match field {
                    crate::widgets::Field::Check { label, .. }
                    | crate::widgets::Field::Label(label) => label == text,
                    _ => false,
                })
                .unwrap_or_else(|| panic!("missing {text}"))
        };
        let scan = crate::lang::msg("MPluginsManagerScanSymlinks");
        let title = crate::lang::msg("MPluginConfirmationTitle");
        let ofp = crate::lang::msg("MPluginsManagerOFP");
        assert!(pos(&scan) < pos(&title) && pos(&title) < pos(&ofp));
        for label in ["&Temporary panel", "&Process list", "&Hello sample"] {
            assert!(
                form.fields.iter().all(|field| {
                    !matches!(field, crate::widgets::Field::Check { label: text, .. } if text == label)
                }),
                "plugin manager settings no longer uses {label}"
            );
        }
        assert!(app.config.plugin_temp);
        assert!(app.config.plugin_proc);
        assert!(app.config.plugin_hello);

        crate::actions::on_done(
            &mut app,
            crate::widgets::Done::Form {
                id: "opt.plugman".into(),
                texts: Vec::new(),
                checks: vec![false, false, true, true, true, true, true],
                combos: Vec::new(),
                button: 1,
            },
        );
        assert!(
            app.config.plugins_manager.oem_plugins_support,
            "Cancel writes nothing"
        );
        assert!(app.config.plugins_manager.scan_symlinks);
        assert!(!app.config.plugins_manager.open_file_plugin);
        assert!(app.config.plugin_temp);

        app.config.plugin_temp = false;
        app.config.plugin_proc = true;
        app.config.plugin_hello = false;
        crate::actions::run_menu(&mut app, "opt.plugcfg");
        let cfg_form = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(dialog)) => &option_fields(dialog),
            other => panic!("opt.plugcfg must push a form, got {other:?}"),
        };
        assert_eq!(cfg_form.id, "opt.plugcfg");
        assert_eq!(cfg_form.title, "Plugins");
        assert_ne!(
            cfg_form.title,
            crate::lang::msg("MPluginsManagerSettingsTitle")
        );
        let cfg_checks: Vec<(String, bool)> = cfg_form
            .fields
            .iter()
            .filter_map(|field| match field {
                crate::widgets::Field::Check { label, value, .. } => Some((label.clone(), *value)),
                _ => None,
            })
            .collect();
        assert_eq!(
            cfg_checks,
            vec![
                ("&Temporary panel".into(), false),
                ("&Process list".into(), true),
                ("&Hello sample".into(), false),
            ]
        );
        assert!(!app.config.plugin_temp);
        assert!(app.config.plugin_proc);
        assert!(!app.config.plugin_hello);
    }

    #[test]
    fn dialog_settings() {
        let scratch = Scratch::new("dialog");
        let path = scratch.0.join("far.db");
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let defaults = DialogSettings::load(&db);
            assert!(defaults.edit_history);
            assert!(!defaults.edit_block);
            assert!(defaults.del_removes_blocks);
            assert!(defaults.auto_complete);
            assert!(!defaults.eulbs_clear);
            assert_eq!(defaults.mouse_button, 0xFFFF);
            assert_eq!(db.get_i64("Dialog", "EditHistory", -1), -1);
            assert_eq!(db.get_i64("Dialog", "EditBlock", -1), -1);
            assert_eq!(db.get_i64("Dialog", "DelRemovesBlocks", -1), -1);
            assert_eq!(db.get_i64("Dialog", "AutoComplete", -1), -1);
            assert_eq!(db.get_i64("Dialog", "EULBsClear", -1), -1);
            assert_eq!(db.get_i64("Dialog", "MouseButton", -1), -1);
            assert_eq!(db.get_i64("Dialog", "CBoxMaxHeight", -1), -1);

            let mut settings = defaults;
            settings.edit_history = false;
            settings.edit_block = true;
            settings.del_removes_blocks = false;
            settings.auto_complete = false;
            settings.eulbs_clear = true;
            settings.mouse_button = 1;
            settings.apply_form(&[], &[false, true, false, false, true, true]);
            assert_eq!(
                settings.mouse_button, 0xFFFF,
                "a checked mouse button is stored as 0xFFFF"
            );
            assert!(!settings.edit_history);
            assert!(settings.edit_block);
            assert!(!settings.del_removes_blocks);
            assert!(!settings.auto_complete);
            assert!(settings.eulbs_clear);
            settings.save(&db).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert!(
                !db.get_bool("Dialog", "EditHistory", true),
                "EditHistory false must be stored, not the default"
            );
            assert_eq!(db.get_string("Dialog", "EditHistory"), None);
            assert_eq!(db.get_i64("Dialog", "EditHistory", -1), 0);
            assert!(db.get_bool("Dialog", "EditBlock", false));
            assert_eq!(db.get_i64("Dialog", "EditBlock", -1), 1);
            assert_eq!(db.get_string("Dialog", "EditBlock"), None);
            assert!(!db.get_bool("Dialog", "DelRemovesBlocks", true));
            assert!(!db.get_bool("Dialog", "AutoComplete", true));
            assert!(db.get_bool("Dialog", "EULBsClear", false));
            assert_eq!(
                db.get_i64("Dialog", "MouseButton", 0),
                0xFFFF,
                "a checked mouse button is stored as 0xFFFF (65535), not 1"
            );
            assert_eq!(
                db.get_string("Dialog", "MouseButton"),
                None,
                "MouseButton is an integer, not text"
            );
            assert_eq!(db.get_i64("Dialog", "CBoxMaxHeight", -1), -1);
            let loaded = DialogSettings::load(&db);
            assert!(!loaded.edit_history);
            assert!(loaded.edit_block);
            assert!(!loaded.del_removes_blocks);
            assert!(!loaded.auto_complete);
            assert!(loaded.eulbs_clear);
            assert_eq!(loaded.mouse_button, 0xFFFF);

            let mut cfg = Config::default();
            cfg.dialog.edit_history = true;
            cfg.dialog.mouse_button = 0;
            cfg.read_dialog(&db);
            assert!(!cfg.dialog.edit_history);
            assert!(cfg.dialog.edit_block);
            assert_eq!(cfg.dialog.mouse_button, 0xFFFF);
        }

        let empty = ConfigDb::open_at(&scratch.0.join("empty.db")).unwrap();
        let mut cleared = DialogSettings::load(&empty);
        assert_eq!(cleared.mouse_button, 0xFFFF);
        cleared.mouse_button = 7;
        cleared.apply_form(&[], &[true, false, true, true, false, false]);
        assert_eq!(cleared.mouse_button, 0, "a clear box is stored as 0");
        assert!(cleared.edit_history);
        assert!(!cleared.edit_block);
        assert!(cleared.del_removes_blocks);
        assert!(cleared.auto_complete);
        assert!(!cleared.eulbs_clear);
        cleared.save(&empty).unwrap();
        assert_eq!(empty.get_i64("Dialog", "MouseButton", -1), 0);
        assert_eq!(empty.get_string("Dialog", "MouseButton"), None);
        assert!(empty.get_bool("Dialog", "EditHistory", false));

        let mut turned_on = DialogSettings::load(&empty);
        assert_eq!(turned_on.mouse_button, 0);
        turned_on.apply_form(&[], &[false, true, false, false, true, true]);
        assert_eq!(turned_on.mouse_button, 0xFFFF);

        empty.set_i64("Dialog", "MouseButton", 1).unwrap();
        let partial = DialogSettings::load(&empty);
        assert_eq!(partial.mouse_button, 1);

        let mut cfg = Config::default();
        cfg.dialog.edit_history = false;
        cfg.dialog.edit_block = true;
        cfg.dialog.mouse_button = 0;
        cfg.write_dialog(&empty).unwrap();
        assert!(!empty.get_bool("Dialog", "EditHistory", true));
        assert!(empty.get_bool("Dialog", "EditBlock", false));
        assert_eq!(empty.get_i64("Dialog", "MouseButton", -1), 0);
        assert_eq!(empty.get_i64("Dialog", "CBoxMaxHeight", -1), -1);

        let json_path = scratch.0.join("boot.json");
        let mut shown = Config::default();
        shown.dialog.edit_history = false;
        shown.dialog.edit_block = true;
        shown.dialog.del_removes_blocks = false;
        shown.dialog.auto_complete = false;
        shown.dialog.eulbs_clear = true;
        shown.dialog.mouse_button = 0;
        save_with(Some(&empty), &json_path, &shown).unwrap();
        let booted = load_with(Some(&empty), &json_path);
        assert!(!booted.dialog.edit_history);
        assert!(booted.dialog.edit_block);
        assert!(!booted.dialog.del_removes_blocks);
        assert!(!booted.dialog.auto_complete);
        assert!(booted.dialog.eulbs_clear);
        assert_eq!(booted.dialog.mouse_button, 0);

        let mut app = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
        crate::actions::run_menu(&mut app, "opt.dialog");
        assert!(
            app.modal
                .iter()
                .all(|modal| !matches!(modal, crate::widgets::Modal::Ask(ask) if ask.id == "info")),
            "opt.dialog must not push an info message"
        );
        let form = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(form)) => form,
            other => panic!("opt.dialog must push a dialog, got {other:?}"),
        };
        assert_eq!(form.id, "opt.dialog");
        assert_eq!(form.title, crate::lang::msg("MConfigDlgSetsTitle"));
        assert_eq!(form.title, "Dialog settings");
        let checks: Vec<(String, bool)> = form.items().filter_map(|(_,item)|match item.control {
                crate::dialog::Control::Checkbox(value) => Some((item.label.clone(),value)),
                _ => None,
            })
            .collect();
        assert_eq!(
            checks,
            vec![
                (crate::lang::msg("MConfigDialogsEditHistory"), true),
                (crate::lang::msg("MConfigDialogsEditBlock"), false),
                (crate::lang::msg("MConfigDialogsDelRemovesBlocks"), true),
                (crate::lang::msg("MConfigDialogsAutoComplete"), true),
                (crate::lang::msg("MConfigDialogsEULBsClear"), false),
                (crate::lang::msg("MConfigDialogsMouseButton"), true),
            ]
        );
        assert_eq!(checks[0].0, "&History in dialog edit controls");
        assert_eq!(checks[5].0, "Mouse click &outside a dialog closes it");
        assert_eq!(form.checks().len(), checks.len());
        assert!(app.config.dialog.edit_history);
        assert_eq!(app.config.dialog.mouse_button, 0xFFFF);

        crate::actions::on_done(
            &mut app,
            crate::widgets::Done::Form {
                id: "opt.dialog".into(),
                texts: Vec::new(),
                checks: vec![false, true, false, false, true, false],
                combos: Vec::new(),
                button: 1,
            },
        );
        assert!(app.config.dialog.edit_history, "Cancel writes nothing");
        assert!(!app.config.dialog.edit_block);
        assert_eq!(app.config.dialog.mouse_button, 0xFFFF);

        app.config.dialog.mouse_button = 1;
        crate::actions::run_menu(&mut app, "opt.dialog");
        let partial_form = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(form)) => form,
            other => panic!("opt.dialog must push a dialog, got {other:?}"),
        };
        let mouse_checked=|form:&crate::dialog::Dialog|{
            form.items().find_map(|(_,item)|match item.control {
                crate::dialog::Control::Checkbox(value) if item.label==crate::lang::msg("MConfigDialogsMouseButton")=>Some(value),
                _=>None,
            })
        };
        assert_eq!(
            mouse_checked(partial_form),
            Some(true),
            "the box is checked when the stored value is not 0"
        );

        app.config.dialog.mouse_button = 0;
        crate::actions::run_menu(&mut app, "opt.dialog");
        let clear_form = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(form)) => form,
            other => panic!("opt.dialog must push a dialog, got {other:?}"),
        };
        assert_eq!(mouse_checked(clear_form), Some(false));
        assert_eq!(app.config.dialog.mouse_button, 0);
    }

    #[test]
    fn vmenu_settings() {
        let scratch = Scratch::new("vmenu");
        let path = scratch.0.join("far.db");
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let defaults = VMenuSettings::load(&db);
            assert_eq!(defaults.l_btn_click, 1);
            assert_eq!(defaults.r_btn_click, 1);
            assert_eq!(defaults.m_btn_click, 2);
            assert_eq!(db.get_i64("VMenu", "LBtnClick", -1), -1);
            assert_eq!(db.get_i64("VMenu", "RBtnClick", -1), -1);
            assert_eq!(db.get_i64("VMenu", "MBtnClick", -1), -1);

            let mut settings = defaults;
            settings.apply_form(&[2, 0, 1]);
            assert_eq!(settings.l_btn_click, 2, "left click apply is integer 2");
            assert_eq!(settings.r_btn_click, 0, "right click ignore is integer 0");
            assert_eq!(settings.m_btn_click, 1, "middle click cancel is integer 1");
            settings.save(&db).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert_eq!(
                db.get_i64("VMenu", "LBtnClick", -1),
                2,
                "left click apply survives reopen"
            );
            assert_eq!(db.get_string("VMenu", "LBtnClick"), None);
            assert_eq!(db.get_i64("VMenu", "RBtnClick", -1), 0);
            assert_eq!(db.get_string("VMenu", "RBtnClick"), None);
            assert_eq!(db.get_i64("VMenu", "MBtnClick", -1), 1);
            assert_eq!(db.get_string("VMenu", "MBtnClick"), None);
            let loaded = VMenuSettings::load(&db);
            assert_eq!(loaded.l_btn_click, 2);
            assert_eq!(loaded.r_btn_click, 0);
            assert_eq!(loaded.m_btn_click, 1);

            let mut cfg = Config::default();
            cfg.vmenu.l_btn_click = 1;
            cfg.read_vmenu(&db);
            assert_eq!(cfg.vmenu.l_btn_click, 2);
            assert_eq!(cfg.vmenu.r_btn_click, 0);
            assert_eq!(cfg.vmenu.m_btn_click, 1);

            cfg.vmenu.l_btn_click = 0;
            cfg.vmenu.r_btn_click = 2;
            cfg.vmenu.m_btn_click = 1;
            cfg.write_vmenu(&db).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert_eq!(db.get_i64("VMenu", "LBtnClick", -1), 0);
            assert_eq!(db.get_i64("VMenu", "RBtnClick", -1), 2);
            assert_eq!(db.get_i64("VMenu", "MBtnClick", -1), 1);
            let json_path = scratch.0.join("boot.json");
            let mut shown = Config::default();
            shown.vmenu.l_btn_click = 2;
            shown.vmenu.r_btn_click = 0;
            shown.vmenu.m_btn_click = 1;
            save_with(Some(&db), &json_path, &shown).unwrap();
            let booted = load_with(Some(&db), &json_path);
            assert_eq!(booted.vmenu.l_btn_click, 2);
            assert_eq!(booted.vmenu.r_btn_click, 0);
            assert_eq!(booted.vmenu.m_btn_click, 1);
        }

        let items = vec![
            (1, crate::lang::msg("MConfigVMenuClickCancel")),
            (2, crate::lang::msg("MConfigVMenuClickApply")),
            (0, crate::lang::msg("MConfigVMenuClickIgnore")),
        ];
        assert_eq!(items[0].1, "Cancel menu");
        assert_eq!(items[1].1, "Execute selected item");
        assert_eq!(items[2].1, "Do nothing");

        let mut app = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
        assert_eq!(app.config.vmenu.l_btn_click, 1);
        assert_eq!(app.config.vmenu.r_btn_click, 1);
        assert_eq!(app.config.vmenu.m_btn_click, 2);
        crate::actions::run_menu(&mut app, "opt.vmenu");
        assert!(
            app.modal
                .iter()
                .all(|modal| !matches!(modal, crate::widgets::Modal::Ask(ask) if ask.id == "info")),
            "opt.vmenu must not push an info message"
        );
        let dialog = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(dialog)) => dialog.clone(),
            other => panic!("opt.vmenu must push a form, got {other:?}"),
        };
        let form = option_fields(&dialog);
        assert_eq!(form.id, "opt.vmenu");
        assert_eq!(form.title, crate::lang::msg("MConfigVMenuTitle"));
        assert_eq!(form.title, "Menu settings");
        assert!(form.edits().is_empty());
        assert!(form.checks().is_empty());
        assert_eq!(form.combos(), vec![1, 1, 2]);
        let combos: Vec<(String, i64, Vec<(i64, String)>)> = form
            .fields
            .iter()
            .filter_map(|field| match field {
                crate::widgets::Field::Combo {
                    label,
                    value,
                    items,
                } => Some((label.clone(), *value, items.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(combos.len(), 3);
        assert_eq!(form.fields.len(), 3);
        assert_eq!(combos[0].0, crate::lang::msg("MConfigVMenuLBtnClick"));
        assert_eq!(combos[0].0, "&Left mouse click outside a menu");
        assert_eq!(combos[0].1, 1);
        assert_eq!(combos[0].2, items);
        assert_eq!(combos[1].0, crate::lang::msg("MConfigVMenuRBtnClick"));
        assert_eq!(combos[1].0, "&Right mouse click outside a menu");
        assert_eq!(combos[1].1, 1);
        assert_eq!(combos[1].2, items);
        assert_eq!(combos[2].0, crate::lang::msg("MConfigVMenuMBtnClick"));
        assert_eq!(combos[2].0, "&Middle mouse click outside a menu");
        assert_eq!(combos[2].1, 2);
        assert_eq!(combos[2].2, items);

        let area = ratatui::layout::Rect::new(0, 0, 120, 30);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        crate::draw::render(&app, area, &mut buf);
        let text = buffer_text(&buf);
        assert!(text.contains("Menu settings"), "{text}");
        assert!(text.contains("Left mouse click outside a menu"), "{text}");
        assert!(text.contains("Right mouse click outside a menu"), "{text}");
        assert!(text.contains("Middle mouse click outside a menu"), "{text}");
        assert!(text.contains("Cancel menu"), "{text}");
        assert!(text.contains("Execute selected item"), "{text}");
        assert!(!text.contains("&Left"), "{text}");
        assert!(!text.contains("&Right"), "{text}");
        assert!(!text.contains("&Middle"), "{text}");
        assert!(!text.contains("Do nothing"), "{text}");
        assert!(!text.contains("Letters jump to hotkeys"), "{text}");

        let mut dialog = dialog;
        dialog.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Right));
        assert_eq!(option_fields(&dialog).combos(), vec![2, 1, 2]);
        dialog.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Right));
        assert_eq!(option_fields(&dialog).combos(), vec![0, 1, 2]);
        dialog.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Left));
        assert_eq!(option_fields(&dialog).combos(), vec![2, 1, 2]);
        dialog.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Tab));
        dialog.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Right));
        assert_eq!(option_fields(&dialog).combos(), vec![2, 2, 2]);
        match dialog.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Enter)) {
            crate::widgets::WidgetOut::Done(crate::widgets::Done::Dialog(result)) => {
                assert_eq!(result.id, "opt.vmenu");
                assert!(result.texts.is_empty());
                assert!(result.checks.is_empty());
                assert_eq!(result.combo_values, vec![2, 2, 2]);
                assert_eq!(Some(result.control), dialog.default_button());
            }
            other => panic!("Enter on a combo must submit the form, got {other:?}"),
        }

        crate::actions::on_done(
            &mut app,
            crate::widgets::Done::Form {
                id: "opt.vmenu".into(),
                texts: Vec::new(),
                checks: Vec::new(),
                combos: vec![2, 0, 0],
                button: 1,
            },
        );
        assert_eq!(app.config.vmenu.l_btn_click, 1, "Cancel writes nothing");
        assert_eq!(app.config.vmenu.r_btn_click, 1);
        assert_eq!(app.config.vmenu.m_btn_click, 2);

        app.config.vmenu.l_btn_click = 2;
        app.config.vmenu.r_btn_click = 0;
        app.config.vmenu.m_btn_click = 1;
        crate::actions::run_menu(&mut app, "opt.vmenu");
        let shown = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(dialog)) => &option_fields(dialog),
            other => panic!("opt.vmenu must push a form, got {other:?}"),
        };
        assert_eq!(shown.id, "opt.vmenu");
        assert_eq!(shown.combos(), vec![2, 0, 1]);
        assert!(shown.fields.iter().any(|field| {
            matches!(field, crate::widgets::Field::Combo { label, value, items }
                if label == "&Left mouse click outside a menu"
                    && *value == 2
                    && items.iter().any(|(item, text)| *item == 2 && text == "Execute selected item"))
        }));
    }

    #[test]
    fn cmdline_settings() {
        let scratch = Scratch::new("cmdline");
        let path = scratch.0.join("far.db");
        let sample = std::path::Path::new("/var/opt/far");
        let shown = crate::platform::path::display(sample);
        let classic = crate::platform::path::prompt(sample);
        assert_eq!(classic, format!("{shown}>"));
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let defaults = CmdlineSettings::load(&db);
            assert!(!defaults.edit_block);
            assert!(defaults.del_removes_blocks);
            assert!(defaults.auto_complete);
            assert!(!defaults.use_prompt_format);
            assert_eq!(defaults.prompt_format, "$p$g");
            assert!(defaults.use_home_dir);
            assert_eq!(defaults.home_dir, "%FARHOME%");
            assert_eq!(db.get_i64("Cmdline", "EditBlock", -1), -1);
            assert_eq!(db.get_i64("Cmdline", "DelRemovesBlocks", -1), -1);
            assert_eq!(db.get_i64("Cmdline", "AutoComplete", -1), -1);
            assert_eq!(db.get_i64("Cmdline", "UsePromptFormat", -1), -1);
            assert_eq!(db.get_string("Cmdline", "PromptFormat"), None);
            assert_eq!(db.get_i64("System.Executor", "UseHomeDir", -1), -1);
            assert_eq!(db.get_string("System.Executor", "~"), None);
            assert_eq!(defaults.prompt(sample), classic);

            let mut settings = defaults;
            settings.apply_form(
                &["$p$g".into(), "%FARHOME%".into()],
                &[true, false, false, true, false],
            );
            assert!(settings.edit_block);
            assert!(!settings.del_removes_blocks);
            assert!(!settings.auto_complete);
            assert!(settings.use_prompt_format);
            assert_eq!(settings.prompt_format, "$p$g");
            assert!(!settings.use_home_dir);
            assert_eq!(settings.home_dir, "%FARHOME%");
            assert_eq!(
                settings.prompt(sample),
                classic,
                "$p$g with the flag set is the same prompt as path>"
            );
            settings.save(&db).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert_eq!(
                db.get_string("Cmdline", "PromptFormat").as_deref(),
                Some("$p$g")
            );
            assert_eq!(db.get_i64("Cmdline", "PromptFormat", -1), -1);
            assert_eq!(db.get_string("Cmdline", "EditBlock"), None);
            assert_eq!(db.get_i64("Cmdline", "EditBlock", -1), 1);
            assert_eq!(db.get_i64("Cmdline", "DelRemovesBlocks", -1), 0);
            assert_eq!(db.get_i64("Cmdline", "AutoComplete", -1), 0);
            assert_eq!(db.get_i64("Cmdline", "UsePromptFormat", -1), 1);
            assert_eq!(db.get_string("Cmdline", "UsePromptFormat"), None);
            assert_eq!(db.get_i64("System.Executor", "UseHomeDir", -1), 0);
            assert_eq!(db.get_string("System.Executor", "UseHomeDir"), None);
            assert_eq!(
                db.get_string("System.Executor", "~").as_deref(),
                Some("%FARHOME%")
            );
            assert_eq!(db.get_string("System.Executor", "HomeDir"), None);
            assert_eq!(db.get_i64("System.Executor", "~", -1), -1);
            let loaded = CmdlineSettings::load(&db);
            assert_eq!(loaded.prompt_format, "$p$g");
            assert!(loaded.use_prompt_format);
            assert_eq!(loaded.prompt(sample), classic);
            assert!(!loaded.use_home_dir);
            assert_eq!(loaded.home_dir, "%FARHOME%");

            let mut cfg = Config::default();
            assert!(cfg.quote_names);
            cfg.cmdline.prompt_format = "($p)".into();
            cfg.cmdline.use_prompt_format = false;
            cfg.read_cmdline(&db);
            assert_eq!(cfg.cmdline.prompt_format, "$p$g");
            assert!(cfg.cmdline.use_prompt_format);
            assert!(cfg.quote_names);

            cfg.cmdline.use_prompt_format = true;
            cfg.cmdline.prompt_format = "($p)".into();
            cfg.cmdline.use_home_dir = true;
            cfg.cmdline.home_dir = "/opt/far".into();
            cfg.cmdline.edit_block = false;
            cfg.cmdline.del_removes_blocks = true;
            cfg.cmdline.auto_complete = true;
            cfg.write_cmdline(&db).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let loaded = CmdlineSettings::load(&db);
            assert_eq!(loaded.prompt_format, "($p)");
            assert!(loaded.use_prompt_format);
            assert_eq!(loaded.home_dir, "/opt/far");
            assert!(loaded.use_home_dir);
            let custom = loaded.prompt(sample);
            assert!(
                custom.contains(&format!("({shown})")),
                "the path sits inside parentheses: {custom}"
            );
            assert_ne!(custom, classic);
            assert_eq!(custom, format!("({shown})"));
            let mut expanded = loaded.clone();
            expanded.prompt_format = "pre $$ mid $q $g tail$".into();
            assert_eq!(expanded.prompt(sample), "pre $ mid = > tail$");

            let mut cleared = loaded;
            cleared.use_prompt_format = false;
            cleared.prompt_format = "($p)".into();
            assert_eq!(cleared.prompt(sample), classic);

            let json_path = scratch.0.join("boot.json");
            let mut shown_cfg = Config::default();
            shown_cfg.cmdline.edit_block = true;
            shown_cfg.cmdline.del_removes_blocks = false;
            shown_cfg.cmdline.auto_complete = false;
            shown_cfg.cmdline.use_prompt_format = true;
            shown_cfg.cmdline.prompt_format = "$p$g".into();
            shown_cfg.cmdline.use_home_dir = false;
            shown_cfg.cmdline.home_dir = "%FARHOME%".into();
            shown_cfg.quote_names = true;
            save_with(Some(&db), &json_path, &shown_cfg).unwrap();
            let booted = load_with(Some(&db), &json_path);
            assert!(booted.cmdline.edit_block);
            assert!(!booted.cmdline.del_removes_blocks);
            assert!(!booted.cmdline.auto_complete);
            assert!(booted.cmdline.use_prompt_format);
            assert_eq!(booted.cmdline.prompt_format, "$p$g");
            assert!(!booted.cmdline.use_home_dir);
            assert_eq!(booted.cmdline.home_dir, "%FARHOME%");
            assert_eq!(booted.cmdline.prompt(sample), classic);
            assert!(booted.quote_names);
            assert_eq!(
                db.get_string("Cmdline", "PromptFormat").as_deref(),
                Some("$p$g")
            );
        }

        let mut app = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
        assert!(app.config.quote_names);
        assert!(!app.config.cmdline.use_prompt_format);
        let work = app.work_dir();
        let work_shown = crate::platform::path::display(&work);
        let work_classic = crate::platform::path::prompt(&work);
        assert_eq!(app.config.cmdline.prompt(&work), work_classic);
        let area = ratatui::layout::Rect::new(0, 0, 120, 30);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        crate::draw::render(&app, area, &mut buf);
        let text = buffer_text(&buf);
        assert!(
            text.contains(&work_classic),
            "a clear flag still draws path>: {text}"
        );

        app.config.cmdline.use_prompt_format = true;
        app.config.cmdline.prompt_format = "($p)".into();
        let wrapped = app.config.cmdline.prompt(&work);
        assert!(wrapped.contains(&format!("({work_shown})")));
        assert_ne!(wrapped, work_classic);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        crate::draw::render(&app, area, &mut buf);
        let text = buffer_text(&buf);
        assert!(
            text.contains(&format!("({work_shown})")),
            "the drawn prompt wraps the path: {text}"
        );
        assert!(
            !text.contains(&work_classic),
            "the old path> prompt is gone: {text}"
        );

        app.config.cmdline.use_prompt_format = false;
        app.config.cmdline.prompt_format = "($p)".into();
        assert_eq!(app.config.cmdline.prompt(&work), work_classic);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        crate::draw::render(&app, area, &mut buf);
        let text = buffer_text(&buf);
        assert!(text.contains(&work_classic), "{text}");

        app.config.quote_names = false;
        app.config.cmdline = CmdlineSettings::default();
        crate::actions::run_menu(&mut app, "opt.cmdline");
        assert!(
            app.modal
                .iter()
                .all(|modal| !matches!(modal, crate::widgets::Modal::Ask(ask) if ask.id == "info")),
            "opt.cmdline must not push an info message"
        );
        let form = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(dialog)) => &option_fields(dialog),
            other => panic!("opt.cmdline must push a form, got {other:?}"),
        };
        assert_eq!(form.id, "opt.cmdline");
        assert_eq!(form.title, crate::lang::msg("MConfigCmdlineTitle"));
        assert_eq!(form.title, "Command line settings");
        assert_ne!(form.title, "Command line");
        assert_eq!(
            crate::lang::msg("MConfigCmdlineEditBlock"),
            "&Persistent blocks"
        );
        assert_eq!(
            crate::lang::msg("MConfigCmdlineDelRemovesBlocks"),
            "&Del removes blocks"
        );
        assert_eq!(
            crate::lang::msg("MConfigCmdlineAutoComplete"),
            "&AutoComplete"
        );
        assert_eq!(
            crate::lang::msg("MConfigCmdlineUsePromptFormat"),
            "Set command line prompt &format"
        );
        assert_eq!(
            crate::lang::msg("MConfigCmdlineUseHomeDir"),
            "Use &home dir"
        );
        assert!(form.combos().is_empty());
        assert_eq!(form.checks(), vec![false, true, true, false, true]);
        assert_eq!(
            form.edits(),
            vec!["$p$g".to_string(), "%FARHOME%".to_string()]
        );
        let kinds: Vec<String> = form
            .fields
            .iter()
            .map(|field| match field {
                crate::widgets::Field::Check { label, value, .. } => {
                    format!("check:{label}:{value}")
                }
                crate::widgets::Field::Edit { value, .. } => format!("edit:{value}"),
                crate::widgets::Field::Label(text) => format!("label:{text}"),
                crate::widgets::Field::Combo { label, .. } => format!("combo:{label}"),
            })
            .collect();
        assert_eq!(
            kinds,
            vec![
                format!(
                    "check:{}:false",
                    crate::lang::msg("MConfigCmdlineEditBlock")
                ),
                format!(
                    "check:{}:true",
                    crate::lang::msg("MConfigCmdlineDelRemovesBlocks")
                ),
                format!(
                    "check:{}:true",
                    crate::lang::msg("MConfigCmdlineAutoComplete")
                ),
                format!(
                    "check:{}:false",
                    crate::lang::msg("MConfigCmdlineUsePromptFormat")
                ),
                "edit:$p$g".into(),
                format!(
                    "check:{}:true",
                    crate::lang::msg("MConfigCmdlineUseHomeDir")
                ),
                "edit:%FARHOME%".into(),
            ]
        );
        assert!(form.fields.iter().all(|field| {
            !matches!(field, crate::widgets::Field::Check { label, .. } if label.contains("Quote"))
        }));
        assert!(!app.config.quote_names);

        let mut buf = ratatui::buffer::Buffer::empty(area);
        crate::draw::render(&app, area, &mut buf);
        let text = buffer_text(&buf);
        assert!(text.contains("Command line settings"), "{text}");
        assert!(text.contains("Persistent blocks"), "{text}");
        assert!(text.contains("Del removes blocks"), "{text}");
        assert!(text.contains("AutoComplete"), "{text}");
        assert!(text.contains("Set command line prompt format"), "{text}");
        assert!(text.contains("Use home dir"), "{text}");
        assert!(text.contains("$p$g"), "{text}");
        assert!(text.contains("%FARHOME%"), "{text}");
        assert!(!text.contains("Quote names"), "{text}");
        assert!(!text.contains("&Persistent"), "{text}");

        crate::actions::on_done(
            &mut app,
            crate::widgets::Done::Form {
                id: "opt.cmdline".into(),
                texts: vec!["($p)".into(), "/opt/far".into()],
                checks: vec![true, false, false, true, false],
                combos: Vec::new(),
                button: 1,
            },
        );
        assert!(!app.config.cmdline.edit_block, "Cancel writes nothing");
        assert!(app.config.cmdline.del_removes_blocks);
        assert!(app.config.cmdline.auto_complete);
        assert!(!app.config.cmdline.use_prompt_format);
        assert_eq!(app.config.cmdline.prompt_format, "$p$g");
        assert!(app.config.cmdline.use_home_dir);
        assert_eq!(app.config.cmdline.home_dir, "%FARHOME%");
        assert!(
            !app.config.quote_names,
            "this dialog does not edit quote_names"
        );

        app.config.cmdline.edit_block = true;
        app.config.cmdline.del_removes_blocks = false;
        app.config.cmdline.auto_complete = false;
        app.config.cmdline.use_prompt_format = true;
        app.config.cmdline.prompt_format = "($p)".into();
        app.config.cmdline.use_home_dir = false;
        app.config.cmdline.home_dir = "/opt/far".into();
        crate::actions::run_menu(&mut app, "opt.cmdline");
        let shown_form = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(dialog)) => &option_fields(dialog),
            other => panic!("opt.cmdline must push a form, got {other:?}"),
        };
        assert_eq!(shown_form.id, "opt.cmdline");
        assert_eq!(shown_form.title, crate::lang::msg("MConfigCmdlineTitle"));
        assert_eq!(shown_form.checks(), vec![true, false, false, true, false]);
        assert_eq!(
            shown_form.edits(),
            vec!["($p)".to_string(), "/opt/far".to_string()]
        );
    }

    #[test]
    fn autocomplete_settings() {
        let scratch = Scratch::new("complete");
        let path = scratch.0.join("far.db");
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let defaults = AutoCompleteSettings::load(&db);
            assert!(defaults.show_list);
            assert!(!defaults.modal_list);
            assert!(!defaults.append);
            assert_eq!(db.get_i64("Interface.Completion", "ShowList", -1), -1);
            assert_eq!(db.get_i64("Interface.Completion", "ModalList", -1), -1);
            assert_eq!(db.get_i64("Interface.Completion", "Append", -1), -1);
            assert_eq!(
                db.get_i64("Interface.Completion", "AppendCompletion", -1),
                -1
            );

            let mut settings = AutoCompleteSettings::default();
            settings.apply_form(&[false, true, true]);
            assert!(!settings.show_list);
            assert!(settings.modal_list);
            assert!(settings.append);
            settings.save(&db).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert_eq!(db.get_i64("Interface.Completion", "ShowList", -1), 0);
            assert_eq!(db.get_i64("Interface.Completion", "ModalList", -1), 1);
            assert_eq!(db.get_i64("Interface.Completion", "Append", -1), 1);
            assert_eq!(db.get_string("Interface.Completion", "ShowList"), None);
            assert_eq!(db.get_string("Interface.Completion", "ModalList"), None);
            assert_eq!(db.get_string("Interface.Completion", "Append"), None);
            assert_eq!(
                db.get_i64("Interface.Completion", "AppendCompletion", -1),
                -1
            );
            let loaded = AutoCompleteSettings::load(&db);
            assert!(!loaded.show_list);
            assert!(
                loaded.modal_list,
                "ModalList stays true while ShowList is false"
            );
            assert!(loaded.append);

            let mut cfg = Config::default();
            assert!(cfg.tab_complete);
            cfg.autocomplete.show_list = true;
            cfg.autocomplete.modal_list = false;
            cfg.autocomplete.append = false;
            cfg.read_autocomplete(&db);
            assert!(!cfg.autocomplete.show_list);
            assert!(cfg.autocomplete.modal_list);
            assert!(cfg.autocomplete.append);
            assert!(
                cfg.tab_complete,
                "reading completion rows does not edit tab_complete"
            );

            cfg.autocomplete.show_list = true;
            cfg.autocomplete.modal_list = false;
            cfg.autocomplete.append = true;
            cfg.tab_complete = false;
            cfg.write_autocomplete(&db).unwrap();
            assert!(!cfg.tab_complete);
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let loaded = AutoCompleteSettings::load(&db);
            assert!(loaded.show_list);
            assert!(!loaded.modal_list);
            assert!(loaded.append);
            assert_eq!(db.get_i64("Interface.Completion", "TabComplete", -1), -1);

            let json_path = scratch.0.join("boot.json");
            let mut shown = Config::default();
            shown.tab_complete = true;
            shown.autocomplete.show_list = false;
            shown.autocomplete.modal_list = true;
            shown.autocomplete.append = false;
            save_with(Some(&db), &json_path, &shown).unwrap();
            let booted = load_with(Some(&db), &json_path);
            assert!(!booted.autocomplete.show_list);
            assert!(booted.autocomplete.modal_list);
            assert!(!booted.autocomplete.append);
            assert!(booted.tab_complete);
            assert_eq!(db.get_i64("Interface.Completion", "ShowList", -1), 0);
            assert_eq!(db.get_i64("Interface.Completion", "ModalList", -1), 1);
            assert_eq!(db.get_i64("Interface.Completion", "Append", -1), 0);
        }

        let mut app = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
        assert!(app.config.tab_complete);
        app.config.autocomplete.show_list = false;
        app.config.autocomplete.modal_list = true;
        app.config.autocomplete.append = false;
        crate::actions::run_menu(&mut app, "opt.complete");
        assert!(
            app.modal
                .iter()
                .all(|modal| !matches!(modal, crate::widgets::Modal::Ask(ask) if ask.id == "info")),
            "opt.complete must not push an info message"
        );
        let form = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(form)) => form.clone(),
            other => panic!("opt.complete must push a dialog, got {other:?}"),
        };
        assert_eq!(form.id, "opt.complete");
        assert_eq!(form.title, crate::lang::msg("MConfigAutoCompleteTitle"));
        assert_eq!(form.title, "AutoComplete settings");
        assert_ne!(form.title, "Autocomplete");
        fn check_field(dialog:&crate::dialog::Dialog,label:&str)->(bool,bool) {
            dialog.items().find_map(|(id,item)|match item.control {
                crate::dialog::Control::Checkbox(value) if item.label==label=>Some((value,!dialog.enabled(id))),
                _=>None,
            }).unwrap()
        }
        assert_eq!(form.checks(), vec![false, true, false]);
        let show = crate::lang::msg("MConfigAutoCompleteShowList");
        let modal = crate::lang::msg("MConfigAutoCompleteModalList");
        let append = crate::lang::msg("MConfigAutoCompleteAutoAppend");
        assert_eq!(show, "&Show a list");
        assert_eq!(modal, "&Modal mode");
        assert_eq!(append, "&Append the first matched item");
        assert_eq!(check_field(&form, &show), (false, false));
        assert_eq!(
            check_field(&form, &modal),
            (true, true),
            "a clear ShowList disables ModalList and keeps its value"
        );
        assert_eq!(check_field(&form, &append), (false, false));
        assert!(form.items().all(|(_,item)| !item.label.contains("Tab completes")));
        assert!(app.config.tab_complete);

        let area = ratatui::layout::Rect::new(0, 0, 80, 24);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        crate::draw::render(&app, area, &mut buf);
        let text = buffer_text(&buf);
        assert!(text.contains("AutoComplete settings"), "{text}");
        assert!(text.contains("Show a list"), "{text}");
        assert!(text.contains("Modal mode"), "{text}");
        assert!(text.contains("Append the first matched item"), "{text}");
        assert!(!text.contains("Tab completes"), "{text}");
        assert!(!text.contains("&Show"), "{text}");
        let inactive = label_style(&buf, "odal mode");
        assert_eq!(inactive.fg, Some(ratatui::style::Color::DarkGray));
        assert_eq!(inactive.bg, Some(ratatui::style::Color::Gray));
        let mark = label_style(&buf, "[x]");
        assert_eq!(
            mark.fg,
            Some(ratatui::style::Color::DarkGray),
            "the disabled box is inactive"
        );
        let show_style = label_style(&buf, "how a list");
        assert_ne!(show_style.fg, Some(ratatui::style::Color::DarkGray));

        let tab = crate::keys::Key::plain(crate::keys::BaseKey::Tab);
        let back = crate::keys::Key::plain(crate::keys::BaseKey::BackTab);
        let space = crate::keys::Key::char(' ');
        let alt_m = crate::keys::Key {
            base: crate::keys::BaseKey::Char('m'),
            ctrl: false,
            alt: true,
            shift: false,
        };
        let mut form = form;
        assert_eq!(form.focus(), form.items().next().map(|(id,_)|id));
        form.on_key(tab);
        form.on_key(space);
        assert_eq!(
            form.checks(),
            vec![false, true, true],
            "Tab skips the disabled ModalList check, so Space toggles Append"
        );
        assert_eq!(check_field(&form, &modal).1, true);
        form.on_key(alt_m);
        assert_eq!(
            form.checks(),
            vec![false, true, true],
            "a hotkey does not toggle a disabled ModalList"
        );
        form.on_key(back);
        form.on_key(space);
        assert_eq!(form.checks(), vec![true, true, true]);
        assert!(
            !check_field(&form, &modal).1,
            "checking ShowList enables ModalList again"
        );
        assert!(check_field(&form, &modal).0);
        form.on_key(tab);
        form.on_key(space);
        assert_eq!(form.checks(), vec![true, false, true]);
        form.on_key(back);
        form.on_key(space);
        assert_eq!(form.checks(), vec![false, false, true]);
        assert!(
            check_field(&form, &modal).1,
            "clearing ShowList disables ModalList"
        );
        assert!(
            !check_field(&form, &modal).0,
            "disabling ModalList does not change its value"
        );
        let disabled_modal = form.checks();
        let mut written = AutoCompleteSettings::default();
        written.apply_form(&disabled_modal);
        assert!(!written.show_list);
        assert!(!written.modal_list);
        assert!(written.append);
        {
            let db = ConfigDb::open_at(&path).unwrap();
            written.save(&db).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let loaded = AutoCompleteSettings::load(&db);
            assert!(!loaded.show_list);
            assert!(!loaded.modal_list);
            assert!(loaded.append);
        }
        form.on_key(space);
        assert_eq!(
            form.checks(),
            vec![true, false, true],
            "checking ShowList again keeps the previous ModalList value"
        );
        assert!(!check_field(&form, &modal).1);

        crate::actions::on_done(
            &mut app,
            crate::widgets::Done::Form {
                id: "opt.complete".into(),
                texts: Vec::new(),
                checks: vec![true, false, true],
                combos: Vec::new(),
                button: 1,
            },
        );
        assert!(!app.config.autocomplete.show_list, "Cancel writes nothing");
        assert!(app.config.autocomplete.modal_list);
        assert!(!app.config.autocomplete.append);
        assert!(
            app.config.tab_complete,
            "this dialog does not edit tab_complete"
        );

        crate::actions::run_menu(&mut app, "opt.complete");
        let shown = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(form)) => form,
            other => panic!("opt.complete must push a dialog, got {other:?}"),
        };
        assert_eq!(shown.id, "opt.complete");
        assert_eq!(shown.title, crate::lang::msg("MConfigAutoCompleteTitle"));
        assert_eq!(shown.checks(), vec![false, true, false]);
        assert_eq!(check_field(shown, &modal), (true, true));
    }

    #[test]
    fn info_panel_settings() {
        let scratch = Scratch::new("info");
        let path = scratch.0.join("far.db");
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let defaults = InfoPanelSettings::load(&db);
            assert!(!defaults.show_power_status);
            assert!(defaults.show_cd_info);
            assert_eq!(defaults.computer_name_format, 4);
            assert_eq!(defaults.user_name_format, 0);
            assert_eq!(db.get_i64("Panel.Info", "ShowPowerStatus", -1), -1);
            assert_eq!(db.get_i64("Panel.Info", "ShowCDInfo", -1), -1);
            assert_eq!(db.get_i64("Panel.Info", "InfoComputerNameFormat", -1), -1);
            assert_eq!(db.get_i64("Panel.Info", "InfoUserNameFormat", -1), -1);
            assert_eq!(db.get_i64("Panel.Info", "ComputerNameFormat", -1), -1);
            assert_eq!(db.get_i64("Panel.Info", "UserNameFormat", -1), -1);

            let mut settings = defaults;
            settings.apply_form(&[true, false], &[0, 14]);
            assert!(settings.show_power_status);
            assert!(!settings.show_cd_info);
            assert_eq!(
                settings.computer_name_format, 0,
                "NetBIOS is integer 0, not the default 4"
            );
            assert_eq!(settings.user_name_format, 14);
            settings.save(&db).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert_eq!(
                db.get_i64("Panel.Info", "InfoComputerNameFormat", -1),
                0,
                "InfoComputerNameFormat 0 survives reopen"
            );
            assert_eq!(db.get_string("Panel.Info", "InfoComputerNameFormat"), None);
            assert_eq!(db.get_i64("Panel.Info", "ShowPowerStatus", -1), 1);
            assert_eq!(db.get_string("Panel.Info", "ShowPowerStatus"), None);
            assert!(
                db.get_bool("Panel.Info", "ShowPowerStatus", false),
                "ShowPowerStatus true round-trips"
            );
            assert_eq!(db.get_i64("Panel.Info", "ShowCDInfo", -1), 0);
            assert_eq!(db.get_string("Panel.Info", "ShowCDInfo"), None);
            assert_eq!(db.get_i64("Panel.Info", "InfoUserNameFormat", -1), 14);
            assert_eq!(db.get_string("Panel.Info", "InfoUserNameFormat"), None);
            assert_eq!(db.get_i64("Panel.Info", "ComputerNameFormat", -1), -1);
            assert_eq!(db.get_i64("Panel.Info", "UserNameFormat", -1), -1);
            let loaded = InfoPanelSettings::load(&db);
            assert!(loaded.show_power_status);
            assert!(!loaded.show_cd_info);
            assert_eq!(loaded.computer_name_format, 0);
            assert_eq!(loaded.user_name_format, 14);

            let mut cfg = Config::default();
            cfg.info_panel.computer_name_format = 4;
            cfg.info_panel.show_power_status = false;
            cfg.info_panel.show_cd_info = true;
            cfg.info_panel.user_name_format = 0;
            cfg.read_info_panel(&db);
            assert_eq!(cfg.info_panel.computer_name_format, 0);
            assert!(cfg.info_panel.show_power_status);
            assert!(!cfg.info_panel.show_cd_info);
            assert_eq!(cfg.info_panel.user_name_format, 14);

            cfg.info_panel.computer_name_format = 1;
            cfg.info_panel.show_power_status = false;
            cfg.info_panel.show_cd_info = true;
            cfg.info_panel.user_name_format = 10;
            cfg.write_info_panel(&db).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert_eq!(db.get_i64("Panel.Info", "InfoComputerNameFormat", -1), 1);
            assert_eq!(db.get_i64("Panel.Info", "ShowPowerStatus", -1), 0);
            assert_eq!(db.get_i64("Panel.Info", "ShowCDInfo", -1), 1);
            assert_eq!(db.get_i64("Panel.Info", "InfoUserNameFormat", -1), 10);
            let json_path = scratch.0.join("boot.json");
            let mut shown = Config::default();
            shown.info_panel.show_power_status = true;
            shown.info_panel.show_cd_info = false;
            shown.info_panel.computer_name_format = 0;
            shown.info_panel.user_name_format = 14;
            save_with(Some(&db), &json_path, &shown).unwrap();
            let booted = load_with(Some(&db), &json_path);
            assert!(booted.info_panel.show_power_status);
            assert!(!booted.info_panel.show_cd_info);
            assert_eq!(booted.info_panel.computer_name_format, 0);
            assert_eq!(booted.info_panel.user_name_format, 14);
        }

        let computer = computer_name_items();
        let user = user_name_items();
        assert_eq!(computer.len(), 8);
        assert_eq!(user.len(), 11);
        assert_eq!(
            computer.iter().map(|(value, _)| *value).collect::<Vec<_>>(),
            vec![0, 1, 2, 3, 4, 5, 6, 7]
        );
        assert_eq!(
            user.iter().map(|(value, _)| *value).collect::<Vec<_>>(),
            vec![0, 1, 2, 3, 6, 7, 8, 10, 12, 13, 14]
        );
        assert_eq!(computer[0].1, "NetBIOS");
        assert_eq!(computer[4].1, "Physical NetBIOS");
        assert_eq!(user[0].1, "Logon name");
        assert_eq!(user[6].1, "User Principial Name");
        assert_eq!(user[10].1, "Surname");

        let mut app = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
        assert!(!app.config.info_panel.show_power_status);
        assert!(app.config.info_panel.show_cd_info);
        assert_eq!(app.config.info_panel.computer_name_format, 4);
        assert_eq!(app.config.info_panel.user_name_format, 0);
        crate::actions::run_menu(&mut app, "opt.info");
        assert!(
            app.modal.iter().all(|modal| !matches!(
                modal,
                crate::widgets::Modal::Ask(ask) if ask.id == "info"
            )),
            "opt.info must not push an info message"
        );
        let dialog = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(dialog)) => dialog.clone(),
            other => panic!("opt.info must push a form, got {other:?}"),
        };
        let form = option_fields(&dialog);
        assert_eq!(form.id, "opt.info");
        assert_eq!(form.title, crate::lang::msg("MConfigInfoPanelTitle"));
        assert_eq!(form.title, "InfoPanel settings");
        assert!(form.edits().is_empty());
        assert_eq!(form.checks(), vec![false, true]);
        assert_eq!(form.combos(), vec![4, 0]);
        assert_eq!(form.fields.len(), 4);
        let combos: Vec<(String, i64, Vec<(i64, String)>)> = form
            .fields
            .iter()
            .filter_map(|field| match field {
                crate::widgets::Field::Combo {
                    label,
                    value,
                    items,
                } => Some((label.clone(), *value, items.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(combos.len(), 2);
        assert_eq!(combos[0].0, crate::lang::msg("MConfigInfoPanelCNTitle"));
        assert_eq!(combos[0].0, "Computer &name format");
        assert_eq!(combos[0].1, 4);
        assert_eq!(combos[0].2, computer);
        assert_eq!(combos[1].0, crate::lang::msg("MConfigInfoPanelUNTitle"));
        assert_eq!(combos[1].0, "&User name format");
        assert_eq!(combos[1].1, 0);
        assert_eq!(combos[1].2, user);
        assert_eq!(
            check_field(&form, &crate::lang::msg("MConfigInfoPanelShowPowerStatus")),
            (false, false)
        );
        assert_eq!(
            check_field(&form, &crate::lang::msg("MConfigInfoPanelShowCDInfo")),
            (true, false)
        );
        let shown_fields = format!("{:?}", form.fields);
        assert!(
            !shown_fields.contains("The info panel shows the current file"),
            "{shown_fields}"
        );

        let area = ratatui::layout::Rect::new(0, 0, 120, 30);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        crate::draw::render(&app, area, &mut buf);
        let text = buffer_text(&buf);
        assert!(text.contains("InfoPanel settings"), "{text}");
        assert!(text.contains("Show power status"), "{text}");
        assert!(text.contains("Show CD drive parameters"), "{text}");
        assert!(text.contains("Computer name format"), "{text}");
        assert!(text.contains("User name format"), "{text}");
        assert!(text.contains("Physical NetBIOS"), "{text}");
        assert!(text.contains("Logon name"), "{text}");
        assert!(
            !text.contains("The info panel shows the current file"),
            "{text}"
        );
        assert!(!text.contains("&power"), "{text}");
        assert!(!text.contains("&CD"), "{text}");

        let mut dialog = dialog;
        dialog.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Tab));
        dialog.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Tab));
        dialog.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Right));
        assert_eq!(option_fields(&dialog).combos(), vec![5, 0]);
        dialog.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Left));
        dialog.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Left));
        assert_eq!(option_fields(&dialog).combos(), vec![3, 0]);
        dialog.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Tab));
        for _ in 0..4 {
            dialog.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Right));
        }
        assert_eq!(option_fields(&dialog).combos(), vec![3, 6]);
        dialog.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Left));
        assert_eq!(option_fields(&dialog).combos(), vec![3, 3]);
        match dialog.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Enter)) {
            crate::widgets::WidgetOut::Done(crate::widgets::Done::Dialog(result)) => {
                assert_eq!(result.id, "opt.info");
                assert!(result.texts.is_empty());
                assert_eq!(result.checks, vec![false, true]);
                assert_eq!(result.combo_values, vec![3, 3]);
                assert_eq!(Some(result.control), dialog.default_button());
            }
            other => panic!("Enter on a combo must submit the form, got {other:?}"),
        }

        crate::actions::on_done(
            &mut app,
            crate::widgets::Done::Form {
                id: "opt.info".into(),
                texts: Vec::new(),
                checks: vec![true, false],
                combos: vec![0, 14],
                button: 1,
            },
        );
        assert!(
            !app.config.info_panel.show_power_status,
            "Cancel writes nothing"
        );
        assert!(app.config.info_panel.show_cd_info);
        assert_eq!(app.config.info_panel.computer_name_format, 4);
        assert_eq!(app.config.info_panel.user_name_format, 0);

        app.config.info_panel.show_power_status = true;
        app.config.info_panel.show_cd_info = false;
        app.config.info_panel.computer_name_format = 0;
        app.config.info_panel.user_name_format = 14;
        crate::actions::run_menu(&mut app, "opt.info");
        let shown = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(dialog)) => &option_fields(dialog),
            other => panic!("opt.info must push a form, got {other:?}"),
        };
        assert_eq!(shown.id, "opt.info");
        assert_eq!(shown.title, crate::lang::msg("MConfigInfoPanelTitle"));
        assert_eq!(shown.checks(), vec![true, false]);
        assert_eq!(shown.combos(), vec![0, 14]);
        assert!(shown.fields.iter().any(|field| {
            matches!(field, crate::widgets::Field::Combo { label, value, items }
                if label == "Computer &name format"
                    && *value == 0
                    && items.iter().any(|(item, text)| *item == 0 && text == "NetBIOS"))
        }));
    }

    #[test]
    fn profile_group_selection_follows_nested_exclusion_and_ignores_unknown_groups() {
        use crate::filelist::{FileList, Place};
        let scratch = Scratch::new("mask-group-profile");
        let db = ConfigDb::open_at(&scratch.0.join("far.db")).unwrap();
        insert_mask_group(&db, "mine", "<ext>|bad*").unwrap();
        insert_mask_group(&db, "ext", "*.mine,<unknown>").unwrap();
        for name in ["good.mine", "bad.mine", "other"] {
            std::fs::write(scratch.0.join(name), "").unwrap();
        }
        let cfg = load_with(Some(&db), &scratch.0.join("config.json"));
        let mut panel = FileList::open(Place::Dir(scratch.0.clone()), crate::state::list_opt(&cfg, true), 3);
        assert!(panel.select_mask("<mine>", true, false));
        let marked: Vec<_> = panel.entries.iter().filter(|e| e.selected).map(|e| &e.info.name).collect();
        assert_eq!(marked, ["good.mine"]);
        assert!(!panel.select_mask("<unknown>", true, true));
    }

    #[test]
    fn mask_groups() {
        const ARC: &str = "*.zip,*.rar,*.[7bgxl]z,*.[bg]zip,*.tar,*.t[agbxl]z,*.z,*.ar[cj],*.r[0-9][0-9],*.a[0-9][0-9],*.bz2,*.cab,*.jar,*.lha,*.lzh,*.ha,*.ac[bei],*.pa[ck],*.rk,*.cpio,*.rpm,*.zoo,*.hqx,*.sit,*.ice,*.uc2,*.ain,*.imp,*.777,*.ufa,*.boa,*.bs[2a],*.sea,*.[ah]pk,*.ddi,*.x2,*.rkv,*.[lw]sz,*.h[ay]p,*.lim,*.sqz,*.chz,*.aa[br],*.zst";
        const TEMP: &str = "*.bak,*.tmp";
        const EXEC: &str = "*.exe,*.cmd,*.bat,*.com,%PATHEXT%";

        let scratch = Scratch::new("masks");
        let path = scratch.0.join("far.db");
        {
            let db = ConfigDb::open_at(&path).unwrap();
            insert_mask_group(&db, "mine", "*.mine").unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let stored = db
                .get_string("Masks", "mine")
                .expect("mine survives reopen");
            let mut masks = crate::filemasks::FileMasks::new();
            assert!(masks.set(&stored));
            assert!(masks.compare("a.mine"));
            assert!(!masks.compare("a.txt"));
            delete_mask_group(&db, "mine").unwrap();
            assert_eq!(db.get_string("Masks", "mine"), None);
            // Ctrl+R writes the three defaults and does not remove other names.
            restore_mask_groups(&db).unwrap();
            assert_eq!(db.get_string("Masks", "exec").as_deref(), Some(EXEC));
            assert_eq!(db.get_string("Masks", "temp").as_deref(), Some(TEMP));
            assert_eq!(db.get_string("Masks", "arc").as_deref(), Some(ARC));
            insert_mask_group(&db, "mine", "*.mine").unwrap();
            restore_mask_groups(&db).unwrap();
            assert_eq!(db.get_string("Masks", "mine").as_deref(), Some("*.mine"));
            assert_eq!(db.get_string("Masks", "exec").as_deref(), Some(EXEC));
            assert_eq!(db.get_string("Masks", "temp").as_deref(), Some(TEMP));
            assert_eq!(db.get_string("Masks", "arc").as_deref(), Some(ARC));
        }

        let empty = ConfigDb::open_at(&scratch.0.join("empty.db")).unwrap();
        let _ = load_with(Some(&empty), &scratch.0.join("empty.json"));
        assert_eq!(empty.get_string("Masks", "exec").as_deref(), Some(EXEC));
        assert_eq!(empty.get_string("Masks", "temp").as_deref(), Some(TEMP));
        assert_eq!(empty.get_string("Masks", "arc").as_deref(), Some(ARC));

        let only_mine = ConfigDb::open_at(&scratch.0.join("mine.db")).unwrap();
        insert_mask_group(&only_mine, "mine", "*.mine").unwrap();
        let _ = load_with(Some(&only_mine), &scratch.0.join("mine.json"));
        assert_eq!(
            only_mine.get_string("Masks", "mine").as_deref(),
            Some("*.mine")
        );
        assert_eq!(only_mine.get_string("Masks", "exec"), None);
        assert_eq!(only_mine.get_string("Masks", "temp"), None);
        assert_eq!(only_mine.get_string("Masks", "arc"), None);

        // Do not call run_menu: that reads config_dir()/far.db through ConfigDb::open().
        let listed = ConfigDb::open_at(&path).unwrap();
        let rows = listed.list_strings("Masks").unwrap();
        assert!(rows.iter().any(|(name, _)| name == "mine"));
        let items = rows
            .iter()
            .map(|(name, value)| crate::widgets::VItem::item(name, value, ""))
            .collect();
        let mut app = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
        app.modal
            .push(crate::widgets::Modal::List(crate::widgets::VMenu::new(
                "opt.masks",
                &crate::lang::msg("MMaskGroupTitle"),
                items,
            )));
        assert!(
            app.modal.iter().all(|modal| match modal {
                crate::widgets::Modal::Ask(ask) => {
                    ask.id != "info" && ask.lines.iter().all(|line| !line.contains("<exec>"))
                }
                _ => true,
            }),
            "opt.masks must not push an info note about <exec> programs"
        );
        let menu = match app.modal.last() {
            Some(crate::widgets::Modal::List(menu)) => menu,
            other => panic!("opt.masks must push a menu, got {other:?}"),
        };
        assert_eq!(menu.id, "opt.masks");
        assert_eq!(menu.title, crate::lang::msg("MMaskGroupTitle"));
        assert_eq!(menu.title, "Groups of file masks");

        let key = |base| crate::keys::Key::plain(base);
        crate::input::on_input(
            &mut app,
            crate::keys::Input::Key(key(crate::keys::BaseKey::Insert)),
        );
        let form = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(dialog)) => &option_fields(dialog),
            other => panic!("Ins must open an empty mask-group form, got {other:?}"),
        };
        assert_eq!(form.id, "opt.masks.insert");
        assert_eq!(form.title, crate::lang::msg("MMaskGroupTitle"));
        let labels: Vec<String> = form
            .fields
            .iter()
            .filter_map(|field| match field {
                crate::widgets::Field::Label(text) => Some(text.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            labels,
            vec![
                crate::lang::msg("MMaskGroupName"),
                crate::lang::msg("MMaskGroupMasks"),
            ]
        );
        assert_eq!(form.edits(), vec![String::new(), String::new()]);
        let buttons: Vec<String> = form
            .buttons
            .iter()
            .map(|button| button.label.clone())
            .collect();
        assert_eq!(
            buttons,
            vec![crate::lang::msg("MOk"), crate::lang::msg("MCancel")]
        );
        crate::input::on_input(
            &mut app,
            crate::keys::Input::Key(key(crate::keys::BaseKey::Esc)),
        );
        assert!(matches!(
            app.modal.last(),
            Some(crate::widgets::Modal::List(menu)) if menu.id == "opt.masks"
        ));

        crate::input::on_input(
            &mut app,
            crate::keys::Input::Key(key(crate::keys::BaseKey::F(7))),
        );
        let find = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(dialog)) => &option_fields(dialog),
            other => panic!("F7 must open the find-mask form, got {other:?}"),
        };
        assert_eq!(find.id, "opt.masks.find");
        assert_eq!(find.title, crate::lang::msg("MFileFilterTitle"));
        assert_eq!(find.title, "Filter");
        assert!(find.fields.iter().any(|field| matches!(
            field,
            crate::widgets::Field::Label(text) if text == &crate::lang::msg("MMaskGroupFindMask")
        )));
        crate::input::on_input(
            &mut app,
            crate::keys::Input::Key(key(crate::keys::BaseKey::Esc)),
        );

        crate::input::on_input(
            &mut app,
            crate::keys::Input::Key(crate::keys::Key {
                base: crate::keys::BaseKey::Char('r'),
                ctrl: true,
                alt: false,
                shift: false,
            }),
        );
        let ask = match app.modal.last() {
            Some(crate::widgets::Modal::Ask(ask)) => ask,
            other => panic!("Ctrl+R must ask before restoring defaults, got {other:?}"),
        };
        assert_eq!(ask.id, "opt.masks.restore");
        assert_eq!(ask.title, crate::lang::msg("MMaskGroupTitle"));
        assert_eq!(ask.lines, vec![crate::lang::msg("MMaskGroupRestore")]);
        assert_eq!(
            ask.buttons,
            vec![crate::lang::msg("MYes"), crate::lang::msg("MCancel")]
        );
        crate::input::on_input(
            &mut app,
            crate::keys::Input::Key(key(crate::keys::BaseKey::Esc)),
        );
        assert!(matches!(
            app.modal.last(),
            Some(crate::widgets::Modal::List(menu)) if menu.id == "opt.masks"
        ));
        crate::input::on_input(
            &mut app,
            crate::keys::Input::Key(key(crate::keys::BaseKey::Esc)),
        );
        assert!(app.modal.is_empty(), "Esc with no filter closes the menu");

        let mut groups = crate::widgets::VMenu::new(
            "opt.masks",
            "Groups of file masks",
            vec![
                crate::widgets::VItem::item("mine", "mine", ""),
                crate::widgets::VItem::item("arc", "arc", ""),
            ],
        );
        groups.items[1].hidden = true;
        groups.filtered = true;
        groups.cursor = 0;
        let cleared = groups.on_key(key(crate::keys::BaseKey::Enter));
        assert!(matches!(cleared, crate::widgets::WidgetOut::Stay));
        assert!(
            !groups.filtered,
            "Enter clears the filter and does not edit"
        );
        assert!(groups.items.iter().all(|item| !item.hidden));
        groups.items[1].hidden = true;
        groups.filtered = true;
        let cleared = groups.on_key(key(crate::keys::BaseKey::F(10)));
        assert!(matches!(cleared, crate::widgets::WidgetOut::Stay));
        assert!(!groups.filtered);
        groups.filtered = true;
        let cleared = groups.on_key(key(crate::keys::BaseKey::Esc));
        assert!(
            matches!(cleared, crate::widgets::WidgetOut::Stay),
            "Esc clears the filter instead of closing"
        );
        let closed = groups.on_key(key(crate::keys::BaseKey::Esc));
        assert!(matches!(closed, crate::widgets::WidgetOut::Cancel));
        let edited = groups.on_key(key(crate::keys::BaseKey::Enter));
        assert!(matches!(
            edited,
            crate::widgets::WidgetOut::Done(crate::widgets::Done::Mask {
                cmd: crate::widgets::MaskCmd::Edit
            })
        ));
        let mut sort = crate::widgets::VMenu::new(
            "sort",
            "Sort",
            vec![crate::widgets::VItem::item("name", "&Name", "")],
        );
        assert!(matches!(
            sort.on_key(key(crate::keys::BaseKey::Enter)),
            crate::widgets::WidgetOut::Done(crate::widgets::Done::Pick { .. })
        ));
        assert!(matches!(
            sort.on_key(key(crate::keys::BaseKey::Insert)),
            crate::widgets::WidgetOut::Stay
        ));

        let mut hidden = crate::widgets::VMenu::new(
            "opt.masks",
            &crate::lang::msg("MMaskGroupTitle"),
            vec![
                crate::widgets::VItem::item("mine", "mine", ""),
                crate::widgets::VItem::item("arc", "arc", ""),
            ],
        );
        hidden.apply_filter(&[true, true]);
        assert!(hidden.items.iter().all(|item| item.hidden));
        assert!(
            matches!(
                hidden.on_key(key(crate::keys::BaseKey::Delete)),
                crate::widgets::WidgetOut::Stay
            ),
            "a filter that hides every row must not delete"
        );
        assert!(
            matches!(
                hidden.on_key(key(crate::keys::BaseKey::F(4))),
                crate::widgets::WidgetOut::Stay
            ),
            "a filter that hides every row must not edit"
        );
        let mut app = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
        app.modal.push(crate::widgets::Modal::List(hidden));
        crate::actions::on_done(
            &mut app,
            crate::widgets::Done::Mask {
                cmd: crate::widgets::MaskCmd::Delete,
            },
        );
        crate::actions::on_done(
            &mut app,
            crate::widgets::Done::Mask {
                cmd: crate::widgets::MaskCmd::Edit,
            },
        );
        assert!(
            matches!(app.modal.last(), Some(crate::widgets::Modal::List(menu)) if menu.id == "opt.masks"),
            "hidden rows are not a selection"
        );

        let mut app = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
        app.modal.push(crate::widgets::Modal::List(groups));
        crate::actions::on_done(
            &mut app,
            crate::widgets::Done::Mask {
                cmd: crate::widgets::MaskCmd::Delete,
            },
        );
        let ask = match app.modal.last() {
            Some(crate::widgets::Modal::Ask(ask)) => ask,
            other => panic!("Del must ask before deleting, got {other:?}"),
        };
        assert_eq!(ask.id, "opt.masks.delete");
        assert_eq!(ask.title, crate::lang::msg("MMaskGroupTitle"));
        assert_eq!(
            ask.lines,
            vec![crate::lang::msg("MMaskGroupAskDelete"), "mine".into()]
        );
        assert_eq!(
            ask.buttons,
            vec![crate::lang::msg("MDelete"), crate::lang::msg("MCancel")]
        );
        crate::actions::on_done(
            &mut app,
            crate::widgets::Done::Ask {
                id: "opt.masks.delete".into(),
                button: 1,
            },
        );
        assert!(
            matches!(app.modal.first(), Some(crate::widgets::Modal::List(menu)) if menu.items.iter().any(|item| item.id == "mine")),
            "Cancel deletes nothing"
        );
    }

    #[test]
    fn confirmations() {
        const NAMES: [&str; 14] = [
            "Copy",
            "Move",
            "RO",
            "Drag",
            "Delete",
            "DeleteFolder",
            "Esc",
            "RemoveConnection",
            "RemoveSUBST",
            "DetachVHD",
            "RemoveHotPlug",
            "AllowReedit",
            "HistoryClear",
            "Exit",
        ];
        const IDS: [&str; 14] = [
            "MSetConfirmCopy",
            "MSetConfirmMove",
            "MSetConfirmRO",
            "MSetConfirmDrag",
            "MSetConfirmDelete",
            "MSetConfirmDeleteFolders",
            "MSetConfirmEsc",
            "MSetConfirmRemoveConnection",
            "MSetConfirmRemoveSUBST",
            "MSetConfirmDetachVHD",
            "MSetConfirmRemoveHotPlug",
            "MSetConfirmAllowReedit",
            "MSetConfirmHistoryClear",
            "MSetConfirmExit",
        ];
        // Dialog order. Index 2 is RO. Index 4 is Delete. Index 9 is DetachVHD. Index 13 is Exit.
        let chosen = [
            true, false, false, true, false, true, false, true, false, false, true, false, true,
            false,
        ];

        let scratch = Scratch::new("confirm");
        let path = scratch.0.join("far.db");
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let defaults = ConfirmationSettings::load(&db);
            assert_eq!(confirmation_bits(&defaults), [true; 14]);
            for name in NAMES {
                assert_eq!(db.get_i64("Confirmations", name, -1), -1, "{name}");
                assert_eq!(db.get_string("Confirmations", name), None, "{name}");
            }
            assert_eq!(
                db.get_i64("Confirmations", "EscTwiceToInterrupt", -1),
                -1,
                "EscTwiceToInterrupt is not one of the 14 boxes"
            );

            let mut settings = defaults;
            settings.apply_form(&chosen);
            assert_eq!(confirmation_bits(&settings), chosen);
            settings.save(&db).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            for (name, on) in NAMES.iter().zip(chosen) {
                assert_eq!(
                    db.get_i64("Confirmations", name, -1),
                    if on { 1 } else { 0 },
                    "{name} is an integer"
                );
                assert_eq!(db.get_string("Confirmations", name), None, "{name}");
                assert_eq!(
                    db.get_bool("Confirmations", name, !on),
                    on,
                    "{name} round-trips"
                );
            }
            assert!(
                !db.get_bool("Confirmations", "DetachVHD", true),
                "DetachVHD false survives reopen"
            );
            assert_eq!(db.get_i64("Confirmations", "DetachVHD", -1), 0);
            assert_eq!(db.get_i64("Confirmations", "EscTwiceToInterrupt", -1), -1);
            let loaded = ConfirmationSettings::load(&db);
            assert_eq!(confirmation_bits(&loaded), chosen);
            assert!(!loaded.detach_vhd);
            assert!(!loaded.remove_subst);
            assert!(loaded.remove_hot_plug);
            assert!(!loaded.exit);
            assert!(!loaded.delete);
            assert!(!loaded.ro);

            let mut cfg = Config::default();
            cfg.confirm_quit = true;
            cfg.confirm_delete = true;
            cfg.confirm_overwrite = true;
            cfg.read_confirmations(&db);
            assert!(!cfg.confirm_quit, "Exit false copies onto confirm_quit");
            assert!(
                !cfg.confirm_delete,
                "Delete false copies onto confirm_delete"
            );
            assert!(
                cfg.confirm_overwrite,
                "overwrite is not a Confirmations row"
            );
            assert_eq!(confirmation_bits(&cfg.confirmations), chosen);

            cfg.confirmations.detach_vhd = true;
            cfg.confirmations.exit = true;
            cfg.confirmations.delete = true;
            cfg.write_confirmations(&db).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert!(db.get_bool("Confirmations", "DetachVHD", false));
            assert!(db.get_bool("Confirmations", "Exit", false));
            assert!(db.get_bool("Confirmations", "Delete", false));
            assert!(!db.get_bool("Confirmations", "Move", true));
            let mut restored = ConfirmationSettings::load(&db);
            restored.detach_vhd = false;
            restored.exit = false;
            restored.delete = false;
            restored.save(&db).unwrap();
        }

        let json_path = scratch.0.join("boot.json");
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let mut shown = Config::default();
            shown.confirm_quit = true;
            shown.confirm_delete = true;
            shown.confirm_overwrite = false;
            shown.confirmations = ConfirmationSettings::load(&db);
            assert!(!shown.confirmations.exit);
            assert!(!shown.confirmations.detach_vhd);
            save_with(Some(&db), &json_path, &shown).unwrap();
            let booted = load_with(Some(&db), &json_path);
            assert!(!booted.confirm_quit, "stored Exit false replaces JSON true");
            assert!(!booted.confirm_delete);
            assert!(!booted.confirm_overwrite);
            assert!(!booted.confirmations.detach_vhd);
            assert!(!booted.confirmations.exit);
        }

        let missing = ConfigDb::open_at(&scratch.0.join("missing.db")).unwrap();
        let missing_json = scratch.0.join("missing.json");
        let mut json_false = Config::default();
        json_false.confirm_quit = false;
        json_false.confirm_delete = false;
        json_false.confirm_overwrite = false;
        save_with(None, &missing_json, &json_false).unwrap();
        let replaced = load_with(Some(&missing), &missing_json);
        assert!(
            replaced.confirm_quit,
            "a missing Exit row is true and replaces JSON false"
        );
        assert!(
            replaced.confirm_delete,
            "a missing Delete row is true and replaces JSON false"
        );
        assert!(
            !replaced.confirm_overwrite,
            "overwrite stays on the JSON document"
        );
        assert!(replaced.confirmations.exit);
        assert!(replaced.confirmations.delete);
        assert!(replaced.confirmations.detach_vhd);
        assert_eq!(missing.get_i64("Confirmations", "Exit", -1), -1);
        assert_eq!(missing.get_i64("Confirmations", "Delete", -1), -1);
        assert_eq!(
            missing.get_i64("Confirmations", "EscTwiceToInterrupt", -1),
            -1
        );

        let json_only = scratch.0.join("json-only.json");
        save_with(None, &json_only, &json_false).unwrap();
        let kept = load_with(None, &json_only);
        assert!(!kept.confirm_quit);
        assert!(!kept.confirm_delete);
        assert!(!kept.confirm_overwrite);
        assert!(
            !kept.confirmations.exit,
            "without far.db the Exit box follows confirm_quit"
        );
        assert!(!kept.confirmations.delete);
        assert!(kept.confirmations.copy);
        assert!(kept.confirmations.detach_vhd);

        let mut partial = ConfirmationSettings::default();
        partial.exit = false;
        partial.detach_vhd = false;
        partial.apply_form(&[false]);
        assert!(!partial.copy);
        assert!(partial.move_files);
        assert!(partial.ro);
        assert!(!partial.detach_vhd);
        assert!(!partial.exit);

        let mut mapped = Config::default();
        mapped.confirm_overwrite = true;
        mapped.confirm_quit = true;
        mapped.confirm_delete = true;
        mapped.apply_confirmations(&chosen);
        assert_eq!(confirmation_bits(&mapped.confirmations), chosen);
        assert!(!mapped.confirm_quit, "Exit copies onto confirm_quit");
        assert!(!mapped.confirm_delete, "Delete copies onto confirm_delete");
        assert!(
            mapped.confirm_overwrite,
            "checks[2] is RO and must not clear confirm_overwrite"
        );
        assert!(!mapped.confirmations.ro);

        for op in [
            crate::platform::detach_vhd(),
            crate::platform::remove_subst(),
            crate::platform::remove_hotplug(),
        ] {
            let err = op.expect_err("Linux cannot perform this confirmation operation");
            assert_eq!(err.kind(), std::io::ErrorKind::Unsupported);
        }

        let mut asking = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
        assert!(asking.config.confirm_quit);
        asking.config.auto_save = false;
        crate::actions::quit_ask(&mut asking);
        assert!(!asking.quit, "Exit true asks before quitting");
        match asking.modal.last() {
            Some(crate::widgets::Modal::Ask(ask)) => assert_eq!(ask.id, "quit"),
            other => panic!("Exit true must push a quit confirm, got {other:?}"),
        }

        let mut app = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
        app.config.confirmations = ConfirmationSettings::load(&ConfigDb::open_at(&path).unwrap());
        app.config.confirm_quit = app.config.confirmations.exit;
        app.config.confirm_delete = app.config.confirmations.delete;
        app.config.auto_save = false;
        assert!(!app.config.confirm_quit);
        crate::actions::quit_ask(&mut app);
        assert!(app.quit, "Exit false quits without a confirm");
        assert!(
            app.modal.is_empty(),
            "Exit false does not push a confirm, got {:?}",
            app.modal
        );

        app.quit = false;
        app.config.confirm_quit = true;
        app.config.confirm_delete = true;
        app.config.confirm_overwrite = true;
        crate::actions::run_menu(&mut app, "opt.confirm");
        assert!(
            app.modal
                .iter()
                .all(|modal| !matches!(modal, crate::widgets::Modal::Ask(ask) if ask.id == "info")),
            "opt.confirm must not push an info message"
        );
        let dialog = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(dialog)) => dialog.clone(),
            other => panic!("opt.confirm must push a form, got {other:?}"),
        };
        let form = option_fields(&dialog);
        assert_eq!(form.id, "opt.confirm");
        assert_eq!(form.title, crate::lang::msg("MSetConfirmTitle"));
        assert_eq!(form.title, "Confirmations");
        assert!(form.edits().is_empty());
        assert!(form.combos().is_empty());
        assert_eq!(form.fields.len(), 14);
        assert_eq!(form.checks(), chosen);
        let labels: Vec<String> = form
            .fields
            .iter()
            .map(|field| match field {
                crate::widgets::Field::Check { label, .. } => label.clone(),
                other => panic!("confirmations fields are checks, got {other:?}"),
            })
            .collect();
        assert_eq!(
            labels,
            IDS.map(crate::lang::msg).to_vec(),
            "the form is the 14 Far boxes"
        );
        assert_eq!(labels[2], "&Overwrite and delete R/O files");
        assert_eq!(labels[9], "Detach &virtual disk");
        assert_eq!(labels[13], "E&xit");
        for old in ["&Quit", "&Delete", "&Overwrite"] {
            assert!(
                labels.iter().all(|label| label != old),
                "confirmations is not the {old} box"
            );
        }
        assert_eq!(crate::lang::msg("MSetConfirmCopy"), "&Copy");
        assert_eq!(crate::lang::msg("MSetConfirmMove"), "&Move");
        assert_eq!(crate::lang::msg("MSetConfirmDelete"), "De&lete");
        assert_eq!(
            crate::lang::msg("MSetConfirmDeleteFolders"),
            "Delete non-empty &folders"
        );
        assert_eq!(
            crate::lang::msg("MSetConfirmRemoveSUBST"),
            "Delete &SUBST-disk"
        );
        assert_eq!(
            crate::lang::msg("MSetConfirmRemoveHotPlug"),
            "Hot&Plug-device removal"
        );

        let area = ratatui::layout::Rect::new(0, 0, 120, 40);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        crate::draw::render(&app, area, &mut buf);
        let text = buffer_text(&buf);
        assert!(text.contains("Confirmations"), "{text}");
        assert!(text.contains("Overwrite and delete R/O files"), "{text}");
        assert!(text.contains("Detach virtual disk"), "{text}");
        assert!(text.contains("SUBST-disk"), "{text}");
        assert!(text.contains("HotPlug-device removal"), "{text}");
        assert!(text.contains("Clear history list"), "{text}");

        let mut dialog = dialog;
        let cancel = dialog.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Esc));
        assert!(matches!(cancel, crate::widgets::WidgetOut::Cancel));
        crate::input::on_input(
            &mut app,
            crate::keys::Input::Key(crate::keys::Key::plain(crate::keys::BaseKey::Esc)),
        );
        assert!(
            app.modal
                .iter()
                .all(|modal| !matches!(modal, crate::widgets::Modal::Dialog(form) if form.id == "opt.confirm")),
            "Esc closes the form"
        );
        assert!(app.config.confirm_overwrite, "Esc writes nothing");
        assert!(app.config.confirm_quit, "Esc writes nothing");
        assert!(!app.config.confirmations.exit, "Esc writes nothing");
        assert!(!app.config.confirmations.detach_vhd, "Esc writes nothing");

        crate::actions::on_done(
            &mut app,
            crate::widgets::Done::Form {
                id: "opt.confirm".into(),
                texts: Vec::new(),
                checks: vec![false; 14],
                combos: Vec::new(),
                button: 1,
            },
        );
        assert!(app.config.confirm_overwrite, "Cancel writes nothing");
        assert!(app.config.confirm_quit, "Cancel writes nothing");
        assert!(app.config.confirm_delete, "Cancel writes nothing");
        assert!(!app.config.confirmations.ro, "Cancel writes nothing");
        assert!(!app.config.confirmations.exit, "Cancel writes nothing");
        assert!(
            !app.config.confirmations.detach_vhd,
            "Cancel writes nothing"
        );

        app.config.confirmations = ConfirmationSettings::default();
        crate::actions::run_menu(&mut app, "opt.confirm");
        let shown = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(dialog)) => &option_fields(dialog),
            other => panic!("opt.confirm must push a form, got {other:?}"),
        };
        assert_eq!(shown.id, "opt.confirm");
        assert_eq!(shown.title, "Confirmations");
        assert_eq!(shown.checks(), vec![true; 14]);
        assert_ne!(
            shown.checks(),
            vec![
                app.config.confirm_quit,
                app.config.confirm_delete,
                app.config.confirm_overwrite
            ]
        );
    }

    #[test]
    fn panel_modes() {
        const ORDER: [(u8, &str, &str); 10] = [
            (1, "MMenuBriefView", "&Brief"),
            (2, "MMenuMediumView", "&Medium"),
            (3, "MMenuFullView", "&Full"),
            (4, "MMenuWideView", "&Wide"),
            (5, "MMenuDetailedView", "Detai&led"),
            (6, "MMenuDizView", "&Descriptions"),
            (7, "MMenuLongDizView", "Lon&g descriptions"),
            (8, "MMenuOwnersView", "File own&ers"),
            (9, "MMenuLinksView", "File lin&ks"),
            (0, "MMenuAlternativeView", "&Alternative full"),
        ];
        const TITLES: &str = "N,S,C0";
        const WIDTHS: &str = "0,8,5";
        const STATUS_TITLES: &str = "NR,S";
        const STATUS_WIDTHS: &str = "0,6";
        // Bits 0, 1, 2, 3, 5, and 6. Bit 4 (16) is not a checkbox.
        const FLAGS: i64 = 1 + 2 + 4 + 8 + 32 + 64;

        let scratch = Scratch::new("modes");
        let path = scratch.0.join("far.db");
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert!(
                db.child_key(0, "panelmodes", false).unwrap().is_none(),
                "a missing mode row is not seeded"
            );
            let missing = super::load_panel_mode(&db, super::PanelModeSlot::Predefined(3));
            assert_eq!(missing, super::PanelMode::default());
            assert_eq!(missing.name, "");
            assert_eq!(missing.column_titles, "");
            assert!(db.child_key(0, "panelmodes", false).unwrap().is_none());

            let mut full = super::PanelMode::default();
            full.column_titles = TITLES.into();
            full.column_widths = WIDTHS.into();
            full.status_column_titles = STATUS_TITLES.into();
            full.status_column_widths = STATUS_WIDTHS.into();
            full.flags = FLAGS;
            super::save_panel_mode(&db, super::PanelModeSlot::Predefined(3), &full).unwrap();

            let mut brief = super::PanelMode::default();
            brief.name = "KeptBrief".into();
            brief.column_titles = "BR".into();
            super::save_panel_mode(&db, super::PanelModeSlot::Predefined(1), &brief).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let full = super::load_panel_mode(&db, super::PanelModeSlot::Predefined(3));
            assert_eq!(full.name, "");
            assert_eq!(
                full.column_titles, TITLES,
                "Full ColumnTitles survives reopen"
            );
            assert_eq!(full.column_widths, WIDTHS);
            assert_eq!(full.status_column_titles, STATUS_TITLES);
            assert_eq!(full.status_column_widths, STATUS_WIDTHS);
            assert_eq!(full.flags, FLAGS);
            assert_eq!(db.get_string("panelmodes", "ColumnTitles"), None);
            assert!(db.list_strings("panelmodes").unwrap().is_empty());

            let root = db
                .child_key(0, "panelmodes", false)
                .unwrap()
                .expect("panelmodes");
            let full_key = db.child_key(root, "3", false).unwrap().expect("mode id 3");
            assert_eq!(
                db.get_value(full_key, "ColumnTitles"),
                Some(StoredValue::Text(TITLES.into()))
            );
            assert_eq!(
                db.get_value(full_key, "Name"),
                Some(StoredValue::Text(String::new()))
            );
            assert_eq!(
                db.get_value(full_key, "Flags"),
                Some(StoredValue::Integer(FLAGS))
            );
            assert_eq!(FLAGS & 16, 0);
            let brief_key = db.child_key(root, "1", false).unwrap().expect("Brief row");
            assert_eq!(
                db.get_value(brief_key, "Name"),
                Some(StoredValue::Text("KeptBrief".into()))
            );
            assert_eq!(
                db.get_value(brief_key, "ColumnTitles"),
                Some(StoredValue::Text("BR".into()))
            );
            for id in ["0", "2", "4", "5", "6", "7", "8", "9"] {
                assert!(
                    db.child_key(root, id, false).unwrap().is_none(),
                    "built-in mode {id} is not seeded"
                );
            }

            assert!(
                !super::delete_panel_mode(&db, super::PanelModeSlot::Predefined(1)).unwrap(),
                "Del on Brief does nothing"
            );
            assert_eq!(
                db.get_value(brief_key, "ColumnTitles"),
                Some(StoredValue::Text("BR".into())),
                "the Brief row stays"
            );
            assert_eq!(
                db.get_value(brief_key, "Name"),
                Some(StoredValue::Text("KeptBrief".into()))
            );
            assert_eq!(
                db.get_value(full_key, "ColumnTitles"),
                Some(StoredValue::Text(TITLES.into())),
                "the Full string stays"
            );

            let menu = crate::actions::panel_modes_menu(Some(&db));
            assert_eq!(menu.id, "opt.modes");
            assert_eq!(menu.title, crate::lang::msg("MEditPanelModes"));
            assert_eq!(menu.title, "Edit panel modes");
            assert_eq!(menu.items.len(), 10, "no separator without a custom mode");
            assert_eq!(menu.items[2].id, "3", "display index 2 is Far mode id 3");
            assert_eq!(menu.items[0].id, "1");
            assert_eq!(menu.items[9].id, "0");
            assert_eq!(menu.items[2].label, crate::lang::msg("MMenuFullView"));
            assert_eq!(
                menu.items[2].label, "&Full",
                "an empty Name still shows the Full message"
            );
            assert_ne!(menu.items[2].label, TITLES);
            assert_eq!(menu.items[0].label, "KeptBrief");
            for (index, (id, msg_id, english)) in ORDER.iter().copied().enumerate() {
                assert_eq!(menu.items[index].id, id.to_string());
                if id != 1 {
                    assert_eq!(menu.items[index].label, crate::lang::msg(msg_id));
                    assert_eq!(menu.items[index].label, english);
                }
            }
            assert_eq!(crate::filelist::view_mode(8).title, "Owners");
            assert_eq!(menu.items[7].label, "File own&ers");
            assert_eq!(crate::filelist::view_mode(3).title, "Full");
            assert_eq!(crate::filelist::view_mode(3).columns.len(), 4);

            let mut custom_a = super::PanelMode::default();
            custom_a.name = "Extra".into();
            custom_a.column_titles = "X".into();
            let mut custom_b = super::PanelMode::default();
            custom_b.column_titles = "Y".into();
            super::save_panel_mode(&db, super::PanelModeSlot::Custom(0), &custom_a).unwrap();
            super::save_panel_mode(&db, super::PanelModeSlot::Custom(1), &custom_b).unwrap();
            let custom_root = db
                .child_key(root, "CustomModes", false)
                .unwrap()
                .expect("CustomModes");
            let custom_key = db
                .child_key(custom_root, "0", false)
                .unwrap()
                .expect("custom 0");
            assert_eq!(
                db.get_value(custom_key, "Name"),
                Some(StoredValue::Text("Extra".into()))
            );
            assert_eq!(
                db.get_value(
                    db.child_key(custom_root, "1", false).unwrap().unwrap(),
                    "ColumnTitles"
                ),
                Some(StoredValue::Text("Y".into()))
            );

            let listed = crate::actions::panel_modes_menu(Some(&db));
            assert_eq!(listed.items.len(), 13);
            assert!(listed.items[10].separator);
            assert_eq!(listed.items[11].id, "custom.0");
            assert_eq!(listed.items[11].label, "Extra");
            assert_eq!(listed.items[12].id, "custom.1");
            assert_eq!(
                listed.items[12].label, "",
                "an empty custom name does not borrow a predefined title"
            );

            assert!(super::delete_panel_mode(&db, super::PanelModeSlot::Custom(0)).unwrap());
            assert!(!super::delete_panel_mode(&db, super::PanelModeSlot::Predefined(1)).unwrap());
            let renamed = super::load_panel_mode(&db, super::PanelModeSlot::Custom(0));
            assert_eq!(renamed.column_titles, "Y");
            assert_eq!(renamed.name, "");
            assert!(db.child_key(custom_root, "1", false).unwrap().is_none());
            assert_eq!(
                db.child_key(root, "0", false).unwrap(),
                None,
                "Alternative is not the deleted custom mode"
            );
            super::save_panel_mode(&db, super::PanelModeSlot::Custom(1), &custom_a).unwrap();
            assert_eq!(
                super::load_panel_mode(&db, super::PanelModeSlot::Custom(0)).column_titles,
                "Y"
            );
            assert_eq!(
                super::load_panel_mode(&db, super::PanelModeSlot::Custom(1)).name,
                "Extra"
            );
            assert!(db.child_key(custom_root, "2", false).unwrap().is_none());
            assert_eq!(
                super::load_panel_mode(&db, super::PanelModeSlot::Predefined(3)).column_titles,
                TITLES
            );
            assert_eq!(
                db.get_value(brief_key, "ColumnTitles"),
                Some(StoredValue::Text("BR".into()))
            );

            let mut menu = crate::actions::panel_modes_menu(Some(&db));
            let key = |base| crate::keys::Key::plain(base);
            assert!(matches!(
                menu.on_key(key(crate::keys::BaseKey::Delete)),
                crate::widgets::WidgetOut::Stay
            ));
            assert_eq!(menu.items[0].id, "1");
            menu.cursor = 2;
            assert!(matches!(
                menu.on_key(key(crate::keys::BaseKey::Enter)),
                crate::widgets::WidgetOut::Done(crate::widgets::Done::Mode {
                    cmd: crate::widgets::ModeCmd::Edit
                })
            ));
            assert!(matches!(
                menu.on_key(key(crate::keys::BaseKey::F(4))),
                crate::widgets::WidgetOut::Done(crate::widgets::Done::Mode {
                    cmd: crate::widgets::ModeCmd::Edit
                })
            ));
            assert!(matches!(
                menu.on_key(key(crate::keys::BaseKey::Insert)),
                crate::widgets::WidgetOut::Done(crate::widgets::Done::Mode {
                    cmd: crate::widgets::ModeCmd::Insert
                })
            ));
            menu.cursor = 12;
            assert!(matches!(
                menu.on_key(key(crate::keys::BaseKey::Delete)),
                crate::widgets::WidgetOut::Done(crate::widgets::Done::Mode {
                    cmd: crate::widgets::ModeCmd::Delete
                })
            ));
            menu.cursor = 10;
            assert!(matches!(
                menu.on_key(key(crate::keys::BaseKey::Delete)),
                crate::widgets::WidgetOut::Stay
            ));
            assert!(matches!(
                menu.on_key(key(crate::keys::BaseKey::Enter)),
                crate::widgets::WidgetOut::Stay
            ));
            let jumped = menu.on_key(crate::keys::Key::char('f'));
            assert!(matches!(jumped, crate::widgets::WidgetOut::Stay));
            assert_eq!(menu.cursor, 2, "Full's hotkey moves and does not pick");
            assert!(matches!(
                menu.on_key(key(crate::keys::BaseKey::Esc)),
                crate::widgets::WidgetOut::Cancel
            ));

            let mut sort = crate::widgets::VMenu::new(
                "sort",
                "Sort",
                vec![crate::widgets::VItem::item("name", "&Name", "")],
            );
            assert!(matches!(
                sort.on_key(key(crate::keys::BaseKey::Enter)),
                crate::widgets::WidgetOut::Done(crate::widgets::Done::Pick { .. })
            ));
            assert!(matches!(
                sort.on_key(key(crate::keys::BaseKey::Insert)),
                crate::widgets::WidgetOut::Stay
            ));
            assert!(matches!(
                sort.on_key(key(crate::keys::BaseKey::Delete)),
                crate::widgets::WidgetOut::Stay
            ));
            assert!(matches!(
                sort.on_key(key(crate::keys::BaseKey::F(4))),
                crate::widgets::WidgetOut::Stay
            ));

            let loaded = super::load_panel_mode(&db, super::PanelModeSlot::Predefined(3));
            let form = option_fields(&crate::actions::panel_mode_form(&loaded));
            assert_eq!(form.id, "opt.modes.edit");
            assert_eq!(form.title, "Edit panel modes");
            assert_eq!(
                form.edits(),
                vec![
                    String::new(),
                    TITLES.into(),
                    WIDTHS.into(),
                    STATUS_TITLES.into(),
                    STATUS_WIDTHS.into(),
                ]
            );
            assert_eq!(form.checks(), vec![true, true, true, true, true, true]);
            let labels: Vec<String> = form
                .fields
                .iter()
                .filter_map(|field| match field {
                    crate::widgets::Field::Label(text) => Some(text.clone()),
                    crate::widgets::Field::Check { label, .. } => Some(label.clone()),
                    _ => None,
                })
                .collect();
            assert_eq!(
                labels,
                [
                    "MEditPanelModeName",
                    "MEditPanelModeTypes",
                    "MEditPanelModeWidths",
                    "MEditPanelModeStatusTypes",
                    "MEditPanelModeStatusWidths",
                    "MEditPanelModeFullscreen",
                    "MEditPanelModeAlignExtensions",
                    "MEditPanelModeAlignFolderExtensions",
                    "MEditPanelModeFoldersUpperCase",
                    "MEditPanelModeFilesLowerCase",
                    "MEditPanelModeUpperToLowerCase",
                ]
                .map(crate::lang::msg)
                .to_vec()
            );
            assert_eq!(labels[1], "Column &types");
            assert_eq!(labels[5], "&Fullscreen view");
            let buttons: Vec<String> = form
                .buttons
                .iter()
                .map(|button| button.label.clone())
                .collect();
            assert_eq!(
                buttons,
                vec![crate::lang::msg("MOk"), crate::lang::msg("MCancel")]
            );
            assert_eq!(buttons, vec!["OK".to_string(), "Cancel".to_string()]);
            assert!(buttons
                .iter()
                .all(|label| label != "Reset" && label != "&Reset"));

            let round = super::PanelMode::from_form(&form.edits(), &form.checks());
            assert_eq!(round, loaded);
            super::save_panel_mode(&db, super::PanelModeSlot::Predefined(3), &round).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert_eq!(
                super::load_panel_mode(&db, super::PanelModeSlot::Predefined(3)).column_titles,
                TITLES
            );
            let mut app = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
            app.config.auto_save = false;
            app.modal.push(crate::widgets::Modal::List(
                crate::actions::panel_modes_menu(Some(&db)),
            ));
            let key = |base| crate::keys::Key::plain(base);
            crate::input::on_input(
                &mut app,
                crate::keys::Input::Key(key(crate::keys::BaseKey::Delete)),
            );
            assert!(
                matches!(app.modal.last(), Some(crate::widgets::Modal::List(menu)) if menu.id == "opt.modes"),
                "Del on Brief keeps the menu"
            );
            assert_eq!(
                super::load_panel_mode(&db, super::PanelModeSlot::Predefined(1)).column_titles,
                "BR"
            );
            assert_eq!(
                super::load_panel_mode(&db, super::PanelModeSlot::Predefined(3)).column_titles,
                TITLES
            );
            crate::input::on_input(
                &mut app,
                crate::keys::Input::Key(key(crate::keys::BaseKey::Insert)),
            );
            let form = match app.modal.last() {
                Some(crate::widgets::Modal::Dialog(dialog)) => &option_fields(dialog),
                other => panic!("Ins must open an empty edit form, got {other:?}"),
            };
            assert_eq!(form.id, "opt.modes.edit");
            assert_eq!(form.edits(), vec![String::new(); 5]);
            assert_eq!(form.checks(), vec![false; 6]);
            assert_eq!(form.buttons.len(), 2);
            crate::input::on_input(
                &mut app,
                crate::keys::Input::Key(key(crate::keys::BaseKey::Esc)),
            );
            assert!(
                matches!(app.modal.last(), Some(crate::widgets::Modal::List(menu)) if menu.id == "opt.modes" && menu.items.len() == 13 && !menu.modes_insert)
            );
            assert!(
                db.child_key(
                    db.child_key(
                        db.child_key(0, "panelmodes", false).unwrap().unwrap(),
                        "CustomModes",
                        false
                    )
                    .unwrap()
                    .unwrap(),
                    "2",
                    false
                )
                .unwrap()
                .is_none(),
                "opening the insert form writes nothing"
            );
            crate::actions::on_done(
                &mut app,
                crate::widgets::Done::Form {
                    id: "opt.modes.edit".into(),
                    texts: vec![
                        "nope".into(),
                        "CHANGED".into(),
                        String::new(),
                        String::new(),
                        String::new(),
                    ],
                    checks: vec![false; 6],
                    combos: Vec::new(),
                    button: 1,
                },
            );
            assert_eq!(
                super::load_panel_mode(&db, super::PanelModeSlot::Predefined(3)).column_titles,
                TITLES,
                "Cancel writes nothing"
            );

            crate::input::on_input(
                &mut app,
                crate::keys::Input::Key(key(crate::keys::BaseKey::Esc)),
            );
            assert!(app.modal.is_empty(), "Esc closes the mode menu");

            app.active_side_mut().files.mode = 3;
            crate::input::on_input(
                &mut app,
                crate::keys::Input::Key(crate::keys::Key {
                    base: crate::keys::BaseKey::Char('1'),
                    ctrl: true,
                    alt: false,
                    shift: false,
                }),
            );
            assert_eq!(
                app.active_side().files.mode,
                1,
                "Ctrl+1 still selects Brief"
            );
            crate::input::on_input(
                &mut app,
                crate::keys::Input::Key(crate::keys::Key {
                    base: crate::keys::BaseKey::Char('0'),
                    ctrl: true,
                    alt: false,
                    shift: false,
                }),
            );
            assert_eq!(
                app.active_side().files.mode,
                crate::filelist::mode_from_digit(0)
            );
            assert_eq!(app.active_side().files.mode, 0);

            let area = ratatui::layout::Rect::new(0, 0, 80, 25);
            let mut buf = ratatui::buffer::Buffer::empty(area);
            app.modal.push(crate::widgets::Modal::List(
                crate::actions::panel_modes_menu(Some(&db)),
            ));
            crate::draw::render(&app, area, &mut buf);
            let text = buffer_text(&buf);
            assert!(text.contains("Edit panel modes"), "{text}");
            assert!(text.contains("Full"), "{text}");
            assert!(text.contains("KeptBrief"), "{text}");
        }
    }

    #[test]
    fn diz_config() {
        let scratch = Scratch::new("diz");
        let path = scratch.0.join("far.db");
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let defaults = DizSettings::load(&db);
            assert_eq!(defaults.list_names, "Descript.ion,Files.bbs");
            assert!(defaults.set_hidden);
            assert!(!defaults.ro_update);
            assert_eq!(defaults.start_pos, 0);
            assert_eq!(defaults.update_mode, 1);
            assert!(!defaults.ansi_by_default);
            assert!(!defaults.save_in_utf);
            assert_eq!(db.get_string("Descriptions", "ListNames"), None);
            assert_eq!(db.get_i64("Descriptions", "ListNames", -1), -1);
            assert_eq!(db.get_i64("Descriptions", "SetHidden", -1), -1);
            assert_eq!(db.get_i64("Descriptions", "ROUpdate", -1), -1);
            assert_eq!(db.get_i64("Descriptions", "StartPos", -1), -1);
            assert_eq!(db.get_i64("Descriptions", "UpdateMode", -1), -1);
            assert_eq!(db.get_i64("Descriptions", "AnsiByDefault", -1), -1);
            assert_eq!(db.get_i64("Descriptions", "SaveInUTF", -1), -1);
            assert_eq!(db.get_i64("Descriptions", "ValidateConversion", -1), -1);
            assert_eq!(db.get_string("Descriptions", "ValidateConversion"), None);
            assert_eq!(db.get_string("Descriptions", "strListNames"), None);

            let mut settings = defaults;
            settings.apply_form(
                &["descript.ion,files.bbs".to_string(), "12".to_string()],
                &[false, true, true, true],
                &[2],
            );
            assert_eq!(settings.list_names, "descript.ion,files.bbs");
            assert!(
                !settings.set_hidden,
                "checks[0] is SetHidden, not read_descriptions"
            );
            assert!(settings.ro_update);
            assert_eq!(settings.start_pos, 12);
            assert_eq!(settings.update_mode, 2);
            assert!(settings.ansi_by_default);
            assert!(settings.save_in_utf);
            settings.save(&db).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert_eq!(
                db.get_string("Descriptions", "ListNames").as_deref(),
                Some("descript.ion,files.bbs"),
                "ListNames survives reopen"
            );
            assert_eq!(db.get_i64("Descriptions", "SetHidden", -1), 0);
            assert_eq!(db.get_string("Descriptions", "SetHidden"), None);
            assert!(
                !db.get_bool("Descriptions", "SetHidden", true),
                "SetHidden false round-trips as an integer"
            );
            assert_eq!(db.get_i64("Descriptions", "ROUpdate", -1), 1);
            assert_eq!(db.get_i64("Descriptions", "StartPos", -1), 12);
            assert_eq!(db.get_string("Descriptions", "StartPos"), None);
            assert_eq!(db.get_i64("Descriptions", "UpdateMode", -1), 2);
            assert_eq!(db.get_i64("Descriptions", "AnsiByDefault", -1), 1);
            assert_eq!(db.get_i64("Descriptions", "SaveInUTF", -1), 1);
            assert_eq!(db.get_i64("Descriptions", "ValidateConversion", -1), -1);
            assert_eq!(db.get_string("Descriptions", "ValidateConversion"), None);
            let loaded = DizSettings::load(&db);
            assert_eq!(loaded.list_names, "descript.ion,files.bbs");
            assert!(!loaded.set_hidden);
            assert!(loaded.ro_update);
            assert_eq!(loaded.start_pos, 12);
            assert_eq!(loaded.update_mode, 2);
            assert!(loaded.ansi_by_default);
            assert!(loaded.save_in_utf);

            let mut cfg = Config::default();
            assert!(cfg.read_descriptions);
            cfg.read_diz(&db);
            assert_eq!(cfg.diz.list_names, "descript.ion,files.bbs");
            assert!(
                cfg.read_descriptions,
                "Descriptions rows do not clear read_descriptions"
            );
            cfg.diz.list_names = "other".into();
            cfg.diz.set_hidden = true;
            cfg.diz.update_mode = 0;
            cfg.diz.start_pos = 3;
            cfg.write_diz(&db).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert_eq!(
                db.get_string("Descriptions", "ListNames").as_deref(),
                Some("other")
            );
            assert_eq!(db.get_i64("Descriptions", "SetHidden", -1), 1);
            assert_eq!(db.get_i64("Descriptions", "UpdateMode", -1), 0);
            assert_eq!(db.get_i64("Descriptions", "StartPos", -1), 3);
            let json_path = scratch.0.join("boot.json");
            let mut shown = Config::default();
            shown.read_descriptions = false;
            shown.diz.list_names = "descript.ion,files.bbs".into();
            shown.diz.set_hidden = false;
            shown.diz.ro_update = true;
            shown.diz.start_pos = 12;
            shown.diz.update_mode = 2;
            shown.diz.ansi_by_default = true;
            shown.diz.save_in_utf = true;
            save_with(Some(&db), &json_path, &shown).unwrap();
            let booted = load_with(Some(&db), &json_path);
            assert!(
                !booted.read_descriptions,
                "read_descriptions stays on the JSON document"
            );
            assert_eq!(booted.diz.list_names, "descript.ion,files.bbs");
            assert!(!booted.diz.set_hidden);
            assert!(booted.diz.ro_update);
            assert_eq!(booted.diz.start_pos, 12);
            assert_eq!(booted.diz.update_mode, 2);
            assert!(booted.diz.ansi_by_default);
            assert!(booted.diz.save_in_utf);
            assert_eq!(db.get_i64("Descriptions", "ValidateConversion", -1), -1);
        }

        let names = {
            let db = ConfigDb::open_at(&path).unwrap();
            DizSettings::load(&db).list_names
        };
        assert_eq!(names, "descript.ion,files.bbs");

        let dir = scratch.0.join("lists");
        crate::platform::fs::create_dir(&dir).unwrap();
        crate::platform::fs::write_bytes(&dir.join("note.txt"), b"x").unwrap();
        crate::platform::fs::write_bytes(&dir.join("files.bbs"), b"note.txt hello from bbs\n")
            .unwrap();
        assert!(!crate::platform::fs::exists(&dir.join("descript.ion")));

        let mut cfg = Config::default();
        cfg.read_descriptions = true;
        cfg.diz.ansi_by_default = true;
        cfg.diz.list_names = names.clone();
        let opt = crate::state::list_opt(&cfg, true);
        assert!(opt.read_descriptions);
        assert_eq!(opt.diz.list_names, names);
        assert_eq!(
            described(&dir, &opt).as_deref(),
            Some("hello from bbs"),
            "the reader uses files.bbs when descript.ion is absent"
        );
        cfg.diz.list_names = ",;descript.ion;;files.bbs".into();
        let split = crate::state::list_opt(&cfg, true);
        assert_eq!(
            described(&dir, &split).as_deref(),
            Some("hello from bbs"),
            "empty tokens are skipped and semicolon is a separator"
        );
        cfg.read_descriptions = false;
        let closed = crate::state::list_opt(&cfg, true);
        assert!(!closed.read_descriptions);
        assert_eq!(
            described(&dir, &closed).as_deref(),
            Some(""),
            "read_descriptions false does not read the list"
        );

        crate::platform::fs::write_bytes(&dir.join("descript.ion"), b"note.txt from ion\n")
            .unwrap();
        cfg.read_descriptions = true;
        cfg.diz.list_names = "descript.ion,files.bbs".into();
        assert_eq!(
            described(&dir, &crate::state::list_opt(&cfg, true)).as_deref(),
            Some("from ion"),
            "the first existing name wins"
        );

        let saved = scratch.0.join("save");
        crate::platform::fs::create_dir(&saved).unwrap();
        let mut write_diz = crate::dizlist::DizList::new();
        let mut write_settings = DizSettings::default();
        write_settings.list_names = "descript.ion,files.bbs".into();
        write_settings.ansi_by_default = true;
        write_diz.set("note.txt", "", "saved line", &write_settings);
        write_diz.flush(&saved, None, &write_settings, |_| false).unwrap();
        assert!(crate::platform::fs::exists(&saved.join("descript.ion")));
        assert!(!crate::platform::fs::exists(&saved.join("files.bbs")));
        let written = String::from_utf8(
            crate::platform::fs::read_bytes(&saved.join("descript.ion")).unwrap(),
        )
        .unwrap();
        assert!(written.contains("note.txt"), "{written}");
        assert!(written.contains("saved line"), "{written}");

        let mut kept = DizSettings::default();
        kept.start_pos = 7;
        kept.apply_form(&["a;b".into(), "nope".into()], &[true], &[]);
        assert_eq!(kept.list_names, "a;b");
        assert_eq!(
            kept.start_pos, 7,
            "a non-decimal StartPos keeps the current value"
        );
        assert!(kept.set_hidden);
        assert_eq!(kept.update_mode, 1);
        kept.apply_form(&["a;b".into(), " 4 ".into()], &[false], &[0]);
        assert_eq!(kept.start_pos, 4);
        assert!(!kept.set_hidden);
        assert_eq!(kept.update_mode, 0);

        let mut app = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
        assert!(app.config.read_descriptions);
        assert_eq!(app.config.diz.list_names, "Descript.ion,Files.bbs");
        app.config.read_descriptions = false;
        app.config.diz.list_names = "from-panel".into();
        app.apply_shared_flags();
        assert_eq!(app.left.files.opt.diz.list_names, "from-panel");
        assert_eq!(app.right.files.opt.diz.list_names, "from-panel");
        assert!(!app.left.files.opt.read_descriptions);
        app.config.diz = DizSettings::default();
        app.config.read_descriptions = false;
        crate::actions::run_menu(&mut app, "opt.desc");
        assert!(
            app.modal
                .iter()
                .all(|modal| !matches!(modal, crate::widgets::Modal::Ask(_))),
            "opt.desc must not push an info message"
        );
        let Some(crate::widgets::Modal::Dialog(dialog)) = app.modal.last() else {
            panic!("expected the File descriptions dialog");
        };
        let mut form = dialog.clone();
        assert_eq!(form.id, "opt.desc");
        assert_eq!(form.title, crate::lang::msg("MCfgDizTitle"));
        let crate::widgets::WidgetOut::Done(crate::widgets::Done::Dialog(result)) =
            form.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Enter)) else {
                panic!("expected the default File descriptions draft");
            };
        assert_eq!(result.texts, ["Descript.ion,Files.bbs", "0"]);
        assert_eq!(result.checks, [true, false, false, false]);
        assert_eq!(result.radio_selections, [Some(1)]);
        let area = ratatui::layout::Rect::new(0, 0, 120, 30);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        crate::draw::render(&app, area, &mut buf);
        let text = buffer_text(&buf);
        for label in [
            "File descriptions", "Description list names delimited with commas:",
            "Descript.ion,Files.bbs", "Hidden", "read only", "Position of new descriptions",
            "( ) Do not update descriptions", "(•) Update if displayed", "( ) Always update",
            "ANSI", "UTF-8",
        ] {
            assert!(text.contains(label), "{label} missing from {text}");
        }
        assert!(!text.contains("Read descript.ion"), "{text}");

        assert!(matches!(
            form.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Esc)),
            crate::widgets::WidgetOut::Cancel
        ));
        crate::input::on_input(
            &mut app,
            crate::keys::Input::Key(crate::keys::Key::plain(crate::keys::BaseKey::Esc)),
        );
        assert!(app.modal.is_empty(), "Esc closes the dialog");
        assert_eq!(app.config.diz.list_names, "Descript.ion,Files.bbs");
        assert!(app.config.diz.set_hidden);
        assert_eq!(app.config.diz.update_mode, 1);
        assert!(
            !app.config.read_descriptions,
            "Esc writes nothing, including read_descriptions"
        );

        crate::actions::on_done(
            &mut app,
            crate::widgets::Done::Form {
                id: "opt.desc".into(),
                texts: vec!["changed".into(), "9".into()],
                checks: vec![false, true, true, true],
                combos: vec![0],
                button: 1,
            },
        );
        assert_eq!(app.config.diz.list_names, "Descript.ion,Files.bbs");
        assert!(app.config.diz.set_hidden);
        assert!(!app.config.diz.ro_update);
        assert_eq!(app.config.diz.start_pos, 0);
        assert_eq!(app.config.diz.update_mode, 1);
        assert!(!app.config.diz.ansi_by_default);
        assert!(!app.config.diz.save_in_utf);
        assert!(!app.config.read_descriptions, "Cancel writes nothing");
    }

    #[test]
    fn folder_info_files() {
        const DEFAULT: &str = "DirInfo,File_Id.diz,Descript.ion,ReadMe.*,Read.Me";
        let scratch = Scratch::new("folderinfo");
        let path = scratch.0.join("far.db");
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let loaded = SystemSettings::load(&db);
            assert_eq!(loaded.folder_info_files, DEFAULT);
            assert_eq!(db.get_string("System", "FolderInfo"), None);
            assert_eq!(db.get_string("System", "FolderInfoFiles"), None);
            assert_eq!(db.get_string("System", "strFolderInfoFiles"), None);
            assert_eq!(db.get_i64("System", "FolderInfo", -1), -1);

            db.set_string("System", "QuotedSymbols", " &()").unwrap();
            let mut settings = loaded;
            settings.apply_folder_info(&["Read.Me,notes.txt".to_string()]);
            assert_eq!(settings.folder_info_files, "Read.Me,notes.txt");
            settings.save(&db).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert_eq!(
                db.get_string("System", "FolderInfo").as_deref(),
                Some("Read.Me,notes.txt"),
                "a different list round-trips through open_at"
            );
            assert_eq!(
                db.get_string("System", "QuotedSymbols").as_deref(),
                Some(" &()"),
                "saving FolderInfo must not delete other System names"
            );
            assert_eq!(db.get_string("System", "FolderInfoFiles"), None);
            assert_eq!(db.get_string("System", "strFolderInfoFiles"), None);
            let loaded = SystemSettings::load(&db);
            assert_eq!(loaded.folder_info_files, "Read.Me,notes.txt");
            assert!(loaded.delete_to_recycle_bin);

            let mut settings = loaded;
            settings.apply_folder_info(&[String::new()]);
            assert_eq!(
                settings.folder_info_files, "",
                "an empty edit is stored, not replaced with the default"
            );
            settings.apply_folder_info(&[]);
            assert_eq!(
                settings.folder_info_files, "",
                "a missing edit keeps the current value"
            );
            settings.save(&db).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert_eq!(db.get_string("System", "FolderInfo").as_deref(), Some(""));
            assert_eq!(SystemSettings::load(&db).folder_info_files, "");
            assert_eq!(
                db.get_string("System", "QuotedSymbols").as_deref(),
                Some(" &()")
            );

            let mut cfg = Config::default();
            cfg.use_trash = false;
            cfg.system.folder_info_files = "alpha.txt,beta.diz".into();
            cfg.write_system(&db).unwrap();
            let mut again = Config::default();
            again.use_trash = true;
            again.read_system(&db);
            assert_eq!(again.system.folder_info_files, "alpha.txt,beta.diz");
            assert!(!again.use_trash);

            let json_path = scratch.0.join("boot.json");
            let mut shown = Config::default();
            shown.color_scheme = "kept".into();
            shown.system.folder_info_files = "from-memory".into();
            save_with(Some(&db), &json_path, &shown).unwrap();
            let booted = load_with(Some(&db), &json_path);
            assert_eq!(booted.color_scheme, "kept");
            assert_eq!(booted.system.folder_info_files, "from-memory");
            let doc = db.get_string(SCAFFOLD_KEY, DOCUMENT_NAME).unwrap();
            assert!(doc.contains("kept"));
            assert!(!doc.contains("folder_info_files"));
            assert!(!doc.contains("from-memory"));
            assert!(!doc.contains("\"FolderInfo\""));
            assert_eq!(
                db.get_string("System", "FolderInfo").as_deref(),
                Some("from-memory")
            );
            assert_eq!(
                db.get_string("System", "QuotedSymbols").as_deref(),
                Some(" &()")
            );
        }

        let empty = ConfigDb::open_at(&scratch.0.join("empty.db")).unwrap();
        let loaded = load_with(Some(&empty), &scratch.0.join("missing.json"));
        assert_eq!(loaded.system.folder_info_files, DEFAULT);
        assert_eq!(empty.get_string("System", "FolderInfo"), None);

        let mut app = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
        assert_eq!(app.config.system.folder_info_files, DEFAULT);
        crate::actions::run_menu(&mut app, "opt.folderinfo");
        assert!(
            app.modal
                .iter()
                .all(|modal| !matches!(modal, crate::widgets::Modal::Ask(_))),
            "opt.folderinfo must not push an info message"
        );
        let dialog = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(dialog)) => dialog.clone(),
            other => panic!("opt.folderinfo must push a form, got {other:?}"),
        };
        let form = option_fields(&dialog);
        assert_eq!(form.id, "opt.folderinfo");
        assert_eq!(form.title, crate::lang::msg("MSetFolderInfoTitle"));
        assert_eq!(form.title, "Folder description files");
        assert_eq!(form.edits(), vec![DEFAULT.to_string()]);
        assert!(form.checks().is_empty());
        assert!(form.combos().is_empty(), "no history list");
        assert_eq!(form.buttons.len(), 2);
        assert_eq!(form.button, 0);
        assert_eq!(form.buttons[0].label, crate::lang::msg("MOk"));
        assert_eq!(form.buttons[1].label, crate::lang::msg("MCancel"));
        assert_eq!(form.buttons[0].label, "OK");
        assert_eq!(form.buttons[1].label, "Cancel");
        let kinds: Vec<&str> = form
            .fields
            .iter()
            .map(|field| match field {
                crate::widgets::Field::Label(text)
                    if text == &crate::lang::msg("MSetFolderInfoNames") =>
                {
                    "label"
                }
                crate::widgets::Field::Edit { value, .. } if value == DEFAULT => "edit",
                _ => "other",
            })
            .collect();
        assert_eq!(kinds, vec!["label", "edit"]);
        assert_eq!(
            match &form.fields[0] {
                crate::widgets::Field::Label(text) => text.as_str(),
                _ => "",
            },
            "Enter file names delimited with commas (wildcards are allowed)"
        );

        let area = ratatui::layout::Rect::new(0, 0, 100, 16);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        crate::draw::render(&app, area, &mut buf);
        let text = buffer_text(&buf);
        assert!(text.contains("Folder description files"), "{text}");
        assert!(
            text.contains("Enter file names delimited with commas (wildcards are allowed)"),
            "{text}"
        );
        assert!(text.contains(DEFAULT), "{text}");
        assert!(!text.contains("F3 on a directory"), "{text}");
        assert!(!text.contains("history"), "{text}");

        crate::input::on_input(
            &mut app,
            crate::keys::Input::Key(crate::keys::Key::plain(crate::keys::BaseKey::Char('Z'))),
        );
        crate::input::on_input(
            &mut app,
            crate::keys::Input::Key(crate::keys::Key::plain(crate::keys::BaseKey::Esc)),
        );
        assert!(app.modal.is_empty(), "Esc closes the dialog");
        assert_eq!(
            app.config.system.folder_info_files, DEFAULT,
            "Esc writes nothing"
        );

        crate::actions::on_done(
            &mut app,
            crate::widgets::Done::Form {
                id: "opt.folderinfo".into(),
                texts: vec!["changed.diz,other.txt".into()],
                checks: Vec::new(),
                combos: Vec::new(),
                button: 1,
            },
        );
        assert_eq!(
            app.config.system.folder_info_files, DEFAULT,
            "Cancel writes nothing"
        );

        app.config.system.folder_info_files = "shown.txt,DirInfo".into();
        crate::actions::run_menu(&mut app, "opt.folderinfo");
        let shown = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(dialog)) => &option_fields(dialog),
            other => panic!("opt.folderinfo must push a form, got {other:?}"),
        };
        assert_eq!(shown.edits(), vec!["shown.txt,DirInfo".to_string()]);
        assert_eq!(shown.fields.len(), 2);
    }

    #[test]
    fn viewer_config() {
        let texts = |command: &str, tab: &str, max_line: &str, code_page: &str| -> Vec<String> {
            vec![
                command.to_string(),
                tab.to_string(),
                max_line.to_string(),
                code_page.to_string(),
            ]
        };
        let scratch = Scratch::new("viewer");
        let path = scratch.0.join("far.db");
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let defaults = ViewerSettings::load(&db);
            assert!(!defaults.use_external_viewer);
            assert_eq!(defaults.external_viewer_name, "");
            assert!(defaults.persistent_blocks);
            assert_eq!(defaults.tab_size, 8);
            assert!(defaults.show_arrows);
            assert!(!defaults.visible_0x00);
            assert!(!defaults.show_scrollbar);
            assert!(defaults.save_pos);
            assert!(defaults.save_codepage);
            assert!(defaults.save_short_pos);
            assert_eq!(defaults.max_line_size, 10000);
            assert!(defaults.save_view_mode);
            assert!(!defaults.save_wrap_mode);
            assert!(defaults.detect_dump_mode);
            assert!(defaults.auto_detect_code_page);
            assert_eq!(defaults.default_code_page, -1);
            for name in [
                "UseExternalViewer",
                "ExternalViewerName",
                "PersistentBlocks",
                "TabSize",
                "ShowArrows",
                "Visible0x00",
                "ShowScrollbar",
                "SaveViewerPos",
                "SaveViewerCodepage",
                "SaveViewerShortPos",
                "MaxLineSize",
                "SaveViewMode",
                "SaveViewerWrapMode",
                "DetectDumpMode",
                "AutoDetectCodePage",
                "DefaultCodePage",
                "F8CPs",
                "IsWrap",
                "SearchWrapStop",
                "ShowKeyBar",
                "ShowTitleBar",
                "Wrap",
                "ZeroChar",
            ] {
                assert_eq!(db.get_string("Viewer", name), None, "{name}");
                let missing = if name == "DefaultCodePage" { -2 } else { -1 };
                assert_eq!(db.get_i64("Viewer", name, missing), missing, "{name}");
            }
            assert_eq!(db.get_i64("ViOpt", "TabSize", -1), -1);

            let mut settings = defaults;
            settings.apply_form(
                &texts("less", "4", "12345", "1252"),
                &[
                    true, false, false, true, true, true, false, false, false, true, false, false,
                ],
            );
            assert!(settings.use_external_viewer);
            assert_eq!(settings.external_viewer_name, "less");
            assert!(!settings.persistent_blocks);
            assert_eq!(settings.tab_size, 4);
            assert!(!settings.show_arrows);
            assert!(settings.visible_0x00);
            assert!(settings.show_scrollbar);
            assert!(settings.save_pos);
            assert!(
                settings.save_codepage,
                "SavePos forces SaveCodepage even when that check is clear"
            );
            assert!(!settings.save_short_pos);
            assert_eq!(settings.max_line_size, 12345);
            assert!(!settings.save_view_mode);
            assert!(settings.save_wrap_mode);
            assert!(!settings.detect_dump_mode);
            assert!(!settings.auto_detect_code_page);
            assert_eq!(settings.default_code_page, 1252);
            settings.save(&db).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert_eq!(db.get_i64("Viewer", "UseExternalViewer", -1), 1);
            assert_eq!(db.get_string("Viewer", "UseExternalViewer"), None);
            assert_eq!(
                db.get_string("Viewer", "ExternalViewerName").as_deref(),
                Some("less")
            );
            assert_eq!(db.get_i64("Viewer", "PersistentBlocks", -1), 0);
            assert_eq!(db.get_string("Viewer", "PersistentBlocks"), None);
            assert_eq!(db.get_i64("Viewer", "TabSize", -1), 4);
            assert_eq!(db.get_string("Viewer", "TabSize"), None);
            assert_eq!(db.get_i64("Viewer", "ShowArrows", -1), 0);
            assert_eq!(db.get_i64("Viewer", "Visible0x00", -1), 1);
            assert_eq!(db.get_string("Viewer", "Visible0x00"), None);
            assert_eq!(db.get_i64("Viewer", "ShowScrollbar", -1), 1);
            assert_eq!(db.get_i64("Viewer", "SaveViewerPos", -1), 1);
            assert_eq!(db.get_i64("Viewer", "SaveViewerCodepage", -1), 1);
            assert_eq!(db.get_i64("Viewer", "SaveViewerShortPos", -1), 0);
            assert_eq!(
                db.get_i64("Viewer", "MaxLineSize", -1),
                12345,
                "MaxLineSize 12345 round-trips through open_at"
            );
            assert_eq!(db.get_string("Viewer", "MaxLineSize"), None);
            assert_eq!(db.get_i64("Viewer", "SaveViewMode", -1), 0);
            assert_eq!(db.get_i64("Viewer", "SaveViewerWrapMode", -1), 1);
            assert_eq!(db.get_string("Viewer", "SaveViewerWrapMode"), None);
            assert_eq!(db.get_i64("Viewer", "DetectDumpMode", -1), 0);
            assert_eq!(db.get_i64("Viewer", "AutoDetectCodePage", -1), 0);
            assert_eq!(db.get_i64("Viewer", "DefaultCodePage", -2), 1252);
            assert_eq!(db.get_string("Viewer", "DefaultCodePage"), None);
            for name in [
                "F8CPs",
                "IsWrap",
                "SearchWrapStop",
                "ShowKeyBar",
                "ShowTitleBar",
                "Wrap",
                "ZeroChar",
            ] {
                assert_eq!(db.get_i64("Viewer", name, -1), -1, "{name}");
                assert_eq!(db.get_string("Viewer", name), None, "{name}");
            }
            let loaded = ViewerSettings::load(&db);
            assert!(loaded.use_external_viewer);
            assert_eq!(loaded.external_viewer_name, "less");
            assert!(!loaded.persistent_blocks);
            assert_eq!(loaded.tab_size, 4);
            assert!(!loaded.show_arrows);
            assert!(loaded.visible_0x00);
            assert!(loaded.show_scrollbar);
            assert!(loaded.save_pos);
            assert!(loaded.save_codepage);
            assert!(!loaded.save_short_pos);
            assert_eq!(loaded.max_line_size, 12345);
            assert!(!loaded.save_view_mode);
            assert!(loaded.save_wrap_mode);
            assert!(!loaded.detect_dump_mode);
            assert!(!loaded.auto_detect_code_page);
            assert_eq!(loaded.default_code_page, 1252);

            let tab_file = scratch.0.join("tab.txt");
            crate::platform::fs::write_bytes(&tab_file, b"\t").unwrap();
            let viewed = crate::viewer::Viewer::open(
                &tab_file,
                false,
                loaded.tab_size,
                loaded.visible_0x00,
            )
            .unwrap();
            assert_eq!(
                viewed.lines,
                vec!["    ".to_string()],
                "TabSize 4 expands a line that is only a tab into four spaces"
            );
            assert!(!viewed.hex);
            assert!(!viewed.truncated);
            let eight =
                crate::viewer::Viewer::open(&tab_file, false, 8, false).unwrap();
            assert_eq!(eight.lines[0], "        ");
            let mid = scratch.0.join("mid.txt");
            crate::platform::fs::write_bytes(&mid, b"a\tb").unwrap();
            let stop = crate::viewer::Viewer::open(&mid, false, 4, false).unwrap();
            assert_eq!(
                stop.lines[0], "a   b",
                "a tab at column 1 advances to column 4"
            );
            let nul = scratch.0.join("nul.bin");
            crate::platform::fs::write_bytes(&nul, &[b'a', 0, b'b']).unwrap();
            let hidden = crate::viewer::Viewer::open(&nul, false, 8, false).unwrap();
            assert_eq!(hidden.lines.len(), 1);
            assert_eq!(hidden.lines[0], "a b");
            assert_eq!(hidden.lines[0].chars().nth(1), Some(' '));
            let mut shown = crate::viewer::Viewer::open(&nul, false, 8, true).unwrap();
            assert_eq!(shown.lines.len(), 1);
            assert_eq!(shown.lines[0].chars().next(), Some('a'));
            assert_eq!(shown.lines[0].chars().nth(2), Some('b'));
            assert_ne!(shown.lines[0].chars().nth(1), Some(' '));
            assert_eq!(shown.lines[0], "a\u{00b7}b");
            shown.on_key(crate::keys::Key::plain(crate::keys::BaseKey::F(8)), 20);
            assert_eq!(shown.encoding, crate::viewer::Encoding::Latin1);
            assert_eq!(shown.lines[0], "a\u{00b7}b");
            let mixed = scratch.0.join("mixed.txt");
            crate::platform::fs::write_bytes(&mixed, &[b'a', b'b', 0, b'\t']).unwrap();
            let mixed_view = crate::viewer::Viewer::open(&mixed, false, 4, true).unwrap();
            assert_eq!(
                mixed_view.lines[0], "ab\u{00b7} ",
                "a visible NUL takes a column, so the tab stops at column 4"
            );
            let mut wrapped =
                crate::viewer::Viewer::open(&tab_file, true, 4, false).unwrap();
            assert!(wrapped.wrap);
            assert_eq!(wrapped.lines[0], "    ");
            wrapped.on_key(crate::keys::Key::plain(crate::keys::BaseKey::F(2)), 20);
            assert!(!wrapped.wrap);
            assert_eq!(wrapped.lines[0], "    ");

            let big_path = scratch.0.join("big.txt");
            let mut big = vec![b'z'; 8 * 1024 * 1024 + 32];
            big[..5].copy_from_slice(b"kept\n");
            crate::platform::fs::write_bytes(&big_path, &big).unwrap();
            let opened = crate::viewer::Viewer::open(&big_path, false, loaded.tab_size, false)
                .expect("opening a file does not fail because of its size");
            assert!(opened.size > 8 * 1024 * 1024);
            assert!(!opened.truncated);
            assert!(!opened.hex);
            assert_eq!(opened.lines[0], "kept");
            assert!(opened.lines.get(1).is_some_and(|line| {
                line.starts_with('z') && line.len() > loaded.max_line_size as usize
            }));

            let mut cfg = Config::default();
            assert!(!cfg.viewer_wrap);
            cfg.viewer_wrap = true;
            cfg.viewer.tab_size = 99;
            cfg.viewer.save_wrap_mode = false;
            cfg.read_viewer(&db);
            assert!(
                cfg.viewer_wrap,
                "Viewer rows do not change viewer_wrap"
            );
            assert_eq!(cfg.viewer.tab_size, 4);
            assert_eq!(cfg.viewer.max_line_size, 12345);
            assert!(cfg.viewer.save_wrap_mode);
            cfg.viewer.tab_size = 6;
            cfg.viewer_wrap = false;
            cfg.write_viewer(&db).unwrap();
            assert!(!cfg.viewer_wrap);
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert_eq!(ViewerSettings::load(&db).tab_size, 6);
            assert_eq!(db.get_i64("Viewer", "Wrap", -1), -1);
            assert_eq!(db.get_i64("Viewer", "MaxLineSize", -1), 12345);
            let json_path = scratch.0.join("boot.json");
            let mut shown = Config::default();
            shown.viewer_wrap = true;
            shown.viewer.tab_size = 4;
            shown.viewer.max_line_size = 12345;
            shown.viewer.visible_0x00 = true;
            shown.viewer.external_viewer_name = "less".into();
            shown.viewer.default_code_page = -1;
            save_with(Some(&db), &json_path, &shown).unwrap();
            let booted = load_with(Some(&db), &json_path);
            assert!(booted.viewer_wrap);
            assert_eq!(booted.viewer.tab_size, 4);
            assert_eq!(booted.viewer.max_line_size, 12345);
            assert!(booted.viewer.visible_0x00);
            assert_eq!(booted.viewer.external_viewer_name, "less");
            assert_eq!(booted.viewer.default_code_page, -1);
            let doc = db.get_string(SCAFFOLD_KEY, DOCUMENT_NAME).unwrap();
            assert!(doc.contains("viewer_wrap"));
            assert!(!doc.contains("visible_0x00"));
            assert!(!doc.contains("external_viewer_name"));
            assert!(!doc.contains("max_line_size"));
            assert!(!doc.contains("\"TabSize\""));
            assert_eq!(db.get_i64("Viewer", "TabSize", -1), 4);
            assert_eq!(db.get_i64("Viewer", "MaxLineSize", -1), 12345);
            assert_eq!(db.get_i64("Viewer", "Wrap", -1), -1);
        }

        let mut clamp = ViewerSettings::default();
        clamp.apply_form(&texts("x", "0", "10000", "-1"), &[]);
        assert_eq!(clamp.tab_size, 8, "TabSize 0 becomes 8");
        assert_eq!(clamp.external_viewer_name, "x");
        clamp.apply_form(&texts("x", "513", "10000", "-1"), &[]);
        assert_eq!(clamp.tab_size, 8, "TabSize 513 becomes 8");
        clamp.apply_form(&texts("x", "-4", "10000", "-1"), &[]);
        assert_eq!(clamp.tab_size, 8);
        clamp.apply_form(&texts("x", "512", "10000", "-1"), &[]);
        assert_eq!(clamp.tab_size, 512);
        clamp.apply_form(&texts("x", "1", "10000", "-1"), &[]);
        assert_eq!(clamp.tab_size, 1);
        clamp.apply_form(&texts("x", "nope", "wide", "cp"), &[]);
        assert_eq!(clamp.tab_size, 1, "a non-decimal TabSize keeps the current value");
        assert_eq!(clamp.max_line_size, 10000);
        assert_eq!(clamp.default_code_page, -1);
        clamp.apply_form(&texts("", "4", "12345", "-1"), &[]);
        assert_eq!(clamp.tab_size, 4);
        assert_eq!(clamp.max_line_size, 12345);
        assert_eq!(clamp.external_viewer_name, "");
        clamp.save_pos = false;
        clamp.save_codepage = true;
        clamp.apply_form(
            &texts("", "4", "12345", "-1"),
            &[
                false, true, true, false, false, false, false, true, true, false, true, true,
            ],
        );
        assert!(!clamp.save_pos);
        assert!(
            !clamp.save_codepage,
            "a clear SavePos lets SaveCodepage change"
        );
        clamp.apply_form(&[], &[]);
        assert_eq!(clamp.tab_size, 4, "a missing edit keeps the current value");
        assert_eq!(clamp.max_line_size, 12345);
        assert!(!clamp.save_codepage);

        let mut app = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
        app.config.viewer_wrap = true;
        crate::actions::run_menu(&mut app, "opt.viewer");
        assert!(
            app.modal.iter().all(|modal| !matches!(
                modal,
                crate::widgets::Modal::Ask(ask) if ask.id == "info"
            )),
            "opt.viewer must not push an info message"
        );
        let dialog = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(dialog)) => dialog.clone(),
            other => panic!("opt.viewer must push a form, got {other:?}"),
        };
        let form = option_fields(&dialog);
        assert_eq!(form.id, "opt.viewer");
        assert_eq!(form.title, crate::lang::msg("MViewConfigTitle"));
        assert_eq!(form.title, "Viewer");
        assert_eq!(form.button, 0);
        assert_eq!(form.buttons.len(), 2);
        assert_eq!(form.buttons[0].label, "&Ok");
        assert_eq!(form.buttons[1].label, "&Cancel");
        assert!(form.combos().is_empty(), "DefaultCodePage is an edit, not a menu");
        assert_eq!(
            form.edits(),
            vec![
                String::new(),
                "8".to_string(),
                "10000".to_string(),
                "-1".to_string()
            ]
        );
        assert_eq!(
            form.checks(),
            vec![
                false, true, true, false, false, true, true, true, true, false, true, true
            ]
        );
        let save_pos = crate::lang::msg("MViewConfigSavePos");
        let save_cp = crate::lang::msg("MViewConfigSaveCodepage");
        assert_eq!(save_pos, "&Save file position");
        assert_eq!(save_cp, "Save file &code page");
        assert_eq!(check_field(&form, &save_pos), (true, false));
        assert_eq!(
            check_field(&form, &save_cp),
            (true, true),
            "SavePos checked forces SaveCodepage checked and not focusable"
        );
        assert_eq!(form.checks()[5], true, "checks[5] is SavePos");
        assert_eq!(form.checks()[6], true, "checks[6] is SaveCodepage");
        assert!(form.fields.iter().all(|field| {
            !matches!(field, crate::widgets::Field::Check { label, .. } if label.contains("Wrap lines"))
        }));
        assert!(app.config.viewer_wrap);
        let kinds: Vec<&str> = form
            .fields
            .iter()
            .map(|field| match field {
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MViewConfigExternalF3") && !*value =>
                {
                    "check-external"
                }
                crate::widgets::Field::Label(text)
                    if text == &crate::lang::msg("MViewConfigExternalCommand") =>
                {
                    "label-command"
                }
                crate::widgets::Field::Edit { value, .. } if value.is_empty() => "edit-command",
                crate::widgets::Field::Label(text)
                    if text == &crate::lang::msg("MViewConfigInternal") =>
                {
                    "label-internal"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MViewConfigPersistentSelection") && *value =>
                {
                    "check-persistent"
                }
                crate::widgets::Field::Edit { value, .. } if value == "8" => "edit-tab",
                crate::widgets::Field::Label(text)
                    if text == &crate::lang::msg("MViewConfigTabSize") =>
                {
                    "label-tab"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MViewConfigArrows") && *value =>
                {
                    "check-arrows"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MViewConfigVisible0x00") && !*value =>
                {
                    "check-visible"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MViewConfigScrollbar") && !*value =>
                {
                    "check-scrollbar"
                }
                crate::widgets::Field::Check { label, value, disabled, .. }
                    if label == &save_pos && *value && !*disabled =>
                {
                    "check-save-pos"
                }
                crate::widgets::Field::Check { label, value, disabled, .. }
                    if label == &save_cp && *value && *disabled =>
                {
                    "check-save-cp"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MViewConfigSaveShortPos") && *value =>
                {
                    "check-save-short"
                }
                crate::widgets::Field::Edit { value, .. } if value == "10000" => "edit-max",
                crate::widgets::Field::Label(text)
                    if text == &crate::lang::msg("MViewConfigMaxLineSize") =>
                {
                    "label-max"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MViewConfigSaveViewMode") && *value =>
                {
                    "check-save-view"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MViewConfigSaveWrapMode") && !*value =>
                {
                    "check-save-wrap"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MViewConfigDetectDumpMode") && *value =>
                {
                    "check-dump"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MViewAutoDetectCodePage") && *value =>
                {
                    "check-auto"
                }
                crate::widgets::Field::Label(text)
                    if text == &crate::lang::msg("MViewConfigDefaultCodePage") =>
                {
                    "label-cp"
                }
                crate::widgets::Field::Edit { value, .. } if value == "-1" => "edit-cp",
                _ => "other",
            })
            .collect();
        assert_eq!(
            kinds,
            vec![
                "check-external",
                "label-command",
                "edit-command",
                "label-internal",
                "check-persistent",
                "edit-tab",
                "label-tab",
                "check-arrows",
                "check-visible",
                "check-scrollbar",
                "check-save-pos",
                "check-save-cp",
                "check-save-short",
                "edit-max",
                "label-max",
                "check-save-view",
                "check-save-wrap",
                "check-dump",
                "check-auto",
                "label-cp",
                "edit-cp",
            ]
        );

        let area = ratatui::layout::Rect::new(0, 0, 100, 40);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        crate::draw::render(&app, area, &mut buf);
        let text = buffer_text(&buf);
        assert!(text.contains("Viewer"), "{text}");
        assert!(text.contains("Internal viewer"), "{text}");
        assert!(text.contains("Persistent selection"), "{text}");
        assert!(text.contains("Tab size"), "{text}");
        assert!(text.contains("Visible"), "{text}");
        assert!(text.contains("Save file position"), "{text}");
        assert!(text.contains("code page"), "{text}");
        assert!(text.contains("bookmarks"), "{text}");
        assert!(text.contains("Maximum line width"), "{text}");
        assert!(text.contains("10000"), "{text}");
        assert!(text.contains("-1"), "{text}");
        assert!(text.contains("Autodetect"), "{text}");
        assert!(text.contains("Default code page"), "{text}");
        assert!(!text.contains("Wrap lines"), "{text}");
        let inactive = label_style(&buf, "ode page");
        assert_eq!(inactive.fg, Some(ratatui::style::Color::DarkGray));
        assert_eq!(inactive.bg, Some(ratatui::style::Color::Gray));

        let tab_key = crate::keys::Key::plain(crate::keys::BaseKey::Tab);
        let back = crate::keys::Key::plain(crate::keys::BaseKey::BackTab);
        let space = crate::keys::Key::char(' ');
        let mut dialog = dialog;
        // SaveCodepage's hotkey is C, which is also Cancel, so Space is the toggle.
        for _ in 0..8 {
            dialog.on_key(tab_key);
        }
        dialog.on_key(space);
        assert!(
            !dialog.checks()[7],
            "Tab skips the disabled SaveCodepage and toggles SaveShortPos"
        );
        assert!(dialog.checks()[6]);
        assert!(check_field(&option_fields(&dialog), &save_cp).1);
        dialog.on_key(back);
        dialog.on_key(space);
        assert!(
            !dialog.checks()[5],
            "BackTab from SaveShortPos lands on SavePos"
        );
        assert_eq!(
            check_field(&option_fields(&dialog), &save_cp),
            (true, false),
            "a clear SavePos enables SaveCodepage and leaves it checked"
        );
        dialog.on_key(tab_key);
        dialog.on_key(space);
        assert_eq!(
            check_field(&option_fields(&dialog), &save_cp),
            (false, false),
            "SaveCodepage can change while SavePos is clear"
        );
        dialog.on_key(back);
        dialog.on_key(space);
        assert_eq!(check_field(&option_fields(&dialog), &save_pos), (true, false));
        assert_eq!(
            check_field(&option_fields(&dialog), &save_cp),
            (true, true),
            "checking SavePos forces SaveCodepage checked and not focusable"
        );

        assert!(matches!(
            dialog.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Esc)),
            crate::widgets::WidgetOut::Cancel
        ));
        crate::input::on_input(
            &mut app,
            crate::keys::Input::Key(crate::keys::Key::plain(crate::keys::BaseKey::Esc)),
        );
        assert!(app.modal.is_empty(), "Esc closes the dialog");
        assert!(app.config.viewer.save_pos);
        assert!(app.config.viewer.save_codepage);
        assert_eq!(app.config.viewer.tab_size, 8);
        assert!(app.config.viewer_wrap, "Esc writes nothing");

        crate::actions::on_done(
            &mut app,
            crate::widgets::Done::Form {
                id: "opt.viewer".into(),
                texts: texts("changed", "4", "12345", "1252"),
                checks: vec![
                    true, false, false, true, true, false, false, false, false, true, false, false,
                ],
                combos: Vec::new(),
                button: 1,
            },
        );
        assert!(!app.config.viewer.use_external_viewer);
        assert_eq!(app.config.viewer.external_viewer_name, "");
        assert_eq!(app.config.viewer.tab_size, 8);
        assert_eq!(app.config.viewer.max_line_size, 10000);
        assert!(!app.config.viewer.visible_0x00);
        assert!(app.config.viewer.save_pos);
        assert!(
            app.config.viewer_wrap,
            "Cancel writes nothing, including viewer_wrap"
        );

        app.config.viewer.external_viewer_name = "less".into();
        app.config.viewer.tab_size = 4;
        app.config.viewer.max_line_size = 12345;
        app.config.viewer.default_code_page = 1252;
        app.config.viewer.visible_0x00 = true;
        app.config.viewer.save_pos = false;
        app.config.viewer.save_codepage = false;
        app.config.viewer.save_wrap_mode = true;
        crate::actions::run_menu(&mut app, "opt.viewer");
        let shown = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(dialog)) => &option_fields(dialog),
            other => panic!("opt.viewer must push a form, got {other:?}"),
        };
        assert_eq!(shown.id, "opt.viewer");
        assert_eq!(
            shown.edits(),
            vec![
                "less".to_string(),
                "4".to_string(),
                "12345".to_string(),
                "1252".to_string()
            ]
        );
        assert!(shown.checks()[3], "checks[3] is Visible0x00");
        assert!(!shown.checks()[5]);
        assert!(!shown.checks()[6]);
        assert_eq!(check_field(shown, &save_cp), (false, false));
        assert!(shown.checks()[9], "checks[9] is SaveWrapMode");
        assert!(app.config.viewer_wrap);
    }

    #[test]
    fn editor_config() {
        let texts = |command: &str, tab: &str, code_page: &str| -> Vec<String> {
            vec![command.to_string(), tab.to_string(), code_page.to_string()]
        };
        let scratch = Scratch::new("editor");
        let path = scratch.0.join("far.db");
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let defaults = EditorSettings::load(&db);
            assert!(!defaults.use_external_editor);
            assert_eq!(defaults.external_editor_name, "");
            assert_eq!(defaults.expand_tabs, 0);
            assert!(!defaults.persistent_blocks);
            assert!(defaults.del_removes_blocks);
            assert!(!defaults.auto_indent);
            assert_eq!(defaults.tab_size, 8);
            assert!(!defaults.show_white_space);
            assert!(defaults.cursor_beyond_eol);
            assert!(!defaults.search_sel_found);
            assert!(!defaults.search_cursor_at_end);
            assert!(!defaults.show_scroll_bar);
            assert!(!defaults.show_line_numbers);
            assert!(defaults.save_pos);
            assert!(defaults.save_short_pos);
            assert!(defaults.edit_opened_for_write);
            assert_eq!(defaults.read_only_lock, 0);
            assert!(defaults.auto_detect_code_page);
            assert_eq!(defaults.default_code_page, -1);
            for name in EDITOR_STORED {
                assert_eq!(db.get_string("Editor", name), None, "{name}");
                let missing = if *name == "DefaultCodePage" { -2 } else { -1 };
                assert_eq!(db.get_i64("Editor", name, missing), missing, "{name}");
            }
            for name in EDITOR_EXCLUDED {
                assert_eq!(db.get_string("Editor", name), None, "{name}");
                assert_eq!(db.get_i64("Editor", name, -1), -1, "{name}");
            }
            assert_eq!(db.get_i64("EdOpt", "TabSize", -1), -1);

            db.set_string("Editor", "WordDiv", " ,;").unwrap();
            db.set_i64("Editor", "CreateBackups", 1).unwrap();
            db.set_i64("Editor", "AddUnicodeBOM", 1).unwrap();
            db.set_i64("Editor", "FileSizeLimit", 99).unwrap();
            db.set_bool("Editor", "ShowKeyBar", true).unwrap();
            db.set_bool("Editor", "ShowTitleBar", true).unwrap();
            db.set_string("Editor", "CursorBeyondEOL", "wrong-name")
                .unwrap();

            let mut settings = defaults;
            settings.apply_form(
                &texts("vim", "2", "1252"),
                &[
                    true, true, false, true, true, false, true, true, true, true, false, false,
                    false, true, true, false,
                ],
                &[2],
            );
            assert!(settings.use_external_editor);
            assert_eq!(settings.external_editor_name, "vim");
            assert_eq!(settings.expand_tabs, 2, "ExpandTabs value 2 is not renumbered to 1");
            assert!(settings.persistent_blocks);
            assert!(!settings.del_removes_blocks);
            assert!(settings.auto_indent);
            assert_eq!(settings.tab_size, 2);
            assert!(settings.show_white_space);
            assert!(!settings.cursor_beyond_eol);
            assert!(settings.search_sel_found);
            assert!(settings.search_cursor_at_end);
            assert!(settings.show_scroll_bar);
            assert!(settings.show_line_numbers);
            assert!(!settings.save_pos);
            assert!(!settings.save_short_pos);
            assert!(!settings.edit_opened_for_write);
            assert_eq!(settings.read_only_lock, 3, "both ReadOnlyLock bits pack into one integer");
            assert!(!settings.auto_detect_code_page);
            assert_eq!(settings.default_code_page, 1252);
            settings.save(&db).unwrap();
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert_eq!(db.get_i64("Editor", "UseExternalEditor", -1), 1);
            assert_eq!(db.get_string("Editor", "UseExternalEditor"), None);
            assert_eq!(
                db.get_string("Editor", "ExternalEditorName").as_deref(),
                Some("vim")
            );
            assert_eq!(db.get_i64("Editor", "ExpandTabs", -1), 2);
            assert_eq!(db.get_string("Editor", "ExpandTabs"), None);
            assert_eq!(db.get_i64("Editor", "PersistentBlocks", -1), 1);
            assert_eq!(db.get_i64("Editor", "DelRemovesBlocks", -1), 0);
            assert_eq!(db.get_i64("Editor", "AutoIndent", -1), 1);
            assert_eq!(db.get_string("Editor", "AutoIndent"), None);
            assert_eq!(
                db.get_i64("Editor", "TabSize", -1),
                2,
                "TabSize 2 round-trips through open_at"
            );
            assert_eq!(db.get_string("Editor", "TabSize"), None);
            assert_eq!(db.get_i64("Editor", "ShowWhiteSpace", -1), 1);
            assert_eq!(db.get_i64("Editor", "EditorCursorBeyondEOL", -1), 0);
            assert_eq!(db.get_string("Editor", "EditorCursorBeyondEOL"), None);
            assert_eq!(db.get_i64("Editor", "SearchSelFound", -1), 1);
            assert_eq!(db.get_i64("Editor", "SearchCursorAtEnd", -1), 1);
            assert_eq!(db.get_i64("Editor", "ShowScrollBar", -1), 1);
            assert_eq!(db.get_string("Editor", "ShowScrollBar"), None);
            assert_eq!(db.get_i64("Editor", "ShowLineNumbers", -1), 1);
            assert_eq!(db.get_i64("Editor", "SaveEditorPos", -1), 0);
            assert_eq!(db.get_i64("Editor", "SaveEditorShortPos", -1), 0);
            assert_eq!(db.get_i64("Editor", "EditOpenedForWrite", -1), 0);
            assert_eq!(db.get_i64("Editor", "ReadOnlyLock", -1), 3);
            assert_eq!(db.get_string("Editor", "ReadOnlyLock"), None);
            assert_eq!(db.get_i64("Editor", "AutoDetectCodePage", -1), 0);
            assert_eq!(db.get_i64("Editor", "DefaultCodePage", -2), 1252);
            assert_eq!(db.get_string("Editor", "DefaultCodePage"), None);
            assert_eq!(db.get_string("Editor", "WordDiv").as_deref(), Some(" ,;"));
            assert_eq!(db.get_i64("Editor", "CreateBackups", -1), 1);
            assert_eq!(db.get_i64("Editor", "AddUnicodeBOM", -1), 1);
            assert_eq!(db.get_i64("Editor", "FileSizeLimit", -1), 99);
            assert_eq!(db.get_i64("Editor", "ShowKeyBar", -1), 1);
            assert_eq!(db.get_i64("Editor", "ShowTitleBar", -1), 1);
            assert_eq!(
                db.get_string("Editor", "CursorBeyondEOL").as_deref(),
                Some("wrong-name"),
                "CursorBeyondEOL is not the dialog name"
            );
            for name in [
                "AllowEmptySpaceAfterEof",
                "BSLikeDel",
                "CharCodeBase",
                "F8CPs",
                "KeepEditorEOL",
                "NewFileUnixEOL",
                "SaveSafely",
                "SearchAllUseAltFileNameFormat",
                "UndoDataSize",
                "SavePos",
                "SaveShortPos",
                "ExternalEditor",
                "ShowScrollbar",
                "LockEditing",
                "WarnBeforeOpenRO",
            ] {
                assert_eq!(db.get_i64("Editor", name, -1), -1, "{name}");
                assert_eq!(db.get_string("Editor", name), None, "{name}");
            }
            let loaded = EditorSettings::load(&db);
            assert!(loaded.use_external_editor);
            assert_eq!(loaded.external_editor_name, "vim");
            assert_eq!(loaded.expand_tabs, 2);
            assert!(loaded.persistent_blocks);
            assert!(!loaded.del_removes_blocks);
            assert!(
                loaded.auto_indent,
                "AutoIndent true round-trips through open_at"
            );
            assert_eq!(loaded.tab_size, 2);
            assert!(loaded.show_white_space);
            assert!(!loaded.cursor_beyond_eol);
            assert!(loaded.search_sel_found);
            assert!(loaded.search_cursor_at_end);
            assert!(loaded.show_scroll_bar);
            assert!(loaded.show_line_numbers);
            assert!(!loaded.save_pos);
            assert!(!loaded.save_short_pos);
            assert!(!loaded.edit_opened_for_write);
            assert_eq!(loaded.read_only_lock, 3);
            assert!(!loaded.auto_detect_code_page);
            assert_eq!(loaded.default_code_page, 1252);

            let plain = scratch.0.join("plain.txt");
            crate::platform::fs::write_bytes(&plain, b"  hello").unwrap();
            let mut indented = crate::editor::Editor::open(&plain, loaded.tab_size as usize, false, true)
                .unwrap();
            indented.on_key(crate::keys::Key::plain(crate::keys::BaseKey::End), 20);
            indented.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Enter), 20);
            assert_eq!(indented.lines[0], "  hello");
            assert_eq!(
                indented.lines[1], "  ",
                "AutoIndent true copies leading spaces onto the new line"
            );
            assert_eq!(indented.col, 2);
            assert_eq!(indented.row, 1);
            let mut mid = crate::editor::Editor::open(&plain, 2, false, true).unwrap();
            for _ in 0..3 {
                mid.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Right), 20);
            }
            mid.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Enter), 20);
            assert_eq!(mid.lines[0], "  h");
            assert_eq!(mid.lines[1], "  ello");
            assert_eq!(mid.col, 2);
            let mut off = crate::editor::Editor::open(&plain, 2, false, false).unwrap();
            off.on_key(crate::keys::Key::plain(crate::keys::BaseKey::End), 20);
            off.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Enter), 20);
            assert_eq!(off.lines, vec!["  hello".to_string(), String::new()]);
            assert_eq!(off.col, 0, "AutoIndent false does not copy leading spaces");

            let tabbed = scratch.0.join("tabbed.txt");
            crate::platform::fs::write_bytes(&tabbed, b"\t  x").unwrap();
            let mut copied = crate::editor::Editor::open(&tabbed, 2, false, true).unwrap();
            assert_eq!(
                copied.lines,
                vec!["\t  x".to_string()],
                "a tab already in the file is not expanded"
            );
            copied.on_key(crate::keys::Key::plain(crate::keys::BaseKey::End), 20);
            copied.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Enter), 20);
            assert_eq!(copied.lines[0], "\t  x");
            assert_eq!(copied.lines[1], "\t  ");
            assert_eq!(copied.col, 3);

            let fresh = scratch.0.join("new-tab.txt");
            let mut typed = crate::editor::Editor::open(&fresh, 2, false, false).unwrap();
            let tab_key = crate::keys::Key::plain(crate::keys::BaseKey::Tab);
            typed.on_key(tab_key, 20);
            assert_eq!(
                typed.lines,
                vec!["  ".to_string()],
                "TabSize 2 inserts two spaces"
            );
            assert_eq!(typed.col, 2);
            typed.on_key(tab_key, 20);
            assert_eq!(typed.lines[0], "    ");
            let mut eight = crate::editor::Editor::open(&scratch.0.join("tab8.txt"), 8, false, false)
                .unwrap();
            eight.on_key(tab_key, 20);
            assert_eq!(eight.lines[0], "        ");

            let bak_dir = scratch.0.join("saved");
            crate::platform::fs::create_dir(&bak_dir).unwrap();
            let kept = bak_dir.join("keep.txt");
            crate::platform::fs::write_bytes(&kept, b"old").unwrap();
            let mut backed = crate::editor::Editor::open(&kept, 2, true, false).unwrap();
            assert!(backed.backup);
            backed.on_key(crate::keys::Key::char('Z'), 20);
            backed.save().unwrap();
            assert_eq!(
                crate::platform::fs::read_bytes(&bak_dir.join("keep.txt.bak")).unwrap(),
                b"old"
            );
            assert_eq!(crate::platform::fs::read_bytes(&kept).unwrap(), b"Zold");

            let nul = scratch.0.join("nul.bin");
            crate::platform::fs::write_bytes(&nul, &[b'a', 0, b'b']).unwrap();
            let binary = crate::editor::Editor::open(&nul, 2, true, true).unwrap();
            assert_eq!(binary.lines, ["a\0b"]);
            let only_nul = scratch.0.join("zero.bin");
            crate::platform::fs::write_bytes(&only_nul, &[0]).unwrap();
            assert_eq!(
                crate::editor::Editor::open(&only_nul, 8, false, false).unwrap().lines,
                ["\0"]
            );
            let big_path = scratch.0.join("big.txt");
            let big = vec![b'a'; 16 * 1024 * 1024 + 1];
            crate::platform::fs::write_bytes(&big_path, &big).unwrap();
            assert_eq!(
                crate::editor::Editor::open(&big_path, 2, false, true).unwrap().lines[0].len(),
                big.len()
            );

            let mut cfg = Config::default();
            assert!(!cfg.editor_backup);
            assert_eq!(cfg.editor_tab, 8);
            cfg.editor_backup = true;
            cfg.editor_tab = 4;
            cfg.editor.tab_size = 99;
            cfg.editor.auto_indent = false;
            cfg.read_editor(&db);
            assert!(cfg.editor_backup, "Editor rows do not change editor_backup");
            assert_eq!(cfg.editor_tab, 4, "Editor rows do not change editor_tab");
            assert_eq!(cfg.editor.tab_size, 2);
            assert!(cfg.editor.auto_indent);
            assert_eq!(cfg.editor.read_only_lock, 3);
            cfg.editor.tab_size = 6;
            cfg.editor.auto_indent = false;
            cfg.editor_backup = false;
            cfg.write_editor(&db).unwrap();
            assert!(!cfg.editor_backup);
            assert_eq!(db.get_i64("Editor", "CreateBackups", -1), 1);
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert_eq!(EditorSettings::load(&db).tab_size, 6);
            assert!(!EditorSettings::load(&db).auto_indent);
            assert_eq!(db.get_i64("Editor", "CreateBackups", -1), 1);
            assert_eq!(db.get_string("Editor", "WordDiv").as_deref(), Some(" ,;"));
            let json_path = scratch.0.join("boot.json");
            let mut shown = Config::default();
            shown.editor_backup = true;
            shown.editor_tab = 4;
            shown.editor.tab_size = 2;
            shown.editor.auto_indent = true;
            shown.editor.external_editor_name = "vim".into();
            shown.editor.expand_tabs = 1;
            shown.editor.default_code_page = 1252;
            shown.editor.read_only_lock = 2;
            save_with(Some(&db), &json_path, &shown).unwrap();
            let booted = load_with(Some(&db), &json_path);
            assert!(booted.editor_backup);
            assert_eq!(booted.editor_tab, 4);
            assert_eq!(booted.editor.tab_size, 2);
            assert!(booted.editor.auto_indent);
            assert_eq!(booted.editor.external_editor_name, "vim");
            assert_eq!(booted.editor.expand_tabs, 1);
            assert_eq!(booted.editor.default_code_page, 1252);
            assert_eq!(booted.editor.read_only_lock, 2);
            let doc = db.get_string(SCAFFOLD_KEY, DOCUMENT_NAME).unwrap();
            assert!(doc.contains("editor_backup"));
            assert!(doc.contains("editor_tab"));
            assert!(!doc.contains("auto_indent"));
            assert!(!doc.contains("external_editor_name"));
            assert!(!doc.contains("expand_tabs"));
            assert!(!doc.contains("read_only_lock"));
            assert!(!doc.contains("cursor_beyond_eol"));
            assert!(!doc.contains("\"TabSize\""));
            assert!(!doc.contains("AutoIndent"));
            assert!(!doc.contains("ExpandTabs"));
            assert!(!doc.contains("CreateBackups"));
            assert_eq!(db.get_i64("Editor", "TabSize", -1), 2);
            assert_eq!(db.get_i64("Editor", "AutoIndent", -1), 1);
            assert_eq!(db.get_i64("Editor", "ExpandTabs", -1), 1);
            assert_eq!(db.get_i64("Editor", "ReadOnlyLock", -1), 2);
            assert_eq!(db.get_i64("Editor", "CreateBackups", -1), 1);
            assert_eq!(db.get_string("Editor", "WordDiv").as_deref(), Some(" ,;"));
        }

        let mut clamp = EditorSettings::default();
        clamp.apply_form(&texts("x", "0", "-1"), &[], &[]);
        assert_eq!(clamp.tab_size, 8, "TabSize 0 becomes 8");
        assert_eq!(clamp.external_editor_name, "x");
        assert!(!clamp.auto_indent);
        clamp.apply_form(&texts("x", "513", "-1"), &[], &[]);
        assert_eq!(clamp.tab_size, 8, "TabSize 513 becomes 8");
        clamp.apply_form(&texts("x", "-4", "-1"), &[], &[]);
        assert_eq!(clamp.tab_size, 8);
        clamp.apply_form(&texts("x", "16", "-1"), &[], &[]);
        assert_eq!(clamp.tab_size, 16, "the old 1..=16 clamp is gone");
        clamp.apply_form(&texts("x", "512", "-1"), &[], &[]);
        assert_eq!(clamp.tab_size, 512);
        clamp.apply_form(&texts("x", "1", "-1"), &[], &[]);
        assert_eq!(clamp.tab_size, 1);
        clamp.apply_form(&texts("x", "nope", "cp"), &[], &[]);
        assert_eq!(clamp.tab_size, 1, "a non-decimal TabSize keeps the current value");
        assert_eq!(clamp.default_code_page, -1);
        clamp.apply_form(&texts("", " 2 ", "1252"), &[], &[1]);
        assert_eq!(clamp.tab_size, 2);
        assert_eq!(clamp.default_code_page, 1252);
        assert_eq!(clamp.external_editor_name, "");
        assert_eq!(clamp.expand_tabs, 1);
        clamp.auto_indent = true;
        clamp.read_only_lock = 32 | 2;
        clamp.apply_form(&[], &[], &[]);
        assert_eq!(clamp.tab_size, 2, "a missing edit keeps the current value");
        assert!(clamp.auto_indent, "a missing check keeps AutoIndent");
        assert_eq!(clamp.expand_tabs, 1, "a missing combo keeps ExpandTabs");
        assert_eq!(clamp.read_only_lock, 34);
        let mut only_lock = [false; 16];
        only_lock[13] = true;
        clamp.apply_form(&texts("", "2", "1252"), &only_lock, &[0]);
        assert_eq!(
            clamp.read_only_lock, 32 | 1,
            "the two checks change only bits 0 and 1"
        );
        assert!(!clamp.auto_indent);
        assert_eq!(clamp.expand_tabs, 0);
        clamp.apply_form(&texts("vim", "2", "-1"), &only_lock, &[7]);
        assert_eq!(clamp.expand_tabs, 7, "an ExpandTabs value is stored as given");

        let empty = ConfigDb::open_at(&scratch.0.join("empty.db")).unwrap();
        let loaded = load_with(Some(&empty), &scratch.0.join("missing.json"));
        assert_eq!(loaded.editor.tab_size, 8);
        assert!(!loaded.editor.auto_indent);
        assert!(loaded.editor.cursor_beyond_eol);
        assert!(loaded.editor.del_removes_blocks);
        assert!(loaded.editor.save_pos);
        assert!(loaded.editor.edit_opened_for_write);
        assert_eq!(loaded.editor.default_code_page, -1);
        assert_eq!(loaded.editor.read_only_lock, 0);
        assert_eq!(loaded.editor.expand_tabs, 0);
        assert!(!loaded.editor_backup);
        assert_eq!(loaded.editor_tab, 8);
        assert_eq!(empty.get_i64("Editor", "TabSize", -1), -1);
        assert_eq!(empty.get_i64("Editor", "AutoIndent", -1), -1);

        let mut app = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
        assert!(!app.config.editor_backup);
        assert_eq!(app.config.editor_tab, 8);
        crate::actions::run_menu(&mut app, "opt.editor");
        assert!(
            app.modal.iter().all(|modal| !matches!(
                modal,
                crate::widgets::Modal::Ask(ask) if ask.id == "info"
            )),
            "opt.editor must not push an info message"
        );
        let dialog = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(dialog)) => dialog.clone(),
            other => panic!("opt.editor must push a form, got {other:?}"),
        };
        let form = option_fields(&dialog);
        assert_eq!(form.id, "opt.editor");
        assert_eq!(form.title, crate::lang::msg("MEditConfigTitle"));
        assert_eq!(form.title, "Editor");
        assert_eq!(form.button, 0);
        assert_eq!(form.buttons.len(), 2);
        assert_eq!(form.buttons[0].label, "&Ok");
        assert_eq!(form.buttons[1].label, "&Cancel");
        assert_eq!(
            form.edits(),
            vec![String::new(), "8".to_string(), "-1".to_string()]
        );
        assert_eq!(form.combos(), vec![0]);
        assert_eq!(
            form.checks(),
            vec![
                false, false, true, false, false, true, false, false, false, false, true, true,
                true, false, false, true
            ]
        );
        assert!(!form.checks()[3], "checks[3] is AutoIndent");
        assert!(!form.checks()[13], "checks[13] is ReadOnlyLock bit 0");
        assert!(!form.checks()[14], "checks[14] is ReadOnlyLock bit 1");
        assert!(form.fields.iter().all(|field| {
            let label = match field {
                crate::widgets::Field::Check { label, .. }
                | crate::widgets::Field::Label(label)
                | crate::widgets::Field::Combo { label, .. } => label.as_str(),
                crate::widgets::Field::Edit { .. } => "",
            };
            !label.to_ascii_lowercase().contains("backup") && !label.contains(".bak")
        }));
        let kinds: Vec<&str> = form
            .fields
            .iter()
            .map(|field| match field {
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MEditConfigEditorF4") && !*value =>
                {
                    "check-external"
                }
                crate::widgets::Field::Label(text)
                    if text == &crate::lang::msg("MEditConfigEditorCommand") =>
                {
                    "label-command"
                }
                crate::widgets::Field::Edit { value, .. } if value.is_empty() => "edit-command",
                crate::widgets::Field::Label(text)
                    if text == &crate::lang::msg("MEditConfigInternal") =>
                {
                    "label-internal"
                }
                crate::widgets::Field::Label(text)
                    if text == &crate::lang::msg("MEditConfigExpandTabsTitle") =>
                {
                    "label-expand"
                }
                crate::widgets::Field::Combo { label, value, items }
                    if label.is_empty()
                        && *value == 0
                        && items.len() == 3
                        && items[0].0 == 0
                        && items[1].0 == 2
                        && items[2].0 == 1
                        && items[0].1 == "Do not expand tabs"
                        && items[1].1 == "Expand newly entered tabs to spaces"
                        && items[2].1 == "Expand all tabs to spaces" =>
                {
                    "combo-expand"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MEditConfigPersistentBlocks") && !*value =>
                {
                    "check-persistent"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MEditConfigDelRemovesBlocks") && *value =>
                {
                    "check-del"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MEditConfigAutoIndent") && !*value =>
                {
                    "check-auto"
                }
                crate::widgets::Field::Edit { value, .. } if value == "8" => "edit-tab",
                crate::widgets::Field::Label(text)
                    if text == &crate::lang::msg("MEditConfigTabSize") =>
                {
                    "label-tab"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MEditShowWhiteSpace") && !*value =>
                {
                    "check-space"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MEditCursorBeyondEnd") && *value =>
                {
                    "check-beyond"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MEditConfigSelFound") && !*value =>
                {
                    "check-found"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MEditConfigCursorAtEnd") && !*value =>
                {
                    "check-end"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MEditConfigScrollbar") && !*value =>
                {
                    "check-scroll"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MEditConfigLineNumbers") && !*value =>
                {
                    "check-numbers"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MEditConfigSavePos") && *value =>
                {
                    "check-save-pos"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MEditConfigSaveShortPos") && *value =>
                {
                    "check-save-short"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MEditShareWrite") && *value =>
                {
                    "check-share"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MEditLockROFileModification") && !*value =>
                {
                    "check-lock"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MEditWarningBeforeOpenROFile") && !*value =>
                {
                    "check-warn"
                }
                crate::widgets::Field::Check { label, value, .. }
                    if label == &crate::lang::msg("MEditAutoDetectCodePage") && *value =>
                {
                    "check-detect"
                }
                crate::widgets::Field::Label(text)
                    if text == &crate::lang::msg("MEditConfigDefaultCodePage") =>
                {
                    "label-cp"
                }
                crate::widgets::Field::Edit { value, .. } if value == "-1" => "edit-cp",
                _ => "other",
            })
            .collect();
        assert_eq!(
            kinds,
            vec![
                "check-external",
                "label-command",
                "edit-command",
                "label-internal",
                "label-expand",
                "combo-expand",
                "check-persistent",
                "check-del",
                "check-auto",
                "edit-tab",
                "label-tab",
                "check-space",
                "check-beyond",
                "check-found",
                "check-end",
                "check-scroll",
                "check-numbers",
                "check-save-pos",
                "check-save-short",
                "check-share",
                "check-lock",
                "check-warn",
                "check-detect",
                "label-cp",
                "edit-cp",
            ]
        );

        let area = ratatui::layout::Rect::new(0, 0, 100, 40);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        crate::draw::render(&app, area, &mut buf);
        let text = buffer_text(&buf);
        assert!(text.contains("Editor"), "{text}");
        assert!(text.contains("external editor"), "{text}");
        assert!(text.contains("Editor command"), "{text}");
        assert!(text.contains("Internal editor"), "{text}");
        assert!(text.contains("Expand"), "{text}");
        assert!(text.contains("Do not expand tabs"), "{text}");
        assert!(text.contains("Persistent blocks"), "{text}");
        assert!(text.contains("Del removes blocks"), "{text}");
        assert!(text.contains("indent"), "{text}");
        assert!(text.contains("Tab size"), "{text}");
        assert!(text.contains("white space"), "{text}");
        assert!(text.contains("Cursor beyond"), "{text}");
        assert!(text.contains("lect found"), "{text}");
        assert!(text.contains("rsor at the end"), "{text}");
        assert!(text.contains("scrollbar"), "{text}");
        assert!(text.contains("line numbers"), "{text}");
        assert!(text.contains("Save file position"), "{text}");
        assert!(text.contains("bookmarks"), "{text}");
        assert!(text.contains("opened for writing"), "{text}");
        assert!(text.contains("read-only"), "{text}");
        assert!(text.contains("Autodetect code page"), "{text}");
        assert!(text.contains("Default code page:"), "{text}");
        assert!(text.contains("-1"), "{text}");
        assert!(!text.to_ascii_lowercase().contains("backup"), "{text}");
        assert!(!text.contains(".bak"), "{text}");

        let mut cycling = dialog;
        let tab_key = crate::keys::Key::plain(crate::keys::BaseKey::Tab);
        let right = crate::keys::Key::plain(crate::keys::BaseKey::Right);
        cycling.on_key(tab_key);
        cycling.on_key(tab_key);
        cycling.on_key(right);
        assert_eq!(
            option_fields(&cycling).combos(),
            vec![2],
            "Right from Do not expand tabs selects Expand newly entered tabs, value 2"
        );
        cycling.on_key(right);
        assert_eq!(option_fields(&cycling).combos(), vec![1]);
        cycling.on_key(right);
        assert_eq!(option_fields(&cycling).combos(), vec![0]);

        crate::input::on_input(
            &mut app,
            crate::keys::Input::Key(crate::keys::Key::plain(crate::keys::BaseKey::Esc)),
        );
        assert!(app.modal.is_empty(), "Esc closes the dialog");
        assert_eq!(app.config.editor.tab_size, 8);
        assert!(!app.config.editor.auto_indent);
        assert!(!app.config.editor_backup, "Esc writes nothing");
        assert_eq!(app.config.editor_tab, 8);

        crate::actions::on_done(
            &mut app,
            crate::widgets::Done::Form {
                id: "opt.editor".into(),
                texts: texts("changed", "2", "1252"),
                checks: vec![
                    true, true, false, true, true, false, true, true, true, true, false, false,
                    false, true, true, false,
                ],
                combos: vec![2],
                button: 1,
            },
        );
        assert!(!app.config.editor.use_external_editor);
        assert_eq!(app.config.editor.external_editor_name, "");
        assert_eq!(app.config.editor.tab_size, 8);
        assert!(!app.config.editor.auto_indent);
        assert_eq!(app.config.editor.expand_tabs, 0);
        assert_eq!(app.config.editor.read_only_lock, 0);
        assert!(!app.config.editor_backup, "Cancel writes nothing");
        assert_eq!(app.config.editor_tab, 8);

        app.config.editor.use_external_editor = true;
        app.config.editor.external_editor_name = "vim".into();
        app.config.editor.tab_size = 2;
        app.config.editor.auto_indent = true;
        app.config.editor.expand_tabs = 2;
        app.config.editor.default_code_page = 1252;
        app.config.editor.read_only_lock = 1;
        app.config.editor_backup = true;
        app.config.editor_tab = 7;
        crate::actions::run_menu(&mut app, "opt.editor");
        let shown = match app.modal.last() {
            Some(crate::widgets::Modal::Dialog(dialog)) => &option_fields(dialog),
            other => panic!("opt.editor must push a form, got {other:?}"),
        };
        assert_eq!(shown.id, "opt.editor");
        assert_eq!(
            shown.edits(),
            vec!["vim".to_string(), "2".to_string(), "1252".to_string()]
        );
        assert_eq!(shown.combos(), vec![2]);
        assert!(shown.checks()[0], "checks[0] is UseExternalEditor");
        assert!(shown.checks()[3], "checks[3] is AutoIndent");
        assert!(shown.checks()[13]);
        assert!(!shown.checks()[14], "bit 1 of ReadOnlyLock 1 is clear");
        assert!(app.config.editor_backup);

        let note = scratch.0.join("note.txt");
        crate::platform::fs::write_bytes(&note, b"\thi").unwrap();
        crate::actions::edit_path(&mut app, &note);
        assert!(app.shell.is_none(), "do not spawn an external editor");
        let edited = match app.screens.last_mut() {
            Some(crate::state::Screen::Editor(edited)) => edited,
            other => panic!("edit_path must open the internal editor, got {other:?}"),
        };
        assert_eq!(edited.tab, 2, "the editor uses TabSize, not editor_tab");
        assert!(edited.auto_indent);
        assert!(edited.backup, "editor_backup is still passed to Editor::open");
        assert_eq!(edited.lines, vec!["\thi".to_string()]);
        edited.on_key(crate::keys::Key::plain(crate::keys::BaseKey::End), 20);
        edited.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Enter), 20);
        assert_eq!(edited.lines[1], "\t");
        edited.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Tab), 20);
        assert_eq!(edited.lines[1], "\t  ");
        assert_eq!(app.config.editor_tab, 7);
    }

    #[test]
    fn code_pages() {
        let scratch = Scratch::new("codepage");
        let db = ConfigDb::open_at(&scratch.0.join("far.db")).unwrap();
        assert_eq!(ViewerSettings::load(&db).default_code_page, -1);
        assert_eq!(EditorSettings::load(&db).default_code_page, -1);
        assert_eq!(db.get_i64("Viewer", "DefaultCodePage", -2), -2);
        assert_eq!(db.get_i64("Editor", "DefaultCodePage", -2), -2);
        db.set_i64("Viewer", "TabSize", 4).unwrap();
        db.set_i64("Editor", "TabSize", 2).unwrap();

        let json_path = scratch.0.join("boot.json");
        save_with(None, &json_path, &Config::default()).unwrap();
        let booted = load_with(Some(&db), &json_path);
        assert_eq!(booted.viewer.default_code_page, -1);
        assert_eq!(booted.editor.default_code_page, -1);
        assert_eq!(
            db.get_i64("Viewer", "DefaultCodePage", -2),
            -2,
            "boot does not rewrite a missing DefaultCodePage to 65001"
        );
        assert_eq!(db.get_i64("Editor", "DefaultCodePage", -2), -2);

        db.set_i64("Viewer", "DefaultCodePage", 99999).unwrap();
        db.set_i64("Editor", "DefaultCodePage", 99999).unwrap();
        let mut app = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
        app.config.viewer.default_code_page = 99999;
        app.config.editor.default_code_page = 99999;
        crate::actions::run_menu(&mut app, "opt.codepage");
        let shown = code_page_text(&app);
        assert!(
            !shown.contains("In the viewer, F8 switches UTF-8 and Latin-1."),
            "the options command must not say that F8 is the code-page feature: {shown}"
        );
        assert!(
            !shown.contains("Latin-1"),
            "the code-page menu is not the viewer F8 toggle: {shown}"
        );
        let menu = match app.modal.last_mut() {
            Some(crate::widgets::Modal::List(menu)) => menu,
            other => panic!("opt.codepage must push one menu, got {other:?}"),
        };
        assert_eq!(menu.id, "opt.codepage");
        assert_eq!(menu.title, crate::lang::msg("MGetCodePageTitle"));
        assert_eq!(menu.title, "Code pages");
        let labels: Vec<&str> = menu.items.iter().map(|item| item.label.as_str()).collect();
        let ids: Vec<&str> = menu.items.iter().map(|item| item.id.as_str()).collect();
        assert!(
            labels.iter().any(|label| *label == "UTF-8"),
            "menu text must contain UTF-8, got {labels:?}"
        );
        assert_eq!(
            labels.iter().filter(|label| **label == "UTF-8").count(),
            1,
            "UTF-8 is one row, not a second ANSI row: {labels:?}"
        );
        assert_eq!(
            labels,
            ["UTF-8", "437", "850", "866", "1251", "1252", "20866"]
        );
        assert_eq!(
            ids,
            ["65001", "437", "850", "866", "1251", "1252", "20866"]
        );
        assert!(
            menu.items.iter().all(|item| !item.checked),
            "99999 is not a menu row and is not checked"
        );
        assert_eq!(menu.cursor, 0);
        assert!(ids.iter().all(|id| *id != "99999"));
        let cancel = menu.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Esc));
        assert!(matches!(cancel, crate::widgets::WidgetOut::Cancel));
        assert_eq!(db.get_i64("Viewer", "DefaultCodePage", -2), 99999);
        assert_eq!(db.get_i64("Editor", "DefaultCodePage", -2), 99999);

        app.modal.clear();
        app.config.viewer.default_code_page = 99999;
        app.config.editor.default_code_page = 1252;
        crate::actions::run_menu(&mut app, "opt.codepage");
        {
            let menu = match app.modal.last() {
                Some(crate::widgets::Modal::List(menu)) => menu,
                other => panic!("opt.codepage must push one menu, got {other:?}"),
            };
            let index = menu
                .items
                .iter()
                .position(|item| item.id == "1252")
                .expect("1252");
            assert!(menu.items[index].checked);
            assert_eq!(menu.cursor, index);
            assert_eq!(menu.items.iter().filter(|item| item.checked).count(), 1);
        }

        app.modal.clear();
        app.config.viewer.default_code_page = 866;
        app.config.editor.default_code_page = 1252;
        crate::actions::run_menu(&mut app, "opt.codepage");
        {
            let menu = match app.modal.last() {
                Some(crate::widgets::Modal::List(menu)) => menu,
                other => panic!("opt.codepage must push one menu, got {other:?}"),
            };
            let index = menu
                .items
                .iter()
                .position(|item| item.id == "866")
                .expect("866");
            assert!(
                menu.items[index].checked,
                "the viewer page wins when both stored pages are in the list"
            );
            assert_eq!(menu.cursor, index);
        }

        app.modal.clear();
        app.config.viewer.default_code_page = 1252;
        app.config.editor.default_code_page = 1252;
        crate::actions::run_menu(&mut app, "opt.codepage");
        let item = {
            let menu = match app.modal.last_mut() {
                Some(crate::widgets::Modal::List(menu)) => menu,
                other => panic!("opt.codepage must push one menu, got {other:?}"),
            };
            let index = menu
                .items
                .iter()
                .position(|item| item.id == "1252")
                .expect("1252");
            assert!(menu.items[index].checked, "1252 starts checked");
            assert_eq!(menu.cursor, index, "1252 starts as the cursor");
            assert_eq!(menu.items.iter().filter(|item| item.checked).count(), 1);
            let picked = menu.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Enter));
            match picked {
                crate::widgets::WidgetOut::Done(crate::widgets::Done::Pick { menu, item }) => {
                    assert_eq!(menu, "opt.codepage");
                    item
                }
                other => panic!("choosing a code page must pick its menu id, got {other:?}"),
            }
        };
        assert_eq!(item, "1252");
        assert!(app.config.choose_code_page(&item));
        app.config.write_default_code_pages(&db).unwrap();
        assert_eq!(app.config.viewer.default_code_page, 1252);
        assert_eq!(app.config.editor.default_code_page, 1252);
        assert_eq!(db.get_i64("Viewer", "DefaultCodePage", -2), 1252);
        assert_eq!(db.get_i64("Editor", "DefaultCodePage", -2), 1252);
        assert_eq!(db.get_string("Viewer", "DefaultCodePage"), None);
        assert_eq!(db.get_string("Editor", "DefaultCodePage"), None);
        assert_eq!(ViewerSettings::load(&db).default_code_page, 1252);
        assert_eq!(EditorSettings::load(&db).default_code_page, 1252);
        assert_eq!(db.get_i64("Viewer", "TabSize", -2), 4);
        assert_eq!(db.get_i64("Editor", "TabSize", -2), 2);

        assert!(!app.config.choose_code_page("UTF-8"));
        assert_eq!(app.config.viewer.default_code_page, 1252);
        assert_eq!(app.config.editor.default_code_page, 1252);
        assert_eq!(db.get_i64("Viewer", "DefaultCodePage", -2), 1252);
        assert_eq!(db.get_string("Viewer", "DefaultCodePage"), None);

        app.modal.clear();
        app.config.viewer.default_code_page = -1;
        app.config.editor.default_code_page = -1;
        crate::actions::run_menu(&mut app, "opt.codepage");
        let utf8 = {
            let menu = match app.modal.last_mut() {
                Some(crate::widgets::Modal::List(menu)) => menu,
                other => panic!("opt.codepage must push one menu, got {other:?}"),
            };
            assert!(menu.items.iter().all(|item| !item.checked));
            assert_eq!(menu.cursor, 0);
            let picked = menu.on_key(crate::keys::Key::plain(crate::keys::BaseKey::Enter));
            match picked {
                crate::widgets::WidgetOut::Done(crate::widgets::Done::Pick { menu, item }) => {
                    assert_eq!(menu, "opt.codepage");
                    item
                }
                other => panic!("choosing UTF-8 must pick its menu id, got {other:?}"),
            }
        };
        assert_eq!(utf8, "65001");
        assert!(app.config.choose_code_page(&utf8));
        app.config.write_default_code_pages(&db).unwrap();
        assert_eq!(db.get_i64("Viewer", "DefaultCodePage", -2), 65001);
        assert_eq!(db.get_i64("Editor", "DefaultCodePage", -2), 65001);
        assert_eq!(db.get_string("Viewer", "DefaultCodePage"), None);
        assert_eq!(db.get_string("Editor", "DefaultCodePage"), None);
        assert_eq!(db.get_i64("Viewer", "TabSize", -2), 4);
        assert_eq!(db.get_i64("Editor", "TabSize", -2), 2);
    }

    #[test]
    fn set_colors() {
        let scratch = Scratch::new("colors");
        let path = scratch.0.join("far.db");
        let mut cfg = Config::default();
        assert_eq!(cfg.palette().panel, crate::palette::s(11, 1));
        {
            let db = ConfigDb::open_at(&path).unwrap();
            cfg.set_color_index(&db, "Panel.Text", 11, 4).unwrap();
            assert_eq!(
                cfg.palette().panel,
                crate::palette::s(11, 4),
                "a present Panel.Text row replaces the panel colors"
            );
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let blob = db.get_color("Panel.Text").expect("Panel.Text row");
            assert_eq!(blob.len(), 24);
            assert_eq!(blob[12], 4);
            assert_eq!(blob[8], 11);
            assert_eq!(blob[0], 0x0F);
            assert_eq!(blob[11], 0xFF);
            assert_eq!(blob[15], 0xFF);
            assert!(blob[16..].iter().all(|byte| *byte == 0));
            assert_eq!(
                blob,
                vec![
                    0x0F, 0, 0, 0, 0, 0, 0, 0, 11, 0, 0, 0xFF, 4, 0, 0, 0xFF, 0, 0, 0, 0, 0, 0,
                    0, 0,
                ]
            );

            let mut again = Config::default();
            again.read_panel_color(&db);
            assert_eq!(again.color_scheme, "default");
            assert_eq!(again.palette().panel, crate::palette::s(11, 4));

            cfg.choose_color_scheme(&db, "black").unwrap();
            assert_eq!(cfg.color_scheme, "black");
            assert_eq!(
                db.get_string(COLOR_SCHEME_KEY, COLOR_SCHEME_NAME).as_deref(),
                Some("black")
            );
            assert_eq!(
                db.get_string(SCAFFOLD_KEY, "color_scheme"),
                None,
                "the import snapshot is not the live scheme"
            );
            let blob = db.get_color("Panel.Text").unwrap();
            assert_eq!(blob.len(), 24);
            assert_eq!(blob[8], 7);
            assert_eq!(blob[12], 0);
            assert_eq!(cfg.palette().panel, crate::palette::s(7, 0));
        }
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let booted = load_with(Some(&db), &scratch.0.join("missing.json"));
            assert_eq!(booted.color_scheme, "black");
            let blob = db.get_color("Panel.Text").unwrap();
            assert_eq!(blob[8], 7);
            assert_eq!(blob[12], 0);
            assert_eq!(booted.palette().panel, crate::palette::s(7, 0));
            assert_eq!(db.get_string(SCAFFOLD_KEY, "color_scheme"), None);
        }
    }

    fn code_page_text(app: &crate::state::App) -> String {
        let mut text = String::new();
        for modal in &app.modal {
            match modal {
                crate::widgets::Modal::Ask(ask) => {
                    text.push_str(&ask.title);
                    text.push('\n');
                    for line in &ask.lines {
                        text.push_str(line);
                        text.push('\n');
                    }
                }
                crate::widgets::Modal::List(menu) => {
                    text.push_str(&menu.title);
                    text.push('\n');
                    for item in &menu.items {
                        text.push_str(&item.id);
                        text.push(' ');
                        text.push_str(&item.label);
                        text.push('\n');
                    }
                }
                _ => {}
            }
        }
        text
    }

    const EDITOR_STORED: &[&str] = &[
        "UseExternalEditor",
        "ExternalEditorName",
        "ExpandTabs",
        "PersistentBlocks",
        "DelRemovesBlocks",
        "AutoIndent",
        "TabSize",
        "ShowWhiteSpace",
        "EditorCursorBeyondEOL",
        "SearchSelFound",
        "SearchCursorAtEnd",
        "ShowScrollBar",
        "ShowLineNumbers",
        "SaveEditorPos",
        "SaveEditorShortPos",
        "EditOpenedForWrite",
        "ReadOnlyLock",
        "AutoDetectCodePage",
        "DefaultCodePage",
    ];

    const EDITOR_EXCLUDED: &[&str] = &[
        "AddUnicodeBOM",
        "AllowEmptySpaceAfterEof",
        "BSLikeDel",
        "CharCodeBase",
        "CreateBackups",
        "CursorBeyondEOL",
        "ExternalEditor",
        "F8CPs",
        "FileSizeLimit",
        "KeepEditorEOL",
        "NewFileUnixEOL",
        "SavePos",
        "SaveSafely",
        "SaveShortPos",
        "SearchAllUseAltFileNameFormat",
        "ShowKeyBar",
        "ShowScrollbar",
        "ShowTitleBar",
        "UndoDataSize",
        "WordDiv",
    ];

    fn described(dir: &std::path::Path, opt: &crate::filelist::ListOpt) -> Option<String> {
        let list = crate::filelist::FileList::open(
            crate::filelist::Place::Dir(dir.to_path_buf()),
            opt.clone(),
            3,
        );
        list.entries
            .iter()
            .find(|entry| entry.info.name == "note.txt")
            .map(|entry| entry.description.clone())
    }

    fn confirmation_bits(settings: &ConfirmationSettings) -> [bool; 14] {
        [
            settings.copy,
            settings.move_files,
            settings.ro,
            settings.drag,
            settings.delete,
            settings.delete_folder,
            settings.esc,
            settings.remove_connection,
            settings.remove_subst,
            settings.detach_vhd,
            settings.remove_hot_plug,
            settings.allow_reedit,
            settings.history_clear,
            settings.exit,
        ]
    }

    fn computer_name_items() -> Vec<(i64, String)> {
        vec![
            (0, crate::lang::msg("MConfigInfoPanelCNNetBIOS")),
            (1, crate::lang::msg("MConfigInfoPanelCNDnsHostname")),
            (2, crate::lang::msg("MConfigInfoPanelCNDnsDomain")),
            (3, crate::lang::msg("MConfigInfoPanelCNDnsFullyQualified")),
            (4, crate::lang::msg("MConfigInfoPanelCNPhysicalNetBIOS")),
            (5, crate::lang::msg("MConfigInfoPanelCNPhysicalDnsHostname")),
            (6, crate::lang::msg("MConfigInfoPanelCNPhysicalDnsDomain")),
            (
                7,
                crate::lang::msg("MConfigInfoPanelCNPhysicalDnsFullyQualified"),
            ),
        ]
    }

    fn user_name_items() -> Vec<(i64, String)> {
        vec![
            (0, crate::lang::msg("MConfigInfoPanelUNLogon")),
            (1, crate::lang::msg("MConfigInfoPanelUNFullyQualifiedDN")),
            (2, crate::lang::msg("MConfigInfoPanelUNSamCompatible")),
            (3, crate::lang::msg("MConfigInfoPanelUNDisplay")),
            (6, crate::lang::msg("MConfigInfoPanelUNUniqueId")),
            (7, crate::lang::msg("MConfigInfoPanelUNCanonical")),
            (8, crate::lang::msg("MConfigInfoPanelUNUserPrincipal")),
            (10, crate::lang::msg("MConfigInfoPanelUNServicePrincipal")),
            (12, crate::lang::msg("MConfigInfoPanelUNDnsDomain")),
            (13, crate::lang::msg("MConfigInfoPanelUNGivenName")),
            (14, crate::lang::msg("MConfigInfoPanelUNSurname")),
        ]
    }

    fn check_field(form: &crate::widgets::Form, label: &str) -> (bool, bool) {
        form.fields
            .iter()
            .find_map(|field| match field {
                crate::widgets::Field::Check {
                    label: text,
                    value,
                    disabled,
                } if text == label => Some((*value, *disabled)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing check {label}"))
    }

    #[test]
    fn panel_renders_group_upper_lower_then_last_with_separate_storage() {
        use crate::{draw, state::App};
        use ratatui::{buffer::Buffer, layout::Rect};
        let scratch = Scratch::new("highlight-ordered-stores");
        let root = scratch.0.join("files");
        crate::platform::fs::create_dir(&root).unwrap();
        crate::platform::fs::write_bytes(&root.join("hello.log"), b"x").unwrap();
        let db = ConfigDb::open_at(&scratch.0.join("far.db")).unwrap();
        let mut groups = Vec::new();
        for (store, name, mark, cont) in [
            ("Highlight", "Group0", "G", 1), ("SortGroups", "UpperGroup0", "U", 0),
            ("SortGroups", "LowerGroup0", "L", 0), ("Highlight", "LastGroup0", "Z", 0),
        ] {
            let outer = db.child_key(0, store, true).unwrap().unwrap();
            let key = db.child_key(outer, name, true).unwrap().unwrap();
            db.set_value(key, "Mask", &StoredValue::Text("*.log".into())).unwrap();
            db.set_value(key, "Mark", &StoredValue::Text(mark.into())).unwrap();
            db.set_value(key, "MarkChar", &StoredValue::Integer(0)).unwrap();
            db.set_value(key, "ContinueProcessing", &StoredValue::Integer(cont)).unwrap();
            groups.push(key);
        }
        for (index, expected) in [(1, "U"), (2, "L"), (3, "Z")] {
            let mut app = App::fresh(root.clone(), root.clone());
            app.config = load_with(Some(&db), &scratch.0.join("config.json"));
            assert_eq!(app.config.highlights.len(), 1);
            app.right.visible = false;
            app.left.files.mode = 3;
            let area = Rect::new(0, 0, 80, 18);
            let mut buf = Buffer::empty(area);
            draw::render(&app, area, &mut buf);
            let panel = draw::layout(&app, area).left.unwrap();
            let y = draw::file_first_row(panel, &app.config.panel) + 1;
            assert_eq!(buf.cell((1, y)).unwrap().symbol(), expected);
            super::save_highlights(&db, &app.config.highlights).unwrap();
            db.delete_key(groups[index]).unwrap();
        }
    }

    #[test]
    fn default_highlight_predicates_match_attributes_then_named_groups() {
        use crate::filefilterparams::{attribute, FilterFile};
        use crate::hilight::get_hi_color;
        let rules = super::default_highlights();
        for (name, attrs, normal, cursor) in [
            ("dir.zip", attribute::HIDDEN | attribute::DIRECTORY, 3, 8),
            ("system", attribute::SYSTEM, 3, 8),
            ("dir.zip", attribute::DIRECTORY, 15, 15),
            ("go.sh", 0, 10, 10), ("archive.zip", 0, 13, 13), ("old.bak", 0, 6, 6),
        ] {
            let file = FilterFile { name, size: 0, created: None, modified: None, opened: None,
                changed: None, attributes: attrs, hard_links: 1 };
            let actual = get_hi_color(&file, &rules, std::time::SystemTime::UNIX_EPOCH);
            assert_eq!(actual.states[0].file.foreground, Some(normal), "{name}");
            assert_eq!(actual.states[2].file.foreground, Some(cursor), "{name}");
        }
    }

    #[test]
    fn empty_stored_mark_takes_precedence_over_legacy_markchar() {
        let scratch = Scratch::new("c7-empty-mark");
        let db = ConfigDb::open_at(&scratch.0.join("far.db")).unwrap();
        let root = db.child_key(0, "Highlight", true).unwrap().unwrap();
        let group = db.child_key(root, "Group0", true).unwrap().unwrap();
        db.set_value(group, "Mark", &StoredValue::Text(String::new())).unwrap();
        db.set_value(group, "MarkChar", &StoredValue::Integer(65)).unwrap();
        assert_eq!(super::load_highlights(&db).unwrap().unwrap()[0].mark, "");
    }

    #[test]
    fn highlight_form_edit_preserves_unexposed_conditions_and_selected_color() {
        let mut rule = super::HighlightRule { mask: "*.log".into(), fg: 10,
            ..super::HighlightRule::default() };
        rule.size_used = true;
        rule.size_above = "2K".into();
        rule.colors.states[1].file.background = Some(4);
        rule.apply_form(&["*.txt".into(), "T".into(), "12".into()], &[true]);
        assert_eq!(rule.mask, "*.txt");
        assert_eq!(rule.mark, "T");
        assert_eq!(rule.size_above, "2K");
        assert!(rule.size_used);
        assert_eq!(rule.colors.states[1].file.background, Some(4));
        assert!(!rule.colors.inherit_mark);
    }

    #[test]
    fn highlight_form_mask_edit_preserves_rgb_and_transparent_mark() {
        let mut rule = super::HighlightRule { mask: "*.log".into(), fg: 1,
            mark: "T".into(), ..super::HighlightRule::default() };
        rule.colors.states[0].file.foreground = Some(0xff33_2211);
        rule.colors.mark = "T".into();
        rule.colors.inherit_mark = true;
        rule.apply_form(&["*.txt".into(), "T".into(), "1".into()], &[false]);
        assert_eq!(rule.mask, "*.txt");
        assert_eq!(rule.colors.states[0].file.foreground, Some(0xff33_2211));
        assert!(rule.colors.inherit_mark);
    }

    #[test]
    fn unchanged_legacy_palette_color_keeps_blob_style_and_underline() {
        let scratch = Scratch::new("highlight-legacy-color");
        let path = scratch.0.join("far.db");
        let mut blob = crate::palette::index_color(0, 0);
        let flags = 0x5000_0000_0000_000fu64;
        blob[..8].copy_from_slice(&flags.to_le_bytes());
        blob[16..20].copy_from_slice(&0xff00_000eu32.to_le_bytes());
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let root = db.child_key(0, "Highlight", true).unwrap().unwrap();
            let group = db.child_key(root, "Group0", true).unwrap().unwrap();
            db.set_value(group, "Mask", &StoredValue::Text("*.log".into())).unwrap();
            db.set_blob(group, "NormalColor", &blob).unwrap();
        }
        let db = ConfigDb::open_at(&path).unwrap();
        let mut rules = super::load_highlights(&db).unwrap().unwrap();
        assert_eq!(rules[0].colors.states[0].file.flags & 0x5000_0000_0000_0000, 0x5000_0000_0000_0000);
        assert_eq!(rules[0].colors.states[0].file.underline, Some(0xff00_000e));
        rules[0].apply_form(&["*.log".into(), "".into(), "0".into()], &[false]);
        super::save_highlights(&db, &rules).unwrap();
        let group = db.child_key(db.child_key(0, "Highlight", false).unwrap().unwrap(), "Group0", false).unwrap().unwrap();
        assert_eq!(db.get_blob(group, "NormalColor"), Some(blob.to_vec()));
        drop(db);
        let reopened = ConfigDb::open_at(&path).unwrap();
        let rules = super::load_highlights(&reopened).unwrap().unwrap();
        let file = crate::filefilterparams::FilterFile { name: "a.log", size: 1,
            created: None, modified: None, opened: None, changed: None, attributes: 0, hard_links: 1 };
        let resolved = crate::hilight::get_hi_color(&file, &rules, std::time::SystemTime::UNIX_EPOCH);
        assert_eq!(resolved.states[0].file.foreground, None);
        assert_eq!(resolved.states[0].file.background, None);
        assert_eq!(resolved.states[0].file.underline, Some(0xff00_000e));
        assert_eq!(resolved.states[0].file.flags & 0x5000_0000_0000_0000, 0x5000_0000_0000_0000);
    }

    #[test]
    fn transparent_color_payload_does_not_override_palette_or_prior_rule() {
        let scratch = Scratch::new("highlight-transparent-payload");
        let path = scratch.0.join("far.db");
        let mut blob = crate::palette::index_color(12, 1);
        blob[11] = 0;
        let db = ConfigDb::open_at(&path).unwrap();
        let root = db.child_key(0, "Highlight", true).unwrap().unwrap();
        let group = db.child_key(root, "Group0", true).unwrap().unwrap();
        db.set_value(group, "Mask", &StoredValue::Text("*.log".into())).unwrap();
        db.set_blob(group, "NormalColor", &blob).unwrap();
        let loaded = super::load_highlights(&db).unwrap().unwrap();
        let file = crate::filefilterparams::FilterFile { name: "a.log", size: 1,
            created: None, modified: None, opened: None, changed: None, attributes: 0, hard_links: 1 };
        let alone = crate::hilight::get_hi_color(&file, &loaded, std::time::SystemTime::UNIX_EPOCH);
        assert_eq!(alone.states[0].file.foreground, None);
        let first = super::HighlightRule { mask: "*.log".into(), fg: 10,
            continue_processing: true, ..super::HighlightRule::default() };
        let together = crate::hilight::get_hi_color(&file, &[first, loaded[0].clone()], std::time::SystemTime::UNIX_EPOCH);
        assert_eq!(together.states[0].file.foreground, Some(10));
    }

    #[test]
    fn highlight_empty_mark_inheritance_survives_reopen() {
        let scratch = Scratch::new("highlight-empty-mark");
        let path = scratch.0.join("far.db");
        let mut inherit = super::HighlightRule { mask: "*.log".into(),
            ..super::HighlightRule::default() };
        inherit.colors.inherit_mark = true;
        let mut clear = inherit.clone();
        clear.colors.inherit_mark = false;
        let legacy = super::HighlightRule { mask: "*.txt".into(), mark: "L".into(),
            ..super::HighlightRule::default() };
        {
            let db = ConfigDb::open_at(&path).unwrap();
            super::save_highlights(&db, &[inherit, clear, legacy]).unwrap();
        }
        let db = ConfigDb::open_at(&path).unwrap();
        let loaded = super::load_highlights(&db).unwrap().unwrap();
        assert!(loaded[0].colors.inherit_mark);
        assert!(!loaded[1].colors.inherit_mark);
        assert!(!loaded[2].colors.inherit_mark);
        assert_eq!(loaded[2].mark, "L");
    }

    #[test]
    fn new_highlight_form_mark_survives_database_reopen() {
        let scratch = Scratch::new("highlight-form-mark");
        let path = scratch.0.join("far.db");
        let rule = super::HighlightRule::from_form(
            &["*.log".into(), "L".into(), "10".into()], &[true]);
        {
            let db = ConfigDb::open_at(&path).unwrap();
            super::save_highlights(&db, &[rule]).unwrap();
        }
        let db = ConfigDb::open_at(&path).unwrap();
        let loaded = super::load_highlights(&db).unwrap().unwrap();
        assert_eq!(loaded[0].mark, "L");
        assert!(!loaded[0].colors.inherit_mark);
    }

    #[test]
    fn highlight_rule_reopens_with_conditions_colors_and_mark() {
        use crate::filefilterparams::{attribute, DateType, FilterDates};
        use std::time::{Duration, SystemTime};
        let scratch = Scratch::new("highlight-full");
        let path = scratch.0.join("far.db");
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(2_000_000_000);
        let mut rule = super::HighlightRule { mask: "*.log|secret*".into(),
            mark: "!".into(), continue_processing: true, ..super::HighlightRule::default() };
        rule.title = "Important logs".into();
        rule.attr_used = true;
        rule.attr_set = attribute::HIDDEN;
        rule.attr_clear = attribute::DIRECTORY;
        rule.size_used = true;
        rule.size_above = "10".into();
        rule.size_below = "2K".into();
        rule.date_used = true;
        rule.date_type = DateType::Modified;
        rule.dates = FilterDates::Absolute { after: Some(now - Duration::from_secs(10)), before: Some(now) };
        rule.colors.states[0].file.foreground = Some(10);
        rule.colors.states[1].file.background = Some(4);
        rule.colors.states[2].file.foreground = Some(0xff33_2211);
        rule.colors.states[1].mark.foreground = Some(14);
        rule.colors.inherit_mark = false;
        rule.colors.mark = "!".into();
        {
            let db = ConfigDb::open_at(&path).unwrap();
            super::save_highlights(&db, &[rule]).unwrap();
        }
        let db = ConfigDb::open_at(&path).unwrap();
        let loaded = super::load_highlights(&db).unwrap().unwrap();
        let kept = &loaded[0];
        assert_eq!(kept.title, "Important logs");
        assert_eq!(kept.mark, "!");
        assert!(kept.continue_processing);
        assert_eq!(kept.colors.states[0].file.foreground, Some(0xff00_000a));
        assert_eq!(kept.colors.states[1].file.background, Some(0xff00_0004));
        assert_eq!(kept.colors.states[2].file.foreground, Some(0xff33_2211));
        assert_eq!(kept.colors.states[2].file.flags & 1, 0, "RGB foreground stays RGB");
        assert_eq!(kept.colors.states[1].mark.foreground, Some(0xff00_000e));
        assert!(!kept.colors.inherit_mark);
        assert_eq!((kept.size_above.as_str(), kept.size_below.as_str()), ("10", "2K"));
        assert_eq!((kept.attr_set, kept.attr_clear), (attribute::HIDDEN, attribute::DIRECTORY));
        let file = crate::filefilterparams::FilterFile { name: "trace.log", size: 20,
            created: None, modified: Some(now - Duration::from_secs(5)), opened: None,
            changed: None, attributes: attribute::HIDDEN, hard_links: 1 };
        assert!(kept.filter_params().file_in_filter(&file, now));
        assert!(crate::hilight::get_hi_color(&file, &loaded, now).matched);
    }

    #[test]
    fn highlight() {
        let scratch = Scratch::new("highlight");
        let path = scratch.0.join("far.db");
        let json = scratch.0.join("missing-config.json");
        {
            let db = ConfigDb::open_at(&path).unwrap();
            assert!(
                db.child_key(0, "Highlight", false).unwrap().is_none(),
                "a missing Highlight key is not seeded"
            );
            let kept = load_with(Some(&db), &json);
            assert_eq!(
                kept.highlights
                    .iter()
                    .map(|rule| rule.mask.as_str())
                    .collect::<Vec<_>>(),
                vec!["", "", "", "<exec>", "<arc>", "<temp>"],
                "no Highlight key keeps the default rules"
            );
            assert_eq!(kept.highlights[0].attr_set, crate::filefilterparams::attribute::HIDDEN);
            assert!(db.child_key(0, "Highlight", false).unwrap().is_none());
            super::save_highlights(
                &db,
                &[super::HighlightRule {
                    mask: "*.log".into(),
                    fg: 10,
                    ..super::HighlightRule::default()
                }],
            )
            .unwrap();
        }
        let db = ConfigDb::open_at(&path).unwrap();
        let root = db
            .child_key(0, "Highlight", false)
            .unwrap()
            .expect("Highlight");
        let group = db
            .child_key(root, "Group0", false)
            .unwrap()
            .expect("Group0");
        assert!(db.child_key(root, "Group1", false).unwrap().is_none());
        assert!(db.child_key(root, "LastGroup0", false).unwrap().is_none());
        assert!(
            db.child_key(0, "SortGroups", false).unwrap().is_none(),
            "this task does not create SortGroups"
        );
        assert!(db.child_key(0, "UpperGroup", false).unwrap().is_none());
        assert!(db.child_key(0, "LowerGroup", false).unwrap().is_none());
        assert!(db.child_key(0, "LastGroup", false).unwrap().is_none());
        assert_eq!(
            db.get_value(group, "Mask"),
            Some(StoredValue::Text("*.log".into()))
        );
        assert_eq!(db.get_value(group, "NormalColor"), None);
        let normal = db.get_blob(group, "NormalColor").expect("NormalColor");
        assert_eq!(normal[8], 10);
        assert_eq!(normal, crate::palette::index_color(10, 1));
        assert_eq!(
            db.get_blob(group, "SelectedColor").as_deref(),
            Some(crate::palette::index_color(0, 0).as_slice())
        );
        assert_eq!(
            db.get_color("NormalColor"),
            None,
            "highlight colors are not palette rows"
        );
        assert_eq!(
            db.get_value(group, "UseMask"),
            Some(StoredValue::Integer(1))
        );
        assert_eq!(
            db.get_value(group, "ContinueProcessing"),
            Some(StoredValue::Integer(0))
        );
        assert_eq!(
            db.get_value(group, "Mark"),
            Some(StoredValue::Text(String::new()))
        );
        assert_eq!(
            db.get_value(group, "MarkChar"),
            Some(StoredValue::Integer(0xff0000))
        );
        assert_eq!(
            db.get_value(group, "Title"),
            Some(StoredValue::Text(String::new()))
        );
        for name in [
            "UseDate",
            "DateType",
            "DateTimeAfter",
            "DateTimeBefore",
            "DateRelative",
            "UseSize",
            "UseHardLinks",
            "HardLinksAbove",
            "HardLinksBelow",
            "UseAttr",
            "AttrSet",
            "AttrClear",
        ] {
            assert_eq!(
                db.get_value(group, name),
                Some(StoredValue::Integer(0)),
                "{name}"
            );
        }
        for name in ["SizeAboveS", "SizeBelowS"] {
            assert_eq!(
                db.get_value(group, name),
                Some(StoredValue::Text(String::new())),
                "{name}"
            );
        }
        for name in [
            "CursorColor",
            "SelectedCursorColor",
            "MarkCharNormalColor",
            "MarkCharSelectedColor",
            "MarkCharCursorColor",
            "MarkCharSelectedCursorColor",
        ] {
            assert_eq!(
                db.get_blob(group, name).as_deref(),
                Some(crate::palette::index_color(0, 0).as_slice()),
                "{name}"
            );
        }
        let loaded = load_with(Some(&db), &json);
        assert_eq!(loaded.highlights.len(), 1);
        assert_eq!(loaded.highlights[0].mask, "*.log");
        assert_eq!(loaded.highlights[0].fg, 10);
        let mask = crate::filemasks::Mask::new(&loaded.highlights[0].mask);
        assert!(mask.matches("a.log", false));
        assert!(!mask.matches("a.txt", false));

        let ten = db.child_key(root, "Group10", true).unwrap().unwrap();
        let two = db.child_key(root, "Group2", true).unwrap().unwrap();
        db.set_value(ten, "Mask", &StoredValue::Text("ten".into()))
            .unwrap();
        db.set_value(two, "Mask", &StoredValue::Text("two".into()))
            .unwrap();
        let ordered = load_with(Some(&db), &json);
        assert_eq!(
            ordered
                .highlights
                .iter()
                .map(|rule| rule.mask.as_str())
                .collect::<Vec<_>>(),
            vec!["*.log", "two", "ten"],
            "Group10 sorts by its integer, not by text or insert order"
        );

        let shown = super::HighlightRule {
            mask: "*.log".into(),
            fg: 10,
            mark: "L".into(),
            continue_processing: true,
            ..super::HighlightRule::default()
        };
        let mut menu = crate::actions::highlight_rules_menu(&[
            shown.clone(),
            super::HighlightRule {
                mask: "<dir>".into(),
                fg: 14,
                ..super::HighlightRule::default()
            },
        ]);
        assert_eq!(menu.id, "opt.highlight");
        assert_eq!(menu.title, crate::lang::msg("MHighlightTitle"));
        assert_eq!(menu.title, "Files highlighting");
        assert_eq!(menu.items.len(), 2);
        assert_eq!(menu.items[0].id, "0");
        assert_eq!(menu.items[0].label, "*.log");
        assert_eq!(menu.items[1].label, "<dir>");
        assert!(crate::filemasks::Mask::new("<dir>").matches("folder", true));
        assert!(!crate::filemasks::Mask::new("<dir>").matches("folder", false));
        assert!(crate::filemasks::Mask::new("<exec>").matches("run.sh", false));
        assert!(crate::filemasks::Mask::new("<arc>").matches("a.zip", false));
        let key = |base| crate::keys::Key::plain(base);
        let ctrl = |base| crate::keys::Key {
            base,
            ctrl: true,
            alt: false,
            shift: false,
        };
        assert!(matches!(
            menu.on_key(key(crate::keys::BaseKey::Enter)),
            crate::widgets::WidgetOut::Done(crate::widgets::Done::Highlight {
                cmd: crate::widgets::HighlightCmd::Edit
            })
        ));
        assert!(matches!(
            menu.on_key(key(crate::keys::BaseKey::F(4))),
            crate::widgets::WidgetOut::Done(crate::widgets::Done::Highlight {
                cmd: crate::widgets::HighlightCmd::Edit
            })
        ));
        assert!(matches!(
            menu.on_key(key(crate::keys::BaseKey::Insert)),
            crate::widgets::WidgetOut::Done(crate::widgets::Done::Highlight {
                cmd: crate::widgets::HighlightCmd::Insert
            })
        ));
        assert!(matches!(
            menu.on_key(key(crate::keys::BaseKey::Delete)),
            crate::widgets::WidgetOut::Done(crate::widgets::Done::Highlight {
                cmd: crate::widgets::HighlightCmd::Delete
            })
        ));
        assert!(matches!(
            menu.on_key(ctrl(crate::keys::BaseKey::Up)),
            crate::widgets::WidgetOut::Done(crate::widgets::Done::Highlight {
                cmd: crate::widgets::HighlightCmd::Up
            })
        ));
        assert!(matches!(
            menu.on_key(ctrl(crate::keys::BaseKey::Down)),
            crate::widgets::WidgetOut::Done(crate::widgets::Done::Highlight {
                cmd: crate::widgets::HighlightCmd::Down
            })
        ));
        assert!(matches!(
            menu.on_key(key(crate::keys::BaseKey::Esc)),
            crate::widgets::WidgetOut::Cancel
        ));
        let mut empty = crate::actions::highlight_rules_menu(&[]);
        assert!(matches!(
            empty.on_key(key(crate::keys::BaseKey::Enter)),
            crate::widgets::WidgetOut::Stay
        ));
        assert!(matches!(
            empty.on_key(key(crate::keys::BaseKey::Delete)),
            crate::widgets::WidgetOut::Stay
        ));
        assert!(matches!(
            empty.on_key(key(crate::keys::BaseKey::Insert)),
            crate::widgets::WidgetOut::Done(crate::widgets::Done::Highlight {
                cmd: crate::widgets::HighlightCmd::Insert
            })
        ));
        let mut modes = crate::actions::panel_modes_menu(None);
        assert!(matches!(
            modes.on_key(key(crate::keys::BaseKey::Enter)),
            crate::widgets::WidgetOut::Done(crate::widgets::Done::Mode {
                cmd: crate::widgets::ModeCmd::Edit
            })
        ));
        assert!(matches!(
            modes.on_key(ctrl(crate::keys::BaseKey::Up)),
            crate::widgets::WidgetOut::Stay
        ));
        let mut sort = crate::widgets::VMenu::new(
            "sort",
            "Sort",
            vec![crate::widgets::VItem::item("name", "&Name", "")],
        );
        assert!(matches!(
            sort.on_key(key(crate::keys::BaseKey::Enter)),
            crate::widgets::WidgetOut::Done(crate::widgets::Done::Pick { .. })
        ));
        assert!(matches!(
            sort.on_key(key(crate::keys::BaseKey::Insert)),
            crate::widgets::WidgetOut::Stay
        ));

        let mut dialog = crate::actions::highlight_form(&shown);
        let form = option_fields(&dialog);
        assert_eq!(form.id, "opt.highlight.edit");
        assert_eq!(form.edits(), vec!["*.log".to_string(), "L".into(), "10".into()]);
        assert_eq!(form.checks(), vec![true]);
        let round = super::HighlightRule::from_form(&form.edits(), &form.checks());
        assert_eq!(round.mask, "*.log");
        assert_eq!(round.mark, "L");
        assert_eq!(round.fg, 10);
        assert!(round.continue_processing);
        assert_eq!(
            super::HighlightRule::from_form(
                &["a".into(), String::new(), "99".into()],
                &[false]
            )
            .fg,
            15
        );
        assert_eq!(
            super::HighlightRule::from_form(
                &["a".into(), String::new(), "-3".into()],
                &[false]
            )
            .fg,
            0
        );
        assert!(matches!(
            dialog.on_key(key(crate::keys::BaseKey::Esc)),
            crate::widgets::WidgetOut::Cancel
        ));

        let mut app = crate::state::App::fresh(scratch.0.clone(), scratch.0.clone());
        app.modal.push(crate::widgets::Modal::List(
            crate::actions::highlight_rules_menu(&[shown]),
        ));
        for base in [crate::keys::BaseKey::Insert, crate::keys::BaseKey::Char('Z'), crate::keys::BaseKey::Esc] {
            crate::input::on_input(&mut app, crate::keys::Input::Key(key(base)));
        }
        assert_eq!(
            db.get_value(group, "Mask"),
            Some(StoredValue::Text("*.log".into())),
            "Cancel writes nothing"
        );
        let menu = match app.modal.last() {
            Some(crate::widgets::Modal::List(menu)) => menu,
            other => panic!("Cancel keeps the highlight menu, got {other:?}"),
        };
        assert!(!menu.highlight_insert);
        assert_eq!(menu.items[0].label, "*.log");
    }

    fn label_style(buf: &ratatui::buffer::Buffer, label: &str) -> ratatui::style::Style {
        for y in 0..buf.area.height {
            let mut row = String::new();
            let mut styles = Vec::new();
            for x in 0..buf.area.width {
                let Some(cell) = buf.cell((x, y)) else {
                    continue;
                };
                row.push_str(cell.symbol());
                styles.push(cell.style());
            }
            if let Some(index) = row.find(label) {
                return styles[index];
            }
        }
        panic!("label {label} is not drawn");
    }

    /// Form checks in dialog order. Index 4 is the saver. Index 6 is copy time.
    fn interface_checks(copy_time: bool) -> Vec<bool> {
        vec![
            true, true, true, false, true, true, copy_time, false, true, false, false, true, false,
            true,
        ]
    }

    fn buffer_text(buf: &ratatui::buffer::Buffer) -> String {
        let mut out = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                if let Some(cell) = buf.cell((x, y)) {
                    out.push_str(cell.symbol());
                }
            }
            out.push('\n');
        }
        out
    }

    /// Form checks in dialog order. Index 6 is the limit checkbox. Index 0 is ShowHidden.
    fn panel_checks(limit_on: bool) -> Vec<bool> {
        vec![
            false, true, false, false, false, true, limit_on, true, true, true, false, true, false,
            false, true, true, false,
        ]
    }
}
