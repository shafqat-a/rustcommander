//! Far's shared user, folder, and extension filters. Flags select the area
//! independently of the predicate stored on each rule.
use std::io;
use std::time::SystemTime;

use crate::configdb::{ConfigDb, StoredValue};
use crate::filefilterparams::{
    attribute, FileFilterParams, FilterArea, FilterFile, FFF_INCLUDE, FFF_STRONG,
};

const AREAS: [(FilterArea, &str); 6] = [
    (FilterArea::PanelLeft, "LeftPanel"),
    (FilterArea::PanelRight, "RightPanel"),
    (FilterArea::FindFile, "FindFile"),
    (FilterArea::Copy, "Copy"),
    (FilterArea::Select, "Select"),
    (FilterArea::Custom, "Custom"),
];

#[derive(Clone, Debug)]
pub struct PanelFilters {
    pub rules: Vec<FileFilterParams>,
    pub folders: FileFilterParams,
    pub extensions: Vec<FileFilterParams>,
    pub(crate) dirty: bool,
}

impl Default for PanelFilters {
    fn default() -> Self {
        let mut folders = FileFilterParams::default();
        folders.set_mask(false, "*");
        folders.set_attr(true, attribute::DIRECTORY, 0);
        Self {
            rules: vec![],
            folders,
            extensions: vec![],
            dirty: false,
        }
    }
}

pub fn extension(name: &str) -> &str {
    name.rfind('.').map_or("", |i| &name[i..])
}

pub fn extension_mask(ext: &str) -> String {
    if ext.is_empty() {
        "*.".into()
    } else {
        format!("*{ext}")
    }
}

pub fn extension_rule(mask: &str) -> FileFilterParams {
    let mut rule = FileFilterParams::default();
    let quoted = if mask.contains([',', ';', ' ']) && !mask.starts_with('"') {
        format!("\"{mask}\"")
    } else {
        mask.into()
    };
    rule.set_mask(true, &quoted);
    rule.set_attr(true, 0, attribute::DIRECTORY);
    rule
}

impl PanelFilters {
    pub fn is_enabled_on_panel(&self, area: FilterArea) -> bool {
        matches!(area, FilterArea::PanelLeft | FilterArea::PanelRight)
            && self
                .rules
                .iter()
                .chain([&self.folders])
                .chain(&self.extensions)
                .any(|rule| rule.flags(area) != 0)
    }

    pub fn file_in_filter(&self, file: &FilterFile<'_>, area: FilterArea, now: SystemTime) -> bool {
        let is_dir = file.attributes & attribute::DIRECTORY != 0;
        let mut has_file_include = false;
        let mut has_folder_include = false;
        let mut matched = None;
        let predicates = self
            .rules
            .iter()
            .map(|r| (r, false, false))
            .chain([(&self.folders, !is_dir, false)])
            .chain(self.extensions.iter().map(|r| (r, is_dir, true)));
        for (rule, skip_match, automatic) in predicates {
            let flags = rule.flags(area);
            let strong = flags & FFF_STRONG != 0;
            if flags == 0 || (matched.is_some() && !strong) {
                continue;
            }
            let include = flags & FFF_INCLUDE != 0;
            if include {
                let exclude_dirs = rule.attr_clear & attribute::DIRECTORY != 0;
                has_file_include |= !rule.attr_used || exclude_dirs;
                has_folder_include |= !rule.attr_used || !exclude_dirs;
            }
            if skip_match {
                continue;
            }
            let matches = if automatic {
                let mask = rule.mask.trim_matches('"');
                let suffix = extension(file.name);
                (mask == "*." && suffix.is_empty())
                    || mask
                        .strip_prefix('*')
                        .is_some_and(|ext| ext.to_lowercase() == suffix.to_lowercase())
                    || rule.file_in_filter(file, now)
            } else {
                rule.file_in_filter(file, now)
            };
            if matches {
                matched = Some(include);
                if strong {
                    break;
                }
            }
        }
        matched.unwrap_or(
            (is_dir && !has_folder_include && area != FilterArea::Select)
                || !(has_file_include || has_folder_include),
        )
    }

    pub fn load(db: &ConfigDb) -> io::Result<Self> {
        let mut result = Self::default();
        let Some(root) = db.child_key(0, "Filters", false)? else {
            return Ok(result);
        };
        if let Some(key) = db.child_key(root, "FoldersFilter", false)? {
            load_flags(db, key, &mut result.folders)?;
        } else {
            legacy_flags(db, root, "FoldersFilterFFlags", &mut result.folders);
        }
        let children = db.list_children(root)?;
        for (prefix, target) in [
            ("Filter", &mut result.rules),
            ("PanelMask", &mut result.extensions),
        ] {
            let mut numbered: Vec<_> = children
                .iter()
                .filter_map(|(key, name)| Some((index(name, prefix)?, *key)))
                .collect();
            numbered.sort_by_key(|pair| pair.0);
            for (_, key) in numbered {
                let mut rule = FileFilterParams::load_from_config(db, key);
                if prefix == "PanelMask" {
                    rule = extension_rule(&rule.mask);
                }
                load_flags(db, key, &mut rule)?;
                target.push(rule);
            }
        }
        Ok(result)
    }

