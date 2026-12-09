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
    Command(DialogCommand),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogCommand {
    ChooseFolder,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Control {
    Edit(crate::cmdline::CmdLine),
    Combo(Choice),
    Label,
    Separator,
    Checkbox(bool),
    Radio {
        group: usize,
        option: usize,
    },
    /// None represents Far's indeterminate state.
    ThreeStateCheckbox(Option<bool>),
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
    radio_selections: Vec<Option<usize>>,
    default: Option<ItemId>,
    focused: Option<ItemId>,
    pressed_button: Option<ItemId>,
    pressed_choice: Option<(ItemId, usize)>,
    dragging_edit: Option<(ItemId, usize)>,
}

/// Accepted values in declaration order and the control that closed the dialog.
#[derive(Clone, Debug)]
pub struct DialogResult {
    pub id: String,
    pub control: ItemId,
    pub checks: Vec<bool>,
    pub three_state_checks: Vec<Option<bool>>,
    pub radio_selections: Vec<Option<usize>>,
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
                radio_selections: Vec::new(),
                default: None,
                focused: None,
                pressed_button: None,
                pressed_choice: None,
                dragging_edit: None,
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
    pub fn three_state_checkbox(&mut self, label: &str, value: Option<bool>) -> ItemId {
        self.push(label, Control::ThreeStateCheckbox(value))
    }
    /// Adds a vertical group. A selected index is relative to this group.
    pub fn radio_group(&mut self, labels: &[String], selected: Option<usize>) -> Vec<ItemId> {
        assert!(!labels.is_empty() && selected.is_none_or(|i| i < labels.len()));
        let group = self.dialog.radio_selections.len();
        self.dialog.radio_selections.push(selected);
        labels
            .iter()
            .enumerate()
            .map(|(option, label)| self.push(label, Control::Radio { group, option }))
            .collect()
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
                Control::Checkbox(_) | Control::ThreeStateCheckbox(_) | Control::Combo(_)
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
                    Control::ThreeStateCheckbox(v) => *v != Some(false),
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
                Control::Button(_)
                    | Control::Checkbox(_)
                    | Control::Radio { .. }
                    | Control::ThreeStateCheckbox(_)
                    | Control::Edit(_)
                    | Control::Combo(_)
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
    fn move_focus(&mut self, next: bool, tab: bool) {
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
            if tab {
                if let Control::Radio { group, option } = self.items[idx].control {
                    if self.radio_selections[group] != Some(option) {
                        continue;
                    }
                }
            }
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
        if let Control::Button(ButtonRole::Command(command)) = self.items[id.0].control {
            return WidgetOut::Command(command);
        }
        if self.items[id.0].control == Control::Button(ButtonRole::Cancel) {
            WidgetOut::Cancel
        } else {
            WidgetOut::Done(Done::Dialog(DialogResult {
                id: self.id.clone(),
                control: id,
                checks: self.checks(),
                radio_selections: self.radio_selections.clone(),
                three_state_checks: self
                    .items
                    .iter()
                    .filter_map(|i| match i.control {
                        Control::ThreeStateCheckbox(state) => Some(state),
                        _ => None,
                    })
                    .collect(),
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
            Control::ThreeStateCheckbox(state) => {
                *state = match *state {
                    Some(false) => Some(true),
                    Some(true) => None,
                    None => Some(false),
                };
                WidgetOut::Stay
            }
            Control::Radio { group, option } => {
                self.radio_selections[*group] = Some(*option);
                WidgetOut::Stay
            }
            Control::Button(_) => self.close(id),
            Control::Edit(_) | Control::Combo(_) | Control::Label | Control::Separator => {
                WidgetOut::Stay
            }
        }
    }
    fn clear_mouse_capture(&mut self) {
        self.pressed_button = None;
        self.pressed_choice = None;
        self.dragging_edit = None;
    }
    pub fn on_key(&mut self, key: Key) -> WidgetOut {
        self.clear_mouse_capture();
        use BaseKey::*;
        if self.field_key(key) {
            return WidgetOut::Stay;
        }
        match (key.ctrl, key.alt, key.shift, key.base) {
            (false, false, false, Esc | F(10)) => return WidgetOut::Cancel,
            (false, false, false, Tab) => self.move_focus(true, true),
            (false, false, false, Down | Right) => self.move_focus(true, false),
            (false, false, _, BackTab) | (false, false, true, Tab) => self.move_focus(false, true),
            (false, false, false, Up | Left) => self.move_focus(false, false),
            (false, false, false, Home) => {
                self.focused = self.first_focusable();
            }
            (false, false, false, End | PageDown) => {
                let popup_open = self.focused.is_some_and(|id| {
                    matches!(&self.items[id.0].control, Control::Combo(choice) if choice.preview.is_some())
                });
                if !popup_open {
                    if let Some(id) = self.default.filter(|&id| self.enabled(id)) {
                        self.focused = Some(id);
                    }
                }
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
                if !key.alt && matches!(c, '+' | '-' | '*') {
                    if let Some(id) = self.focused.filter(|&id| self.enabled(id)) {
                        match &mut self.items[id.0].control {
                            Control::ThreeStateCheckbox(state) => {
                                *state = (c != '*').then_some(c == '+');
                                return WidgetOut::Stay;
                            }
                            Control::Checkbox(value) => {
                                if c != '*' {
                                    *value = c == '+';
                                }
                                return WidgetOut::Stay;
                            }
                            _ => {}
                        }
                    }
                }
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

use ratatui::layout::Rect;
struct PositionedItem {
    field: Option<Rect>,
    id: ItemId,
    bounds: ratatui::layout::Rect,
    label: String,
}

struct Popup {
    id: ItemId,
    bounds: Rect,
    first: usize,
}

struct DialogLayout {
    popup: Option<Popup>,
    frame: ratatui::layout::Rect,
    items: Vec<PositionedItem>,
}

impl DialogLayout {
    fn new(dialog: &Dialog, area: ratatui::layout::Rect) -> Self {
        use unicode_width::UnicodeWidthStr;
        let (buttons, fields): (Vec<_>, Vec<_>) = dialog
            .items()
            .partition(|(_, i)| matches!(i.control, Control::Button(_)));
        let chrome = 2 + usize::from(!buttons.is_empty());
        let height = (fields.len() + chrome).min(usize::from(area.height)) as u16;
        let frame = interf::center(area, dialog.width.min(area.width), height);
        let mut items = Vec::new();
        if frame.width < 6 || frame.height < 3 {
            return Self {
                frame,
                items,
                popup: None,
            };
        }
        let mut popup = None;
        let room = usize::from(frame.height).saturating_sub(chrome);
        let first = fields
            .iter()
            .position(|(id, _)| Some(*id) == dialog.focus())
            .map_or(0, |n| (n + 1).saturating_sub(room));
        for (row, (id, item)) in fields.into_iter().skip(first).take(room).enumerate() {
            let indent = item.indent.min(frame.width - 5);
            let y = frame.y + 1 + row as u16;
            let prefix = match item.control {
                Control::Checkbox(true) | Control::ThreeStateCheckbox(Some(true)) => "[x] ",
                Control::Checkbox(false) | Control::ThreeStateCheckbox(Some(false)) => "[ ] ",
                Control::ThreeStateCheckbox(None) => "[?] ",
                Control::Radio { group, option }
                    if dialog.radio_selections[group] == Some(option) =>
                {
                    "(•) "
                }
                Control::Radio { .. } => "( ) ",
                _ => "",
            };
            let label = format!("{prefix}{}", item.label);
            let width = UnicodeWidthStr::width(interf::strip_hotkey(&label).as_str());
            let is_field = matches!(item.control, Control::Edit(_) | Control::Combo(_));
            let bounds = if item.control == Control::Separator {
                Rect::new(frame.x + 1, y, frame.width - 2, 1)
            } else {
                Rect::new(
                    frame.x + 2 + indent,
                    y,
                    if is_field {
                        frame.width - indent - 4
                    } else {
                        width.min(usize::from(frame.width - indent - 4)) as u16
                    },
                    1,
                )
            };
            let field = is_field.then(|| {
                let start =
                    (width + usize::from(!label.is_empty())).min(usize::from(bounds.width)) as u16;
                Rect::new(bounds.x + start, y, bounds.width - start, 1)
            });
            if let (Some(field), Control::Combo(choice)) = (field, &item.control) {
                if let Some(selected) = choice.preview {
                    let rows = choice.items.len().min(usize::from(area.height)) as u16;
                    let top = (y + 1).min(area.bottom().saturating_sub(rows));
                    popup = Some(Popup {
                        id,
                        bounds: Rect::new(field.x, top, field.width, rows),
                        first: (selected + 1).saturating_sub(usize::from(rows)),
                    });
                }
            }
            items.push(PositionedItem {
                id,
                bounds,
                label,
                field,
            });
        }
        let labels = buttons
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
            .collect::<Vec<_>>();
        let total = labels
            .iter()
            .map(|(_, _, w)| w + 1)
            .sum::<usize>()
            .saturating_sub(1);
        let mut x = frame.x + ((usize::from(frame.width).saturating_sub(total)) / 2).max(1) as u16;
        for (id, label, width) in labels {
            let room = (frame.x + frame.width - 1).saturating_sub(x);
            if room == 0 {
                break;
            }
            let width = width.min(usize::from(room)) as u16;
            items.push(PositionedItem {
                id,
                field: None,
                bounds: Rect::new(x, frame.y + frame.height - 2, width, 1),
                label,
            });
            x = x.saturating_add(width + 1);
        }
        Self {
            frame,
            items,
            popup,
        }
    }
}

impl Dialog {
    pub(crate) fn on_mouse(
        &mut self,
        mouse: crate::keys::Mouse,
        area: ratatui::layout::Rect,
        outside_buttons: i64,
    ) -> WidgetOut {
        use crate::keys::{MouseButton, MouseKind};
        let layout = DialogLayout::new(self, area);
        let contains = |rect: ratatui::layout::Rect| {
            mouse.x >= rect.x
                && mouse.x < rect.right()
                && mouse.y >= rect.y
                && mouse.y < rect.bottom()
        };
        if let Some(popup) = &layout.popup {
            let index =
                contains(popup.bounds).then(|| popup.first + usize::from(mouse.y - popup.bounds.y));
            let Control::Combo(choice) = &mut self.items[popup.id.0].control else {
                unreachable!()
            };
            match mouse.kind {
                MouseKind::Down(MouseButton::Left) => {
                    self.pressed_choice = index.map(|n| (popup.id, n));
                    choice.preview = index;
                }
                MouseKind::Up(MouseButton::Left) => {
                    if let Some((_, n)) = self
                        .pressed_choice
                        .take()
                        .filter(|(id, n)| *id == popup.id && Some(*n) == index)
                    {
                        choice.selected = n;
                        choice.preview = None;
                    }
                }
                _ => {}
            }
            return WidgetOut::Stay;
        }
        let hit = layout
            .items
            .iter()
            .find(|i| contains(i.bounds) && self.focusable(i.id));
        match mouse.kind {
            MouseKind::Down(button) => {
                self.pressed_button = None;
                self.dragging_edit = None;
                if !contains(layout.frame) {
                    return match button {
                        MouseButton::Left if outside_buttons & 1 != 0 => WidgetOut::Cancel,
                        MouseButton::Right if outside_buttons & 2 != 0 => {
                            self.on_key(Key::plain(BaseKey::Enter))
                        }
                        _ => WidgetOut::Stay,
                    };
                }
                if button == MouseButton::Left {
                    if let Some(positioned) = hit {
                        let id = positioned.id;
                        if let Some(field) = positioned.field {
                            self.focused = Some(id);
                            match &mut self.items[id.0].control {
                                Control::Edit(edit) if contains(field) => {
                                    let chars = edit.text.chars().collect::<Vec<_>>();
                                    let (first, _) = edit_view(&chars, edit.cursor, field.width);
                                    edit.cursor = edit_cursor_at(&chars, first, mouse.x - field.x);
                                    edit.clear_mark();
                                    self.dragging_edit = Some((id, first));
                                }
                                Control::Combo(choice) => choice.preview = Some(choice.selected),
                                _ => {}
                            }
                        } else if matches!(self.items[id.0].control, Control::Button(_)) {
                            self.focused = Some(id);
                            self.pressed_button = Some(id);
                        } else {
                            return self.activate(id);
                        }
                    }
                }
            }
            MouseKind::Drag(MouseButton::Left) => {
                if let Some((id, field, first)) = self.dragging_edit.and_then(|(id, first)| {
                    layout
                        .items
                        .iter()
                        .find(|i| i.id == id)
                        .and_then(|i| i.field)
                        .map(|r| (id, r, first))
                }) {
                    if let Control::Edit(edit) = &mut self.items[id.0].control {
                        let old = edit.cursor;
                        let chars = edit.text.chars().collect::<Vec<_>>();
                        edit.cursor = edit_cursor_at(
                            &chars,
                            first,
                            mouse.x.saturating_sub(field.x).min(field.width),
                        );
                        edit.extend_mark(old);
                    }
                }
            }
            MouseKind::Up(MouseButton::Left) => {
                self.dragging_edit = None;
                if let Some(id) = self
                    .pressed_button
                    .take()
                    .filter(|&id| hit.is_some_and(|i| i.id == id))
                {
                    return self.close(id);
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
    let layout = DialogLayout::new(dialog, area);
    let rect = layout.frame;
    if rect.width < 6 || rect.height < 3 {
        return;
    }
    interf::fill(buf, rect, pal.dialog);
    interf::box_single(buf, rect, pal.dialog);
    interf::title_on_top(buf, rect, &dialog.title, pal.dialog);

    for positioned in layout.items {
        let id = positioned.id;
        let bounds = positioned.bounds;
        let control = &dialog.items[id.0].control;
        if *control == Control::Separator {
            interf::hline_single(buf, bounds.x, bounds.y, bounds.width, pal.dialog);
            continue;
        }
        let focused = dialog.focus() == Some(id);
        let (style, hot) = match (dialog.enabled(id), control, focused) {
            (false, _, _) => (pal.dialog_disabled, pal.dialog_disabled),
            (_, Control::Button(_), true) => (pal.dialog_btn_sel, pal.dialog_btn_hot_sel),
            (_, Control::Button(_), false) => (pal.dialog_btn, pal.dialog_btn_hot),
            (_, _, true) => (pal.dialog_edit_sel, pal.dialog_hot),
            _ => (pal.dialog, pal.dialog_hot),
        };
        interf::put_hotkey(
            buf,
            bounds.x,
            bounds.y,
            bounds.width,
            &positioned.label,
            style,
            hot,
        );

        if let Some(field) = positioned.field {
            match control {
                Control::Edit(edit) => draw_edit(
                    edit,
                    buf,
                    field,
                    dialog
                        .dragging_edit
                        .filter(|(item, _)| *item == id)
                        .map(|(_, first)| first),
                    focused,
                    dialog.enabled(id),
                    pal,
                ),
                Control::Combo(choice) if field.width != 0 => {
                    let value = interf::strip_hotkey(&choice.items[choice.selected]);
                    interf::put_clip(
                        buf,
                        field.x,
                        field.y,
                        field.width,
                        &interf::pad_fit(&value, field.width.into(), false),
                        style,
                    );
                    interf::put(buf, field.right() - 1, field.y, "▼", style);
                }
                _ => {}
            }
        }
    }
    if let Some(popup) = layout.popup {
        let Control::Combo(choice) = &dialog.items[popup.id.0].control else {
            unreachable!()
        };
        let rect = popup.bounds;
        for (line, label) in choice
            .items
            .iter()
            .skip(popup.first)
            .take(rect.height.into())
            .enumerate()
        {
            let style = if choice.preview == Some(popup.first + line) {
                pal.hmenu_sel
            } else {
                pal.dialog
            };
            let value = interf::strip_hotkey(label);
            interf::put_clip(
                buf,
                rect.x,
                rect.y + line as u16,
                rect.width,
                &interf::pad_fit(&value, rect.width.into(), false),
                style,
            );
        }
    }
}
fn edit_view(chars: &[char], cursor: usize, width: u16) -> (usize, u16) {
    use unicode_width::UnicodeWidthChar;
    let mut first = cursor.min(chars.len());
    let mut before = 0;
    while first > 0 {
        let w = chars[first - 1].width().unwrap_or(0) as u16;
        if before + w >= width {
            break;
        }
        before += w;
        first -= 1;
    }
    (first, before)
}

fn edit_cursor_at(chars: &[char], first: usize, cell: u16) -> usize {
    use unicode_width::UnicodeWidthChar;
    let mut offset = 0;
    for (i, c) in chars.iter().enumerate().skip(first) {
        offset += c.width().unwrap_or(0) as u16;
        if offset > cell {
            return i;
        }
    }
    chars.len()
}
fn draw_edit(
    edit: &crate::cmdline::CmdLine,
    buf: &mut ratatui::buffer::Buffer,
    field: Rect,
    drag_first: Option<usize>,
    focused: bool,
    enabled: bool,
    pal: &crate::palette::Palette,
) {
    use unicode_width::UnicodeWidthChar;
    let Rect { x, y, width, .. } = field;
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
    let (first, before) = drag_first.map_or_else(
        || edit_view(&chars, cursor, width),
        |first| {
            (
                first,
                chars[first..cursor]
                    .iter()
                    .filter_map(|c| c.width())
                    .sum::<usize>() as u16,
            )
        },
    );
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
