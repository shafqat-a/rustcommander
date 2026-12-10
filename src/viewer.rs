//! Internal viewer. Far keys: F2 wrap, F4 hex, F7 search, Alt+F8 goto, +/- next file, F3/F10/Esc quit.

mod regex;

use std::path::{Path, PathBuf};

use crate::keys::{BaseKey, Key};
use crate::platform::fs;

/// Far's default `ZeroChar` (`·`) when `Visible0x00` is set. A clear flag draws a space.
const PREVIEW_PAGE: u64 = 2 * 1024 * 1024;
const VISIBLE_NUL: char = '\u{00B7}';

#[derive(Clone, Debug)]
pub struct Viewer {
    pub(crate) native_id: isize,
    snapshot: Option<std::sync::Arc<[u8]>>,
    snapshot_offset: u64,
    line_starts: Vec<usize>,
    wrap_start: usize,
    width: usize,
    dump: bool,
    mode_touched: bool,
    pub word_wrap: bool,
    last_match: Option<(String, u64)>,
    pub(crate) names: Vec<PathBuf>,
    pub path: PathBuf,
    #[cfg(target_os="linux")]
    pub(crate) plugin_document: Option<std::rc::Rc<crate::platform::native_panel::transfer::Document>>,
    pub(crate) temporary_source: bool,
    pub(crate) bookmarks: crate::poscache::Bookmarks,
    pub size: u64,
    pub lines: Vec<String>,
    pub truncated: bool,
    pub top: usize,
    pub left: usize,
    pub wrap: bool,
    pub tab_size: i64,
    pub visible_0x00: bool,
    pub hex: bool,
    pub hex_offset: u64,
    pub search: String,
    pub search_hex: bool,
    pub search_regex: bool,
    pub goto_hex: Option<bool>,
    pub search_case: bool,
    pub encoding: Encoding,
    pub status: String,
}

pub use crate::encoding::Encoding;

#[derive(Clone, Debug)]
pub enum ViewerOut {
    Stay,
    Close,
    Edit,
    Help,
    Message(String),
}

impl Viewer {
    /// `wrap` is the live viewer wrap flag. `tab_size` and `visible_0x00` come from viewer settings.
    /// File size does not select hex mode and does not refuse the text.
    pub fn open(
        path: &Path,
        wrap: bool,
        tab_size: i64,
        visible_0x00: bool,
    ) -> Result<Self, String> {
        let (bytes, size) = fs::read_preview(path, 0, PREVIEW_PAGE).map_err(|e| e.to_string())?;
        let mut v = Self::new(path, size, wrap, tab_size, visible_0x00);
        v.cache_window(0, bytes);
        v.load_text()?;
        Ok(v)
    }

    pub(crate) fn preview(
        path: &Path,
        wrap: bool,
        tab_size: i64,
        visible: bool,
    ) -> Result<Self, String> {
        let (bytes, size) = fs::read_preview(path, 0, PREVIEW_PAGE).map_err(|e| e.to_string())?;
        let mut v = Self::new(path, size, wrap, tab_size, visible);
        v.hex = bytes.iter().take(4096).any(|&b| b == 0);
        v.cache_window(0, bytes);
        v.load_text()?;
        Ok(v)
    }

    fn new(path: &Path, size: u64, wrap: bool, tab_size: i64, visible_0x00: bool) -> Self {
        Self {
            native_id: crate::manager::new_window_id(),
            line_starts: Vec::new(),
            wrap_start: 0,
            width: 80,
            dump: false,
            mode_touched: false,
            word_wrap: false,
            last_match: None,
            names: Vec::new(),
            snapshot: None,
            snapshot_offset: 0,
            path: path.to_path_buf(),
            #[cfg(target_os="linux")]
            plugin_document: None,
            temporary_source: false,
            bookmarks: Default::default(),
            size,
            lines: Vec::new(),
            truncated: false,
            top: 0,
            left: 0,
            wrap,
            tab_size,
            visible_0x00,
            hex: false,
            hex_offset: 0,
            search: String::new(),
            search_hex: false,
            search_regex: false,
            goto_hex: None,
            search_case: false,
            encoding: Encoding::Utf8,
            status: String::new(),
        }
    }