    pub fn save(&self, db: &ConfigDb) -> io::Result<()> {
        db.atomic(|| {
            let root = key(db, 0, "Filters")?;
            let extensions: Vec<_> = self
                .extensions
                .iter()
                .filter(|r| AREAS.iter().any(|(a, _)| r.flags(*a) != 0))
                .collect();
            for (id, name) in db.list_children(root)? {
                if index(&name, "Filter").is_some_and(|n| n >= self.rules.len())
                    || index(&name, "PanelMask").is_some_and(|n| n >= extensions.len())
                {
                    db.delete_key(id)?;
                }
            }
            for (i, rule) in self.rules.iter().enumerate() {
                let id = key(db, root, &format!("Filter{i}"))?;
                rule.save_to_config(db, id)?;
                save_flags(db, id, rule)?;
            }
            for (i, rule) in extensions.iter().enumerate() {
                let id = key(db, root, &format!("PanelMask{i}"))?;
                db.set_value(id, "Mask", &StoredValue::Text(rule.mask.clone()))?;
                save_flags(db, id, rule)?;
            }
            save_flags(db, key(db, root, "FoldersFilter")?, &self.folders)
        })
    }

    pub fn swap_panels(&mut self) {
        for rule in self
            .rules
            .iter_mut()
            .chain([&mut self.folders])
            .chain(&mut self.extensions)
        {
            let left = rule.flags(FilterArea::PanelLeft);
            rule.set_flags(FilterArea::PanelLeft, rule.flags(FilterArea::PanelRight));
            rule.set_flags(FilterArea::PanelRight, left);
        }
    }
}

fn index(name: &str, prefix: &str) -> Option<usize> {
    let suffix = name.strip_prefix(prefix)?;
    if suffix.is_empty() || !suffix.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    suffix.parse().ok()
}

fn key(db: &ConfigDb, parent: i64, name: &str) -> io::Result<i64> {
    db.child_key(parent, name, true)?
        .ok_or_else(|| io::Error::other("missing filter key"))
}

fn load_flags(db: &ConfigDb, id: i64, rule: &mut FileFilterParams) -> io::Result<()> {
    let mut found = false;
    if let Some(flags) = db.child_key(id, "Flags", false)? {
        for (area, name) in AREAS {
            if let Some(StoredValue::Integer(v)) = db.get_value(flags, name) {
                rule.set_flags(area, v as u32);
                found = true;
            }
        }
    }
    if !found {
        legacy_flags(db, id, "FFlags", rule);
    }
    Ok(())
}

fn legacy_flags(db: &ConfigDb, id: i64, name: &str, rule: &mut FileFilterParams) {
    if let Some(blob) = db.get_blob(id, name).filter(|b| b.len() == AREAS.len() * 4) {
        for ((area, _), bytes) in AREAS.into_iter().zip(blob.chunks_exact(4)) {
            rule.set_flags(area, u32::from_le_bytes(bytes.try_into().unwrap()));
        }
    }
}

