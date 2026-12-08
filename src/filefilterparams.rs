//! Far-style parameters shared by panel filters and highlighting.

use std::time::{Duration, SystemTime};

use crate::filemasks::FileMasks;
use crate::platform::{fs::FileInfo, security::Attributes};

pub const DEFAULT_SORT_GROUP: i32 = 10_000;
pub const FFF_INCLUDE: u32 = 1;
pub const FFF_EXCLUDE: u32 = 2;
pub const FFF_STRONG: u32 = 1 << 28;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterArea {
    PanelLeft,
    PanelRight,
    FindFile,
    Copy,
    Select,
    Custom,
}
impl FilterArea {
    const fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateType {
    Modified,
    Created,
    Opened,
    Changed,
}
impl Default for DateType {
    fn default() -> Self { Self::Modified }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterDates {
    Absolute {
        after: Option<SystemTime>,
        before: Option<SystemTime>,
    },
    Relative {
        after: Option<Duration>,
        before: Option<Duration>,
    },
}
impl Default for FilterDates {
    fn default() -> Self {
        Self::Absolute {
            after: None,
            before: None,
        }
    }
}

/// Far attribute bits used by the filter. Other bits may be carried by callers.
pub mod attribute {
    pub const READ_ONLY: u32 = 0x01;
    pub const HIDDEN: u32 = 0x02;
    pub const SYSTEM: u32 = 0x04;
    pub const DIRECTORY: u32 = 0x10;
    pub const ARCHIVE: u32 = 0x20;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RuleColor {
    pub foreground: Option<u32>,
    pub background: Option<u32>,
    pub underline: Option<u32>,
    pub flags: u64,
    /// A stored transparent color can still replace inherited style bits.
    pub defined: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StateColors {
    pub file: RuleColor,
    pub mark: RuleColor,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HighlightColors {
    /// Normal, selected, cursor, selected cursor, in Far's order.
    pub states: [StateColors; 4],
    pub mark: String,
    pub inherit_mark: bool,
}
impl Default for HighlightColors {
    fn default() -> Self {
        Self {
            states: [StateColors::default(); 4],
            mark: String::new(),
            inherit_mark: true,
        }
    }
}

/// Supplied metadata avoids host access and accommodates plugin items.
#[derive(Clone, Debug)]
pub struct FilterFile<'a> {
    pub name: &'a str,
    pub size: u64,
    pub created: Option<SystemTime>,
    pub modified: Option<SystemTime>,
    pub opened: Option<SystemTime>,
    pub changed: Option<SystemTime>,
    pub attributes: u32,
    pub hard_links: u64,
}
impl<'a> FilterFile<'a> {
    pub fn from_file_info(info: &'a FileInfo) -> Self {
        Self {
            name: &info.name,
            size: info.size,
            created: info.created,
            modified: info.written,
            opened: info.accessed,
            changed: info.changed,
            attributes: attribute_bits(&info.attributes),
            hard_links: info.attributes.nlink,
        }
    }
}

#[derive(Clone, Debug)]
pub struct FileFilterParams {
    pub title: String,
    pub mask_used: bool,
    pub mask: String,
    compiled_mask: FileMasks,
    pub date_used: bool,
    pub date_type: DateType,
    pub dates: FilterDates,
    pub size_used: bool,
    pub size_above: String,
    pub size_below: String,
    size_above_bytes: u64,
    size_below_bytes: u64,
    pub hard_links_used: bool,
    pub hard_links_above: u32,
    pub hard_links_below: u32,
    pub attr_used: bool,
    pub attr_set: u32,
    pub attr_clear: u32,
    pub colors: HighlightColors,
    pub sort_group: i32,
    pub continue_processing: bool,
    flags: [u32; 6],
}
impl Default for FileFilterParams {
    fn default() -> Self {
        let mut result = Self {
            title: String::new(),
            mask_used: false,
            mask: String::new(),
            compiled_mask: FileMasks::new(),
            date_used: false,
            date_type: DateType::Modified,
            dates: FilterDates::default(),
            size_used: false,
            size_above: String::new(),
            size_below: String::new(),
            size_above_bytes: 0,
            size_below_bytes: 0,
            hard_links_used: false,
            hard_links_above: 0,
            hard_links_below: 0,
            attr_used: false,
            attr_set: 0,
            attr_clear: 0,
            colors: HighlightColors::default(),
            sort_group: DEFAULT_SORT_GROUP,
            continue_processing: false,
            flags: [0; 6],
        };
        result.set_mask(true, "*");
        result
    }
}
impl FileFilterParams {
    /// Read the common `filters::LoadFilter` values from one hierarchical key.
    pub fn load_from_config(db: &crate::configdb::ConfigDb, key: i64) -> Self {
        use crate::configdb::StoredValue;
        let integer = |name| match db.get_value(key, name) {
            Some(StoredValue::Integer(value)) => Some(value), _ => None,
        };
        let int = |name| integer(name).unwrap_or(0);
        let ticks = |name, old_name| integer(name).map(|n| n.max(0) as u64).or_else(|| {
            let blob = db.get_blob(key, old_name)?;
            Some(u64::from_le_bytes(blob.try_into().ok()?))
        }).unwrap_or(0);
        let text = |name| match db.get_value(key, name) {
            Some(StoredValue::Text(value)) => value, _ => String::new(),
        };
        let mut rule = Self::default();
        rule.title = text("Title");
        let use_mask = integer("UseMask").map_or_else(|| int("IgnoreMask") == 0, |v| v != 0);
        rule.set_mask(use_mask, &text("Mask"));
        rule.set_size(int("UseSize") != 0, &text("SizeAboveS"), &text("SizeBelowS"));
        rule.set_hard_links(int("UseHardLinks") != 0, int("HardLinksAbove") as u32, int("HardLinksBelow") as u32);
        let set = integer("AttrSet").unwrap_or_else(|| int("IncludeAttributes")) as u32;
        let clear = integer("AttrClear").unwrap_or_else(|| int("ExcludeAttributes")) as u32;
        rule.set_attr(integer("UseAttr").map_or(set != 0 || clear != 0, |v| v != 0), set, clear);
        let kind = match int("DateType") { 1 => DateType::Created, 2 => DateType::Opened,
            3 => DateType::Changed, _ => DateType::Modified };
        let after = ticks("DateTimeAfter", "DateAfter");
        let before = ticks("DateTimeBefore", "DateBefore");
        let dates = if integer("DateRelative").unwrap_or_else(|| int("RelativeDate")) != 0 {
            FilterDates::Relative { after: Some(ticks_duration(after)), before: Some(ticks_duration(before)) }
        } else {
            FilterDates::Absolute { after: ticks_time(after), before: ticks_time(before) }
        };
        rule.set_date(int("UseDate") != 0, kind, dates);
        rule
    }

    /// Write the common `filters::SaveFilter` values to one hierarchical key.
    pub fn save_to_config(&self, db: &crate::configdb::ConfigDb, key: i64) -> std::io::Result<()> {
        use crate::configdb::StoredValue;
        let int = |name, value| db.set_value(key, name, &StoredValue::Integer(value));
        let text = |name, value: &str| db.set_value(key, name, &StoredValue::Text(value.to_owned()));
        text("Title", &self.title)?;
        int("UseMask", self.mask_used as i64)?;
        text("Mask", &self.mask)?;
        int("UseDate", self.date_used as i64)?;
        int("DateType", match self.date_type { DateType::Modified => 0, DateType::Created => 1,
            DateType::Opened => 2, DateType::Changed => 3 })?;
        let (after, before, relative) = match self.dates {
            FilterDates::Relative { after, before } =>
                (after.map_or(0, duration_ticks), before.map_or(0, duration_ticks), true),
            FilterDates::Absolute { after, before } =>
                (after.map_or(0, time_ticks), before.map_or(0, time_ticks), false),
        };
        int("DateTimeAfter", after as i64)?;
        int("DateTimeBefore", before as i64)?;
        int("DateRelative", relative as i64)?;
        int("UseSize", self.size_used as i64)?;
        text("SizeAboveS", &self.size_above)?;
        text("SizeBelowS", &self.size_below)?;
        int("UseHardLinks", self.hard_links_used as i64)?;
        int("HardLinksAbove", self.hard_links_above as i64)?;
        int("HardLinksBelow", self.hard_links_below as i64)?;
        int("UseAttr", self.attr_used as i64)?;
        int("AttrSet", self.attr_set as i64)?;
        int("AttrClear", self.attr_clear as i64)
    }
    pub fn set_mask(&mut self, used: bool, mask: &str) {
        self.mask_used = used;
        self.mask = mask.to_owned();
        // Far's filemasks::assign leaves the last compiled mask on empty input.
        if used && !mask.is_empty() {
            self.compiled_mask.set(mask);
        }
    }
    pub(crate) fn compile_mask(&mut self, groups: &crate::filemasks::MaskGroups) {
        if self.mask_used && !self.mask.is_empty() {
            self.compiled_mask.set_with_groups(&self.mask, groups);
        }
    }
    pub fn set_date(&mut self, used: bool, date_type: DateType, dates: FilterDates) {
        self.date_used = used;
        self.date_type = date_type;
        self.dates = dates;
    }
    pub fn set_size(&mut self, used: bool, above: &str, below: &str) {
        self.size_used = used;
        self.size_above = above.to_owned();
        self.size_below = below.to_owned();
        self.size_above_bytes = parse_size(above);
        self.size_below_bytes = parse_size(below);
    }
    pub fn set_hard_links(&mut self, used: bool, above: u32, below: u32) {
        self.hard_links_used = used;
        self.hard_links_above = above;
        self.hard_links_below = below;
    }
    pub fn set_attr(&mut self, used: bool, set: u32, clear: u32) {
        self.attr_used = used;
        self.attr_set = set;
        self.attr_clear = clear;
    }
    pub fn set_colors(&mut self, colors: HighlightColors) {
        self.colors = colors;
    }
    pub fn set_flags(&mut self, area: FilterArea, flags: u32) {
        self.flags[area.index()] = flags;
    }
    pub fn flags(&self, area: FilterArea) -> u32 {
        self.flags[area.index()]
    }
    pub fn clear_all_flags(&mut self) {
        self.flags.fill(0);
    }
    pub fn file_in_filter(&self, file: &FilterFile<'_>, now: SystemTime) -> bool {
        if self.attr_used
            && (file.attributes & self.attr_set != self.attr_set
                || file.attributes & self.attr_clear != 0)
        {
            return false;
        }
        if self.size_used
            && ((!self.size_above.is_empty() && file.size < self.size_above_bytes)
                || (!self.size_below.is_empty() && file.size > self.size_below_bytes))
        {
            return false;
        }
        if self.date_used {
            let time = match self.date_type {
                DateType::Modified => file.modified,
                DateType::Created => file.created,
                DateType::Opened => file.opened,
                DateType::Changed => file.changed,
            };
            let (after, before) = match self.dates {
                FilterDates::Absolute { after, before } => (after, before),
                FilterDates::Relative { after, before } => (
                    after
                        .filter(|duration| !duration.is_zero())
                        .and_then(|duration| now.checked_sub(duration)),
                    before
                        .filter(|duration| !duration.is_zero())
                        .and_then(|duration| now.checked_sub(duration)),
                ),
            };
            if (after.is_some() || before.is_some())
                && time.is_none_or(|value| {
                    after.is_some_and(|bound| value < bound)
                        || before.is_some_and(|bound| value > bound)
                })
            {
                return false;
            }
        }
        if self.mask_used
            && !self
                .compiled_mask
                .matches(file.name, file.attributes & attribute::DIRECTORY != 0)
        {
            return false;
        }
        if self.hard_links_used
            && (file.attributes & attribute::DIRECTORY != 0 || file.hard_links < 2)
        {
            return false;
        }
        true
    }
    pub fn file_info_in_filter(&self, info: &FileInfo, now: SystemTime) -> bool {
        self.file_in_filter(&FilterFile::from_file_info(info), now)
    }
}

const UNIX_TICKS: u64 = 116_444_736_000_000_000;
fn ticks_duration(ticks: u64) -> Duration {
    Duration::new(ticks / 10_000_000, ((ticks % 10_000_000) * 100) as u32)
}
fn duration_ticks(duration: Duration) -> u64 {
    duration.as_secs().saturating_mul(10_000_000)
        .saturating_add((duration.subsec_nanos() / 100) as u64)
}
fn ticks_time(ticks: u64) -> Option<SystemTime> {
    if ticks == 0 { return None; }
    if ticks >= UNIX_TICKS { SystemTime::UNIX_EPOCH.checked_add(ticks_duration(ticks - UNIX_TICKS)) }
    else { SystemTime::UNIX_EPOCH.checked_sub(ticks_duration(UNIX_TICKS - ticks)) }
}
fn time_ticks(time: SystemTime) -> u64 {
    match time.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(duration) => UNIX_TICKS.saturating_add(duration_ticks(duration)),
        Err(error) => UNIX_TICKS.saturating_sub(duration_ticks(error.duration())),
    }
}

fn attribute_bits(attributes: &Attributes) -> u32 {
    let mut bits = 0;
    if attributes.read_only {
        bits |= attribute::READ_ONLY;
    }
    if attributes.hidden {
        bits |= attribute::HIDDEN;
    }
    if attributes.system {
        bits |= attribute::SYSTEM;
    }
    if attributes.directory {
        bits |= attribute::DIRECTORY;
    }
    if attributes.archive {
        bits |= attribute::ARCHIVE;
    }
    bits
}

pub fn valid_size(text: &str) -> bool {
    let digits = text.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let suffix = &text[digits.len()..];
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
        && (suffix.is_empty() || (suffix.len() == 1 && "BbKkMmGgTtPpEe".contains(suffix)))
}

/// Far's size notation: uppercase suffixes use powers of 1024; lowercase use 1000.
/// Invalid text converts to zero, while the caller retains the entered text.
pub fn parse_size(text: &str) -> u64 {
    let (digits, multiplier) = match text.as_bytes().last().copied() {
        Some(b'K') => (&text[..text.len() - 1], 1024u64),
        Some(b'M') => (&text[..text.len() - 1], 1024u64.pow(2)),
        Some(b'G') => (&text[..text.len() - 1], 1024u64.pow(3)),
        Some(b'T') => (&text[..text.len() - 1], 1024u64.pow(4)),
        Some(b'P') => (&text[..text.len() - 1], 1024u64.pow(5)),
        Some(b'E') => (&text[..text.len() - 1], 1024u64.pow(6)),
        Some(b'k') => (&text[..text.len() - 1], 1000u64),
        Some(b'm') => (&text[..text.len() - 1], 1000u64.pow(2)),
        Some(b'g') => (&text[..text.len() - 1], 1000u64.pow(3)),
        Some(b't') => (&text[..text.len() - 1], 1000u64.pow(4)),
        Some(b'p') => (&text[..text.len() - 1], 1000u64.pow(5)),
        Some(b'e') => (&text[..text.len() - 1], 1000u64.pow(6)),
        Some(b'B' | b'b') => (&text[..text.len() - 1], 1),
        _ => (text, 1),
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return 0;
    }
    digits
        .parse::<u64>()
        .map(|size| size.wrapping_mul(multiplier))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: SystemTime = SystemTime::UNIX_EPOCH;
    fn file<'a>(name: &'a str, size: u64) -> FilterFile<'a> {
        FilterFile {
            name,
            size,
            created: Some(NOW),
            modified: Some(NOW),
            opened: Some(NOW),
            changed: Some(NOW),
            attributes: 0,
            hard_links: 1,
        }
    }

