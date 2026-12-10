//! Stream and screen-column blocks, and undo records restricted to affected lines.
use super::{byte_index, Editor};
use crate::keys::{BaseKey, Key};
use std::{ops::Range, sync::Mutex};
use unicode_width::UnicodeWidthChar;

type Position = (usize, usize);
#[derive(Clone, Copy, Debug, PartialEq)]
struct Block {
    anchor: Position,
    head: Position,
    column: bool,
}
impl Block {
    fn rows(self) -> Range<usize> {
        self.anchor.0.min(self.head.0)..self.anchor.0.max(self.head.0) + 1
    }
    fn columns(self, row: usize, len: usize) -> Option<Range<usize>> {
        if !self.rows().contains(&row) {
            return None;
        }
        if self.column {
            return Some(self.anchor.1.min(self.head.1)..self.anchor.1.max(self.head.1));
        }
        let (start, end) = (self.anchor.min(self.head), self.anchor.max(self.head));
        Some(
            (if row == start.0 { start.1 } else { 0 })..(if row == end.0 {
                end.1
            } else {
                len + 1
            }),
        )
    }
}
#[derive(Clone, Debug, Default)]
pub(super) struct Editing {
    block: Option<Block>,
    mouse_anchor: Option<Position>,
    typing: Option<Position>,
    undo: Vec<Record>,
    redo: Vec<Record>,
    revision: u64,
    saved: u64,
    serial: u64,
    changes: Vec<LineChange>,
}
impl Editing {
    pub(super) fn unsaved_document(&mut self) {
        self.serial = 1;
        self.revision = 1;
    }
}

#[derive(Clone, Copy, Debug)]
struct LineChange {
    first: usize,
    count: usize,
    inserted: bool,
}

#[derive(Clone, Debug)]
struct Record {
    changes: Vec<LineChange>,
    start: usize,
    replace: usize,
    lines: Vec<String>,
    eols: Vec<String>,
    pos: Position,
    block: Option<Block>,
    revision: u64,
}
#[derive(Clone)]
struct Clipboard {
    text: String,
    column: bool,
}
static CLIPBOARD: Mutex<Option<Clipboard>> = Mutex::new(None);

pub(super) fn cell_width(c: char, cell: usize, tab: usize) -> usize {
    if c == '\t' {
        tab.max(1) - cell % tab.max(1)
    } else {
        c.width().unwrap_or(1)
    }
}
pub(crate) fn cell_at(line: &str, index: usize, tab: usize) -> usize {
    line.chars()
        .take(index)
        .fold(0, |x, c| x + cell_width(c, x, tab))
}
pub(crate) fn index_at(line: &str, target: usize, tab: usize) -> usize {
    let mut x = 0;
    line.chars()
        .position(|c| {
            x += cell_width(c, x, tab);
            x > target
        })
        .unwrap_or_else(|| line.chars().count())
}
// Split at a terminal-cell boundary. A boundary inside a tab leaves its other cells intact.
fn split_cells(line: &str, target: usize, tab: usize) -> (String, String) {
    let mut x = 0;
    for (i, c) in line.char_indices() {
        if x == target {
            return (line[..i].into(), line[i..].into());
        }
        let end = x + cell_width(c, x, tab);
        if end > target {
            let mut before = line[..i].to_owned();
            before.push_str(&" ".repeat(target - x));
            return (
                before,
                format!("{}{}", " ".repeat(end - target), &line[i + c.len_utf8()..]),
            );
        }
        x = end;
    }
    (line.into(), String::new())
}
impl Editor {
    #[cfg(target_os = "linux")]
    pub(crate) fn native_selection(&self)->(isize,isize) {
        self.editing.block.map_or((0,0),|b|(if b.column {2}else{1},b.rows().start as isize))
    }
    pub(crate) fn configure_editing(&mut self, settings: &crate::config::EditorSettings) {
        self.persistent_blocks = settings.persistent_blocks;
        self.del_removes_blocks = settings.del_removes_blocks;
        self.search_options.select_found = settings.search_sel_found;
        self.search_options.cursor_at_end = settings.search_cursor_at_end;
    }

