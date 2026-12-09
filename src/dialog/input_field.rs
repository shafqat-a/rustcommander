//! Single-line edit and dropdown-list controls used by the item-based dialog.
use super::{Control, Dialog, ItemId};
use crate::{
    cmdline::CmdLine,
    keys::{BaseKey, Key},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub items: Vec<String>,
    pub selected: usize,
    pub(crate) preview: Option<usize>,
}

impl Choice {
    pub(crate) fn on_key(&mut self, key: Key) -> bool {
        let last = self.items.len() - 1;
        if self.preview.is_some() && matches!(key.base, BaseKey::Esc | BaseKey::F(10)) {
            self.preview = None;
            return true;
        }
        if key.base == BaseKey::F(4)
            || (key.alt && key.base == BaseKey::Down)
            || (!key.ctrl && !key.alt && key.base == BaseKey::Char(' '))
        {
            if let Some(i) = self.preview.take() {
                self.selected = i;
            } else {
                self.preview = Some(self.selected);
            }
            return true;
        }
        if let Some(i) = self.preview {
            if matches!(key.base, BaseKey::Tab | BaseKey::BackTab) {
                self.selected = i;
                self.preview = None;
                return false;
            }
            if key.base == BaseKey::Enter {
                self.selected = i;
                self.preview = None;
                return true;
            }
            if let BaseKey::Char(c) = key.base {
                if let Some(i) = self.items.iter().position(|label| {
                    crate::interf::hotkey_char(label) == Some(c.to_ascii_lowercase())
                }) {
                    self.selected = i;
                    self.preview = None;
                }
                return true;
            }
        }
        if key.ctrl || key.alt || key.shift {
            return false;
        }
        let old = self.preview.unwrap_or(self.selected);
        let value = match key.base {
            BaseKey::Left | BaseKey::Up => {
                if old == 0 {
                    last
                } else {
                    old - 1
                }
            }
            BaseKey::Right | BaseKey::Down => (old + 1) % self.items.len(),
            BaseKey::Home => 0,
            BaseKey::End => last,
            _ => return false,
        };
        if self.preview.is_some() {
            self.preview = Some(value);
        } else {
            self.selected = value;
        }
        true
    }
}

impl Dialog {
    pub(crate) fn first_edit_text(&self) -> Option<&str> {
        self.items.iter().find_map(|item| match &item.control {
            Control::Edit(edit) => Some(edit.text.as_str()),
            _ => None,
        })
    }
    pub(crate) fn replace_first_edit(&mut self, text: &str) {
        for (index, item) in self.items.iter_mut().enumerate() {
            if let Control::Edit(edit) = &mut item.control {
                edit.clear();
                edit.insert(text);
                self.focused = Some(ItemId(index));
                break;
            }
        }
    }

    pub fn paste(&mut self, text: &str) {
        self.clear_mouse_capture();
        let Some(ItemId(i)) = self.focused else {
            return;
        };
        if let Control::Edit(edit) = &mut self.items[i].control {
            edit.remove_marked_text();
            edit.insert(text.split(['\r', '\n']).next().unwrap_or(""));
        }
    }

    pub(crate) fn field_key(&mut self, key: Key) -> bool {
        let Some(ItemId(i)) = self.focused else {
            return false;
        };
        match &mut self.items[i].control {
            Control::Edit(edit) => edit_key(edit, key),
            Control::Combo(choice) => choice.on_key(key),
            _ => false,
        }
    }
}

fn edit_key(edit: &mut CmdLine, key: Key) -> bool {
    if key.alt {
        return false;
    }
    if key.ctrl && matches!(key.base, BaseKey::Char('a' | 'A')) {
        edit.cursor = edit.text.chars().count();
        edit.clear_mark();
        edit.extend_mark(0);
        return true;
    }
    let old = edit.cursor;
    match key.base {
        BaseKey::Left => edit.left(),
        BaseKey::Right => edit.right(),
        BaseKey::Home => edit.cursor = 0,
        BaseKey::End => edit.cursor = edit.text.chars().count(),
        BaseKey::Backspace => {
            if !edit.remove_marked_text() {
                edit.backspace();
            }
            return true;
        }
        BaseKey::Delete => {
            if !edit.remove_marked_text() {
                edit.delete();
            }
            return true;
        }
        BaseKey::Char(c) if !key.ctrl => {
            edit.remove_marked_text();
            edit.insert(&c.to_string());
            return true;
        }
        _ => return false,
    }
    if key.shift {
        edit.extend_mark(old);
    } else {
        edit.clear_mark();
    }
    true
}
