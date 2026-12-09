//! Internal editor. Line-oriented, enough for Far's F4 / F2 / F7 / F10 flow.

use std::path::{Path, PathBuf};

use crate::keys::{BaseKey, Key};
use crate::platform::fs;

#[derive(Clone, Debug)]
pub struct Editor {
    pub path: PathBuf,
    pub(crate) temporary_source: bool,
    pub lines: Vec<String>,
    pub row: usize,
    pub col: usize,
    pub top: usize,
    pub dirty: bool,
    pub search: String,
    pub replace: String,
    pub tab: usize,
    pub backup: bool,
    /// Enter copies this line's leading spaces and tabs when set.
    pub auto_indent: bool,
    pub crlf: bool,
    pub exists: bool,
}

pub enum EditorOut {
    Stay,
    Close,
    View,
    Help,
    AskSave,
    Message(String),
    Saved,
}

impl Editor {
    pub fn open(path: &Path, tab: usize, backup: bool, auto_indent: bool) -> Result<Self, String> {
        let exists = fs::exists(path);
        let (lines, crlf) = if exists {
            let bytes = fs::read_bytes(path).map_err(|e| e.to_string())?;
            if bytes.len() > 16 * 1024 * 1024 {
                return Err("file is too large for the internal editor".into());
            }
            if bytes.contains(&0) {
                return Err("binary file — use the viewer hex mode".into());
            }
            let text = String::from_utf8_lossy(&bytes);
            let crlf = text.contains("\r\n");
            let lines: Vec<String> = text
                .split('\n')
                .map(|l| l.trim_end_matches('\r').to_string())
                .collect();
            (
                if lines.is_empty() {
                    vec![String::new()]
                } else {
                    lines
                },
                crlf,
            )
        } else {
            (vec![String::new()], fs::prefer_crlf())
        };
        Ok(Self {
            path: path.to_path_buf(),
            temporary_source: false,
            lines,
            row: 0,
            col: 0,
            top: 0,
            dirty: false,
            search: String::new(),
            replace: String::new(),
            tab,
            backup,
            auto_indent,
            crlf,
            exists,
        })
    }

    fn write_to(&self, path: &Path, exists: bool) -> Result<(), String> {
        if self.backup && exists && fs::exists(path) {
            let mut name = path.as_os_str().to_owned();
            name.push(".bak");
            fs::copy_file(path, &PathBuf::from(name), fs::CopyFlag::AllowOverwrite, None)
                .map_err(|err| format!("Cannot create backup: {err}"))?;
        }
        let nl = if self.crlf { "\r\n" } else { "\n" };
        fs::write_bytes(path, self.lines.join(nl).as_bytes()).map_err(|e| e.to_string())
    }

    pub fn save(&mut self) -> Result<(), String> {
        self.write_to(&self.path, self.exists)?;
        self.dirty = false;
        self.exists = true;
        Ok(())
    }

    pub fn save_as(&mut self, path: PathBuf) -> Result<(), String> {
        self.write_to(&path, fs::exists(&path))?;
        if self.path != path {
            self.temporary_source = false;
        }
        self.path = path;
        self.dirty = false;
        self.exists = true;
        Ok(())
    }

    pub fn on_key(&mut self, key: Key, rows: usize) -> EditorOut {
        match (key.ctrl, key.alt, key.shift, key.base) {
            (false, false, false, BaseKey::F(1)) => return EditorOut::Help,
            (false, false, false, BaseKey::F(2)) => match self.save() {
                Ok(()) => return EditorOut::Saved,
                Err(err) => return EditorOut::Message(err),
            },
            (false, false, false, BaseKey::F(6)) => return EditorOut::View,
            (false, false, false, BaseKey::F(10)) | (false, false, false, BaseKey::Esc) => {
                return if self.dirty {
                    EditorOut::AskSave
                } else {
                    EditorOut::Close
                };
            }
            (true, false, false, BaseKey::Char('y') | BaseKey::Char('Y')) => {
                if self.row < self.lines.len() {
                    self.lines.remove(self.row);
                    if self.lines.is_empty() {
                        self.lines.push(String::new());
                    }
                    if self.row >= self.lines.len() {
                        self.row = self.lines.len() - 1;
                    }
                    self.clamp_col();
                    self.dirty = true;
                }
                return EditorOut::Stay;
            }
            (false, false, false, BaseKey::Up) => self.row = self.row.saturating_sub(1),
            (false, false, false, BaseKey::Down) => {
                if self.row + 1 < self.lines.len() {
                    self.row += 1;
                }
            }
            (false, false, false, BaseKey::Left) => self.left(),
            (false, false, false, BaseKey::Right) => self.right(),
            (false, false, false, BaseKey::Home) => self.col = 0,
            (false, false, false, BaseKey::End) => self.col = self.line_len(),
            (false, false, false, BaseKey::PageUp) => {
                self.row = self.row.saturating_sub(rows.max(1))
            }
            (false, false, false, BaseKey::PageDown) => {
                self.row = (self.row + rows.max(1)).min(self.lines.len().saturating_sub(1));
            }
            (false, false, false, BaseKey::Backspace) => self.backspace(),
            (false, false, false, BaseKey::Delete) => self.delete(),
            (false, false, false, BaseKey::Enter) => self.enter(),
            (false, false, false, BaseKey::Tab) => self.insert_text(&" ".repeat(self.tab.max(1))),
            (false, false, false, BaseKey::Char(c)) if !key.ctrl && !key.alt => {
                self.insert_text(&c.to_string())
            }
            _ => return EditorOut::Stay,
        }
        self.clamp_col();
        self.ensure_visible(rows.max(1));
        EditorOut::Stay
    }

