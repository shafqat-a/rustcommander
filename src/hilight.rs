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
        if rule.legacy_fg && rule.colors.states[0].file.foreground.is_none() && rule.fg != 0 {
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

const INHERIT_STYLE: u64 = 0x04;
const STYLE_MASK: u64 = 0xfff0_0000_0000_0000;
const UNDERLINE_STYLE: u64 = 0xc040_0000_0000_0000;

fn merge_color(dest: &mut RuleColor, src: RuleColor) {
    if src == RuleColor::default() { return; }
    let inherited_underline = dest.underline.is_none().then_some((dest.foreground, dest.flags & 1 != 0));
    for (value, bit, target) in [
        (src.foreground, 1, &mut dest.foreground),
        (src.background, 2, &mut dest.background),
        (src.underline, 8, &mut dest.underline),
    ] {
        let Some(value) = value else { continue };
        let alpha = (value >> 24) as u8;
        if alpha == 0 && value > 0xff { continue; }
        if alpha == 255 || value <= 0xff {
            *target = Some(value);
            dest.flags = (dest.flags & !bit) | (src.flags & bit);
        } else {
            let bottom = target.or_else(|| if bit == 8 { inherited_underline.and_then(|v| v.0) } else { None })
                .unwrap_or(0xff00_0000);
            let indexed = dest.flags & bit != 0 ||
                (bit == 8 && target.is_none() && inherited_underline.is_some_and(|v| v.1));
            let bottom_rgb = if indexed || bottom <= 0xff {
                let index = (bottom & 15) as usize;
                const VGA: [(u8,u8,u8);16] = [
                    (0,0,0),(0,0,128),(0,128,0),(0,128,128),
                    (128,0,0),(128,0,128),(128,128,0),(192,192,192),
                    (128,128,128),(0,0,255),(0,255,0),(0,255,255),
                    (255,0,0),(255,0,255),(255,255,0),(255,255,255),
                ];
                let (r,g,b) = VGA[index];
                u32::from(r) | (u32::from(g)<<8) | (u32::from(b)<<16) | 0xff00_0000
            } else { bottom };
            let a = u32::from(alpha);
            let blend = |shift| (((value >> shift & 255u32)*a +
                (bottom_rgb >> shift & 255u32)*(255-a))/255u32) << shift;
            let bottom_alpha = bottom_rgb >> 24;
            let out_alpha = bottom_alpha | ((255-bottom_alpha)*a/255);
            *target = Some((out_alpha<<24) | blend(0) | blend(8) | blend(16));
            dest.flags &= !bit;
        }
    }
    if src.flags & INHERIT_STYLE != 0 {
        dest.flags |= src.flags & (STYLE_MASK & !UNDERLINE_STYLE);
        if src.flags & UNDERLINE_STYLE != 0 {
            dest.flags = (dest.flags & !UNDERLINE_STYLE) | (src.flags & UNDERLINE_STYLE);
        }
    } else {
        dest.flags = (dest.flags & !STYLE_MASK) | (src.flags & STYLE_MASK);
    }
    dest.flags &= !INHERIT_STYLE;
    dest.defined = true;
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
        flags: 3 | INHERIT_STYLE,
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
    resolve_row(entry, current, rules, pal, crate::platform::chrono::now()).file_style
}

pub struct ResolvedRow {
    pub file_style: ratatui::style::Style,
    pub mark: String,
    pub mark_style: ratatui::style::Style,
}

pub fn resolve_row(
    entry: &crate::filelist::Entry,
    current: bool,
    rules: &[HighlightRule],
    pal: &crate::palette::Palette,
    now: SystemTime,
) -> ResolvedRow {
    let state = match (entry.selected, current) {
        (false, false) => 0,
        (true, false) => 1,
        (false, true) => 2,
        (true, true) => 3,
    };
    let normal_style = if entry.is_up || entry.info.is_dir {
        pal.dir
    } else if entry.info.is_symlink {
        pal.link
    } else if entry.info.attributes.hidden {
        pal.hidden
    } else {
        pal.panel
    };
    let fallback = if state == 0 { normal_style } else {
        [
            pal.panel,
            pal.panel_sel,
            pal.panel_cursor,
            pal.panel_cursor_sel,
        ][state]
    };
    if entry.is_up {
        return ResolvedRow { file_style: fallback, mark: String::new(), mark_style: fallback };
    }
    let result = get_hi_color(
        &FilterFile::from_file_info(&entry.info),
        rules,
        now,
    );
    if !result.matched {
        return ResolvedRow { file_style: fallback, mark: String::new(), mark_style: fallback };
    }
    let styles = [
        normal_style,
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
    let colors = apply_final_color(
        &HighlightColors {
            states: result.states,
            mark: result.mark.clone(),
            inherit_mark: false,
        },
        state,
        palette,
    );
    let style = |color: RuleColor| fallback
        .fg(channel_color(
            color.foreground.unwrap_or(palette[state].0 as u32),
            color.flags & 1 != 0,
        ))
        .bg(channel_color(
            color.background.unwrap_or(palette[state].1 as u32),
            color.flags & 2 != 0,
        ));
    ResolvedRow {
        file_style: apply_style(style(colors.file), colors.file),
        mark_style: apply_style(style(colors.mark), colors.mark),
        mark: result.mark,
    }
}

fn apply_style(mut style: ratatui::style::Style, color: RuleColor) -> ratatui::style::Style {
    use ratatui::style::Modifier;
    for (bit, modifier) in [
        (0x1000_0000_0000_0000, Modifier::BOLD),
        (0x2000_0000_0000_0000, Modifier::ITALIC),
        (0x0200_0000_0000_0000, Modifier::CROSSED_OUT),
        (0x0400_0000_0000_0000, Modifier::DIM),
        (0x0800_0000_0000_0000, Modifier::SLOW_BLINK),
        (0x0010_0000_0000_0000, Modifier::REVERSED),
        (0x0020_0000_0000_0000, Modifier::HIDDEN),
    ] {
        if color.flags & bit != 0 { style = style.add_modifier(modifier); }
        else { style = style.remove_modifier(modifier); }
    }
    if color.flags & UNDERLINE_STYLE != 0 { style = style.add_modifier(Modifier::UNDERLINED); }
    if let Some(underline) = color.underline {
        style = style.underline_color(channel_color(underline, color.flags & 8 != 0));
    }
    style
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
    fn json_import_keeps_legacy_numeric_foreground() {
        let rule: HighlightRule = serde_json::from_str(r#"{"mask":"*.log","fg":10}"#).unwrap();
        let result = get_hi_color(&file("a.log", 0), &[rule], SystemTime::UNIX_EPOCH);
        assert_eq!(result.states[0].file.foreground, Some(10));
    }

    #[test]
    fn get_hi_color_blends_partial_alpha_and_replaces_noninherited_style() {
        const BOLD: u64 = 0x1000_0000_0000_0000;
        let mut first = HighlightRule { mask: "*.log".into(),
            continue_processing: true, ..HighlightRule::default() };
        first.colors.states[0].file.foreground = Some(2);
        first.colors.states[0].file.flags = BOLD | 1;
        let mut second = HighlightRule { mask: "*.log".into(),
            ..HighlightRule::default() };
        second.colors.states[0].file.foreground = Some(0x8000_00ff);
        second.colors.states[0].file.flags = 0;
        let result = get_hi_color(&file("a.log", 0), &[first, second], SystemTime::UNIX_EPOCH);
        assert_eq!(result.states[0].file.foreground, Some(0xff00_3f80));
        assert_eq!(result.states[0].file.flags & BOLD, 0);
    }

    #[test]
    fn stored_transparent_plain_color_clears_inherited_bold() {
        const BOLD: u64 = 0x1000_0000_0000_0000;
        let mut first = HighlightRule { mask: "*.log".into(),
            continue_processing: true, ..HighlightRule::default() };
        first.colors.states[0].file.flags = BOLD;
        let mut second = HighlightRule { mask: "*.log".into(),
            ..HighlightRule::default() };
        second.colors.states[0].file.defined = true;
        let result = get_hi_color(&file("a.log", 0), &[first, second], SystemTime::UNIX_EPOCH);
        assert_eq!(result.states[0].file.flags & BOLD, 0);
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