    #[test]
    fn set_mask_excludes_names_and_disabled_mask_allows_them() {
        let mut rule = FileFilterParams::default();
        rule.set_mask(true, "*.rs|test*");
        assert!(rule.file_in_filter(&file("main.rs", 0), NOW));
        assert!(!rule.file_in_filter(&file("test.rs", 0), NOW));
        rule.set_mask(false, "*.rs");
        assert!(rule.file_in_filter(&file("other.txt", 0), NOW));
    }

    #[test]
    fn set_size_includes_both_bounds_and_invalid_text_converts_to_zero() {
        let mut rule = FileFilterParams::default();
        rule.set_size(true, "1K", "2k");
        assert!(!rule.file_in_filter(&file("a", 1023), NOW));
        assert!(rule.file_in_filter(&file("a", 1024), NOW));
        assert!(rule.file_in_filter(&file("a", 2000), NOW));
        assert!(!rule.file_in_filter(&file("a", 2001), NOW));
        rule.set_size(true, "bad", "");
        assert_eq!(rule.size_above, "bad");
        assert!(rule.file_in_filter(&file("a", 0), NOW));
        assert_eq!(parse_size("3m"), 3_000_000);
    }

    #[test]
    fn set_size_uses_unsigned_wraparound_for_valid_suffix_products() {
        const WRAPPED: u64 = 2_305_843_009_213_693_952;
        assert_eq!(parse_size("18E"), WRAPPED);
        let mut rule = FileFilterParams::default();
        rule.set_size(true, "18E", "");
        assert!(!rule.file_in_filter(&file("a", WRAPPED - 1), NOW));
        assert!(rule.file_in_filter(&file("a", WRAPPED), NOW));
        rule.set_size(true, "", "18E");
        assert!(rule.file_in_filter(&file("a", WRAPPED), NOW));
        assert!(!rule.file_in_filter(&file("a", WRAPPED + 1), NOW));
    }