    pub fn load_text(&mut self) -> Result<(), String> {
        let bytes = self.snapshot.as_deref().unwrap_or_default();
        let skip = if self.snapshot_offset == 0 && bytes.starts_with(self.encoding.signature()) {
            self.encoding.signature().len()
        } else {
            0
        };
        let text = self.encoding.decode_lossy(&bytes[skip..]);
        self.line_starts.clear();
        self.line_starts.push(0);
        match self.encoding {
            Encoding::Utf16Le | Encoding::Utf16Be => {
                let lf = if self.encoding == Encoding::Utf16Le {
                    [10, 0]
                } else {
                    [0, 10]
                };
                self.line_starts.extend(
                    bytes
                        .chunks_exact(2)
                        .enumerate()
                        .filter_map(|(i, b)| (b == lf).then_some((i + 1) * 2)),
                );
            }
            _ => self.line_starts.extend(
                bytes
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &b)| (b == 10).then_some(i + 1)),
            ),
        }
        let tab_size = self.tab_size;
        let visible_0x00 = self.visible_0x00;
        self.lines = text
            .split('\n')
            .map(|l| expand_line(l.trim_end_matches('\r'), tab_size, visible_0x00))
            .collect();
        if self.snapshot.is_some() && self.preview_end() < self.size && text.ends_with('\n') {
            self.lines.pop();
            self.line_starts.pop();
        }
        if self.lines.is_empty() {
            self.lines.push(String::new());
        }
        Ok(())
    }

    fn cache_window(&mut self, offset: u64, mut bytes: Vec<u8>) {
        if self.display_mode() == 0 && offset + (bytes.len() as u64) < self.size {
            let end = match self.encoding {
                Encoding::Utf16Le | Encoding::Utf16Be => {
                    let lf = if self.encoding == Encoding::Utf16Le {
                        [10, 0]
                    } else {
                        [0, 10]
                    };
                    bytes
                        .chunks_exact(2)
                        .rposition(|b| b == lf)
                        .map(|i| (i + 1) * 2)
                }
                _ => bytes.iter().rposition(|&b| b == 10).map(|i| i + 1),
            };
            if let Some(end) = end.filter(|&end| end >= bytes.len() / 2) {
                bytes.truncate(end);
            }
        }
        self.snapshot_offset = offset;
        self.snapshot = Some(bytes.into());
    }

    fn preview_end(&self) -> u64 {
        self.snapshot_offset + self.snapshot.as_ref().map_or(0, |b| b.len()) as u64
    }

    fn preview_window(&mut self, offset: u64, length: u64) -> Result<(), String> {
        let (bytes, size) =
            fs::read_preview(&self.path, offset, length).map_err(|e| e.to_string())?;
        self.size = size;
        self.cache_window(offset.min(size), bytes);
        self.load_text()
    }

    /// Scroll across the cached page boundary without loading the entire file.
    fn page_preview(&mut self, key: Key, rows: usize) -> Result<bool, String> {
        let Some(bytes) = self.snapshot.as_ref() else {
            return Ok(false);
        };
        if key.ctrl || key.shift || key.alt {
            return Ok(false);
        }
        let start = self.snapshot_offset;
        let end = start + bytes.len() as u64;
        use BaseKey::*;
        if self.display_mode() != 0 {
            let stride = if self.hex {
                16
            } else {
                self.width.max(1) as u64
            };
            let mut offset = self.hex_offset;
            match key.base {
                End => {
                    offset = (self.size.saturating_sub(1) / stride).saturating_sub(rows as u64 - 1)
                        * stride
                }
                Home => offset = 0,
                Up => offset = offset.saturating_sub(stride),
                Down => offset = offset.saturating_add(stride),
                PageUp => offset = offset.saturating_sub(rows as u64 * stride),
                PageDown => offset = offset.saturating_add(rows as u64 * stride),
                _ => return Ok(false),
            }
            offset = offset.min(self.size.saturating_sub(1)) / stride * stride;
            if offset < start || offset.saturating_add(rows as u64 * stride).min(self.size) > end {
                self.preview_window(offset, PREVIEW_PAGE)?;
            }
            self.hex_offset = offset;
            return Ok(true);
        }
        match key.base {
            End if end < self.size => {
                self.preview_window(
                    self.size.saturating_sub(PREVIEW_PAGE) & !1,
                    PREVIEW_PAGE + 1,
                )?;
            }
            Home if start > 0 => self.preview_window(0, PREVIEW_PAGE)?,
            Down | PageDown if self.top + rows * 2 >= self.lines.len() && end < self.size => {
                let pos = self.line_start();
                let wrap = self.wrap_start;
                if pos > start {
                    self.preview_window(pos, PREVIEW_PAGE)?;
                    self.top = 0;
                    self.wrap_start = wrap;
                } else if !self.wrap
                    || self.wrap_start + rows * self.width >= self.lines[self.top].len()
                {
                    self.preview_window(end, PREVIEW_PAGE)?;
                    self.top = 0;
                    self.wrap_start = 0;
                    return Ok(true);
                }
            }
            Up | PageUp if self.top < rows && start > 0 => {
                let pos = self.byte_position();
                let previous = start.saturating_sub(PREVIEW_PAGE / 2) & !1;
                self.preview_window(previous, PREVIEW_PAGE)?;
                self.seek_byte(pos);
            }
            _ => {}
        }
        Ok(false)
    }

    pub fn on_key(&mut self, key: Key, rows: usize) -> ViewerOut {
        let rows = rows.max(1);
        match self.page_preview(key, rows) {
            Ok(true) => return ViewerOut::Stay,
            Err(e) => return ViewerOut::Message(e),
            Ok(false) => {}
        }
        match (key.ctrl, key.alt, key.shift, key.base) {
            (false, false, false, BaseKey::Esc)
            | (false, false, false, BaseKey::F(3))
            | (false, false, false, BaseKey::F(10)) => ViewerOut::Close,
            (false, false, false, BaseKey::F(1)) => ViewerOut::Help,
            (false, false, false, BaseKey::F(2)) => {
                self.mode_touched = true;
                if self.display_mode() == 0 {
                    self.wrap = !self.wrap;
                    self.wrap_start = 0;
                    self.left = 0;
                } else {
                    self.set_display_mode(if self.dump { 0 } else { 2 });
                }
                ViewerOut::Stay
            }
            (false, false, false, BaseKey::F(4)) => {
                self.set_display_mode(if self.hex {
                    if self.dump {
                        2
                    } else {
                        0
                    }
                } else {
                    1
                });
                ViewerOut::Stay
            }
            (false, false, true, BaseKey::F(2)) => {
                self.mode_touched = true;
                self.word_wrap = !self.word_wrap;
                self.wrap = true;
                self.left = 0;
                self.wrap_start = 0;
                ViewerOut::Stay
            }
            (false, false, false, BaseKey::F(6)) => ViewerOut::Edit,
            (false, false, false, BaseKey::F(8)) => {
                if let Err(err) = self.set_encoding(self.encoding.toggle()) {
                    return ViewerOut::Message(err);
                }
                ViewerOut::Stay
            }
            (false, false, false, BaseKey::Up) => {
                self.scroll(-1, rows);
                ViewerOut::Stay
            }
            (false, false, false, BaseKey::Down) => {
                self.scroll(1, rows);
                ViewerOut::Stay
            }
            (false, false, false, BaseKey::PageUp) => {
                self.scroll(-(rows as isize), rows);
                ViewerOut::Stay
            }
            (false, false, false, BaseKey::PageDown) => {
                self.scroll(rows as isize, rows);
                ViewerOut::Stay
            }
            (false, false, false, BaseKey::Home) => {
                self.top = 0;
                self.wrap_start = 0;
                self.hex_offset = 0;
                ViewerOut::Stay
            }
            (false, false, false, BaseKey::End) => {
                if self.hex {
                    self.hex_offset = self.size.saturating_sub((rows as u64) * 16);
                } else if self.wrap {
                    self.top = self.lines.len().saturating_sub(1);
                    self.wrap_start = self.last_segment(self.top);
                    self.scroll(1 - rows as isize, rows);
                } else {
                    self.top = self.lines.len().saturating_sub(rows);
                }
                ViewerOut::Stay
            }
            (false, false, false, BaseKey::Left) => {
                self.left = self.left.saturating_sub(4);
                ViewerOut::Stay
            }
            (false, false, false, BaseKey::Right) => {
                self.left += 4;
                ViewerOut::Stay
            }
            _ => ViewerOut::Stay,
        }
    }

    pub fn scroll(&mut self, delta: isize, rows: usize) {
        if self.wrap {
            for _ in 0..delta.unsigned_abs() {
                if delta > 0 {
                    let line = &self.lines[self.top];
                    let next = self.wrap_start
                        + segment_len(&line[self.wrap_start..], self.width, self.word_wrap);
                    if next < line.len() {
                        self.wrap_start = next;
                    } else if self.top + 1 < self.lines.len() {
                        self.top += 1;
                        self.wrap_start = 0;
                    } else {
                        break;
                    }
                } else if self.wrap_start > 0 {
                    let limit = self.wrap_start;
                    self.wrap_start = 0;
                    while self.wrap_start < limit {
                        let step = segment_len(
                            &self.lines[self.top][self.wrap_start..],
                            self.width,
                            self.word_wrap,
                        );
                        if self.wrap_start + step >= limit {
                            break;
                        }
                        self.wrap_start += step;
                    }
                } else if self.top > 0 {
                    self.top -= 1;
                    self.wrap_start = self.last_segment(self.top);
                } else {
                    break;
                }
            }
        } else {
            let max = self.lines.len().saturating_sub(rows);
            self.top =
                self.top
                    .saturating_add_signed(delta)
                    .min(if delta < 0 { self.top } else { max });
        }
    }

    fn last_segment(&self, index: usize) -> usize {
        let line = &self.lines[index];
        let mut start = 0;
        while start < line.len() {
            let next = start + segment_len(&line[start..], self.width, self.word_wrap);
            if next >= line.len() {
                break;
            }
            start = next;
        }
        start
    }

    pub fn detect_dump(&mut self) {
        let sample = self.snapshot.as_deref().unwrap_or_default();
        let sample = &sample[..sample.len().min(2048)];
        let binary = match self.encoding {
            Encoding::Utf16Le | Encoding::Utf16Be => {
                sample.chunks_exact(2).any(|pair| pair == [0, 0])
            }
            _ => sample.contains(&0),
        };
        if binary {
            self.dump = true;
        }
    }

    pub fn prefers_dump(&self) -> bool {
        self.dump
    }

    pub fn search_next(&mut self) -> bool {
        self.search_direction(false)
    }

    pub fn start_search(&mut self, reverse: bool) -> bool {
        self.last_match = None;
        self.search_direction(reverse)
    }

    pub fn search_direction(&mut self, reverse: bool) -> bool {
        if self.search.is_empty() {
            return false;
        }
        if self.search_regex && self.search_hex {
            self.status = "Select text regex or hexadecimal bytes".into();
            return false;
        }
        let regex = if self.search_regex {
            match crate::search_regex::compile(&self.search, self.search_case) {
                Ok(re) => Some(re),
                Err(e) => { self.status = e; return false; }
            }
        } else { None };
        let needle = if self.search_regex { Vec::new() } else if self.search_hex {
            let digits = self.search.split_whitespace().collect::<String>();
            if digits.is_empty()
                || digits.len() % 2 != 0
                || !digits.bytes().all(|b| b.is_ascii_hexdigit())
            {
                self.status = "Enter hexadecimal byte pairs".into();
                return false;
            }
            (0..digits.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&digits[i..i + 2], 16).unwrap())
                .collect()
        } else {
            match self.encoding.encode(&self.search) {
                Ok(needle) => needle,
                Err(e) => {
                    self.status = e;
                    return false;
                }
            }
        };
        let previous = self
            .last_match
            .as_ref()
            .filter(|(text, _)| text == &self.search)
            .map(|(_, pos)| *pos);
        let end = self.size.saturating_add(u64::from(regex.is_some()));
        let pivot = previous
            .map_or(
                self.byte_position(),
                |pos| if reverse { pos } else { pos + 1 },
            )
            .min(end);
        let ranges = if reverse {
            [(0, pivot), (pivot, end)]
        } else {
            [(pivot, end), (0, pivot)]
        };
        for (lo, hi) in ranges {
            let found = if let Some(re) = &regex { self.find_regex(re, lo, hi, reverse) }
                else { self.find_bytes(&needle, lo, hi, reverse) };
            match found {
                Ok(Some(hit)) => {
                    self.seek_byte(hit);
                    if self.display_mode() == 0 {
                        let line_start = self.line_start();
                        let raw = self.snapshot.as_deref().unwrap_or_default();
                        let from = (line_start - self.snapshot_offset) as usize;
                        let to = (hit - self.snapshot_offset) as usize;
                        if let Some(prefix) = raw.get(from..to) {
                            let prefix = expand_line(
                                &self.encoding.decode_lossy(prefix),
                                self.tab_size,
                                self.visible_0x00,
                            );
                            if self.wrap {
                                let line = &self.lines[self.top];
                                let mut start = 0;
                                while start < line.len() {
                                    let next = start
                                        + segment_len(&line[start..], self.width, self.word_wrap);
                                    if next > prefix.len() {
                                        break;
                                    }
                                    start = next;
                                }
                                self.wrap_start = start;
                            } else {
                                self.left = if prefix.chars().count() >= self.width {
                                    prefix.chars().count()
                                } else {
                                    0
                                };
                            }
                        }
                    }
                    self.last_match = Some((self.search.clone(), hit));
                    self.status = format!("Match at {hit}");
                    return true;
                }
                Ok(None) => {}
                Err(e) => {
                    self.status = e;
                    return false;
                }
            }
        }
        self.status = "Text not found".into();
        false
    }

    fn find_bytes(
        &self,
        needle: &[u8],
        lo: u64,
        hi: u64,
        reverse: bool,
    ) -> Result<Option<u64>, String> {
        if needle.is_empty() {
            return Ok(None);
        }
        const CHUNK: u64 = 64 * 1024;
        let unicode_needle = (!self.search_case && !self.search_hex && !self.search.is_ascii())
            .then(|| self.search.chars().collect::<Vec<_>>());
        let mut cursor = if reverse { hi } else { lo };
        while if reverse { cursor > lo } else { cursor < hi } {
            let (start, end) = if reverse {
                (cursor.saturating_sub(CHUNK).max(lo), cursor)
            } else {
                (cursor, (cursor + CHUNK).min(hi))
            };
            if let Some(chars) = &unicode_needle {
                // Include a complete final match even when the search chunk splits a code point.
                let read_start = if matches!(self.encoding, Encoding::Utf16Le | Encoding::Utf16Be) {
                    start & !1
                } else {
                    start
                };
                let extra = chars.len() as u64 * 4;
                let (data, _) = fs::read_preview(&self.path, read_start, end - read_start + extra)
                    .map_err(|e| e.to_string())?;
                let decoded: Vec<_> = encoded_chars(self.encoding, &data).collect();
                let mut hits = decoded.windows(chars.len()).filter_map(|window| {
                    let pos = read_start + window[0].0 as u64;
                    (pos >= start
                        && pos < end
                        && window
                            .iter()
                            .zip(chars)
                            .all(|((_, a), b)| a.to_lowercase().eq(b.to_lowercase())))
                    .then_some(pos)
                });
                if let Some(hit) = if reverse {
                    hits.next_back()
                } else {
                    hits.next()
                } {
                    return Ok(Some(hit));
                }
                cursor = if reverse { start } else { end };
                continue;
            }
            let length = (end - start).saturating_add(needle.len() as u64 - 1);
            let (data, _) =
                fs::read_preview(&self.path, start, length).map_err(|e| e.to_string())?;
            let mut matches = data
                .windows(needle.len())
                .take((end - start) as usize)
                .enumerate()
                .filter(|(i, window)| {
                    let aligned = self.search_hex
                        || !matches!(self.encoding, Encoding::Utf16Le | Encoding::Utf16Be)
                        || (start + *i as u64) % 2 == 0;
                    aligned
                        && if self.search_case || self.search_hex {
                            *window == needle
                        } else {
                            window.eq_ignore_ascii_case(needle)
                        }
                });
            let hit = if reverse {
                matches.next_back()
            } else {
                matches.next()
            };
            if let Some((i, _)) = hit {
                return Ok(Some(start + i as u64));
            }
            cursor = if reverse { start } else { end };
        }
        Ok(None)
    }

    pub fn goto_position(&mut self, input: &str) -> Result<(), String> {
        let input = input.trim_end();
        let (row, col) = input
            .split_once([' ', '.', ',', ';', ':'])
            .map_or((input, ""), |(r, c)| (r, c.trim()));
        let base_hex = self.goto_hex.unwrap_or(self.hex);
        let row = parse_coordinate(row, base_hex, self.byte_position(), self.size)?;
        let col = parse_coordinate(col, base_hex, self.left as u64, 0)?;
        if let Some(pos) = row {
            self.seek_byte(pos);
        }
        if self.display_mode() == 0 && !self.wrap {
            if let Some(col) = col {
                self.left = usize::try_from(col).unwrap_or(usize::MAX);
            }
        }
        Ok(())
    }

    pub fn goto_line(&mut self, line: usize) {
        self.hex = false;
        let mut target = line.saturating_sub(1);
        if self.snapshot.is_some() {
            if self.snapshot_offset > 0 {
                if let Err(error) = self.preview_window(0, PREVIEW_PAGE) {
                    self.status = error;
                    return;
                }
            }
            while target >= self.lines.len() && self.preview_end() < self.size {
                target -= self.lines.len();
                let next = self.preview_end();
                if let Err(error) = self.preview_window(next, PREVIEW_PAGE) {
                    self.status = error;
                    break;
                }
                if self.preview_end() <= next {
                    break;
                }
            }
        }
        self.top = target.min(self.lines.len().saturating_sub(1));
        self.wrap_start = 0;
    }

    pub fn hex_lines(&self, rows: usize) -> Vec<String> {
        let mut out = Vec::new();
        let mut off = self.hex_offset;
        for _ in 0..rows {
            if off >= self.size && self.size > 0 && off > 0 {
                break;
            }
            let owned;
            let chunk = if let Some(source) = &self.snapshot {
                let start = off
                    .checked_sub(self.snapshot_offset)
                    .and_then(|v| usize::try_from(v).ok())
                    .unwrap_or(source.len())
                    .min(source.len());
                &source[start..source.len().min(start.saturating_add(16))]
            } else {
                owned = fs::read_bytes_at(&self.path, off, 16).unwrap_or_default();
                &owned
            };
            if chunk.is_empty() && off > 0 {
                break;
            }
            let hex: String = chunk
                .iter()
                .map(|b| format!("{b:02X}"))
                .collect::<Vec<_>>()
                .join(" ");
            let ascii: String = chunk
                .iter()
                .map(|b| {
                    if b.is_ascii_graphic() || *b == b' ' {
                        *b as char
                    } else {
                        '.'
                    }
                })
                .collect();
            out.push(format!("{off:08X}  {hex:<47}  {ascii}"));
            if chunk.is_empty() {
                break;
            }
            off += chunk.len() as u64;
        }
        out
    }

    pub fn saved_mode_flags(&self) -> i64 {
        if !self.mode_touched {
            return 0;
        }
        0x10 | self.display_mode()
            | if self.wrap { 0x20 } else { 0 }
            | if self.word_wrap { 0x40 } else { 0 }
    }

    pub fn restore_mode_flags(&mut self, flags: i64, save_mode: bool, save_wrap: bool) {
        if flags & 0x10 == 0 {
            return;
        }
        if save_mode {
            self.set_display_mode(flags & 0xf);
        }
        if save_wrap {
            self.wrap = flags & 0x20 != 0;
            self.word_wrap = flags & 0x40 != 0;
        }
        self.mode_touched = save_mode || save_wrap;
    }

    pub fn set_encoding(&mut self, encoding: Encoding) -> Result<(), String> {
        let pos = self.byte_position();
        if self.encoding == encoding {
            return Ok(());
        }
        self.encoding = encoding;
        self.preview_window(self.snapshot_offset & !1, PREVIEW_PAGE)?;
        self.seek_byte(pos);
        Ok(())
    }

    pub fn configure_encoding(&mut self, detect: bool, fallback: Encoding) -> Result<(), String> {
        let bytes = self.snapshot.as_deref().unwrap_or_default();
        let encoding = if detect {
            Encoding::detect(bytes, fallback).0
        } else {
            Encoding::signed(bytes).unwrap_or(fallback)
        };
        self.set_encoding(encoding)
    }

    pub fn display_mode(&self) -> i64 {
        if self.hex {
            1
        } else if self.dump {
            2
        } else {
            0
        }
    }

    pub fn set_display_mode(&mut self, mode: i64) {
        if !(0..=2).contains(&mode) {
            return;
        }
        self.mode_touched = true;
        let pos = self.byte_position();
        self.hex = mode == 1;
        if !self.hex {
            self.dump = mode == 2;
        }
        self.seek_byte(pos);
    }

    fn line_start(&self) -> u64 {
        self.snapshot_offset + self.line_starts.get(self.top).copied().unwrap_or(0) as u64
    }

    pub fn byte_position(&self) -> u64 {
        if self.display_mode() != 0 {
            return self.hex_offset;
        }
        let start = self.line_start();
        if !self.wrap || self.wrap_start == 0 {
            return start;
        }
        let snapshot = self.snapshot.as_deref().unwrap_or_default();
        let index = (start - self.snapshot_offset) as usize;
        let slice = &snapshot[index..];
        let skip = if start == 0 && slice.starts_with(self.encoding.signature()) {
            self.encoding.signature().len()
        } else {
            0
        };
        let mut shown = 0;
        let mut column = 0;
        for (offset, ch) in encoded_chars(self.encoding, &slice[skip..]) {
            if shown >= self.wrap_start || ch == '\n' {
                return start + (skip + offset) as u64;
            }
            let tabs = self.tab_size.max(1) as usize;
            if ch == '\t' {
                let pad = tabs - column % tabs;
                shown += pad;
                column += pad;
            } else {
                shown += if ch == '\0' && self.visible_0x00 {
                    VISIBLE_NUL.len_utf8()
                } else {
                    ch.len_utf8()
                };
                column += 1;
            }
        }
        self.preview_end()
    }
    pub fn seek_byte(&mut self, pos: u64) {
        let pos = pos.min(self.size);
        if pos < self.snapshot_offset
            || pos.saturating_add(65536) >= self.preview_end() && self.preview_end() < self.size
        {
            let start = pos.saturating_sub(PREVIEW_PAGE / 4) & !15;
            if let Err(e) = self.preview_window(start, PREVIEW_PAGE) {
                self.status = e;
                return;
            }
        }
        self.hex_offset = pos;
        let index = (pos - self.snapshot_offset) as usize;
        self.top = self
            .line_starts
            .partition_point(|&offset| offset <= index)
            .saturating_sub(1)
            .min(self.lines.len().saturating_sub(1));
        self.wrap_start = 0;
        if self.wrap && self.display_mode() == 0 {
            let begin = (self.line_start() - self.snapshot_offset) as usize;
            let raw = self.snapshot.as_deref().unwrap_or_default();
            let prefix = self
                .encoding
                .decode_lossy(raw.get(begin..index).unwrap_or_default());
            let prefix = expand_line(
                prefix.trim_start_matches('\u{feff}'),
                self.tab_size,
                self.visible_0x00,
            )
            .len();
            let line = &self.lines[self.top];
            while self.wrap_start < line.len() {
                let next = self.wrap_start
                    + segment_len(&line[self.wrap_start..], self.width, self.word_wrap);
                if next > prefix || next == line.len() {
                    break;
                }
                self.wrap_start = next;
            }
        }
    }

    pub fn visible_lines(&self, width: usize, rows: usize) -> Vec<String> {
        if self.hex {
            return self.hex_lines(rows);
        }
        let width = width.max(1);
        if self.dump {
            let start = self.hex_offset.saturating_sub(self.snapshot_offset) as usize;
            let bytes = self.snapshot.as_deref().unwrap_or_default();
            return bytes
                .get(start..)
                .unwrap_or_default()
                .chunks(width)
                .take(rows)
                .map(|row| {
                    self.encoding
                        .decode_lossy(row)
                        .chars()
                        .map(|ch| {
                            if ch == '\0' && self.visible_0x00 {
                                VISIBLE_NUL
                            } else if ch.is_control() {
                                ' '
                            } else {
                                ch
                            }
                        })
                        .collect()
                })
                .collect();
        }
        let mut out = Vec::new();
        for (i, line) in self.lines.iter().enumerate().skip(self.top) {
            if out.len() >= rows {
                break;
            }
            if !self.wrap {
                out.push(line.chars().skip(self.left).collect());
                continue;
            }
            let mut rest = if i == self.top {
                line.get(self.wrap_start..).unwrap_or(line)
            } else {
                line
            };
            loop {
                let end = segment_len(rest, width, self.word_wrap);
                out.push(rest[..end].to_owned());
                rest = &rest[end..];
                if rest.is_empty() || out.len() == rows {
                    break;
                }
            }
        }
        out
    }

    pub fn set_width(&mut self, width: usize) {
        self.width = width.max(1);
    }

    pub fn title(&self) -> String {
        self.path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| self.path.display().to_string())
    }
}

