//! Indexed access for the native SendDlgMessage ABI.
use super::{Control, Dialog, ItemId};
impl Dialog {
    pub(crate) fn native_focus(&mut self, index: usize) -> bool {
        let id = ItemId(index);
        if index >= self.items.len() || !self.focusable(id) {
            return false;
        }
        self.focused = Some(id);
        true
    }
    pub(crate) fn native_text(&self, index: usize) -> Option<&str> {
        let item = self.items.get(index)?;
        Some(match &item.control {
            Control::Edit(edit) => &edit.text,
            _ => &item.label,
        })
    }
    pub(crate) fn native_set_text(&mut self, index: usize, text: &str) -> bool {
        let Some(item) = self.items.get_mut(index) else {
            return false;
        };
        match &mut item.control {
            Control::Edit(edit) => {
                edit.clear();
                edit.insert(text);
            }
            _ => item.label = text.into(),
        }
        true
    }
    pub(crate) fn native_list_position(&self, index: usize) -> Option<(isize, isize)> {
        let Control::ListBox(list) = &self.items.get(index)?.control else {
            return None;
        };
        Some(list.native_position())
    }
    pub(crate) fn native_list_select(
        &mut self,
        index: usize,
        position: (isize, isize),
    ) -> Option<isize> {
        let Control::ListBox(list) = &mut self.items.get_mut(index)?.control else {
            return None;
        };
        list.native_select(position.0, position.1);
        Some(list.native_position().0)
    }
    pub(crate) fn native_radio(&self, index: usize) -> Option<(usize, bool)> {
        let Control::Radio { group, option } = self.items.get(index)?.control else {
            return None;
        };
        Some((group, self.radio_selections[group] == Some(option)))
    }
    pub(crate) fn native_radio_select(&mut self, index: usize, clear: bool) -> Option<usize> {
        let Control::Radio { group, option } = self.items.get(index)?.control else {
            return None;
        };
        let old = self.items.iter().position(|i| matches!(i.control,Control::Radio{group:g,option:o} if group == g && self.radio_selections[g] == Some(o)));
        self.radio_selections[group] = (!clear).then_some(option);
        old
    }
    pub(crate) fn native_check(&mut self, index: usize, change: Option<bool>) -> Option<bool> {
        let Control::Checkbox(value) = &mut self.items.get_mut(index)?.control else {
            return None;
        };
        let old = *value;
        if let Some(new) = change {
            *value = new;
        }
        Some(old)
    }
}