    #[test]
    fn set_date_absolute_and_relative_bounds_are_inclusive() {
        let mut rule = FileFilterParams::default();
        let t = NOW + Duration::from_secs(100);
        rule.set_date(
            true,
            DateType::Modified,
            FilterDates::Absolute {
                after: Some(t),
                before: Some(t),
            },
        );
        let mut item = file("a", 0);
        item.modified = Some(t);
        assert!(rule.file_in_filter(&item, NOW));
        item.modified = Some(t - Duration::from_secs(1));
        assert!(!rule.file_in_filter(&item, NOW));
        rule.set_date(
            true,
            DateType::Changed,
            FilterDates::Relative {
                after: Some(Duration::from_secs(10)),
                before: Some(Duration::from_secs(5)),
            },
        );
        item.changed = Some(NOW + Duration::from_secs(92));
        assert!(rule.file_in_filter(&item, NOW + Duration::from_secs(100)));
        assert!(!rule.file_in_filter(&item, NOW + Duration::from_secs(110)));
    }

    #[test]
    fn zero_relative_date_bounds_do_not_constrain_file_time() {
        let mut rule = FileFilterParams::default();
        rule.set_date(
            true,
            DateType::Modified,
            FilterDates::Relative {
                after: Some(Duration::ZERO),
                before: Some(Duration::ZERO),
            },
        );
        let mut item = file("a", 0);
        item.modified = Some(NOW - Duration::from_secs(100));
        assert!(rule.file_in_filter(&item, NOW));
    }

