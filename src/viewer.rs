//! Internal viewer. Far keys: F2 wrap, F4 hex, F7 search, Alt+F8 goto, +/- next file, F3/F10/Esc quit.

use std::path::{Path, PathBuf};

use crate::keys::{BaseKey, Key};
use crate::platform::fs;

/// Far's default `ZeroChar` (`·`) when `Visible0x00` is set. A clear flag draws a space.
const VISIBLE_NUL: char = '\u{00B7}';

#[derive(Clone, Debug)]
pub struct Viewer {
    pub path: PathBuf,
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
        let mut v = Self {
            path: path.to_path_buf(),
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
        };
        v.load_text()?;
        Ok(v)
    }

    pub fn load_text(&mut self) -> Result<(), String> {
        let bytes = fs::read_bytes(&self.path).map_err(|e| e.to_string())?;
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
        if self.lines.is_empty() {
            self.lines.push(String::new());
        }
        self.truncated = false;
        Ok(())
    }

    pub fn on_key(&mut self, key: Key, rows: usize) -> ViewerOut {
        let rows = rows.max(1);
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
        self.top = line
            .saturating_sub(1)
            .min(self.lines.len().saturating_sub(1));
    }

    pub fn hex_lines(&self, rows: usize) -> Vec<String> {
        let mut out = Vec::new();
        let mut off = self.hex_offset;
        for _ in 0..rows {
            if off >= self.size && self.size > 0 && off > 0 {
                break;
            }
            let chunk = fs::read_bytes_at(&self.path, off, 16).unwrap_or_default();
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