/// Tab stops, not a fixed run of spaces. A 0 byte stays on the line: a space, or `VISIBLE_NUL`.
fn expand_line(line: &str, tab_size: i64, visible_0x00: bool) -> String {
    let width = if tab_size >= 1 { tab_size as usize } else { 8 };
    let mut out = String::with_capacity(line.len());
    let mut col = 0usize;
    for ch in line.chars() {
        if ch == '\t' {
            let pad = width - (col % width);
            out.extend(std::iter::repeat(' ').take(pad));
            col += pad;
        } else if ch == '\0' {
            out.push(if visible_0x00 { VISIBLE_NUL } else { ' ' });
            col += 1;
        } else {
            out.push(ch);
            col += 1;
        }
    }
    out
}

fn segment_len(s: &str, width: usize, word_wrap: bool) -> usize {
    use unicode_width::UnicodeWidthChar;
    let mut used = 0;
    let mut word = 0;
    for (i, ch) in s.char_indices() {
        let count = ch.width().unwrap_or(0);
        if used + count > width && i > 0 {
            return if word_wrap && word > 0 { word } else { i };
        }
        used += count;
        if ch.is_whitespace() {
            word = i + ch.len_utf8();
        }
    }
    s.len()
}

fn parse_coordinate(
    input: &str,
    hex: bool,
    current: u64,
    extent: u64,
) -> Result<Option<u64>, String> {
    let input = input.trim();
    if input.is_empty() {
        return Ok(None);
    }
    let direction = input.as_bytes()[0];
    let value = input.strip_prefix(['+', '-']).unwrap_or(input);
    let percent = value.ends_with('%');
    let value = value.strip_suffix('%').unwrap_or(value);
    let (digits, base) =
        if let Some(n) = value.strip_prefix("0x").or_else(|| value.strip_prefix('$')) {
            (n, 16)
        } else if let Some(n) = value.strip_suffix(['h', 'H']) {
            (n, 16)
        } else if let Some(n) = value.strip_suffix(['m', 'M']) {
            (n, 10)
        } else {
            (value, if hex && !percent { 16 } else { 10 })
        };
    let mut n = u64::from_str_radix(digits, base).map_err(|_| "Invalid position".to_owned())?;
    if percent {
        n = ((n as u128 * extent as u128) / 100).min(u64::MAX as u128) as u64;
    }
    Ok(Some(match direction {
        b'+' => current.saturating_add(n),
        b'-' => current.saturating_sub(n),
        _ => n,
    }))
}

