//! Item-based focus and draft state for Far dialogs.
mod input_field;
pub use input_field::Choice;

use crate::{
    interf,
    keys::{BaseKey, Key},
    widgets::{Done, WidgetOut},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemId(usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonRole {
    Accept,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Control {
    Edit(crate::cmdline::CmdLine),
    Combo(Choice),
    Label,
    Separator,
    Checkbox(bool),
    Button(ButtonRole),
}

#[derive(Debug, Clone)]
pub struct DialogItem {
    pub label: String,
    pub control: Control,
    pub indent: u16,
    disabled: bool,
    enabled_by: Option<ItemId>,
}

#[derive(Debug, Clone)]
pub struct Dialog {
    pub id: String,
    pub title: String,
    pub width: u16,
    items: Vec<DialogItem>,
    default: Option<ItemId>,
    focused: Option<ItemId>,
}

/// Accepted values in declaration order and the control that closed the dialog.
#[derive(Clone, Debug)]
pub struct DialogResult {
    pub id: String,
    pub control: ItemId,
    pub checks: Vec<bool>,
    pub texts: Vec<String>,
    pub combos: Vec<usize>,
}

pub struct DialogBuilder {
    dialog: Dialog,
}
impl DialogBuilder {
    pub fn new(id: &str, title: &str, width: u16) -> Self {
        Self {
            dialog: Dialog {
                id: id.into(),
                title: title.into(),
                width,
                items: Vec::new(),
                default: None,
                focused: None,
            },
        }
    }
    fn push(&mut self, label: &str, control: Control) -> ItemId {
        let id = ItemId(self.dialog.items.len());
        self.dialog.items.push(DialogItem {
            label: label.into(),
            control,
            indent: 0,
            disabled: false,
            enabled_by: None,
        });
        id
    }
    pub fn label(&mut self, label: &str) -> ItemId {
        self.push(label, Control::Label)
    }
    pub fn edit(&mut self, label: &str, initial: &str) -> ItemId {
        let mut value = crate::cmdline::CmdLine::new();
        value.insert(initial);
        value.extend_mark(0);
        self.push(label, Control::Edit(value))
    }
    pub fn combo(&mut self, label: &str, items: Vec<String>, selected: usize) -> ItemId {
        assert!(selected < items.len());
        self.push(
            label,
            Control::Combo(Choice {
                items,
                selected,
                preview: None,
            }),
        )
    }
    pub fn separator(&mut self) -> ItemId {
        self.push("", Control::Separator)
    }
    pub fn checkbox(&mut self, label: &str, value: bool) -> ItemId {
        self.push(label, Control::Checkbox(value))
    }
    pub fn button(&mut self, label: &str, role: ButtonRole) -> ItemId {
        self.push(label, Control::Button(role))
    }
    pub fn set_default(&mut self, id: ItemId) {
        assert!(matches!(
            self.dialog.items[id.0].control,
            Control::Button(_)
        ));
        self.dialog.default = Some(id);
    }
    pub fn set_disabled(&mut self, id: ItemId, disabled: bool) {
        self.dialog.items[id.0].disabled = disabled;
    }
    pub fn indent(&mut self, id: ItemId, cells: u16) {
        self.dialog.items[id.0].indent = cells;
    }
    /// Far's LinkFlags(parent, target, DIF_DISABLE). The target keeps its draft value.
    pub fn link_disable(&mut self, parent: ItemId, target: ItemId) {
        assert!(
            matches!(
                self.dialog.items[parent.0].control,
                Control::Checkbox(_) | Control::Combo(_)
            ) && parent != target
        );
        self.dialog.items[target.0].enabled_by = Some(parent);
    }
    pub fn ok_cancel(&mut self) {
        self.ok_cancel_with(&crate::lang::msg("MOk"), &crate::lang::msg("MCancel"));
    }
    pub fn ok_cancel_with(&mut self, accept: &str, cancel: &str) {
        self.push("", Control::Separator);
        let ok = self.button(accept, ButtonRole::Accept);
        self.set_default(ok);
        self.button(cancel, ButtonRole::Cancel);
    }
    pub fn build(mut self) -> Dialog {
        self.dialog.focused = self.dialog.first_focusable();
        self.dialog
    }
}

impl Dialog {
    pub fn items(&self) -> impl DoubleEndedIterator<Item = (ItemId, &DialogItem)> {
        self.items
            .iter()
            .enumerate()
            .map(|(i, item)| (ItemId(i), item))
    }
    pub fn focus(&self) -> Option<ItemId> {
        self.focused
    }
    pub(crate) fn default_button(&self) -> Option<ItemId> {
        self.default
    }
    pub fn enabled(&self, id: ItemId) -> bool {
        let item = &self.items[id.0];
        !item.disabled
            && item
                .enabled_by
                .is_none_or(|p| match &self.items[p.0].control {
                    Control::Checkbox(v) => *v,
                    Control::Combo(c) => c.selected != 0,
                    _ => false,
                })
    }
    fn first_focusable(&self) -> Option<ItemId> {
        self.items()
            .map(|(id, _)| id)
            .find(|&id| self.focusable(id))
    }
    fn focusable(&self, id: ItemId) -> bool {
        self.enabled(id)
            && matches!(
                self.items[id.0].control,
                Control::Button(_) | Control::Checkbox(_) | Control::Edit(_) | Control::Combo(_)
            )
    }
    pub fn checks(&self) -> Vec<bool> {
        self.items
            .iter()
            .filter_map(|i| match i.control {
                Control::Checkbox(v) => Some(v),
                _ => None,
            })
            .collect()
    }
    fn move_focus(&mut self, next: bool) {
        let count = self.items.len();
        let mut idx = self
            .focused
            .map_or(if next { count.saturating_sub(1) } else { 0 }, |i| i.0);
        for _ in 0..count {
            idx = if next {
                (idx + 1) % count
            } else {
                (idx + count - 1) % count
            };
            if self.focusable(ItemId(idx)) {
                self.focused = Some(ItemId(idx));
                break;
            }
        }
    }
    fn close(&self, id: ItemId) -> WidgetOut {
        if !self.enabled(id) {
            return WidgetOut::Stay;
        }
        if self.items[id.0].control == Control::Button(ButtonRole::Cancel) {
            WidgetOut::Cancel
        } else {
            WidgetOut::Done(Done::Dialog(DialogResult {
                id: self.id.clone(),
                control: id,
                checks: self.checks(),
                texts: self
                    .items
                    .iter()
                    .filter_map(|i| match &i.control {
                        Control::Edit(v) => Some(v.text.clone()),
                        _ => None,
                    })
                    .collect(),
                combos: self
                    .items
                    .iter()
                    .filter_map(|i| match &i.control {
                        Control::Combo(v) => Some(v.selected),
                        _ => None,
                    })
                    .collect(),
            }))
        }
    }
    fn activate(&mut self, id: ItemId) -> WidgetOut {
        if !self.focusable(id) {
            return WidgetOut::Stay;
        }
        self.focused = Some(id);
        match &mut self.items[id.0].control {
            Control::Checkbox(value) => {
                *value = !*value;
                WidgetOut::Stay
            }
            Control::Button(_) => self.close(id),
            Control::Edit(_) | Control::Combo(_) | Control::Label | Control::Separator => {
                WidgetOut::Stay
            }
        }
    }
    pub fn on_key(&mut self, key: Key) -> WidgetOut {
        use BaseKey::*;
        if self.field_key(key) {
            return WidgetOut::Stay;
        }
        match (key.ctrl, key.alt, key.shift, key.base) {
            (false, false, false, Esc | F(10)) => return WidgetOut::Cancel,
            (false, false, false, Tab | Down | Right) => self.move_focus(true),
            (false, false, _, BackTab)
            | (false, false, true, Tab)
            | (false, false, false, Up | Left) => self.move_focus(false),
            (false, false, false, Home) => {
                self.focused = self.first_focusable();
            }
            (ctrl, false, false, Enter) => {
                let focused_button = self
                    .focused
                    .filter(|id| matches!(self.items[id.0].control, Control::Button(_)));
                let target = if ctrl {
                    self.default
                } else {
                    focused_button.or(self.default).or(self.focused)
                };
                return target.map_or(WidgetOut::Stay, |id| self.close(id));
            }
            (false, false, false, Char(' ')) => {
                if let Some(id) = self.focused {
                    return self.activate(id);
                }
            }
            (false, _, _, Char(c)) => {
                let hot = self.items().find_map(|(id, item)| {
                    if !interf::hotkey_char(&item.label).is_some_and(|k| k.eq_ignore_ascii_case(&c))
                    {
                        return None;
                    }
                    if self.focusable(id) {
                        return Some(id);
                    }
                    if item.control == Control::Label {
                        let next = ItemId(id.0 + 1);
                        if next.0 < self.items.len() && self.focusable(next) {
                            return Some(next);
                        }
                    }
                    None
                });
                if let Some(id) = hot {
                    return self.activate(id);
                }
            }
            _ => {}
        }
        WidgetOut::Stay
    }
}

pub(crate) fn render(
    dialog: &Dialog,
    area: ratatui::layout::Rect,
    buf: &mut ratatui::buffer::Buffer,
    pal: &crate::palette::Palette,
) {
    use unicode_width::UnicodeWidthStr;
    let fields: Vec<_> = dialog
        .items()
        .filter(|(_, i)| !matches!(i.control, Control::Button(_)))
        .collect();
    let buttons: Vec<_> = dialog
        .items()
        .filter(|(_, i)| matches!(i.control, Control::Button(_)))
        .collect();
    let borders_and_buttons = 2 + usize::from(!buttons.is_empty());
    let height = (fields.len() + borders_and_buttons).min(usize::from(area.height)) as u16;
    let rect = interf::center(area, dialog.width.min(area.width), height);
    if rect.width < 6 || rect.height < 3 {
        return;
    }
    interf::fill(buf, rect, pal.dialog);
    interf::box_single(buf, rect, pal.dialog);
    interf::title_on_top(buf, rect, &dialog.title, pal.dialog);
    let room = usize::from(rect.height).saturating_sub(borders_and_buttons);
    let first = fields
        .iter()
        .position(|(id, _)| Some(*id) == dialog.focus())
        .map_or(0, |n| (n + 1).saturating_sub(room));
    let mut popup = None;
    for (row, (id, item)) in fields.into_iter().skip(first).take(room).enumerate() {
        let indent = item.indent.min(rect.width - 5);
        let x = rect.x + 2 + indent;
        let y = rect.y + 1 + row as u16;
        if item.control == Control::Separator {
            interf::hline_single(buf, rect.x + 1, y, rect.width - 2, pal.dialog);
            continue;
        }
        let enabled = dialog.enabled(id);
        let style = if !enabled {
            pal.dialog_disabled
        } else if dialog.focus() == Some(id) {
            pal.dialog_edit_sel
        } else {
            pal.dialog
        };
        let hot = if enabled {
            pal.dialog_hot
        } else {
            pal.dialog_disabled
        };
        if matches!(item.control, Control::Edit(_) | Control::Combo(_)) {
            let limit = rect.x + rect.width - 2;
            let mut start =
                interf::put_hotkey(buf, x, y, limit.saturating_sub(x), &item.label, style, hot);
            if !item.label.is_empty() {
                start = start.saturating_add(1);
            }
            let width = limit.saturating_sub(start);
            match &item.control {
                Control::Edit(edit) => {
                    draw_edit(
                        edit,
                        buf,
                        start,
                        y,
                        width,
                        dialog.focus() == Some(id),
                        enabled,
                        pal,
                    );
                }
                Control::Combo(choice) => {
                    let value = interf::strip_hotkey(&choice.items[choice.selected]);
                    interf::put_clip(
                        buf,
                        start,
                        y,
                        width,
                        &interf::pad_fit(&value, width as usize, false),
                        style,
                    );
                    if width > 0 {
                        interf::put(buf, limit - 1, y, "▼", style);
                    }
                    if let Some(i) = choice.preview {
                        popup = Some((start, y, width, choice, i));
                    }
                }
                _ => unreachable!(),
            }
            continue;
        }
        let prefix = match item.control {
            Control::Checkbox(true) => "[x] ",
            Control::Checkbox(false) => "[ ] ",
            _ => "",
        };
        let label = format!("{prefix}{}", item.label);
        interf::put_hotkey(
            buf,
            x,
            y,
            rect.width.saturating_sub(indent + 4),
            &label,
            style,
            hot,
        );
    }
    if buttons.is_empty() {
        return;
    }
    let y = rect.y + rect.height - 2;
    let labels: Vec<_> = buttons
        .into_iter()
        .map(|(id, item)| {
            let label = if Some(id) == dialog.default_button() {
                format!("{{ {} }}", item.label)
            } else {
                format!("[ {} ]", item.label)
            };
            let width = UnicodeWidthStr::width(interf::strip_hotkey(&label).as_str());
            (id, label, width)
        })
        .collect();
    let total = labels
        .iter()
        .map(|(_, _, w)| w + 1)
        .sum::<usize>()
        .saturating_sub(1);
    let mut x = rect.x + ((usize::from(rect.width).saturating_sub(total)) / 2).max(1) as u16;
    for (id, label, _) in labels {
        let style = if !dialog.enabled(id) {
            pal.dialog_disabled
        } else if dialog.focus() == Some(id) {
            pal.dialog_btn_sel
        } else {
            pal.dialog_btn
        };
        let hot = if !dialog.enabled(id) {
            style
        } else if dialog.focus() == Some(id) {
            pal.dialog_btn_hot_sel
        } else {
            pal.dialog_btn_hot
        };
        let room = (rect.x + rect.width - 1).saturating_sub(x);
        if room == 0 {
            break;
        }
        x = interf::put_hotkey(buf, x, y, room, &label, style, hot).saturating_add(1);
    }
    if let Some((x, y, width, choice, selected)) = popup {
        let rows = choice.items.len().min(usize::from(area.height)) as u16;
        let top = (y + 1).min(area.bottom().saturating_sub(rows));
        let first = (selected + 1).saturating_sub(usize::from(rows));
        for (line, label) in choice
            .items
            .iter()
            .skip(first)
            .take(usize::from(rows))
            .enumerate()
        {
            let style = if first + line == selected {
                pal.hmenu_sel
            } else {
                pal.dialog
            };
            let value = interf::strip_hotkey(label);
            interf::put_clip(
                buf,
                x,
                top + line as u16,
                width,
                &interf::pad_fit(&value, width as usize, false),
                style,
            );
        }
    }
}

fn draw_edit(
    edit: &crate::cmdline::CmdLine,
    buf: &mut ratatui::buffer::Buffer,
    x: u16,
    y: u16,
    width: u16,
    focused: bool,
    enabled: bool,
    pal: &crate::palette::Palette,
) {
    use unicode_width::UnicodeWidthChar;
    if width == 0 {
        return;
    }
    let normal = if enabled {
        pal.dialog_edit
    } else {
        pal.dialog_disabled
    };
    let chars = edit.text.chars().collect::<Vec<_>>();
    let cursor = edit.cursor.min(chars.len());
    let mut first = cursor;
    let mut before = 0;
    while first > 0 {
        let w = chars[first - 1].width().unwrap_or(0) as u16;
        if before + w >= width {
            break;
        }
        before += w;
        first -= 1;
    }
    interf::put_clip(buf, x, y, width, &" ".repeat(width as usize), normal);
    let mut offset = 0;
    let marked = edit.selection();
    for (n, &ch) in chars.iter().enumerate().skip(first) {
        let w = ch.width().unwrap_or(0) as u16;
        if offset + w > width {
            break;
        }
        let style = if focused && (n == cursor || marked.as_ref().is_some_and(|r| r.contains(&n))) {
            pal.dialog_edit_sel
        } else {
            normal
        };
        interf::put_clip(buf, x + offset, y, width - offset, &ch.to_string(), style);
        offset += w;
        if offset >= width {
            break;
        }
    }
    if focused && cursor == chars.len() && before < width {
        interf::put(buf, x + before, y, " ", pal.dialog_edit_sel);
    }
}
