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
    pub left_hidden: bool,
    pub right_hidden: bool,
    pub split: u16,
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
    pub highlights: Vec<HighlightRule>,
    pub associations: Vec<Association>,
    pub user_menu: Vec<UserItem>,
    pub history_cmd: Vec<String>,
    pub history_folder: Vec<PathBuf>,
    pub history_view: Vec<PathBuf>,
    pub shortcuts: Vec<Option<PathBuf>>,
    pub plugin_temp: bool,
    pub plugin_proc: bool,
    pub plugin_hello: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortBy {
    Name,
    Ext,
    Write,
    Create,
    Access,
    Size,
    Unsorted,
    Owner,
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
            Self::Owner => "Owner",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HighlightRule {
    pub mask: String,
    pub fg: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Association {
    pub mask: String,
    pub command: String,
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
/// Far `NKeyPanelTree` (`Panel.Tree`).
pub(crate) const PANEL_TREE_KEY: &str = "Panel.Tree";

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
    pub save_folders_history: bool,
    pub save_view_history: bool,
    pub use_registered_types: bool,
    pub update_environment: bool,
    pub elevation_mode: i64,
    pub auto_save_setup: bool,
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
            save_folders_history: true,
            save_view_history: true,
            use_registered_types: true,
            update_environment: false,
            elevation_mode: -1,
            auto_save_setup: false,
            collation: 2,
            digits_as_numbers: false,
            case_sensitive: false,
        }
    }
}

impl SystemSettings {
    pub fn load(db: &crate::configdb::ConfigDb) -> Self {
        Self {
            delete_to_recycle_bin: db.get_bool(SYSTEM_KEY, "DeleteToRecycleBin", true),
            use_system_copy: db.get_bool(SYSTEM_KEY, "UseSystemCopy", true),
            copy_opened: db.get_bool(SYSTEM_KEY, "CopyOpened", true),
            scan_junction: db.get_bool(SYSTEM_KEY, "ScanJunction", true),
            save_history: db.get_bool(SYSTEM_KEY, "SaveHistory", true),
            save_folders_history: db.get_bool(SYSTEM_KEY, "SaveFoldersHistory", true),
            save_view_history: db.get_bool(SYSTEM_KEY, "SaveViewHistory", true),
            use_registered_types: db.get_bool(SYSTEM_KEY, "UseRegisteredTypes", true),
            update_environment: db.get_bool(SYSTEM_KEY, "UpdateEnvironment", false),
            elevation_mode: db.get_i64(SYSTEM_KEY, "ElevationMode", -1),
            auto_save_setup: db.get_bool(SYSTEM_KEY, "AutoSaveSetup", false),
            collation: db.get_i64(SYSTEM_SORT_KEY, "Collation", 2),
            digits_as_numbers: db.get_bool(SYSTEM_SORT_KEY, "DigitsAsNumbers", false),
            case_sensitive: db.get_bool(SYSTEM_SORT_KEY, "CaseSensitive", false),
        }
    }

    pub fn save(&self, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
        db.set_bool(SYSTEM_KEY, "DeleteToRecycleBin", self.delete_to_recycle_bin)?;
        db.set_bool(SYSTEM_KEY, "UseSystemCopy", self.use_system_copy)?;
        db.set_bool(SYSTEM_KEY, "CopyOpened", self.copy_opened)?;
        db.set_bool(SYSTEM_KEY, "ScanJunction", self.scan_junction)?;
        db.set_bool(SYSTEM_KEY, "SaveHistory", self.save_history)?;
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

    pub(crate) fn apply_form(&mut self, texts: &[String], checks: &[bool]) {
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
        if let Some(text) = texts.first() {
            if let Some(value) = parse_collation(text) {
                self.collation = value;
            }
        }
        self.digits_as_numbers = pick(12, self.digits_as_numbers);
        self.case_sensitive = pick(13, self.case_sensitive);
        self.auto_save_setup = pick(14, self.auto_save_setup);
    }
}

pub(crate) fn elevation_on(mode: i64, bit: i64) -> bool {
    mode & bit != 0
}

/// Collation edit text. Far's combo is ordinal 0, invariant 1, linguistic 2.
pub(crate) fn collation_label(value: i64) -> &'static str {
    match value {
        0 => "ordinal",
        1 => "invariant",
        _ => "linguistic",
    }
}

