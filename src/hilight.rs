//! Far-style file highlighting and palette inheritance.

use crate::config::HighlightRule;
use crate::filefilterparams::{FilterFile, HighlightColors, RuleColor, StateColors};
use std::time::SystemTime;

pub fn get_group(
    file: &FilterFile<'_>,
    rules: &[crate::filefilterparams::FileFilterParams],
    now: SystemTime,
) -> i32 {
    rules
        .iter()
        .find(|rule| rule.file_in_filter(file, now))
        .map_or(crate::filefilterparams::DEFAULT_SORT_GROUP, |rule| {
            rule.sort_group
        })
}

#[derive(Clone, Debug, Default)]
pub struct MatchResult {
    pub matched: bool,
    pub states: [StateColors; 4],
    pub mark: String,
}

pub fn get_hi_color(
    file: &FilterFile<'_>,
    rules: &[HighlightRule],
    now: SystemTime,
) -> MatchResult {
    get_hi_color_with_attr_mode(file, rules, now, false)
}

pub fn get_hi_color_with_attr_mode(
    file: &FilterFile<'_>,
    rules: &[HighlightRule],
    now: SystemTime,
    use_attr_highlighting: bool,
) -> MatchResult {
    let mut result = MatchResult::default();
    for rule in rules {
        if use_attr_highlighting && rule.mask_used {
            continue;
        }
        if !rule.filter_params().file_in_filter(file, now) {
            continue;
        }
        result.matched = true;
        for (dest, src) in result.states.iter_mut().zip(rule.colors.states.iter()) {
            merge_color(&mut dest.file, src.file);
            merge_color(&mut dest.mark, src.mark);
        }
        if rule.colors.states[0].file.foreground.is_none() && rule.fg != 0 {
            result.states[0].file.foreground = Some(rule.fg as u32);
        }
        if !rule.colors.inherit_mark {
            result.mark = if rule.colors.mark.is_empty() {
                rule.mark.clone()
            } else {
                rule.colors.mark.clone()
            };
        } else if !rule.mark.is_empty() && rule.colors.mark.is_empty() {
            // Rules created by the original mask/foreground form predate mark inheritance.
            result.mark = rule.mark.clone();
        }
        if !rule.continue_processing {
            break;
        }
    }
    result
}

fn merge_color(dest: &mut RuleColor, src: RuleColor) {
    for (value, bit, target) in [
        (src.foreground, 1, &mut dest.foreground),
        (src.background, 2, &mut dest.background),
        (src.underline, 4, &mut dest.underline),
    ] {
        if let Some(value) = value {
            *target = Some(value);
            if src.flags & bit != 0 || value <= 0xff {
                dest.flags |= bit;
            } else {
                dest.flags &= !bit;
            }
        }
    }
    dest.flags |= src.flags & !7;
}

pub fn apply_final_color(
    colors: &HighlightColors,
    state: usize,
    palette: [(u8, u8); 4],
) -> StateColors {
    final_color(&colors.states, state, palette)
}

fn final_color(colors: &[StateColors; 4], state: usize, palette: [(u8, u8); 4]) -> StateColors {
    let palette_color = |index: usize| RuleColor {
        foreground: Some(palette[index].0 as u32),
        background: Some(palette[index].1 as u32),
        flags: 3,
        ..RuleColor::default()
    };
    let mut normal = palette_color(0);
    merge_color(&mut normal, colors[0].file);
    let mut normal_mark = normal;
    merge_color(&mut normal_mark, colors[0].mark);
    if state == 0 {
        return StateColors {
            file: normal,
            mark: normal_mark,
        };
    }

    let mut top = normal;
    let overlay = if state == 2 { 2 } else { 1 };
    merge_color(&mut top, palette_color(overlay));
    merge_color(&mut top, colors[overlay].file);
    let mut top_mark = normal_mark;
    merge_color(&mut top_mark, top);
    merge_color(&mut top_mark, colors[overlay].mark);
    if state == overlay {
        return StateColors {
            file: top,
            mark: top_mark,
        };
    }

    merge_color(&mut top, palette_color(3));
    merge_color(&mut top, colors[3].file);
    merge_color(&mut top_mark, top);
    merge_color(&mut top_mark, colors[3].mark);
    StateColors {
        file: top,
        mark: top_mark,
    }
}

