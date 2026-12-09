//! Command-line editing and history navigation for the panel screen.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CmdLine {
    pub text: String,
    pub cursor: usize,
    history_pos: Option<usize>,
    history_draft: String,
    completion_prefix: Option<String>,
    mark: Option<(usize, usize)>,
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
        }
    }
    pub fn clear(&mut self) {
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
                    pos.saturating_add_signed(delta)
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
