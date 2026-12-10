//! Item-based focus and draft state for Far dialogs.
mod editor_lines;
#[cfg(target_os="linux")]
mod native;
mod movement;
pub(crate) mod history;
mod input_field;
mod list_box;
pub(crate) mod highlight;
mod user_control;
pub use user_control::{UserControl, UserItem};
pub use input_field::Choice;
pub use list_box::ListBox;

use crate::{
    interf,
    keys::{BaseKey, Key},
    widgets::{Done, WidgetOut},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemId(pub(crate) usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonRole {
    Accept,
    Cancel,
    Command(DialogCommand),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogCommand {
    ChooseFolder,
    HighlightColors,
    HighlightColor(usize),
    EditCopyFilters,
    EditHistory(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Control {
    Edit(crate::cmdline::CmdLine),
    Combo(Choice),
    ListBox(ListBox),
    User(UserItem),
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
    column: Option<ColumnCell>,
    disabled: bool,
    enabled_by: Option<ItemId>,
    history: Option<&'static str>,
    checked_by: Option<ItemId>,
    checkbox_choice: Option<(ItemId, fn(i64) -> bool)>,
}

#[derive(Debug, Clone, Copy)]
struct ColumnCell {
    group: usize,
    row: usize,
    right: bool,
}

impl DialogItem {
    fn height(&self) -> usize {
        match &self.control {
            Control::ListBox(list) => usize::from(list.rows),
            Control::User(control) => usize::from(control.size().1),
            _ => 1,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Dialog {
    pub(crate) native_id: isize,
    pub id: String,
    pub title: String,
    pub width: u16,
    items: Vec<DialogItem>,
    editor_groups: Vec<std::ops::Range<usize>>,
    close_handler: Option<CloseHandler>,
    radio_selections: Vec<Option<usize>>,
    default: Option<ItemId>,
    focused: Option<ItemId>,
    pressed_button: Option<ItemId>,
    pressed_choice: Option<(ItemId, usize)>,
    dragging_edit: Option<(ItemId, usize)>,
    list_scroll: Option<ListScroll>,
    placement: movement::Placement,
}

#[derive(Clone, Debug)]
enum ListScroll {
    Thumb(ItemId),
    Arrow {
        id: ItemId,
        down: bool,
        repeat: std::time::Instant,
    },
}

type CheckClose = dyn Fn(&Dialog, Option<ItemId>) -> Result<(), String> + Send + Sync;

#[derive(Clone)]
struct CloseHandler(std::sync::Arc<CheckClose>);

impl std::fmt::Debug for CloseHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CloseHandler")
    }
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
    pub combo_values: Vec<i64>,
    pub list_selections: Vec<Option<usize>>,
    pub highlight_colors: Option<crate::filefilterparams::HighlightColors>,
}

pub struct DialogBuilder {
    dialog: Dialog,
}
impl DialogBuilder {
    pub fn new(id: &str, title: &str, width: u16) -> Self {
        Self {
            dialog: Dialog {
                native_id: crate::manager::new_window_id(),
                id: id.into(),
                title: title.into(),
                width,
                items: Vec::new(),
                editor_groups: Vec::new(),
                close_handler: None,
                radio_selections: Vec::new(),
                default: None,
                focused: None,
                pressed_button: None,
                pressed_choice: None,
                dragging_edit: None,
                list_scroll: None,
                placement: Default::default(),
            },
        }
    }
    fn push(&mut self, label: &str, control: Control) -> ItemId {
        let id = ItemId(self.dialog.items.len());
        self.dialog.items.push(DialogItem {
            label: label.into(),
            control,
            indent: 0,
            column: None,
            disabled: false,
            enabled_by: None,
            history: None,
            checked_by: None,
            checkbox_choice: None,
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
                values: None,
                selected,
                preview: None,
            }),
        )
    }

    /// Retain the setting's stored value when the displayed choices use sparse identifiers.
    pub fn value_combo(
        &mut self,
        label: &str,
        mut choices: Vec<(i64, String)>,
        value: i64,
    ) -> ItemId {
        let selected = choices
            .iter()
            .position(|(id, _)| *id == value)
            .unwrap_or_else(|| {
                choices.push((value, value.to_string()));
                choices.len() - 1
            });
        let (values, items) = choices.into_iter().unzip();
        self.push(
            label,
            Control::Combo(Choice {
                items,
                values: Some(values),
                selected,
                preview: None,
            }),
        )
    }
    /// Adds a fixed-height list. With keep_open, Enter leaves the dialog open.
    pub fn list_box(
        &mut self,
        items: Vec<String>,
        selected: usize,
        rows: u16,
        keep_open: bool,
    ) -> ItemId {
        self.list_box_items(
            items
                .into_iter()
                .map(|s| crate::widgets::VItem::item("", &s, ""))
                .collect(),
            selected,
            rows,
            keep_open,
        )
    }
    pub fn list_box_items(
        &mut self,
        items: Vec<crate::widgets::VItem>,
        selected: usize,
        rows: u16,
        keep_open: bool,
    ) -> ItemId {
        self.push(
            "",
            Control::ListBox(ListBox::new(items, selected, rows, keep_open)),
        )
    }
    pub fn separator(&mut self) -> ItemId {
        self.separator_text("")
    }
    pub fn separator_text(&mut self, text: &str) -> ItemId {
        self.push(text, Control::Separator)
    }
    pub fn columns(&mut self, left: impl FnOnce(&mut Self), right: impl FnOnce(&mut Self)) {
        let start = self.dialog.items.len();
        left(self);
        let middle = self.dialog.items.len();
        right(self);
        let end = self.dialog.items.len();
        for (range, right) in [(start..middle, false), (middle..end, true)] {
            let mut row = 0;
            for item in &mut self.dialog.items[range] {
                if !matches!(item.control, Control::Button(_)) {
                    item.column = Some(ColumnCell {
                        group: start,
                        row,
                        right,
                    });
                    row += item.height();
                }
            }
        }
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
    /// Validate a native close request. None denotes cancellation, including Escape.
    pub fn on_close(
        &mut self,
        f: impl Fn(&Dialog, Option<ItemId>) -> Result<(), String> + Send + Sync + 'static,
    ) {
        self.dialog.close_handler = Some(CloseHandler(std::sync::Arc::new(f)));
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
    /// Enable a checkbox for the specified choices and select it when entering
    /// the enabled range. Switching within the range preserves the user's value.
    pub(crate) fn checkbox_for_choices(&mut self, combo: ItemId, checkbox: ItemId, allowed: fn(i64)->bool) {
        self.dialog.items[checkbox.0].checkbox_choice = Some((combo, allowed));
    }
    /// Checking the parent forces the dependent checkbox on and locks it.
    pub(crate) fn link_force_checked(&mut self, parent: ItemId, target: ItemId) {
        assert!(matches!(
            self.dialog.items[parent.0].control,
            Control::Checkbox(_)
        ));
        assert!(matches!(
            self.dialog.items[target.0].control,
            Control::Checkbox(_)
        ));
        self.dialog.items[target.0].checked_by = Some(parent);
        self.dialog.sync_forced_checks(parent);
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
            && item.checkbox_choice.is_none_or(|(parent, allowed)| {
                matches!(&self.items[parent.0].control, Control::Combo(choice) if allowed(choice.value_at(choice.selected)))
            })
            && !item.checked_by.is_some_and(|parent| {
                matches!(self.items[parent.0].control, Control::Checkbox(true))
            })
            && item
                .enabled_by
                .is_none_or(|p| match &self.items[p.0].control {
                    Control::Checkbox(v) => *v,
                    Control::ThreeStateCheckbox(v) => *v != Some(false),
                    Control::Combo(c) => c.selected != 0,
                    _ => false,
                })
    }
    fn chrome_rows(&self) -> usize {
        2 + usize::from(
            self.items
                .iter()
                .any(|item| matches!(item.control, Control::Button(_))),
        )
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
                    | Control::ListBox(_)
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
    fn check_close(&self, id: Option<ItemId>) -> Result<(), WidgetOut> {
        if let Some(handler) = &self.close_handler {
            (handler.0)(self, id).map_err(|message| WidgetOut::Rejected {
                title: self.title.clone(),
                message,
            })?;
        }
        Ok(())
    }

    fn cancel(&self) -> WidgetOut {
        self.check_close(None).err().unwrap_or(WidgetOut::Cancel)
    }
    fn close(&self, id: ItemId) -> WidgetOut {
        if !self.enabled(id) {
            return WidgetOut::Stay;
        }
        if let Control::Button(ButtonRole::Command(command)) = self.items[id.0].control {
            return WidgetOut::Command(command);
        }
        if self.items[id.0].control == Control::Button(ButtonRole::Cancel) {
            self.cancel()
        } else if let Err(outcome) = self.check_close(Some(id)) {
            outcome
        } else {
            WidgetOut::Done(Done::Dialog(DialogResult {
                id: self.id.clone(),
                control: id,
                checks: self.checks(),
                highlight_colors: self.highlight_colors(),
                radio_selections: self.radio_selections.clone(),
                list_selections: self
                    .items
                    .iter()
                    .filter_map(|item| match &item.control {
                        Control::ListBox(list) => Some(list.selection()),
                        _ => None,
                    })
                    .collect(),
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
                combo_values: self
                    .items
                    .iter()
                    .filter_map(|item| match &item.control {
                        Control::Combo(choice) => Some(choice.value_at(choice.selected)),
                        _ => None,
                    })
                    .collect(),
            }))
        }
    }
    fn choice_changed(&mut self, parent: ItemId, before: i64, after: i64) {
        if before == after { return; }
        for item in &mut self.items {
            if let Some((combo, allowed)) = item.checkbox_choice {
                if combo == parent && allowed(before) != allowed(after) {
                    item.control = Control::Checkbox(allowed(after));
                }
            }
        }
    }
    fn sync_forced_checks(&mut self, parent: ItemId) {
        if matches!(self.items[parent.0].control, Control::Checkbox(true)) {
            for item in &mut self.items {
                if item.checked_by == Some(parent) {
                    item.control = Control::Checkbox(true);
                }
            }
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
                self.sync_forced_checks(id);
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
            Control::Edit(_)
            | Control::Combo(_)
            | Control::ListBox(_)
            | Control::User(_)
            | Control::Label
            | Control::Separator => WidgetOut::Stay,
        }
    }
    fn clear_mouse_capture(&mut self) {
        self.pressed_button = None;
        self.pressed_choice = None;
        self.dragging_edit = None;
        self.list_scroll = None;
    }
    pub fn on_key(&mut self, key: Key) -> WidgetOut {
        self.on_key_in_area(
            key,
            Rect::new(0, 0, self.width, u16::MAX),
            crate::config::DEFAULT_WORD_DIVIDERS,
        )
    }
    pub(crate) fn on_key_in_area(&mut self, key: Key, area: Rect, dividers: &str) -> WidgetOut {
        if self.placement.keyboard() || (key.ctrl && key.base == BaseKey::F(5)) {
            let layout = DialogLayout::new(self, area);
            if self.placement.key(key, area, layout.frame, layout.offset) {
                self.clear_mouse_capture();
                return WidgetOut::Stay;
            }
        }
        self.clear_mouse_capture();
        use BaseKey::*;
        if key.ctrl && !key.alt && !key.shift && matches!(key.base, Up | Down) {
            if let Some(history) = self.focused.and_then(|id| self.items[id.0].history) {
                return WidgetOut::Command(DialogCommand::EditHistory(history));
            }
        }
        if self.editor_key(key) || self.field_key(key, usize::from(area.height), dividers) {
            return WidgetOut::Stay;
        }
        match (key.ctrl, key.alt, key.shift, key.base) {
            (false, false, false, Esc | F(10)) => return self.cancel(),
            (false, false, false, Tab) => self.tab(true),
            (false, false, false, Down | Right) => self.move_focus(true, false),
            (false, false, _, BackTab) | (false, false, true, Tab) => self.tab(false),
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
                                    self.sync_forced_checks(id);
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
    clipped_rows: usize,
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
    offset: (i32, i32),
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
        let chrome = dialog.chrome_rows();
        let mut rows = 0;
        let mut group = None;
        let mut group_start = 0;
        let fields: Vec<_> = fields
            .into_iter()
            .map(|(id, item)| {
                let start = if let Some(cell) = item.column {
                    if group != Some(cell.group) {
                        group = Some(cell.group);
                        group_start = rows;
                    }
                    group_start + cell.row
                } else {
                    rows
                };
                let end = start + item.height();
                rows = rows.max(end);
                (id, item, start, end)
            })
            .collect();
        let height = (rows + chrome).min(usize::from(area.height)) as u16;
        let centered = interf::center(area, dialog.width.min(area.width), height);
        let (frame, offset) = dialog.placement.layout(area, centered);
        let mut items = Vec::new();
        if frame.width < 6 || frame.height < 3 {
            return Self {
                offset,
                frame,
                items,
                popup: None,
            };
        }
        let mut popup = None;
        let room = usize::from(frame.height).saturating_sub(chrome);
        let focus_end = fields
            .iter()
            .find(|(id, _, _, _)| Some(*id) == dialog.focus())
            .map_or(0, |(_, _, _, end)| *end);
        let first = focus_end.saturating_sub(room);
        for (id, item, start, next_row) in fields {
            let visible_start = start.max(first);
            let visible_height = next_row.min(first + room).saturating_sub(visible_start);
            if visible_height == 0 {
                continue;
            }
            let inner = frame.width - 4;
            let left_width = (inner - 1) / 2;
            let (offset, available) = match item.column {
                Some(ColumnCell { right: true, .. }) => (left_width + 1, inner - left_width - 1),
                Some(_) => (0, left_width),
                None => (0, inner),
            };
            if available == 0 {
                continue;
            }
            let indent = item.indent.min(available - 1);
            let y = frame.y + 1 + (visible_start - first) as u16;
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
            let bounds = if let Control::User(user) = &item.control {
                Rect::new(frame.x + 2 + offset + indent, y, user.size().0.min(available - indent), visible_height as u16)
            } else if item.control == Control::Separator && item.column.is_none() {
                Rect::new(frame.x + 1, y, frame.width - 2, 1)
            } else {
                Rect::new(
                    frame.x + 2 + offset + indent,
                    y,
                    if is_field || matches!(item.control, Control::ListBox(_) | Control::Separator)
                    {
                        available - indent
                    } else {
                        width.min(usize::from(available - indent)) as u16
                    },
                    visible_height as u16,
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
                clipped_rows: visible_start - start,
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
                clipped_rows: 0,
                id,
                field: None,
                bounds: Rect::new(x, frame.y + frame.height - 2, width, 1),
                label,
            });
            x = x.saturating_add(width + 1);
        }
        Self {
            offset,
            frame,
            items,
            popup,
        }
    }
}

impl Dialog {
    pub(crate) fn resize(&mut self, area: Rect) {
        let frame = DialogLayout::new(self, area).frame;
        self.placement.resize(area, frame);
    }

    /// Advances an arrow held on a list scrollbar and requests short terminal polling until release.
    pub fn poll_list_scrollbar(&mut self, area: Rect, now: std::time::Instant) -> bool {
        let Some(ListScroll::Arrow { id, down, repeat }) = self.list_scroll else {
            return false;
        };
        if now < repeat {
            return true;
        }
        let layout = DialogLayout::new(self, area);
        if let Some(item) = layout.items.iter().find(|item| item.id == id) {
            let rows = usize::from(item.bounds.height);
            if let Control::ListBox(list) = &mut self.items[id.0].control {
                if list.has_scrollbar(rows) {
                    list.step(down, false, rows);
                    self.list_scroll = Some(ListScroll::Arrow {
                        id,
                        down,
                        repeat: now + std::time::Duration::from_millis(80),
                    });
                    return true;
                }
            }
        }
        self.list_scroll = None;
        false
    }

    pub(crate) fn on_mouse(
        &mut self,
        mouse: crate::keys::Mouse,
        area: ratatui::layout::Rect,
        outside_buttons: i64,
    ) -> WidgetOut {
        use crate::keys::{MouseButton, MouseKind};
        let layout = DialogLayout::new(self, area);
        let screen_mouse = mouse;
        if self.placement.mouse(mouse, area, layout.frame) {
            return WidgetOut::Stay;
        }
        let offset = layout.popup.as_ref().map_or(layout.offset, |popup| popup.offset(area, layout.offset));
        let mouse = movement::local_mouse(mouse, offset);
        let contains = |rect: ratatui::layout::Rect| {
            mouse.x >= rect.x
                && mouse.x < rect.right()
                && mouse.y >= rect.y
                && mouse.y < rect.bottom()
        };
        match mouse.kind {
            MouseKind::Drag(MouseButton::Left) => {
                if let Some(ListScroll::Thumb(id)) = self.list_scroll {
                    if let Some(item) = layout.items.iter().find(|item| item.id == id) {
                        if let Control::ListBox(list) = &mut self.items[id.0].control {
                            list.drag_thumb(
                                usize::from(mouse.y.saturating_sub(item.bounds.y)),
                                usize::from(item.bounds.height),
                            );
                        }
                    }
                    return WidgetOut::Stay;
                }
                if let Some(ListScroll::Arrow { id, down, .. }) = self.list_scroll {
                    if layout.items.iter().any(|item| {
                        item.id == id
                            && mouse.x == item.bounds.right() - 1
                            && mouse.y
                                == if down {
                                    item.bounds.bottom() - 1
                                } else {
                                    item.bounds.y
                                }
                    }) {
                        return WidgetOut::Stay;
                    }
                    self.list_scroll = None;
                }
            }
            MouseKind::Down(_) | MouseKind::Up(_) => self.list_scroll = None,
            _ => {}
        }
        if let Some(popup) = &layout.popup {
            let index =
                contains(popup.bounds).then(|| popup.first + usize::from(mouse.y - popup.bounds.y));
            let Control::Combo(choice) = &mut self.items[popup.id.0].control else {
                unreachable!()
            };
            match mouse.kind {
                MouseKind::ScrollUp | MouseKind::ScrollDown if index.is_some() => {
                    if let Some(old) = choice.preview {
                        choice.preview = Some(if mouse.kind == MouseKind::ScrollUp {
                            old.saturating_sub(1)
                        } else {
                            (old + 1).min(choice.items.len() - 1)
                        });
                    }
                }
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
                        let before = choice.value_at(choice.selected);
                        let after = choice.value_at(n);
                        choice.selected = n;
                        choice.preview = None;
                        self.choice_changed(popup.id,before,after);
                    }
                }
                _ => {}
            }
            return WidgetOut::Stay;
        }
        if mouse.kind == MouseKind::Down(MouseButton::Left) {
            for item in &layout.items {
                if contains(item.bounds) && self.enabled(item.id) {
                    if let Control::User(user) = &self.items[item.id.0].control {
                        return user.click(self, usize::from(mouse.x - item.bounds.x), usize::from(mouse.y - item.bounds.y) + item.clipped_rows);
                    }
                }
            }
        }
        let hit = layout
            .items
            .iter()
            .find(|i| contains(i.bounds) && self.focusable(i.id));
        match mouse.kind {
            MouseKind::ScrollUp | MouseKind::ScrollDown => {
                if let Some(item) = hit {
                    if let Some(history) = self.items[item.id.0].history {
                        self.focused = Some(item.id);
                        return WidgetOut::Command(DialogCommand::EditHistory(history));
                    }
                    if let Control::ListBox(list) = &mut self.items[item.id.0].control {
                        let key = if mouse.kind == MouseKind::ScrollUp {
                            BaseKey::Up
                        } else {
                            BaseKey::Down
                        };
                        list.on_key(Key::plain(key), usize::from(item.bounds.height));
                    }
                }
            }
            MouseKind::Down(button) => {
                self.pressed_button = None;
                self.dragging_edit = None;
                if !contains(layout.frame) {
                    return match button {
                        MouseButton::Left if outside_buttons & 1 != 0 => self.cancel(),
                        MouseButton::Right if outside_buttons & 2 != 0 => {
                            self.on_key(Key::plain(BaseKey::Enter))
                        }
                        _ => WidgetOut::Stay,
                    };
                }
                if button == MouseButton::Left {
                    if let Some(positioned) = hit {
                        let id = positioned.id;
                        if let Control::ListBox(list) = &mut self.items[id.0].control {
                            self.focused = Some(id);
                            let row = usize::from(mouse.y - positioned.bounds.y);
                            let rows = usize::from(positioned.bounds.height);
                            if mouse.x == positioned.bounds.right() - 1 && list.has_scrollbar(rows)
                            {
                                if row == 0 || row + 1 == rows {
                                    let down = row != 0;
                                    list.step(down, false, rows);
                                    self.list_scroll = Some(ListScroll::Arrow {
                                        id,
                                        down,
                                        repeat: std::time::Instant::now()
                                            + std::time::Duration::from_millis(350),
                                    });
                                } else {
                                    list.drag_thumb(row, rows);
                                    self.list_scroll = Some(ListScroll::Thumb(id));
                                }
                            } else {
                                list.click(row, rows);
                            }
                        } else if let Some(field) = positioned.field {
                            self.focused = Some(id);
                            if let Some(history) = self.items[id.0].history {
                                if contains(field) && mouse.x == field.right() - 1 {
                                    return WidgetOut::Command(DialogCommand::EditHistory(history));
                                }
                            }
                            let has_history = self.items[id.0].history.is_some();
                            match &mut self.items[id.0].control {
                                Control::Edit(edit) if contains(field) => {
                                    let chars = edit.text.chars().collect::<Vec<_>>();
                                    let (first, _) = edit_view(
                                        &chars,
                                        edit.cursor,
                                        field.width.saturating_sub(u16::from(has_history)),
                                    );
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
                    } else {
                        self.placement.start_mouse(screen_mouse, layout.frame, layout.offset);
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
    let mut layout = DialogLayout::new(dialog, area);
    let popup = layout.popup.take();
    let offset = layout.offset;
    let frame = layout.frame;
    if offset == (0, 0) {
        render_frame(dialog, layout, buf, pal);
        if let Some(popup) = popup { render_popup(dialog, popup, buf, pal); }
        return;
    }
    let mut canvas = ratatui::buffer::Buffer::empty(frame);
    render_frame(dialog, layout, &mut canvas, pal);
    movement::copy_visible(&canvas, frame, buf, offset);
    if let Some(popup) = popup {
        let bounds = popup.bounds;
        let offset = popup.offset(area, offset);
        let mut canvas = ratatui::buffer::Buffer::empty(bounds);
        render_popup(dialog, popup, &mut canvas, pal);
        movement::copy_visible(&canvas, bounds, buf, offset);
    }
}

fn render_frame(
    dialog: &Dialog, layout: DialogLayout, buf: &mut ratatui::buffer::Buffer,
    pal: &crate::palette::Palette,
) {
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
        if let Control::User(user) = control {
            user.render(dialog, bounds, positioned.clipped_rows, buf, pal);
            continue;
        }
        if *control == Control::Separator {
            interf::hline_single(buf, bounds.x, bounds.y, bounds.width, pal.dialog);
            interf::title_on_top(buf, bounds, &positioned.label, pal.dialog);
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
        if let Control::ListBox(list) = control {
            list.render(buf, bounds, pal, dialog.enabled(id));
            continue;
        }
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
                Control::Edit(edit) => {
                    let mut field = field;
                    if field.width > 0 && dialog.items[id.0].history.is_some() {
                        field.width -= 1;
                        interf::put_clip(buf, field.right(), field.y, 1, "↓", style);
                    }
                    draw_edit(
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
                    );
                }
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
    if dialog.placement.keyboard() {
        use ratatui::style::{Color, Style};
        let style = Style::default().fg(Color::Yellow).bg(Color::LightRed);
        for (x,y,mark) in [(rect.x,rect.y,"\\"), (rect.right()-1,rect.y,"/"),
            (rect.x,rect.bottom()-1,"/"), (rect.right()-1,rect.bottom()-1,"\\")] {
            interf::put(buf,x,y,mark,style);
        }
    }
}

impl Popup {
    fn offset(&self, area: Rect, delta: (i32, i32)) -> (i32, i32) {
        let top = i32::from(self.bounds.y);
        let y = (top + delta.1).clamp(
            area.y.into(),
            area.bottom().saturating_sub(self.bounds.height).into(),
        );
        (delta.0, y - top)
    }
}

fn render_popup(
    dialog: &Dialog,
    popup: Popup,
    buf: &mut ratatui::buffer::Buffer,
    pal: &crate::palette::Palette,
) {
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
