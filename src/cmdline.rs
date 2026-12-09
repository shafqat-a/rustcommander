//! Command-line editing and history navigation for the panel screen.

pub(crate) mod prompt;

use std::time::{Duration, Instant};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CmdLine {
    pub text: String,
    pub cursor: usize,
    history_pos: Option<usize>,
    history_draft: String,
    completion_prefix: Option<String>,
    mark: Option<(usize, usize)>,
    mouse_view_start: usize,
    last_press: Option<(Instant, usize, u8)>,
}

impl CmdLine {
    pub fn new() -> Self {
        Self {
            text: String::new(),
            cursor: 0,
            history_pos: None,
            history_draft: String::new(),
            completion_prefix: None,
            mark: None,
            mouse_view_start: 0,
            last_press: None,
        }
    }
    /// Byte and character offsets of the first grapheme visible in the field.
    pub(crate) fn visible_start(&self, room: usize) -> (usize, usize) {
        let mut cursor = 0;
        let mut caret_byte = self.text.len();
        let mut caret_width = 1;
        for (byte, glyph) in self.text.grapheme_indices(true) {
            let next = cursor + glyph.chars().count();
            if self.cursor < next {
                caret_byte = byte;
                caret_width = UnicodeWidthStr::width(glyph).max(1);
                break;
            }
            cursor = next;
        }

        let mut first_byte = caret_byte;
        let mut first_char = cursor;
        let mut used = caret_width;
        for (byte, glyph) in self.text[..caret_byte].grapheme_indices(true).rev() {
            used += UnicodeWidthStr::width(glyph);
            if used > room || byte < self.mouse_view_start {
                break;
            }
            first_byte = byte;
            first_char -= glyph.chars().count();
        }
        (first_byte, first_char)
    }

    pub(crate) fn reset_mouse(&mut self) {
        self.last_press = None;
        self.mouse_view_start = 0;
    }

    pub(crate) fn point(
        &mut self,
        cell: usize,
        room: usize,
        left_press: bool,
        persistent: bool,
        dividers: &str,
    ) {
        let (start, mut index) = self.visible_start(room);
        let mut column = 0;
        for glyph in self.text[start..].graphemes(true) {
            column += glyph.width();
            if column > cell {
                break;
            }
            index += glyph.chars().count();
        }
        self.mouse_view_start = start;
        self.cursor = index;
        self.end_completion();
        if !persistent {
            self.clear_mark();
        }
        let previous = self.last_press.take();
        if left_press {
            let now = Instant::now();
            let count = previous
                .filter(|(time, old_cell, _)| {
                    *old_cell == cell && now.duration_since(*time) <= Duration::from_millis(500)
                })
                .map_or(1, |(_, _, count)| count + 1);
            if count == 3 {
                self.mark = Some((0, self.text.chars().count())).filter(|(_, end)| *end > 0);
            } else {
                self.last_press = Some((now, cell, count));
                if count == 2 {
                    if let Some(word) = self.word_at_cursor(dividers) {
                        self.mark = Some(word);
                    }
                }
            }
        }
    }

    fn word_at_cursor(&self, dividers: &str) -> Option<(usize, usize)> {
        let chars: Vec<_> = self.text.chars().collect();
        let pos = self.cursor.min(chars.len());
        let separator = |c: &char| c.is_whitespace() || dividers.contains(*c);
        let mut start = chars[..pos]
            .iter()
            .rposition(separator)
            .map_or(0, |i| i + 1);
        let mut end = chars[pos..]
            .iter()
            .position(separator)
            .map_or(chars.len(), |i| pos + i);
        if start == end {
            if chars.get(pos).is_some_and(|c| !c.is_whitespace()) {
                end += 1;
            } else if start > 0 && !chars[start - 1].is_whitespace() {
                start -= 1;
            }
        }
        (start < end).then_some((start, end))
    }

    pub fn clear(&mut self) {
        self.reset_mouse();
        self.text.clear();
        self.cursor = 0;
        self.reset_history_navigation();
        self.clear_mark();
    }
    pub(crate) fn reset_history_navigation(&mut self) {
        self.end_completion();
        self.history_pos = None;
        self.history_draft.clear();
    }
    pub(crate) fn end_completion(&mut self) {
        self.completion_prefix = None;
    }