pub(crate) fn parse_collation(text: &str) -> Option<i64> {
    match text.trim() {
        "ordinal" => Some(0),
        "invariant" => Some(1),
        "linguistic" => Some(2),
        _ => None,
    }
}

/// Rows behind Options → Panel settings.
/// Bools are 0 or 1. `AutoUpdateLimit` is an integer; 0 means off.
#[derive(Clone, Debug)]
pub struct PanelSettings {
    pub show_hidden: bool,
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
            show_hidden: true,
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
            show_hidden: db.get_bool(PANEL_KEY, "ShowHidden", true),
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
        db.set_bool(PANEL_KEY, "ShowHidden", self.show_hidden)?;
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
        db.set_bool(
            PANEL_LAYOUT_KEY,
            "DetailedJunction",
            self.detailed_junction,
        )?;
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
    pub auto_change_folder: bool,
    pub min_tree_count: i64,
}

impl Default for TreeSettings {
    fn default() -> Self {
        Self {
            auto_change_folder: false,
            min_tree_count: 4,
        }
    }
}

impl TreeSettings {
    pub fn load(db: &crate::configdb::ConfigDb) -> Self {
        Self {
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
            left_hidden: false,
            right_hidden: false,
            split: 50,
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
            auto_save: false,
            system: SystemSettings::default(),
            panel: PanelSettings::default(),
            tree: TreeSettings::default(),
            highlights: default_highlights(),
            associations: Vec::new(),
            user_menu: default_user_menu(),
            history_cmd: Vec::new(),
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
    vec![
        HighlightRule {
            mask: "<exec>".into(),
            fg: 10,
        },
        HighlightRule {
            mask: "<arc>".into(),
            fg: 13,
        },
        HighlightRule {
            mask: "*.bak,*.tmp,~*".into(),
            fg: 8,
        },
    ]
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
    if let Some(db) = db {
        cfg.read_system(db);
        cfg.read_panel(db);
        cfg.read_tree(db);
    } else {
        // No far.db: keep the dialog aligned with the fields the app already uses.
        cfg.system.delete_to_recycle_bin = cfg.use_trash;
        cfg.system.auto_save_setup = cfg.auto_save;
        cfg.panel.select_folders = cfg.select_folders;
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
        let _ = db.set_string(
            crate::configdb::SCAFFOLD_KEY,
            crate::configdb::DOCUMENT_NAME,
            &text,
        );
        return cfg;
    }
    Config::default()
}

fn save_with(
    db: Option<&crate::configdb::ConfigDb>,
    path: &Path,
    cfg: &Config,
) -> Result<(), String> {
    let text = serde_json::to_string_pretty(cfg).map_err(|err| err.to_string())?;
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
        cfg.write_panel(db).map_err(|err| err.to_string())?;
        cfg.write_tree(db).map_err(|err| err.to_string())?;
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
            Ok(db) => load_with(Some(&db), &path),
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
        palette::scheme(&self.color_scheme)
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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{load_with, save_with, Config, PanelSettings, SystemSettings, TreeSettings};
    use crate::configdb::{
        ConfigDb, DOCUMENT_NAME, IMPORT_KEY, IMPORT_MARKER, IMPORT_NAME, SCAFFOLD_KEY,
    };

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

    fn sample() -> Config {
        let mut cfg = Config::default();
        cfg.color_scheme = "from-file".into();
        cfg.show_clock = false;
        cfg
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
        let form = match app.modal.last() {
            Some(crate::widgets::Modal::Form(form)) => form,
            other => panic!("opt.system must push a form, got {other:?}"),
        };
        assert_eq!(form.id, "opt.system");
        assert_eq!(form.title, crate::lang::msg("MConfigSystemTitle"));
        for id in [
            "MConfigRecycleBin",
            "MConfigSystemCopy",
            "MConfigCopySharing",
            "MConfigScanJunction",
            "MConfigSaveHistory",
            "MConfigSaveFoldersHistory",
            "MConfigSaveViewHistory",
            "MConfigRegisteredTypes",
            "MConfigUpdateEnvironment",
            "MConfigElevationModify",
            "MConfigElevationRead",
            "MConfigElevationUsePrivileges",
            "MConfigSortingDigitsAsNumbers",
            "MConfigSortingCase",
            "MConfigAutoSave",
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
            matches!(field, crate::widgets::Field::Check { label, value: true } if label == &crate::lang::msg("MConfigRecycleBin"))
        }));
        assert!(form.fields.iter().any(|field| {
            matches!(field, crate::widgets::Field::Check { label, value: false } if label == &crate::lang::msg("MConfigAutoSave"))
        }));
        assert!(form.fields.iter().any(|field| {
            matches!(field, crate::widgets::Field::Check { label, value: true } if label == &crate::lang::msg("MConfigElevationModify"))
        }));
        assert!(form.fields.iter().any(|field| {
            matches!(field, crate::widgets::Field::Label(text) if text == &crate::lang::msg("MConfigSortingCollation"))
        }));
        assert!(form.fields.iter().any(|field| {
            matches!(field, crate::widgets::Field::Label(text) if text == &crate::lang::msg("MConfigElevation"))
        }));
        assert!(form.fields.iter().any(|field| {
            matches!(field, crate::widgets::Field::Edit { value, .. } if value == "linguistic")
        }));
        assert!(form.fields.iter().all(|field| {
            !matches!(field, crate::widgets::Field::Check { label, .. } if label == "Select &folders")
        }));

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
    fn panel_settings() {
        let scratch = Scratch::new("panel");
        let path = scratch.0.join("far.db");
        {
            let db = ConfigDb::open_at(&path).unwrap();
            let mut settings = PanelSettings::default();
            settings.show_hidden = false;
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
        }

        let empty = ConfigDb::open_at(&scratch.0.join("empty.db")).unwrap();
        let mut cfg = Config::default();
        assert!(!cfg.select_folders, "Far's default replaces the scaffold true");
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
            app.modal.iter().all(
                |modal| !matches!(modal, crate::widgets::Modal::Ask(ask) if ask.id == "info")
            ),
            "opt.panel must not push an info message"
        );
        let form = match app.modal.last() {
            Some(crate::widgets::Modal::Form(form)) => form,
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
            matches!(field, crate::widgets::Field::Check { label, value: true } if label == &crate::lang::msg("MConfigHidden"))
        }));
        assert!(form.fields.iter().any(|field| {
            matches!(field, crate::widgets::Field::Check { label, value: false } if label == &crate::lang::msg("MConfigSelectFolders"))
        }));
        assert!(form.fields.iter().any(|field| {
            matches!(field, crate::widgets::Field::Check { label, value: false } if label == &crate::lang::msg("MConfigAutoUpdateLimit"))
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
            };
            settings.save(&db).unwrap();
            let TreeSettings {
                auto_change_folder,
                min_tree_count,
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
            app.modal.iter().all(
                |modal| !matches!(modal, crate::widgets::Modal::Ask(ask) if ask.id == "info")
            ),
            "opt.tree must not push an info message"
        );
        let form = match app.modal.last() {
            Some(crate::widgets::Modal::Form(form)) => form,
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
            matches!(field, crate::widgets::Field::Check { label, value: true }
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
                button: 1,
            },
        );
        assert!(app.config.tree.auto_change_folder, "Cancel writes nothing");
        assert_eq!(app.config.tree.min_tree_count, 7);
    }

    /// Form checks in dialog order. Index 6 is the limit checkbox. Index 0 is ShowHidden.
    fn panel_checks(limit_on: bool) -> Vec<bool> {
        vec![
            false, true, false, false, false, true, limit_on, true, true, true, false, true,
            false, false, true, true, false,
        ]
    }
}