fn encoded_chars(encoding: Encoding, bytes: &[u8]) -> impl Iterator<Item = (usize, char)> + '_ {
    let mut pos = 0;
    std::iter::from_fn(move || {
        let rest = bytes.get(pos..)?;
        let first = *rest.first()?;
        let (ch, length) = match encoding {
            Encoding::Utf8 => {
                let n = match first {
                    0..=127 => 1,
                    194..=223 => 2,
                    224..=239 => 3,
                    240..=244 => 4,
                    _ => 1,
                };
                rest.get(..n)
                    .and_then(|part| std::str::from_utf8(part).ok())
                    .and_then(|s| s.chars().next())
                    .map(|c| (c, n))
                    .unwrap_or((char::REPLACEMENT_CHARACTER, 1))
            }
            Encoding::Utf16Le | Encoding::Utf16Be => {
                let mut units = rest.chunks_exact(2).take(2).map(|p| {
                    if encoding == Encoding::Utf16Le {
                        u16::from_le_bytes([p[0], p[1]])
                    } else {
                        u16::from_be_bytes([p[0], p[1]])
                    }
                });
                let ch = char::decode_utf16(&mut units)
                    .next()
                    .and_then(Result::ok)
                    .unwrap_or(char::REPLACEMENT_CHARACTER);
                (ch, (ch.len_utf16() * 2).min(rest.len()))
            }
            _ => (
                encoding
                    .single_char(first)
                    .unwrap_or(char::REPLACEMENT_CHARACTER),
                1,
            ),
        };
        let start = pos;
        pos += length;
        Some((start, ch))
    })
}