    pub(crate) fn complete_from_history(&mut self, entries: &[String]) {
        let prefix = self.completion_prefix.get_or_insert_with(|| {
            self.history_pos = None;
            self.history_draft.clone_from(&self.text);
            self.text.clone()
        });
        let start = self.history_pos.map_or(0, |pos| pos + 1).min(entries.len());
        let prefix_len = prefix.chars().count();
        let folded = prefix.to_lowercase();
        for index in (start..entries.len()).chain(0..start) {
            let line = &entries[index];
            if line == prefix || !line.to_lowercase().starts_with(&folded) {
                continue;
            }
            self.text.clone_from(line);
            self.cursor = line.chars().count();
            self.mark = (self.cursor > prefix_len).then_some((prefix_len, self.cursor));
            self.history_pos = Some(index);
            return;
        }
        self.clear_mark();
    }

    pub fn step_history(&mut self, entries: &[String], older: bool) {
        if entries.is_empty() {
            return;
        }
        self.history_pos = match (self.history_pos, older) {
            (None, true) => {
                self.history_draft.clone_from(&self.text);
                Some(0)
            }
            (None, false) => return,
            (Some(pos), true) => Some((pos + 1).min(entries.len() - 1)),
            (Some(pos), false) => pos.checked_sub(1),
        };
        if let Some(line) = self.history_pos.and_then(|pos| entries.get(pos)) {
            self.text.clone_from(line);
        } else {
            self.text = std::mem::take(&mut self.history_draft);
        }
        self.cursor = self.text.chars().count();
        self.clear_mark();
    }
    pub fn selection(&self) -> Option<std::ops::Range<usize>> {
        let (a, b) = self.mark?;
        Some(a.min(b)..a.max(b))
    }

    pub fn clear_mark(&mut self) {
        self.mark = None;
    }

    pub fn extend_mark(&mut self, previous_cursor: usize) {
        let anchor = match self.mark {
            Some((start, end)) if end == previous_cursor => start,
            _ => previous_cursor,
        };
        self.mark = (anchor != self.cursor).then_some((anchor, self.cursor));
    }

    pub fn remove_marked_text(&mut self) -> bool {
        let Some(range) = self.selection() else {
            return false;
        };
        self.text.replace_range(
            byte_at(&self.text, range.start)..byte_at(&self.text, range.end),
            "",
        );
        self.cursor = range.start;
        self.clear_mark();
        true
    }

    fn shift_mark(&mut self, at: usize, delta: isize) {
        if let Some((start, end)) = self.mark {
            let adjust = |pos: usize| {
                if pos > at {
                    pos.saturating_add_signed(delta).max(at)
                } else {
                    pos
                }
            };
            let (start, end) = (adjust(start), adjust(end));
            self.mark = (start != end).then_some((start, end));
        }
    }