pub fn row_style(
    entry: &crate::filelist::Entry,
    current: bool,
    rules: &[HighlightRule],
    pal: &crate::palette::Palette,
) -> ratatui::style::Style {
    let state = match (entry.selected, current) {
        (false, false) => 0,
        (true, false) => 1,
        (false, true) => 2,
        (true, true) => 3,
    };
    let fallback = if state == 0 {
        if entry.is_up || entry.info.is_dir {
            pal.dir
        } else if entry.info.is_symlink {
            pal.link
        } else if entry.info.attributes.hidden {
            pal.hidden
        } else {
            pal.panel
        }
    } else {
        [
            pal.panel,
            pal.panel_sel,
            pal.panel_cursor,
            pal.panel_cursor_sel,
        ][state]
    };
    if entry.is_up {
        return fallback;
    }
    let result = get_hi_color(
        &FilterFile::from_file_info(&entry.info),
        rules,
        SystemTime::now(),
    );
    if !result.matched {
        return fallback;
    }
    let styles = [
        pal.panel,
        pal.panel_sel,
        pal.panel_cursor,
        pal.panel_cursor_sel,
    ];
    let palette = styles.map(|style| {
        (
            crate::palette::color_index(style.fg),
            crate::palette::color_index(style.bg),
        )
    });
    let color = apply_final_color(
        &HighlightColors {
            states: result.states,
            mark: result.mark,
            inherit_mark: false,
        },
        state,
        palette,
    )
    .file;
    fallback
        .fg(channel_color(
            color.foreground.unwrap_or(palette[state].0 as u32),
            color.flags & 1 != 0,
        ))
        .bg(channel_color(
            color.background.unwrap_or(palette[state].1 as u32),
            color.flags & 2 != 0,
        ))
}

