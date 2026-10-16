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
            use_trash: false,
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
            auto_save: true,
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

    use super::{load_with, save_with, Config};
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
}
