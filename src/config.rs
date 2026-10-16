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
            select_folders: true,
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
    } else {
        // No far.db: keep the dialog aligned with the fields delete and quit already use.
        cfg.system.delete_to_recycle_bin = cfg.use_trash;
        cfg.system.auto_save_setup = cfg.auto_save;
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

    use super::{load_with, save_with, Config, SystemSettings};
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
}