fn channel_color(value: u32, indexed: bool) -> ratatui::style::Color {
    if indexed || value <= 0xff {
        crate::palette::ansi(value as u8 & 15)
    } else {
        ratatui::style::Color::Rgb(value as u8, (value >> 8) as u8, (value >> 16) as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::HighlightRule;
    use crate::filefilterparams::{attribute, FilterFile, RuleColor};
    use std::time::{Duration, SystemTime};

    fn file<'a>(name: &'a str, attributes: u32) -> FilterFile<'a> {
        FilterFile {
            name,
            size: 20,
            created: None,
            modified: None,
            opened: None,
            changed: None,
            attributes,
            hard_links: 1,
        }
    }

    #[test]
    fn get_hi_color_continues_and_composes_channels_and_mark() {
        let mut first = HighlightRule {
            mask: "*.log".into(),
            fg: 10,
            mark: "A".into(),
            continue_processing: true,
            ..HighlightRule::default()
        };
        first.colors.states[0].file.foreground = Some(10);
        let mut second = HighlightRule {
            mask: "*.log".into(),
            mark: "B".into(),
            ..HighlightRule::default()
        };
        second.colors.states[0].file.background = Some(4);
        second.colors.inherit_mark = false;
        let result = get_hi_color(&file("a.log", 0), &[first, second], SystemTime::UNIX_EPOCH);
        assert_eq!(result.states[0].file.foreground, Some(10));
        assert_eq!(result.states[0].file.background, Some(4));
        assert_eq!(result.mark, "B");
    }

    #[test]
    fn get_hi_color_transparent_mark_inherits_previous_mark() {
        let first = HighlightRule {
            mask: "*.log".into(),
            mark: "A".into(),
            continue_processing: true,
            ..HighlightRule::default()
        };
        let mut second = HighlightRule {
            mask: "*.log".into(),
            mark: "B".into(),
            ..HighlightRule::default()
        };
        second.colors.mark = "B".into();
        second.colors.inherit_mark = true;
        let result = get_hi_color(&file("a.log", 0), &[first, second], SystemTime::UNIX_EPOCH);
        assert_eq!(result.mark, "A");
    }

    #[test]
    fn get_hi_color_unmatched_rule_keeps_palette_fallback() {
        let rule = HighlightRule {
            mask: "*.log|secret*".into(),
            fg: 10,
            ..HighlightRule::default()
        };
        assert!(
            !get_hi_color(
                &file("secret.log", 0),
                &[rule.clone()],
                SystemTime::UNIX_EPOCH
            )
            .matched
        );
        assert!(!get_hi_color(&file("notes.txt", 0), &[rule], SystemTime::UNIX_EPOCH).matched);
    }

    #[test]
    fn get_hi_color_stops_before_later_matching_rule() {
        let first = HighlightRule {
            mask: "*.log".into(),
            fg: 10,
            ..HighlightRule::default()
        };
        let second = HighlightRule {
            mask: "*.log".into(),
            fg: 12,
            ..HighlightRule::default()
        };
        let result = get_hi_color(&file("a.log", 0), &[first, second], SystemTime::UNIX_EPOCH);
        assert_eq!(result.states[0].file.foreground, Some(10));
    }

    #[test]
    fn get_hi_color_later_legacy_foreground_overrides_when_continuing() {
        let first = HighlightRule {
            mask: "*.log".into(),
            fg: 10,
            continue_processing: true,
            ..HighlightRule::default()
        };
        let second = HighlightRule {
            mask: "*.log".into(),
            fg: 12,
            ..HighlightRule::default()
        };
        let result = get_hi_color(&file("a.log", 0), &[first, second], SystemTime::UNIX_EPOCH);
        assert_eq!(result.states[0].file.foreground, Some(12));
    }

    #[test]
    fn get_hi_color_attr_mode_skips_rules_using_masks() {
        let masked = HighlightRule {
            mask: "*.log".into(),
            fg: 10,
            ..HighlightRule::default()
        };
        let mut attr = HighlightRule {
            fg: 12,
            mask_used: false,
            ..HighlightRule::default()
        };
        attr.attr_used = true;
        attr.attr_set = attribute::HIDDEN;
        let result = get_hi_color_with_attr_mode(
            &file("a.log", attribute::HIDDEN),
            &[masked, attr],
            SystemTime::UNIX_EPOCH,
            true,
        );
        assert_eq!(result.states[0].file.foreground, Some(12));
    }

    #[test]
    fn get_group_uses_first_matching_sort_rule_only() {
        let mut first = crate::filefilterparams::FileFilterParams::default();
        first.set_mask(true, "*.log");
        first.sort_group = 3;
        let mut second = crate::filefilterparams::FileFilterParams::default();
        second.set_mask(true, "*.log");
        second.sort_group = 4;
        assert_eq!(
            get_group(&file("a.log", 0), &[first, second], SystemTime::UNIX_EPOCH),
            3
        );
    }

    #[test]
    fn get_hi_color_matches_directory_and_metadata_conditions() {
        let mut rule = HighlightRule {
            mask: "*".into(),
            ..HighlightRule::default()
        };
        rule.attr_used = true;
        rule.attr_set = attribute::DIRECTORY;
        rule.size_used = true;
        rule.size_above = "10".into();
        rule.date_used = true;
        rule.dates = crate::filefilterparams::FilterDates::Relative {
            after: Some(Duration::from_secs(10)),
            before: None,
        };
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
        let mut dir = file("docs", attribute::DIRECTORY);
        dir.modified = Some(now - Duration::from_secs(5));
        assert!(get_hi_color(&dir, &[rule.clone()], now).matched);
        dir.size = 9;
        assert!(!get_hi_color(&dir, &[rule.clone()], now).matched);
        dir.size = 20;
        dir.modified = Some(now - Duration::from_secs(11));
        assert!(!get_hi_color(&dir, &[rule.clone()], now).matched);
        assert!(!get_hi_color(&file("docs", 0), &[rule], now).matched);
    }

    #[test]
    fn row_style_applies_directory_rule_to_selected_state() {
        use crate::filelist::{Entry, ItemSource};
        use crate::platform::{fs::FileInfo, security::Attributes};
        let mut attributes = Attributes::default();
        attributes.directory = true;
        let entry = Entry {
            info: FileInfo {
                name: "docs".into(),
                alt_name: String::new(),
                path: "docs".into(),
                size: 0,
                allocation_size: 0,
                created: None,
                accessed: None,
                written: None,
                changed: None,
                stream_count: 0,
                streams_size: 0,
                attributes,
                is_dir: true,
                is_symlink: false,
                link_target: None,
            },
            selected: true,
            description: String::new(),
            is_up: false,
            inner: None,
            source: ItemSource::Disk,
            original_position: 0,
            sort_group: crate::filefilterparams::DEFAULT_SORT_GROUP,
        };
        let mut rule = HighlightRule {
            mask: "*".into(),
            ..HighlightRule::default()
        };
        rule.attr_used = true;
        rule.attr_set = attribute::DIRECTORY;
        rule.colors.states[1].file.foreground = Some(14);
        let pal = crate::palette::scheme("default");
        let style = row_style(&entry, false, &[rule], &pal);
        assert_eq!(style.fg, Some(crate::palette::ansi(14)));
        assert_eq!(style.bg, pal.panel_sel.bg);
        let legacy = HighlightRule {
            mask: "*".into(),
            fg: 10,
            ..HighlightRule::default()
        };
        let selected_legacy = row_style(&entry, false, &[legacy], &pal);
        assert_eq!(selected_legacy.fg, pal.panel_sel.fg);
        let mut rgb_rule = HighlightRule {
            mask: "*".into(),
            ..HighlightRule::default()
        };
        rgb_rule.colors.states[1].file.foreground = Some(0xff33_2211);
        let rgb_style = row_style(&entry, false, &[rgb_rule], &pal);
        assert_eq!(
            rgb_style.fg,
            Some(ratatui::style::Color::Rgb(0x11, 0x22, 0x33))
        );
    }

    #[test]
    fn apply_final_color_inherits_normal_into_selected_and_palette() {
        let mut colors = crate::filefilterparams::HighlightColors::default();
        colors.states[0].file = RuleColor {
            foreground: Some(10),
            ..RuleColor::default()
        };
        colors.states[1].file = RuleColor {
            background: Some(4),
            ..RuleColor::default()
        };
        colors.states[1].mark = RuleColor {
            foreground: Some(14),
            ..RuleColor::default()
        };
        let resolved = apply_final_color(&colors, 1, [(7, 1), (0, 3), (15, 2), (15, 4)]);
        assert_eq!(
            (resolved.file.foreground, resolved.file.background),
            (Some(0), Some(4))
        );
        assert_eq!(
            (resolved.mark.foreground, resolved.mark.background),
            (Some(14), Some(4))
        );
    }

    #[test]
    fn apply_final_color_selected_cursor_layers_over_normal_and_selected() {
        let mut colors = crate::filefilterparams::HighlightColors::default();
        colors.states[0].file.foreground = Some(10);
        colors.states[1].file.background = Some(4);
        colors.states[3].file.foreground = Some(14);
        let resolved = apply_final_color(&colors, 3, [(7, 1), (0, 3), (15, 2), (15, 5)]);
        assert_eq!(
            (resolved.file.foreground, resolved.file.background),
            (Some(14), Some(5))
        );
    }
}
