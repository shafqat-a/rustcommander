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
    HighlightRules::new(rules).match_file(file, now, use_attr_highlighting)
}

/// Compile predicates once per panel draw, sharing them across visible rows.
pub struct HighlightRules<'a>(Vec<(&'a HighlightRule, crate::filefilterparams::FileFilterParams)>);

impl<'a> HighlightRules<'a> {
    pub fn new(rules: impl IntoIterator<Item = &'a HighlightRule>) -> Self {
        Self::with_groups(rules, &crate::filemasks::MaskGroups::default())
    }
    pub fn with_groups(rules: impl IntoIterator<Item = &'a HighlightRule>, groups: &crate::filemasks::MaskGroups) -> Self {
        Self(
            rules
                .into_iter()
                .map(|rule| (rule, rule.filter_params_with_groups(groups)))
                .collect(),
        )
    }

    fn match_file(
        &self,
        file: &FilterFile<'_>,
        now: SystemTime,
        use_attr_highlighting: bool,
    ) -> MatchResult {
        let mut result = MatchResult::default();
        for (rule, params) in &self.0 {
            if use_attr_highlighting && rule.mask_used {
                continue;
            }
            if !params.file_in_filter(file, now) {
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
}

const INHERIT_STYLE: u64 = 0x04;
const STYLE_MASK: u64 = 0xfff0_0000_0000_0000;
const UNDERLINE_STYLE: u64 = 0xc040_0000_0000_0000;

fn merge_color(dest: &mut RuleColor, src: RuleColor) {
    if src == RuleColor::default() {
        return;
    }
    merge_channel(
        &mut dest.foreground,
        &mut dest.flags,
        src.foreground,
        src.flags,
        1,
    );
    merge_channel(
        &mut dest.background,
        &mut dest.flags,
        src.background,
        src.flags,
        2,
    );
    if dest.underline.is_none() && src.underline.is_some_and(|v| v > 0xff && (v >> 24) < 255) {
        dest.underline = dest.foreground;
        dest.flags = (dest.flags & !8) | ((dest.flags & 1) << 3);
    }
    merge_channel(
        &mut dest.underline,
        &mut dest.flags,
        src.underline,
        src.flags,
        8,
    );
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

// Values 0..=255 are the original in-memory compact palette indices. Far
// blobs reach this layer with their alpha byte intact (or None if transparent).
fn merge_channel(
    dest: &mut Option<u32>,
    flags: &mut u64,
    src: Option<u32>,
    src_flags: u64,
    bit: u64,
) {
    let Some(top) = src else { return };
    if top <= 0xff || top >> 24 == 255 {
        *dest = Some(top);
        *flags = (*flags & !bit) | (src_flags & bit);
        return;
    }
    let alpha = top >> 24;
    if alpha == 0 {
        return;
    }
    let bottom = dest.map_or(0, |value| rgba(value, *flags & bit != 0));
    let top = rgba(top, src_flags & bit != 0);
    let blend = |shift| {
        (((top >> shift & 255u32) * alpha + (bottom >> shift & 255u32) * (255 - alpha)) / 255u32)
            << shift
    };
    let bottom_alpha = bottom >> 24;
    let out_alpha = bottom_alpha | ((255 - bottom_alpha) * alpha / 255);
    *dest = Some((out_alpha << 24) | blend(0) | blend(8) | blend(16));
    *flags &= !bit;
}

fn rgba(value: u32, indexed: bool) -> u32 {
    if !indexed && value > 0xff {
        return value;
    }
    let index = value as u8;
    let (r, g, b) = match index {
        0..=15 => {
            const VGA: [(u8, u8, u8); 16] = [
                (0, 0, 0),
                (0, 0, 128),
                (0, 128, 0),
                (0, 128, 128),
                (128, 0, 0),
                (128, 0, 128),
                (128, 128, 0),
                (192, 192, 192),
                (128, 128, 128),
                (0, 0, 255),
                (0, 255, 0),
                (0, 255, 255),
                (255, 0, 0),
                (255, 0, 255),
                (255, 255, 0),
                (255, 255, 255),
            ];
            VGA[index as usize]
        }
        16..=231 => {
            let cube = index - 16;
            let level = |v| if v == 0 { 0 } else { 55 + 40 * v };
            (level(cube / 36), level(cube / 6 % 6), level(cube % 6))
        }
        _ => {
            let grey = 8 + 10 * (index - 232);
            (grey, grey, grey)
        }
    };
    let alpha = if value <= 0xff { 255 } else { value >> 24 };
    (alpha << 24) | (u32::from(b) << 16) | (u32::from(g) << 8) | u32::from(r)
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

#[cfg(test)]
fn row_style(
    entry: &crate::filelist::Entry,
    current: bool,
    rules: &[HighlightRule],
    pal: &crate::palette::Palette,
) -> ratatui::style::Style {
    resolve_row(
        entry,
        current,
        &HighlightRules::new(rules),
        pal,
        crate::platform::chrono::now(),
    )
    .file_style
}

pub struct ResolvedRow {
    pub file_style: ratatui::style::Style,
    pub mark: String,
    pub mark_style: ratatui::style::Style,
}

pub fn resolve_row(
    entry: &crate::filelist::Entry,
    current: bool,
    rules: &HighlightRules<'_>,
    pal: &crate::palette::Palette,
    now: SystemTime,
) -> ResolvedRow {
    let state = match (entry.selected, current) {
        (false, false) => 0,
        (true, false) => 1,
        (false, true) => 2,
        (true, true) => 3,
    };
    let styles = [
        pal.panel,
        pal.panel_sel,
        pal.panel_cursor,
        pal.panel_cursor_sel,
    ];
    let fallback = styles[state];
    let result = rules.match_file(&FilterFile::from_file_info(&entry.info), now, false);
    if !result.matched {
        return ResolvedRow {
            file_style: fallback,
            mark: String::new(),
            mark_style: fallback,
        };
    }
    let colors = HighlightColors { states: result.states, mark: result.mark, inherit_mark: false };
    resolve_colors(&colors, state, pal)
}

pub(crate) fn resolve_colors(colors: &HighlightColors, state: usize, pal: &crate::palette::Palette) -> ResolvedRow {
    let styles = [pal.panel, pal.panel_sel, pal.panel_cursor, pal.panel_cursor_sel];
    let fallback = styles[state];
    let colors_mark = if colors.inherit_mark { String::new() } else { colors.mark.clone() };
    let palette = styles.map(|style| {
        (
            crate::palette::color_index(style.fg),
            crate::palette::color_index(style.bg),
        )
    });
    let colors = apply_final_color(
        colors,
        state,
        palette,
    );
    let style = |color: RuleColor| {
        fallback
            .fg(channel_color(
                color.foreground.unwrap_or(palette[state].0 as u32),
                color.flags & 1 != 0,
            ))
            .bg(channel_color(
                color.background.unwrap_or(palette[state].1 as u32),
                color.flags & 2 != 0,
            ))
    };
    ResolvedRow {
        file_style: apply_style(style(colors.file), colors.file),
        mark_style: apply_style(style(colors.mark), colors.mark),
        mark: colors_mark,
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
        if color.flags & bit != 0 {
            style = style.add_modifier(modifier);
        } else {
            style = style.remove_modifier(modifier);
        }
    }
    if color.flags & UNDERLINE_STYLE != 0 {
        style = style.add_modifier(Modifier::UNDERLINED);
    }
    if let Some(underline) = color.underline {
        style = style.underline_color(channel_color(underline, color.flags & 8 != 0));
    }
    style
}

fn channel_color(value: u32, indexed: bool) -> ratatui::style::Color {
    if indexed || value <= 0xff {
        let index = value as u8;
        if index < 16 {
            crate::palette::ansi(index)
        } else {
            ratatui::style::Color::Indexed(index)
        }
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
    fn indexed_cube_and_translucent_foreground_keep_color_and_alpha() {
        use ratatui::style::Color;
        assert_eq!(channel_color(0xff00_00c4, true), Color::Indexed(196));
        assert_eq!(channel_color(0xff00_00ff, false), Color::Rgb(255, 0, 0));
        let mut result = RuleColor::default();
        let overlay = RuleColor {
            foreground: Some(0x8000_00c4),
            flags: 1,
            ..RuleColor::default()
        };
        merge_color(&mut result, overlay);
        assert_eq!(result.foreground, Some(0x8000_0080));
        assert_eq!(result.flags & 1, 0);
    }

    #[test]
    fn get_hi_color_blends_partial_alpha_and_replaces_noninherited_style() {
        const BOLD: u64 = 0x1000_0000_0000_0000;
        let mut first = HighlightRule {
            mask: "*.log".into(),
            continue_processing: true,
            ..HighlightRule::default()
        };
        first.colors.states[0].file.foreground = Some(2);
        first.colors.states[0].file.flags = BOLD | 1;
        let mut second = HighlightRule {
            mask: "*.log".into(),
            ..HighlightRule::default()
        };
        second.colors.states[0].file.foreground = Some(0x8000_00ff);
        second.colors.states[0].file.flags = 0;
        let result = get_hi_color(&file("a.log", 0), &[first, second], SystemTime::UNIX_EPOCH);
        assert_eq!(result.states[0].file.foreground, Some(0xff00_3f80));
        assert_eq!(result.states[0].file.flags & BOLD, 0);
    }

    #[test]
    fn stored_transparent_plain_color_clears_inherited_bold() {
        const BOLD: u64 = 0x1000_0000_0000_0000;
        let mut first = HighlightRule {
            mask: "*.log".into(),
            continue_processing: true,
            ..HighlightRule::default()
        };
        first.colors.states[0].file.flags = BOLD;
        let mut second = HighlightRule {
            mask: "*.log".into(),
            ..HighlightRule::default()
        };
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
        use crate::filelist::{FileList, ListOpt, Place};
        use crate::platform::{env, fs};
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("rc-hilight-directory-{stamp}"));
        fs::create_dir(&dir.join("docs")).unwrap();
        let mut list = FileList::open(Place::Dir(dir.clone()), ListOpt::default(), 3);
        list.position_on("docs");
        list.toggle_select(true);
        let entry = list.current().unwrap();
        fs::remove_tree(&dir).unwrap();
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
        let mut normal = entry.clone();
        normal.selected = false;
        assert_eq!(row_style(&normal, false, &[], &pal), pal.panel);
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