    pub fn insert_text(&mut self, text: &str) {
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                self.split_line();
            }
            let piece = line.trim_end_matches('\r');
            if !piece.is_empty() {
                let col = self.col.min(self.line_len());
                let row = self.current_mut();
                row.insert_str(byte_index(row, col), piece);
                self.col += piece.chars().count();
                self.dirty = true;
            }
        }
    }

    pub fn search_next(&mut self) -> bool {
        if self.search.is_empty() {
            return false;
        }
        let needle = self.search.to_ascii_lowercase();
        let mut r = self.row;
        let mut c = self.col + 1;
        for _ in 0..self.lines.len() {
            let line = &self.lines[r];
            let lower = line.to_ascii_lowercase();
            let rest: String = lower.chars().skip(c).collect();
            if let Some(found) = rest.find(&needle) {
                let prefix: String = lower.chars().take(c).collect();
                self.row = r;
                self.col = prefix.chars().count() + found;
                return true;
            }
            r = (r + 1) % self.lines.len();
            c = 0;
        }
        false
    }

    pub fn replace_one(&mut self) -> bool {
        if !self.search_at_cursor() {
            if !self.search_next() {
                return false;
            }
        }
        let n = self.search.chars().count();
        let col = self.col;
        let replacement = self.replace.clone();
        let row = self.current_mut();
        let start = byte_index(row, col);
        let end = byte_index(row, col + n);
        row.replace_range(start..end, &replacement);
        self.col += replacement.chars().count();
        self.dirty = true;
        true
    }

    fn search_at_cursor(&self) -> bool {
        let line = &self.lines[self.row];
        let rest: String = line.chars().skip(self.col).collect();
        rest.to_ascii_lowercase()
            .starts_with(&self.search.to_ascii_lowercase())
    }

    pub fn ensure_visible(&mut self, rows: usize) {
        if self.row < self.top {
            self.top = self.row;
        } else if self.row >= self.top + rows {
            self.top = self.row + 1 - rows;
        }
    }

    fn left(&mut self) {
        if self.col > 0 {
            self.col -= 1;
        } else if self.row > 0 {
            self.row -= 1;
            self.col = self.line_len();
        }
    }

    fn right(&mut self) {
        if self.col < self.line_len() {
            self.col += 1;
        } else if self.row + 1 < self.lines.len() {
            self.row += 1;
            self.col = 0;
        }
    }

    fn backspace(&mut self) {
        if self.col > 0 {
            let col = self.col - 1;
            let row = self.current_mut();
            let start = byte_index(row, col);
            let end = byte_index(row, col + 1);
            row.replace_range(start..end, "");
            self.col = col;
            self.dirty = true;
        } else if self.row > 0 {
            let cur = self.lines.remove(self.row);
            self.row -= 1;
            self.col = self.line_len();
            self.lines[self.row].push_str(&cur);
            self.dirty = true;
        }
    }

    fn delete(&mut self) {
        if self.col < self.line_len() {
            let col = self.col;
            let row = self.current_mut();
            let start = byte_index(row, col);
            let end = byte_index(row, col + 1);
            row.replace_range(start..end, "");
            self.dirty = true;
        } else if self.row + 1 < self.lines.len() {
            let next = self.lines.remove(self.row + 1);
            self.lines[self.row].push_str(&next);
            self.dirty = true;
        }
    }

    /// Enter. Auto-indent copies leading spaces and tabs that sit before the cursor.
    /// Paste still uses [`Self::split_line`] and does not copy them.
    fn enter(&mut self) {
        let copied = if self.auto_indent {
            let line = self.lines.get(self.row).map(String::as_str).unwrap_or("");
            let leading = leading_indent(line);
            let keep = self.col.min(leading.chars().count());
            leading.chars().take(keep).collect::<String>()
        } else {
            String::new()
        };
        self.split_line();
        if copied.is_empty() {
            return;
        }
        let row = self.current_mut();
        row.insert_str(0, &copied);
        self.col = copied.chars().count();
    }

    fn split_line(&mut self) {
        let col = self.col.min(self.line_len());
        let rest = {
            let row = self.current_mut();
            let start = byte_index(row, col);
            row.split_off(start)
        };
        self.lines.insert(self.row + 1, rest);
        self.row += 1;
        self.col = 0;
        self.dirty = true;
    }

    fn line_len(&self) -> usize {
        self.lines
            .get(self.row)
            .map(|l| l.chars().count())
            .unwrap_or(0)
    }

    fn clamp_col(&mut self) {
        let n = self.line_len();
        if self.col > n {
            self.col = n;
        }
    }

    fn current_mut(&mut self) -> &mut String {
        if self.lines.is_empty() {
            self.lines.push(String::new());
        }
        if self.row >= self.lines.len() {
            self.row = self.lines.len() - 1;
        }
        &mut self.lines[self.row]
    }

    pub fn title(&self) -> String {
        let name = self
            .path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| self.path.display().to_string());
        if self.dirty {
            format!("{name} *")
        } else {
            name
        }
    }
}

fn leading_indent(line: &str) -> String {
    let end = line
        .bytes()
        .position(|byte| byte != b' ' && byte != b'\t')
        .unwrap_or(line.len());
    line[..end].to_string()
}

fn byte_index(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(i, _)| i)
        .unwrap_or(s.len())
}