    pub(super) fn lines_changed(&mut self, first: usize, count: usize, inserted: bool) {
        if count != 0 {
            self.bookmarks.adjust_lines(first, count, inserted);
            self.editing.changes.push(LineChange {
                first,
                count,
                inserted,
            });
        }
    }
    pub(super) fn typing_key(&mut self, key: Key) -> bool {
        let previous = self.editing.typing.take();
        if key.ctrl || key.alt {
            return false;
        }
        let BaseKey::Char(c) = key.base else {
            return false;
        };
        let consecutive = previous == Some((self.row, self.col)) && self.editing.block.is_none();
        if consecutive {
            self.insert_raw(&c.to_string());
        } else {
            self.change(|ed| {
                ed.replace_block();
                ed.insert_raw(&c.to_string());
            });
        }
        self.editing.typing = Some((self.row, self.col));
        true
    }
    pub(crate) fn mark_saved(&mut self) {
        self.editing.typing = None;
        self.editing.saved = self.editing.revision;
    }
    fn record(&self, range: Range<usize>) -> Record {
        Record {
            changes: Vec::new(),
            start: range.start,
            replace: 0,
            lines: self.lines[range.clone()].to_vec(),
            eols: self.eols[range].to_vec(),
            pos: (self.row, self.col),
            block: self.editing.block,
            revision: self.editing.revision,
        }
    }
    pub(super) fn change(&mut self, f: impl FnOnce(&mut Self)) {
        let rows = self
            .editing
            .block
            .map(Block::rows)
            .unwrap_or(self.row..self.row + 1);
        let start = rows.start.min(self.row).saturating_sub(1);
        let end = (rows.end.max(self.row + 1) + 1).min(self.lines.len());
        self.change_rows(start..end, f);
    }
    pub(super) fn change_rows(&mut self, range: Range<usize>, f: impl FnOnce(&mut Self)) {
        self.editing.typing = None;
        self.editing.changes.clear();
        let original_len = self.lines.len();
        let original_dirty = self.dirty;
        let mut rec = self.record(range.clone());
        f(self);
        let after_end = self.lines.len() - (original_len - range.end);
        if rec.lines == self.lines[range.start..after_end]
            && rec.eols == self.eols[range.start..after_end]
        {
            self.dirty = original_dirty;
            return;
        }
        rec.changes = std::mem::take(&mut self.editing.changes);
        rec.replace = after_end - range.start;
        self.editing.undo.push(rec);
        self.editing.redo.clear();
        self.editing.serial += 1;
        self.editing.revision = self.editing.serial;
        self.dirty = true;
    }
    fn undo(&mut self, redo: bool) {
        let stack = if redo {
            &mut self.editing.redo
        } else {
            &mut self.editing.undo
        };
        let Some(record) = stack.pop() else { return };
        let range = record.start..record.start + record.replace;
        let mut reverse = self.record(range.clone());
        for change in record.changes.iter().rev() {
            self.bookmarks
                .adjust_lines(change.first, change.count, !change.inserted);
            reverse.changes.push(LineChange {
                inserted: !change.inserted,
                ..*change
            });
        }
        reverse.replace = record.lines.len();
        self.lines.splice(range.clone(), record.lines);
        self.eols.splice(range, record.eols);
        (self.row, self.col) = record.pos;
        self.editing.revision = record.revision;
        self.editing.block = record.block;
        self.dirty = self.editing.revision != self.editing.saved;
        (if redo {
            &mut self.editing.undo
        } else {
            &mut self.editing.redo
        })
        .push(reverse);
    }
    pub(crate) fn selected_at(&self, row: usize, index: usize, cell: usize) -> bool {
        let Some(b) = self.editing.block else {
            return false;
        };
        b.columns(row, usize::MAX - 1)
            .is_some_and(|r| r.contains(&(if b.column { cell } else { index })))
    }
    pub(super) fn highlight_match(&mut self, row: usize, start: usize, end: usize) {
        self.editing.block = self.search_options.select_found.then_some(Block {
            anchor: (row, start),
            head: (row, end),
            column: false,
        });
    }
    fn delete_block(&mut self) -> bool {
        let Some(b) = self.editing.block.take() else {
            return false;
        };
        if b.column {
            let rows = b.rows();
            let left = b.anchor.1.min(b.head.1);
            let right = b.anchor.1.max(b.head.1);
            if left == right {
                return false;
            }
            for row in rows.clone() {
                let line = &self.lines[row];
                let (mut start, _) = split_cells(line, left, self.tab);
                let (_, end) = split_cells(line, right, self.tab);
                start.push_str(&end);
                self.lines[row] = start;
            }
            self.row = rows.start;
            self.col = index_at(&self.lines[self.row], left, self.tab);
        } else {
            let (start, end) = (b.anchor.min(b.head), b.anchor.max(b.head));
            if start == end {
                return false;
            }
            let mut result =
                self.lines[start.0][..byte_index(&self.lines[start.0], start.1)].to_owned();
            result.push_str(&self.lines[end.0][byte_index(&self.lines[end.0], end.1)..]);
            self.lines_changed(start.0 + 1, end.0 - start.0, false);
            self.lines.splice(start.0..=end.0, [result]);
            self.eols.drain(start.0..end.0);
            (self.row, self.col) = start;
        }
        true
    }
    fn clipboard_block(&self) -> Option<Clipboard> {
        let b = self.editing.block?;
        let mut text = String::new();
        for row in b.rows() {
            let line = &self.lines[row];
            let r = b.columns(row, line.chars().count())?;
            if b.column {
                let mut x = 0;
                for c in line.chars() {
                    let end = x + cell_width(c, x, self.tab);
                    let overlap = end.min(r.end).saturating_sub(x.max(r.start));
                    if overlap != 0 {
                        if c == '\t' || overlap != end - x {
                            text.push_str(&" ".repeat(overlap));
                        } else {
                            text.push(c);
                        }
                    }
                    x = end;
                }
                text.push_str(&" ".repeat(r.end.saturating_sub(x.max(r.start))));
            } else {
                text.push_str(&line[byte_index(line, r.start)..byte_index(line, r.end)]);
            }
            if row + 1 < b.rows().end {
                text.push_str(if b.column { "\n" } else { &self.eols[row] });
            }
        }
        Some(Clipboard {
            text,
            column: b.column,
        })
    }
    fn copy_block(&mut self) {
        if self.editing.block.is_none() {
            let end = if self.row + 1 < self.lines.len() {
                (self.row + 1, 0)
            } else {
                (self.row, self.line_len())
            };
            self.editing.block = Some(Block {
                anchor: (self.row, 0),
                head: end,
                column: false,
            });
        }
        if let Some(clip) = self.clipboard_block() {
            let _ = crate::platform::clipboard::set_text(&clip.text);
            *CLIPBOARD.lock().unwrap() = Some(clip);
        }
    }
    fn paste_clipboard(&mut self) {
        let internal = CLIPBOARD.lock().unwrap().clone();
        let clip = match crate::platform::clipboard::get_text() {
            Ok(text) if internal.as_ref().is_none_or(|c| c.text != text) => Some(Clipboard {
                text,
                column: false,
            }),
            _ => internal,
        };
        let Some(clip) = clip else { return };
        if !clip.column {
            self.insert_text(&clip.text);
            return;
        }
        let block = self
            .editing
            .block
            .map(Block::rows)
            .unwrap_or(self.row..self.row + 1);
        let start = block.start.min(self.row);
        let end =
            (block.end.max(self.row + 1) + clip.text.lines().count() + 1).min(self.lines.len());
        self.change_rows(start..end, |ed| {
            ed.delete_block();
            let x = cell_at(&ed.lines[ed.row], ed.col, ed.tab);
            for (offset, piece) in clip.text.split('\n').enumerate() {
                let row = ed.row + offset;
                if row == ed.lines.len() {
                    ed.lines_changed(row, 1, true);
                    *ed.eols.last_mut().unwrap() = ed.default_eol.clone();
                    ed.lines.push(String::new());
                    ed.eols.push(String::new());
                }
                let width = cell_at(&ed.lines[row], usize::MAX, ed.tab);
                let (mut left, right) = split_cells(&ed.lines[row], x, ed.tab);
                left.push_str(&" ".repeat(x.saturating_sub(width)));
                left.push_str(piece);
                left.push_str(&right);
                ed.lines[row] = left;
            }
        });
    }
    pub(crate) fn mouse(&mut self, mouse: crate::keys::Mouse, rows: usize, width: usize) {
        self.editing.typing = None;
        use crate::keys::{MouseButton, MouseKind};
        match mouse.kind {
            MouseKind::ScrollUp | MouseKind::ScrollDown => {
                let max = self.lines.len().saturating_sub(rows);
                self.top = if mouse.kind == MouseKind::ScrollUp {
                    self.top.saturating_sub(3)
                } else {
                    (self.top + 3).min(max)
                };
            }
            MouseKind::Down(MouseButton::Left)
            | MouseKind::Drag(MouseButton::Left)
            | MouseKind::Up(MouseButton::Left) => {
                let old = (self.row, self.col);
                let row = (self.top
                    + usize::from(mouse.y.saturating_sub(1)).min(rows.saturating_sub(1)))
                .min(self.lines.len() - 1);
                let x =
                    self.left + usize::from(mouse.x.saturating_sub(7)).min(width.saturating_sub(1));
                let col = index_at(&self.lines[row], x, self.tab);
                let column = mouse.alt;
                let head = (row, if column { x } else { col });
                if matches!(mouse.kind, MouseKind::Down(_)) {
                    let old = (
                        old.0,
                        if column {
                            cell_at(&self.lines[old.0], old.1, self.tab)
                        } else {
                            old.1
                        },
                    );
                    let anchor = if mouse.shift {
                        self.editing.block.map_or(old, |b| b.anchor)
                    } else {
                        head
                    };
                    self.editing.mouse_anchor = Some(anchor);
                }
                let Some(anchor) = self.editing.mouse_anchor else {
                    return;
                };
                (self.row, self.col) = (row, col);
                self.editing.block = (anchor != head).then_some(Block {
                    anchor,
                    head,
                    column,
                });
                if matches!(mouse.kind, MouseKind::Up(_)) {
                    self.editing.mouse_anchor = None;
                }
            }
            _ => {}
        }
    }
    pub(super) fn prepare_basic_edit(&mut self, key: Key) -> bool {
        let Some(block) = self.editing.block else {
            return false;
        };
        if !self.persistent_blocks && !block.column && key.base == BaseKey::Backspace && !key.ctrl {
            return self.delete_block();
        }
        if key.ctrl || matches!(key.base, BaseKey::Delete | BaseKey::Backspace) {
            self.editing.block = None;
        }
        false
    }
    pub(super) fn replace_block(&mut self) {
        if !self.persistent_blocks {
            self.delete_block();
        }
    }
    pub(super) fn editing_key(&mut self, key: Key, rows: usize) -> bool {
        use BaseKey::*;
        match (key.ctrl, key.alt, key.shift, key.base) {
            (true, false, redo, Char('z' | 'Z')) => self.undo(redo),
            (false, true, false, Backspace) => self.undo(false),
            (true, false, false, Char('a' | 'A')) => {
                let last = self.lines.len() - 1;
                self.editing.block = Some(Block {
                    anchor: (0, 0),
                    head: (last, self.lines[last].chars().count()),
                    column: false,
                });
            }
            (true, false, false, Char('u' | 'U')) => {
                self.editing.block = None;
                self.editing.mouse_anchor = None;
            }
            (true, false, false, Char('c' | 'C') | Insert) => self.copy_block(),
            (true, false, false, Char('x' | 'X')) | (false, false, true, Delete) => {
                self.copy_block();
                self.change(|ed| {
                    ed.delete_block();
                });
            }
            (true, false, false, Char('v' | 'V')) | (false, false, true, Insert) => {
                self.paste_clipboard()
            }
            (true, false, false, Char('d' | 'D')) => self.change(|ed| {
                ed.delete_block();
            }),
            (false, false, false, Delete)
                if self.del_removes_blocks && self.editing.block.is_some() =>
            {
                self.change(|ed| {
                    if !ed.delete_block() {
                        ed.delete();
                    }
                })
            }
            (
                ctrl,
                alt,
                shift,
                base @ (Left | Right | Up | Down | Home | End | PageUp | PageDown),
            ) => {
                if alt && !shift {
                    return false;
                }
                let column = alt && shift;
                let previous_column = self
                    .editing
                    .block
                    .filter(|b| column && b.column)
                    .map(|b| b.head.1);
                let starting_x = previous_column
                    .unwrap_or_else(|| cell_at(&self.lines[self.row], self.col, self.tab));
                let mut column_head = None;
                let anchor = (self.row, if column { starting_x } else { self.col });
                let last = self.lines.len() - 1;
                let limit = self.line_len();
                match base {
                    Home => {
                        if ctrl {
                            self.row = 0;
                        }
                        self.col = 0;
                    }
                    End => {
                        if ctrl {
                            self.row = last;
                        }
                        self.col = self.line_len();
                    }
                    Left if column => {
                        let next = if self.col == limit
                            && starting_x > cell_at(&self.lines[self.row], self.col, self.tab)
                        {
                            starting_x.saturating_sub(1)
                        } else {
                            cell_at(&self.lines[self.row], self.col.saturating_sub(1), self.tab)
                        };
                        self.col = index_at(&self.lines[self.row], next, self.tab);
                        column_head = Some(next);
                    }
                    Right if column => {
                        let next = if self.col >= limit {
                            starting_x + 1
                        } else {
                            cell_at(&self.lines[self.row], self.col + 1, self.tab)
                        };
                        self.col = index_at(&self.lines[self.row], next, self.tab);
                        column_head = Some(next);
                    }
                    Left if ctrl => {
                        while self.col > 0 {
                            self.left();
                            if self.col == 0
                                || self.lines[self.row]
                                    .chars()
                                    .nth(self.col - 1)
                                    .is_some_and(char::is_whitespace)
                            {
                                break;
                            }
                        }
                    }
                    Right if ctrl => {
                        let mut chars = self.lines[self.row].chars().skip(self.col).peekable();
                        while chars.next_if(|c| !c.is_whitespace()).is_some() {
                            self.col += 1;
                        }
                        while chars.next_if(|c| c.is_whitespace()).is_some() {
                            self.col += 1;
                        }
                    }
                    Left => self.left(),
                    Right => self.right(),
                    Up | Down | PageUp | PageDown => {
                        let n = if matches!(base, PageUp | PageDown) {
                            rows.max(1)
                        } else {
                            1
                        };
                        self.row = if matches!(base, Up | PageUp) {
                            self.row.saturating_sub(n)
                        } else {
                            (self.row + n).min(last)
                        };
                        self.col = index_at(&self.lines[self.row], starting_x, self.tab);
                        column_head = Some(starting_x);
                    }
                    _ => unreachable!(),
                }
                if shift {
                    let head = (
                        self.row,
                        if column {
                            column_head.unwrap_or_else(|| {
                                cell_at(&self.lines[self.row], self.col, self.tab)
                            })
                        } else {
                            self.col
                        },
                    );
                    let anchor = self
                        .editing
                        .block
                        .filter(|b| b.column == column)
                        .map_or(anchor, |b| b.anchor);
                    self.editing.block = (anchor != head).then_some(Block {
                        anchor,
                        head,
                        column,
                    });
                } else if !self.persistent_blocks {
                    self.editing.block = None;
                }
            }
            _ => return false,
        }
        self.ensure_visible(rows.max(1));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stream_text_preserves_mixed_endings_and_unmark_leaves_the_cursor() {
        let dir = crate::platform::fs::TestScratchDir::new();
        let path = dir.file("mixed");
        std::fs::write(&path, b"first\r\nsecond\rlast").unwrap();
        let mut ed = Editor::open(&path, 4, false, false).unwrap();
        ed.row = 1;
        ed.col = 2;
        let ctrl = |c| Key {
            base: BaseKey::Char(c),
            ctrl: true,
            alt: false,
            shift: false,
        };
        ed.on_key(ctrl('a'), 8);
        assert_eq!(ed.clipboard_block().unwrap().text, "first\r\nsecond\rlast");
        ed.on_key(ctrl('u'), 8);
        assert!(ed.clipboard_block().is_none());
        assert_eq!((ed.row, ed.col), (1, 2));
        assert!(!ed.is_modified());
    }
}
