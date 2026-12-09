//! Far prompt color tokens are parsed before environment and dollar expansion.
use ratatui::{
    style::{Color, Modifier, Style},
    text::Span,
};
use std::path::Path;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

fn color(input: &str) -> Option<Color> {
    let (rgb, digits) = input
        .strip_prefix('T')
        .map_or((false, input), |s| (true, s));
    let value = u32::from_str_radix(digits, 16).ok()?;
    Some(if rgb {
        Color::Rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
    } else if (value as u8) < 16 {
        crate::palette::ansi(value as u8)
    } else {
        Color::Indexed(value as u8)
    })
}

fn token_style(token: &str) -> Option<Style> {
    let mut style = Style::default();
    for (i, part) in token.split(':').enumerate() {
        if i >= 4 {
            return None;
        }
        if part.is_empty() {
            continue;
        }
        style = match i {
            0 => style.fg(color(part)?),
            1 => style.bg(color(part)?),
            3 => style.underline_color(color(part)?),
            _ => {
                let mut recognized = false;
                for flag in part.split_whitespace() {
                    let modifier = match flag {
                        "bold" => Modifier::BOLD,
                        "italic" => Modifier::ITALIC,
                        "strikeout" => Modifier::CROSSED_OUT,
                        "faint" => Modifier::DIM,
                        "blink" => Modifier::SLOW_BLINK,
                        "inverse" => Modifier::REVERSED,
                        "invisible" => Modifier::HIDDEN,
                        "underline" | "underline_double" | "underline_curly" | "underline_dot"
                        | "underline_dash" => Modifier::UNDERLINED,
                        "overline" => Modifier::empty(),
                        _ => continue,
                    };
                    recognized = true;
                    style = style.add_modifier(modifier);
                }
                if !recognized {
                    return None;
                }
                style
            }
        }
    }
    Some(style)
}

pub(crate) fn segments(
    path: &Path,
    format: &str,
    stack_depth: usize,
) -> (Vec<Span<'static>>, usize) {
    let mut width = 50;
    let mut spans = Vec::new();
    let mut style = Style::default();
    let mut start = 0;
    let mut cursor = 0;
    while let Some(offset) = format[cursor..].find('(') {
        let begin = cursor + offset;
        let Some(end) = format[begin + 1..]
            .find(')')
            .map(|offset| begin + 1 + offset)
        else {
            break;
        };
        if let Some(next_style) = token_style(&format[begin + 1..end]) {
            crate::platform::path::expand_segment(
                path,
                &format[start..begin],
                stack_depth,
                &mut width,
                &mut spans,
                style,
            );
            start = end + 1;
            cursor = start;
            style = next_style;
        } else {
            cursor = begin + 1;
        }
    }
    crate::platform::path::expand_segment(
        path,
        &format[start..],
        stack_depth,
        &mut width,
        &mut spans,
        style,
    );
    (spans, width)
}

pub(crate) fn clip(spans: &mut Vec<Span<'static>>, limit: usize) -> usize {
    let size: usize = spans.iter().map(|span| span.width()).sum();
    let mut skip = size.saturating_sub(limit);
    if skip > 0 {
        spans.retain_mut(|span| {
            if skip == 0 {
                return true;
            }
            let width = span.width();
            if width <= skip {
                skip -= width;
                return false;
            }
            let mut glyphs = span.content.graphemes(true);
            let mut padding = 0;
            while skip > 0 {
                let Some(glyph) = glyphs.next() else { break };
                padding = glyph.width().saturating_sub(skip);
                skip = skip.saturating_sub(glyph.width());
            }
            span.content = format!("{}{}", " ".repeat(padding), glyphs.as_str()).into();
            true
        });
    }
    size.min(limit)
}
