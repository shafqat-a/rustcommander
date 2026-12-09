//! Internal viewer. Far keys: F2 wrap, F4 hex, F7 search, Alt+F8 goto, +/- next file, F3/F10/Esc quit.

use std::path::{Path, PathBuf};

use crate::keys::{BaseKey, Key};
use crate::platform::fs;

/// Far's default `ZeroChar` (`·`) when `Visible0x00` is set. A clear flag draws a space.
const PREVIEW_PAGE: u64 = 2 * 1024 * 1024;
const VISIBLE_NUL: char = '\u{00B7}';

#[derive(Clone, Debug)]
pub struct Viewer {
    snapshot: Option<std::sync::Arc<[u8]>>,
    snapshot_offset: u64,
    pub path: PathBuf,
    pub(crate) temporary_source: bool,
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
    pub encoding: Encoding,
    pub status: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Latin1,
}

impl Encoding {
    pub fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Latin1 => "Latin-1",
        }
    }
    pub fn toggle(self) -> Self {
        match self {
            Self::Utf8 => Self::Latin1,
            Self::Latin1 => Self::Utf8,
        }
    }
}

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
        let size = fs::file_len(path).map_err(|e| e.to_string())?;
        let mut v = Self::new(path, size, wrap, tab_size, visible_0x00);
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
            snapshot: None,
            snapshot_offset: 0,
            path: path.to_path_buf(),
            temporary_source: false,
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
            encoding: Encoding::Utf8,
            status: String::new(),
        }
    }

    pub fn load_text(&mut self) -> Result<(), String> {
        let owned;
        let bytes = if let Some(source) = &self.snapshot {
            source.as_ref()
        } else {
            owned = fs::read_bytes(&self.path).map_err(|e| e.to_string())?;
            &owned
        };
        let text = match self.encoding {
            Encoding::Utf8 => String::from_utf8_lossy(&bytes).into_owned(),
            Encoding::Latin1 => bytes.iter().map(|b| *b as char).collect(),
        };
        let tab_size = self.tab_size;
        let visible_0x00 = self.visible_0x00;
        self.lines = text
            .split('\n')
            .map(|l| expand_line(l.trim_end_matches('\r'), tab_size, visible_0x00))
            .collect();
        if self.snapshot.is_some() && self.preview_end() < self.size && bytes.last() == Some(&b'\n')
        {
            self.lines.pop();
        }
        if self.lines.is_empty() {
            self.lines.push(String::new());
        }
        Ok(())
    }

    fn cache_window(&mut self, offset: u64, mut bytes: Vec<u8>) {
        if !self.hex && offset + (bytes.len() as u64) < self.size {
            if let Some(i) = bytes.iter().rposition(|&b| b == b'\n') {
                bytes.truncate(i + 1);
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
        if self.hex {
            let mut offset = self.hex_offset;
            match key.base {
                End => offset = self.size.saturating_sub(rows as u64 * 16),
                Home => offset = 0,
                Up => offset = offset.saturating_sub(16),
                Down => offset = offset.saturating_add(16),
                PageUp => offset = offset.saturating_sub(rows as u64 * 16),
                PageDown => offset = offset.saturating_add(rows as u64 * 16),
                _ => return Ok(false),
            }
            offset = offset.min(self.size.saturating_sub(1)) & !15;
            if offset < start || offset.saturating_add(rows as u64 * 16).min(self.size) > end {
                self.preview_window(offset, PREVIEW_PAGE)?;
            }
            self.hex_offset = offset;
            return Ok(true);
        }
        match key.base {
            End if end < self.size => {
                self.preview_window(self.size.saturating_sub(PREVIEW_PAGE), PREVIEW_PAGE)?
            }
            Home if start > 0 => self.preview_window(0, PREVIEW_PAGE)?,
            Down | PageDown if self.top + rows >= self.lines.len() && end < self.size => {
                self.preview_window(end, PREVIEW_PAGE)?;
                self.top = 0;
                return Ok(true);
            }
            Up | PageUp if self.top == 0 && start > 0 => {
                let previous = start.saturating_sub(PREVIEW_PAGE);
                self.preview_window(previous, start - previous)?;
                self.top = self.lines.len().saturating_sub(rows);
                return Ok(true);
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
                self.wrap = !self.wrap;
                ViewerOut::Stay
            }
            (false, false, false, BaseKey::F(4)) => {
                self.hex = !self.hex;
                if self.snapshot.is_some() {
                    self.hex_offset = self.snapshot_offset;
                }
                ViewerOut::Stay
            }
            (false, false, false, BaseKey::F(6)) => ViewerOut::Edit,
            (false, false, false, BaseKey::F(8)) => {
                self.encoding = self.encoding.toggle();
                if let Err(err) = self.load_text() {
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
                self.hex_offset = 0;
                ViewerOut::Stay
            }
            (false, false, false, BaseKey::End) => {
                if self.hex {
                    self.hex_offset = self.size.saturating_sub((rows as u64) * 16);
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
        if self.hex {
            let step = if delta < 0 {
                delta.unsigned_abs() as u64 * 16
            } else {
                0
            };
            if delta < 0 {
                self.hex_offset = self.hex_offset.saturating_sub(step);
            } else {
                let max = self.size.saturating_sub(16);
                self.hex_offset = (self.hex_offset + delta as u64 * 16).min(max);
            }
        } else {
            let max = self.lines.len().saturating_sub(rows);
            let next = self.top as isize + delta;
            self.top = next.clamp(0, max as isize) as usize;
        }
    }

    pub fn search_next(&mut self) -> bool {
        if self.search.is_empty() || self.hex {
            return false;
        }
        let needle = self.search.to_ascii_lowercase();
        let start = self.top + 1;
        for (i, line) in self.lines.iter().enumerate().skip(start) {
            if line.to_ascii_lowercase().contains(&needle) {
                self.top = i;
                return true;
            }
        }
        if self.snapshot.is_some() && (self.snapshot_offset != 0 || self.preview_end() < self.size)
        {
            let original = (self.snapshot_offset, self.top);
            let mut next = self.preview_end();
            let mut wrapped = false;
            loop {
                if next >= self.size {
                    if wrapped {
                        break;
                    }
                    next = 0;
                    wrapped = true;
                }
                if wrapped && next >= original.0 {
                    break;
                }
                if let Err(error) = self.preview_window(next, PREVIEW_PAGE) {
                    self.status = error;
                    break;
                }
                if let Some(hit) = self
                    .lines
                    .iter()
                    .position(|line| line.to_ascii_lowercase().contains(&needle))
                {
                    self.top = hit;
                    return true;
                }
                let end = self.preview_end();
                if end <= next {
                    break;
                }
                next = end;
            }
            if let Err(error) = self.preview_window(original.0, PREVIEW_PAGE) {
                self.status = error;
                return false;
            }
            self.top = original.1.min(self.lines.len().saturating_sub(1));
        }
        for (i, line) in self.lines.iter().enumerate().take(start) {
            if line.to_ascii_lowercase().contains(&needle) {
                self.top = i;
                return true;
            }
        }
        false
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