fn save_flags(db: &ConfigDb, id: i64, rule: &FileFilterParams) -> io::Result<()> {
    let flags = key(db, id, "Flags")?;
    for (area, name) in AREAS {
        db.set_value(flags, name, &StoredValue::Integer(rule.flags(area).into()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filefilterparams::{DateType, FilterDates, FFF_EXCLUDE};
    use std::time::Duration;

    const LEFT: FilterArea = FilterArea::PanelLeft;
    const RIGHT: FilterArea = FilterArea::PanelRight;
    const NOW: SystemTime = SystemTime::UNIX_EPOCH;
    fn fixture(name: &str, size: u64, dir: bool) -> FilterFile<'_> {
        FilterFile {
            name,
            size,
            created: None,
            modified: Some(NOW + Duration::from_secs(30)),
            opened: None,
            changed: None,
            attributes: if dir { attribute::DIRECTORY } else { 0 },
            hard_links: 1,
        }
    }
    fn rule(mask: &str, flags: u32) -> FileFilterParams {
        let mut r = FileFilterParams::default();
        r.set_mask(true, mask);
        r.set_flags(LEFT, flags);
        r
    }

    #[test]
    fn file_in_filter_ex_checks_order_strong_and_folder_default() {
        let mut filters = PanelFilters::default();
        let mut include = rule("*.log", FFF_INCLUDE);
        include.set_attr(true, 0, attribute::DIRECTORY);
        filters.rules = vec![include, rule("secret*", FFF_EXCLUDE)];
        for (name, dir, expected) in [
            ("secret.log", false, true),
            ("plain.txt", false, false),
            ("dir", true, true),
        ] {
            assert_eq!(
                filters.file_in_filter(&fixture(name, 1, dir), LEFT, NOW),
                expected
            );
            assert!(filters.file_in_filter(&fixture(name, 1, dir), RIGHT, NOW));
        }
        filters.rules[1].set_flags(LEFT, FFF_EXCLUDE | FFF_STRONG);
        filters.rules.push(rule("*", FFF_INCLUDE | FFF_STRONG));
        assert!(!filters.file_in_filter(&fixture("secret.log", 1, false), LEFT, NOW));
        assert!(filters.file_in_filter(&fixture("plain.txt", 1, false), LEFT, NOW));
        filters.rules.clear();
        filters.folders.set_flags(LEFT, FFF_INCLUDE);
        assert!(filters.file_in_filter(&fixture("dir", 1, true), LEFT, NOW));
        assert!(!filters.file_in_filter(&fixture("plain.txt", 1, false), LEFT, NOW));
        assert!(filters.is_enabled_on_panel(LEFT));
        assert!(!filters.is_enabled_on_panel(RIGHT));
    }

    #[test]
    fn extension_filters_match_case_variants_in_single_menu_entry() {
        let mut filters = PanelFilters::default();
        let mut ext = extension_rule("*.TxT");
        ext.set_flags(LEFT, FFF_INCLUDE);
        filters.extensions.push(ext);
        assert!(filters.file_in_filter(&fixture("first.TxT", 1, false), LEFT, NOW));
        assert!(filters.file_in_filter(&fixture("other.txt", 1, false), LEFT, NOW));
    }

    #[test]
    fn file_in_filter_boundaries_relative_clock_and_absolute_dates() {
        let mut filters = PanelFilters::default();
        let mut r = rule("*.log", FFF_INCLUDE);
        r.set_size(true, "4", "8");
        r.set_date(
            true,
            DateType::Modified,
            FilterDates::Absolute {
                after: Some(NOW + Duration::from_secs(30)),
                before: Some(NOW + Duration::from_secs(30)),
            },
        );
        filters.rules.push(r);
        for (size, expected) in [(3, false), (4, true), (8, true), (9, false)] {
            assert_eq!(
                filters.file_in_filter(&fixture("x.log", size, false), LEFT, NOW),
                expected
            );
        }
        for secs in [29, 31] {
            let mut f = fixture("x.log", 5, false);
            f.modified = Some(NOW + Duration::from_secs(secs));
            assert!(!filters.file_in_filter(&f, LEFT, NOW));
        }
        filters.rules[0].set_date(
            true,
            DateType::Modified,
            FilterDates::Relative {
                after: Some(Duration::from_secs(10)),
                before: None,
            },
        );
        assert!(filters.file_in_filter(
            &fixture("x.log", 4, false),
            LEFT,
            NOW + Duration::from_secs(40)
        ));
        assert!(!filters.file_in_filter(
            &fixture("x.log", 4, false),
            LEFT,
            NOW + Duration::from_secs(41)
        ));
    }

    #[test]
    fn load_filter_legacy_flags_dates_and_attrs_survive_modern_save() {
        use crate::platform::{env, fs};
        let dir = env::temp_dir().join(format!(
            "rc-c8-legacy-{}",
            SystemTime::now().duration_since(NOW).unwrap().as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("far.db");
        let db = ConfigDb::open_at(&path).unwrap();
        let root = key(&db, 0, "Filters").unwrap();
        let user = key(&db, root, "Filter0").unwrap();
        for (name, value) in [
            ("IgnoreMask", 1),
            ("RelativeDate", 1),
            ("UseDate", 1),
            ("ExcludeAttributes", 16),
        ] {
            db.set_value(user, name, &StoredValue::Integer(value))
                .unwrap();
        }
        db.set_blob(user, "DateAfter", &50_000_001u64.to_le_bytes())
            .unwrap();
        let flags: [u32; 6] = [FFF_INCLUDE, FFF_EXCLUDE, 0, FFF_INCLUDE | FFF_STRONG, 0, 0];
        db.set_blob(
            user,
            "FFlags",
            &flags
                .into_iter()
                .flat_map(u32::to_le_bytes)
                .collect::<Vec<_>>(),
        )
        .unwrap();
        let filters = PanelFilters::load(&db).unwrap();
        let r = &filters.rules[0];
        assert!(!r.mask_used && r.attr_used);
        assert_eq!(r.attr_clear, attribute::DIRECTORY);
        assert_eq!(r.flags(FilterArea::Copy), FFF_INCLUDE | FFF_STRONG);
        assert_eq!(
            r.dates,
            FilterDates::Relative {
                after: Some(Duration::new(5, 100)),
                before: Some(Duration::ZERO)
            }
        );
        filters.save(&db).unwrap();
        drop(db);
        let db = ConfigDb::open_at(&path).unwrap();
        let loaded = PanelFilters::load(&db).unwrap();
        assert_eq!(loaded.rules[0].dates, r.dates);
        assert_eq!(loaded.rules[0].flags(RIGHT), FFF_EXCLUDE);
        assert!(db.child_key(user, "Flags", false).unwrap().is_some());
        drop(db);
        fs::remove_tree(&dir).unwrap();
    }
}