    #[test]
    fn set_attr_requires_all_set_bits_and_no_clear_bits() {
        let mut rule = FileFilterParams::default();
        rule.set_attr(
            true,
            attribute::DIRECTORY | attribute::HIDDEN,
            attribute::READ_ONLY,
        );
        let mut item = file("a", 0);
        item.attributes = attribute::DIRECTORY | attribute::HIDDEN;
        assert!(rule.file_in_filter(&item, NOW));
        item.attributes |= attribute::READ_ONLY;
        assert!(!rule.file_in_filter(&item, NOW));
    }

    #[test]
    fn set_hard_links_accepts_only_nondirectories_with_two_or_more_links() {
        let mut rule = FileFilterParams::default();
        rule.set_hard_links(true, 8, 12);
        let mut item = file("a", 0);
        assert!(!rule.file_in_filter(&item, NOW));
        item.hard_links = 2;
        assert!(rule.file_in_filter(&item, NOW));
        item.attributes = attribute::DIRECTORY;
        assert!(!rule.file_in_filter(&item, NOW));
    }

    #[test]
    fn set_colors_and_area_flags_keep_state_for_consumers() {
        let mut rule = FileFilterParams::default();
        let mut colors = HighlightColors::default();
        colors.states[1].file.foreground = Some(4);
        colors.mark = "!".into();
        colors.inherit_mark = false;
        rule.set_colors(colors.clone());
        rule.set_flags(FilterArea::PanelRight, FFF_EXCLUDE | FFF_STRONG);
        assert_eq!(rule.colors, colors);
        assert_eq!(rule.flags(FilterArea::PanelLeft), 0);
        assert_eq!(rule.flags(FilterArea::PanelRight), FFF_EXCLUDE | FFF_STRONG);
        rule.clear_all_flags();
        assert_eq!(rule.flags(FilterArea::PanelRight), 0);
    }
}
