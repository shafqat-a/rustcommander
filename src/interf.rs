//! Drawing primitives shared by every Far-style screen: boxes, hotkeys, clipped text.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub fn fill(buf: &mut Buffer, area: Rect, style: Style) {
    for y in area.y..area.y.saturating_add(area.height) {
        for x in area.x..area.x.saturating_add(area.width) {
            if let Some(cell) = buf.cell_mut((x, y)) {
                cell.set_symbol(" ").set_style(style);
            }
        }
    }
}

pub fn put(buf: &mut Buffer, x: u16, y: u16, text: &str, style: Style) {
    buf.set_string(x, y, text, style);
}

pub fn put_clip(buf: &mut Buffer, x: u16, y: u16, width: u16, text: &str, style: Style) {
    if width == 0 {
        return;
    }
    buf.set_stringn(x, y, text, width as usize, style);
}

pub fn pad_fit(text: &str, width: usize, align_right: bool) -> String {
    let w = UnicodeWidthStr::width(text);
    if w == width {
        return text.to_string();
    }
    if w > width {
        return truncate(text, width);
    }
    let gap = " ".repeat(width - w);
    if align_right {
        format!("{gap}{text}")
    } else {
        format!("{text}{gap}")
    }
}

pub fn truncate(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if UnicodeWidthStr::width(text) <= width {
        return text.to_string();
    }
    let mut out = String::new();
    let mut used = 0;
    for ch in text.chars() {
        let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + cw > width {
            break;
        }
        out.push(ch);
        used += cw;
    }
    out
}

pub fn box_double(buf: &mut Buffer, area: Rect, style: Style) {
    box_chars(buf, area, style, "╔", "╗", "╚", "╝", "═", "║");
}

pub fn box_single(buf: &mut Buffer, area: Rect, style: Style) {
    box_chars(buf, area, style, "┌", "┐", "└", "┘", "─", "│");
}

fn box_chars(
    buf: &mut Buffer,
    area: Rect,
    style: Style,
    tl: &str,
    tr: &str,
    bl: &str,
    br: &str,
    h: &str,
    v: &str,
) {
    if area.width < 2 || area.height < 2 {
        return;
    }
    let x2 = area.x + area.width - 1;
    let y2 = area.y + area.height - 1;
    put(buf, area.x, area.y, tl, style);
    put(buf, x2, area.y, tr, style);
    put(buf, area.x, y2, bl, style);
    put(buf, x2, y2, br, style);
    for x in area.x + 1..x2 {
        put(buf, x, area.y, h, style);
        put(buf, x, y2, h, style);
    }
    for y in area.y + 1..y2 {
        put(buf, area.x, y, v, style);
        put(buf, x2, y, v, style);
    }
}

pub fn hline_single(buf: &mut Buffer, x: u16, y: u16, width: u16, style: Style) {
    for i in 0..width {
        put(buf, x + i, y, "─", style);
    }
}

pub fn title_on_top(buf: &mut Buffer, area: Rect, title: &str, style: Style) {
    if area.width < 4 || title.is_empty() {
        return;
    }
    let text = format!(" {title} ");
    let tw = UnicodeWidthStr::width(text.as_str());
    if tw + 2 >= area.width as usize {
        put_clip(
            buf,
            area.x + 1,
            area.y,
            area.width.saturating_sub(2),
            &text,
            style,
        );
        return;
    }
    put(buf, area.x + 2, area.y, &text, style);
}

/// Draw `label`, treating `&` as the hotkey marker (Far / Windows dialog convention).
pub fn put_hotkey(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    width: u16,
    label: &str,
    style: Style,
    hot: Style,
) -> u16 {
    let mut col = x;
    let end = x.saturating_add(width);
    let mut chars = label.chars().peekable();
    while let Some(ch) = chars.next() {
        if col >= end {
            break;
        }
        if ch == '&' {
            if chars.peek() == Some(&'&') {
                chars.next();
                put(buf, col, y, "&", style);
                col += 1;
            } else if let Some(h) = chars.next() {
                put(buf, col, y, &h.to_string(), hot);
                col += UnicodeWidthChar::width(h).unwrap_or(1) as u16;
            }
        } else {
            put(buf, col, y, &ch.to_string(), style);
            col += UnicodeWidthChar::width(ch).unwrap_or(1) as u16;
        }
    }
    col
}

pub fn hotkey_char(label: &str) -> Option<char> {
    let mut chars = label.chars();
    while let Some(ch) = chars.next() {
        if ch == '&' {
            if let Some(h) = chars.next() {
                if h != '&' {
                    return Some(h.to_ascii_lowercase());
                }
            }
        }
    }
    None
}

pub fn strip_hotkey(label: &str) -> String {
    let mut out = String::new();
    let mut chars = label.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '&' {
            if chars.peek() == Some(&'&') {
                chars.next();
                out.push('&');
            }
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn center(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    Rect {
        x,
        y,
        width,
        height,
    }
}

pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(' ');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

/// Far's floating binary size for panel totals, or the exact grouped byte count.
pub fn panel_size(bytes: u64, show_bytes: bool) -> String {
    if show_bytes {
        return thousands(bytes);
    }
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    const UNITS: &[u8] = b"BKMGTPE";
    let unit = bytes.ilog2() / 10;
    let divisor = 1u128 << (unit * 10);
    let integral = u128::from(bytes) / divisor;
    let mut digits: u32 = if integral < 10 {
        2
    } else if integral < 100 {
        1
    } else {
        0
    };
    loop {
        let scale = 10u128.pow(digits);
        let rounded = (u128::from(bytes) * scale + divisor / 2) / divisor;
        let whole = rounded / scale;
        if digits > 0 && ((whole >= 10 && digits == 2) || whole >= 100) {
            digits -= 1;
            continue;
        }
        let suffix = UNITS[unit as usize] as char;
        return if digits == 0 {
            format!("{whole} {suffix}")
        } else {
            format!(
                "{whole}.{:0width$} {suffix}",
                rounded % scale,
                width = digits as usize
            )
        };
    }
}

pub fn fit_size(n: u64, width: usize) -> String {
    let full = thousands(n);
    if UnicodeWidthStr::width(full.as_str()) <= width {
        return pad_fit(&full, width, true);
    }
    let (text, _) = human(n);
    pad_fit(&text, width, true)
}

fn human(n: u64) -> (String, &'static str) {
    const UNITS: [&str; 5] = ["", "K", "M", "G", "T"];
    let mut v = n as f64;
    let mut u = 0;
    while v >= 1000.0 && u + 1 < UNITS.len() {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        (n.to_string(), "")
    } else {
        (format!("{v:.1}{}", UNITS[u]), UNITS[u])
    }
}

#[cfg(test)]
mod panel_size_tests {
    use super::panel_size;

    #[test]
    fn panel_size_uses_three_significant_digits_and_binary_units() {
        for (bytes, display) in [
            (0, "0 B"),
            (1023, "1023 B"),
            (1024, "1.00 K"),
            (10 * 1024 - 1, "10.0 K"),
            (100 * 1024 - 1, "100 K"),
            (1024 * 1024 - 1, "1024 K"),
            (u64::MAX, "16.0 E"),
        ] {
            assert_eq!(panel_size(bytes, false), display);
        }
        assert_eq!(panel_size(1234567, true), "1 234 567");
    }
}
