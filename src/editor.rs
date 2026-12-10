//! Internal editor. Line-oriented, enough for Far's F4 / F2 / F7 / F10 flow.

use std::path::{Path, PathBuf};

use crate::keys::{BaseKey, Key};
pub(crate) mod file_dialogs;
mod file_io;
mod position;
use crate::encoding::Encoding;
mod editing;
mod search;
mod style;
pub(crate) use editing::{cell_at, index_at};
pub(crate) use search::SearchOptions;

#[derive(Clone, Debug)]
pub struct Editor {
    pub(crate) native_id: isize,
    #[cfg(target_os = "linux")]
    pub(crate) native_plugins: Vec<std::rc::Rc<crate::platform::native_plugin::NativePlugin>>,
    pub path: PathBuf,
    #[cfg(target_os="linux")]
    pub(crate) plugin_document: Option<std::rc::Rc<crate::platform::native_panel::transfer::Document>>,
    pub(crate) temporary_source: bool,
    pub(crate) bookmarks: crate::poscache::Bookmarks,
    pub lines: Vec<String>,
    pub row: usize,
    pub col: usize,
    pub top: usize,
    pub left: usize,
    editing: editing::Editing,
    persistent_blocks: bool,
    del_removes_blocks: bool,
    pub(crate) search_options: SearchOptions,
    pub dirty: bool,
    pub search: String,
    pub replace: String,
    pub tab: usize,
    pub backup: bool,
    /// Enter copies this line's leading spaces and tabs when set.
    pub auto_indent: bool,
    pub crlf: bool,
    pub encoding: Encoding,
    pub signature: bool,
    pub(crate) eols: Vec<String>,
    pub(crate) default_eol: String,
    pub exists: bool,
    pending_save: Option<file_dialogs::SaveRequest>,
    pub(crate) disk_stamp: Option<(u64, std::time::SystemTime)>,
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
        Self::open_encoded(path, tab, backup, auto_indent, None, true, None)
    }
    pub fn open_encoded(
        path: &Path,
        tab: usize,
        backup: bool,
        auto_indent: bool,
        preferred: Option<Encoding>,
        auto: bool,
        explicit: Option<Encoding>,
    ) -> Result<Self, String> {
        let contents = file_io::Contents::read(path, preferred, auto, explicit)?;
        Ok(Self {
            native_id: crate::manager::new_window_id(),
            #[cfg(target_os = "linux")]
            native_plugins: Vec::new(),
            path: path.to_path_buf(),
            #[cfg(target_os="linux")]
            plugin_document: None,
            temporary_source: false,
            bookmarks: Default::default(),
            lines: contents.lines,
            row: 0,
            col: 0,
            top: 0,
            left: 0,
            editing: Default::default(),
            persistent_blocks: false,
            del_removes_blocks: true,
            search_options: Default::default(),
            dirty: false,
            search: String::new(),
            replace: String::new(),
            tab,
            backup,
            auto_indent,
            crlf: contents.default_eol == "\r\n",
            default_eol: contents.default_eol,
            eols: contents.endings,
            encoding: contents.encoding,
            signature: contents.signature,
            exists: contents.exists,
            pending_save: None,
            disk_stamp: crate::platform::fs::editor_stamp(path),
        })
    }

    pub fn on_key(&mut self, key: Key, rows: usize) -> EditorOut {
        if self.typing_key(key) {
            return EditorOut::Stay;
        }
        if self.editing_key(key, rows) {
            return EditorOut::Stay;
        }
        let mutation = matches!(
            (key.ctrl, key.alt, key.shift, key.base),
            (
                false,
                false,
                false,
                BaseKey::Char(_)
                    | BaseKey::Delete
                    | BaseKey::Enter
                    | BaseKey::Backspace
                    | BaseKey::Tab
            ) | (true, false, false, BaseKey::Char('y' | 'Y'))
        );
        if mutation {
            self.change(|ed| {
                if ed.prepare_basic_edit(key) {
                    return;
                }
                if matches!(key.base, BaseKey::Char(_) | BaseKey::Enter | BaseKey::Tab) && !key.ctrl
                {
                    ed.replace_block();
                }
                ed.basic_key(key, rows);
            });
            return EditorOut::Stay;
        }
        self.basic_key(key, rows)
    }

    fn basic_key(&mut self, key: Key, rows: usize) -> EditorOut {
        match (key.ctrl, key.alt, key.shift, key.base) {
            (false, false, false, BaseKey::F(1)) => return EditorOut::Help,
            (false, false, false, BaseKey::F(2)) => match self.save() {
                Ok(()) => return EditorOut::Saved,
                Err(err) => return EditorOut::Message(err),
            },
            (false, false, false, BaseKey::F(6)) => return EditorOut::View,
            (false, false, false, BaseKey::F(10)) | (false, false, false, BaseKey::Esc) => {
                return if self.is_modified() {
                    EditorOut::AskSave
                } else {
                    EditorOut::Close
                };
            }
            (true, false, false, BaseKey::Char('y') | BaseKey::Char('Y')) => {
                if self.row < self.lines.len() {
                    self.lines_changed(self.row, 1, false);
                    self.lines.remove(self.row);
                    self.eols.remove(self.row);
                    if let Some(last) = self.eols.last_mut() {
                        last.clear();
                    } else {
                        self.eols.push(String::new());
                    }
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
            (false, false, false, BaseKey::Backspace) => self.backspace(),
            (false, false, false, BaseKey::Delete) => self.delete(),
            (false, false, false, BaseKey::Enter) => self.enter(),
            (false, false, false, BaseKey::Tab) => self.insert_raw(&" ".repeat(self.tab.max(1))),
            (false, false, false, BaseKey::Char(c)) if !key.ctrl && !key.alt => {
                self.insert_raw(&c.to_string())
            }
            _ => return EditorOut::Stay,
        }
        self.clamp_col();
        self.ensure_visible(rows.max(1));
        EditorOut::Stay
    }

    pub fn insert_text(&mut self, text: &str) {
        self.change(|ed| {
            ed.replace_block();
            ed.insert_raw(text);
        });
    }
    fn insert_raw(&mut self, text: &str) {
        let normalized;
        let text = if text.contains('\r') {
            normalized = text
                .replace("\r\r\n", "\n")
                .replace("\r\n", "\n")
                .replace('\r', "\n");
            &normalized
        } else {
            text
        };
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

    pub fn ensure_visible(&mut self, rows: usize) {
        if self.row < self.top {
            self.top = self.row;
        } else if self.row >= self.top + rows {
            self.top = self.row + 1 - rows;
        }
    }

    pub(crate) fn fit_horizontal(&mut self, width: usize) {
        let x = cell_at(&self.lines[self.row], self.col, self.tab);
        self.left = self
            .left
            .min(x)
            .max(x.saturating_sub(width.saturating_sub(1)));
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
            self.lines_changed(self.row, 1, false);
            let cur = self.lines.remove(self.row);
            self.eols.remove(self.row - 1);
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
            self.lines_changed(self.row + 1, 1, false);
            let next = self.lines.remove(self.row + 1);
            self.eols.remove(self.row);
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
        let old = self.eols[self.row].clone();
        self.eols.insert(
            self.row,
            if old.is_empty() {
                self.default_eol.clone()
            } else {
                old
            },
        );
        self.lines_changed(self.row + usize::from(col != 0), 1, true);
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

    pub fn is_modified(&self) -> bool {
        self.dirty
    }

    pub fn title(&self) -> String {
        let name = self
            .path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| if self.path.as_os_str().is_empty() { "Untitled".into() } else { self.path.display().to_string() });
        if self.is_modified() {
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
