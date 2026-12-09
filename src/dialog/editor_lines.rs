//! Far emulates a fixed-height command editor with a block of adjacent DIF_EDITOR edits.
use super::{Control, Dialog, DialogBuilder, DialogItem, ItemId};
use crate::{
    cmdline::CmdLine,
    keys::{BaseKey, Key},
};
use std::ops::Range;

impl DialogBuilder {
    pub fn editor_lines(&mut self, initial: &[&str]) -> Vec<ItemId> {
        assert!(!initial.is_empty());
        let start = self.dialog.items.len();
        let ids = initial
            .iter()
            .map(|line| {
                let mut edit = CmdLine::new();
                edit.text = (*line).into();
                self.push("", Control::Edit(edit))
            })
            .collect();
        self.dialog
            .editor_groups
            .push(start..self.dialog.items.len());
        ids
    }
}

fn edit(item: &mut DialogItem) -> &mut CmdLine {
    let Control::Edit(edit) = &mut item.control else {
        unreachable!()
    };
    edit
}

impl Dialog {
    fn editor_group(&self) -> Option<Range<usize>> {
        let id = self.focused?;
        self.editor_groups
            .iter()
            .find(|group| group.contains(&id.0))
            .cloned()
    }

    pub(super) fn tab(&mut self, forward: bool) {
        if let Some(group) = self.editor_group() {
            self.focused = Some(ItemId(if forward { group.end - 1 } else { group.start }));
        }
        self.move_focus(forward, true);
        if !forward {
            if let Some(group) = self.editor_group() {
                let row = self.focused.unwrap().0;
                let best = (group.start..=row).rev().filter(|&i| self.focusable(ItemId(i)))
                    .find(|&i| matches!(&self.items[i].control, Control::Edit(v) if !v.text.is_empty()))
                    .or_else(|| group.into_iter().find(|&i| self.focusable(ItemId(i))));
                self.focused = best.map(ItemId);
            }
        }
    }

    pub(super) fn editor_key(&mut self, key: Key) -> bool {
        use BaseKey::*;
        let Some(group) = self.editor_group() else {
            return false;
        };
        let row = self.focused.unwrap().0;
        let last = group.end - 1;
        let col = edit(&mut self.items[row]).cursor;
        match (key.ctrl, key.alt, key.shift, key.base) {
            (false, false, false, PageUp | PageDown) => {
                let mut enabled = group.filter(|&i| self.focusable(ItemId(i)));
                let target = if key.base == PageDown {
                    enabled.next_back()
                } else {
                    enabled.next()
                };
                self.focused = target.map(ItemId);
            }
            (false, false, false, Up | Down) => {
                self.move_focus(key.base == Down, false);
                if self.editor_group().is_some() {
                    let i = self.focused.unwrap().0;
                    let next = edit(&mut self.items[i]);
                    next.cursor = col.min(next.text.chars().count());
                    next.clear_mark();
                }
            }
            (false, false, false, Enter) => {
                if !edit(&mut self.items[last]).text.is_empty() {
                    return true;
                }
                let line = edit(&mut self.items[row]);
                let at = line
                    .text
                    .char_indices()
                    .nth(col)
                    .map_or(line.text.len(), |(at, _)| at);
                let suffix = line.text.split_off(at);
                line.clear_mark();
                line.cursor = 0;
                if row < last {
                    let mut next_text = suffix;
                    for item in &mut self.items[row + 1..=last] {
                        let next = edit(item);
                        std::mem::swap(&mut next.text, &mut next_text);
                        next.clear_mark();
                        next.cursor = 0;
                    }
                }
                self.move_focus(true, false);
            }
            (false, false, false, Backspace)
                if row > group.start
                    && col == 0
                    && edit(&mut self.items[row]).selection().is_none() =>
            {
                let prev_col = edit(&mut self.items[row - 1]).text.chars().count();
                self.join_editor_lines(row - 1, last);
                self.focused = Some(ItemId(row - 1));
                edit(&mut self.items[row - 1]).cursor = prev_col;
            }
            (false, false, false, Delete) if row < last => {
                let line = edit(&mut self.items[row]);
                if line.selection().is_some() || col < line.text.chars().count() {
                    return false;
                }
                self.join_editor_lines(row, last);
            }
            (true, false, false, Char('y' | 'Y')) => {
                self.delete_editor_line(row, last);
                let line = edit(&mut self.items[row]);
                line.cursor = col.min(line.text.chars().count());
            }
            _ => return false,
        }
        true
    }

    fn join_editor_lines(&mut self, row: usize, last: usize) {
        let next = std::mem::take(&mut edit(&mut self.items[row + 1]).text);
        let line = edit(&mut self.items[row]);
        line.text.push_str(&next);
        line.clear_mark();
        self.delete_editor_line(row + 1, last);
    }

    fn delete_editor_line(&mut self, row: usize, last: usize) {
        let mut next_text = String::new();
        for item in self.items[row..=last].iter_mut().rev() {
            let next = edit(item);
            std::mem::swap(&mut next.text, &mut next_text);
            next.cursor = 0;
            next.clear_mark();
        }
    }
}