    pub fn insert(&mut self, s: &str) {
        self.end_completion();
        let i = byte_at(&self.text, self.cursor);
        self.text.insert_str(i, s);
        let len = s.chars().count();
        self.shift_mark(self.cursor, len as isize);
        self.cursor += len;
    }
    pub fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let c = self.cursor - 1;
        let s = byte_at(&self.text, c);
        let e = byte_at(&self.text, c + 1);
        self.text.replace_range(s..e, "");
        self.shift_mark(c, -1);
        self.cursor = c;
    }
    pub fn delete(&mut self) {
        if self.cursor >= self.text.chars().count() {
            return;
        }
        let s = byte_at(&self.text, self.cursor);
        let e = byte_at(&self.text, self.cursor + 1);
        self.text.replace_range(s..e, "");
        self.shift_mark(self.cursor, -1);
    }
    pub(crate) fn delete_word(&mut self, backwards: bool, dividers: &str) {
        let chars: Vec<_> = self.text.chars().collect();
        let cursor = self.cursor.min(chars.len());
        let range = if backwards {
            let start = (1..cursor)
                .rev()
                .find(|&i| {
                    dividers.contains(chars[i - 1])
                        || chars[i].is_whitespace() != chars[i - 1].is_whitespace()
                })
                .unwrap_or(0);
            start..cursor
        } else {
            let end = (cursor + 1..chars.len())
                .find(|&i| {
                    dividers.contains(chars[i])
                        || (chars[i - 1].is_whitespace() && !chars[i].is_whitespace())
                })
                .unwrap_or(chars.len());
            cursor..end
        };
        self.text.replace_range(
            byte_at(&self.text, range.start)..byte_at(&self.text, range.end),
            "",
        );
        self.cursor = range.start;
        self.shift_mark(range.start, -(range.len() as isize));
        self.end_completion();
    }

    /// Far Edit uses punctuation boundaries and the transition out of a blank run.
    pub fn move_word(&mut self, forward: bool, dividers: &str) {
        let chars: Vec<_> = self.text.chars().collect();
        let divides = |c| c == '\0' || dividers.contains(c);
        let at_boundary = |i: usize| {
            let prev = chars[i - 1];
            let next = chars[i];
            if !next.is_whitespace() && prev.is_whitespace() {
                return true;
            }
            if forward {
                divides(next) && !divides(prev)
            } else {
                !next.is_whitespace() && !divides(next) && divides(prev)
            }
        };
        self.cursor = if forward {
            (self.cursor.saturating_add(1)..chars.len())
                .find(|&i| at_boundary(i))
                .unwrap_or(chars.len())
        } else {
            (1..self.cursor.min(chars.len()))
                .rev()
                .find(|&i| at_boundary(i))
                .unwrap_or(0)
        };
    }
    pub fn left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }
    pub fn right(&mut self) {
        if self.cursor < self.text.chars().count() {
            self.cursor += 1;
        }
    }
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

fn byte_at(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(i, _)| i)
        .unwrap_or(s.len())
}

/// Handle standalone Far directory commands. Shell syntax that needs expansion
/// or combines commands is passed intact to the configured shell.
#[cfg(target_os = "linux")]
pub(crate) fn directory_command(app: &mut crate::App, line: &str, cwd: &std::path::Path) -> bool {
    use crate::platform::{env, fs};
    let (command, args) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    let command = command.to_ascii_lowercase();
    let args = args.trim();
    match command.as_str() {
        "popd" if args.is_empty() => {
            if let Some(path) = app.directory_stack.pop() {
                if fs::is_dir(&path) {
                    app.enter_dir(path);
                } else {
                    crate::actions::warn(
                        app,
                        "Directory",
                        &format!("Cannot enter {}", path.display()),
                    );
                }
            }
        }
        "clrd" if args.is_empty() => app.directory_stack.clear(),
        "pushd" if args.is_empty() => app.directory_stack.push(cwd.to_owned()),
        "pushd" | "chdir" | "cd" => {
            let Some(name) = literal_directory(args) else {
                return false;
            };
            let path = if args.is_empty() || args == "~" {
                env::home()
            } else if args.starts_with("~/") {
                env::home().join(&name[2..])
            } else {
                cwd.join(name)
            };
            match fs::get_long_path_name(&path) {
                Ok(target) if fs::is_dir(&target) => {
                    if command == "pushd" {
                        app.directory_stack.push(cwd.to_owned());
                    }
                    app.enter_dir(target);
                }
                _ => crate::actions::warn(
                    app,
                    "Directory",
                    &format!("Cannot enter {}", path.display()),
                ),
            }
        }
        _ => return false,
    }
    true
}

#[cfg(target_os = "linux")]
fn literal_directory(input: &str) -> Option<String> {
    let mut text = String::new();
    let mut quote = None;
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if q == c => quote = None,
            (None, q @ ('\'' | '"')) => quote = Some(q),
            (Some('\''), c) => text.push(c),
            (None, '\\') => text.push(chars.next()?),
            (Some('"'), '\\') => {
                let next = chars.next()?;
                if !matches!(next, '"' | '\\' | '$' | '`') {
                    text.push('\\');
                }
                text.push(next);
            }
            (_, '$' | '`' | '\n' | '\r') => return None,
            (None, '&' | ';' | '|' | '<' | '>' | '(' | ')' | '*' | '?' | '[' | '#' | '{' | '}') => {
                return None
            }
            _ => text.push(c),
        }
    }
    quote.is_none().then_some(text)
}
