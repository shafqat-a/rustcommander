//! Menus, dialogs, and message boxes. Behavior follows Far: hotkeys, tab order, Esc cancels.

use crate::interf::{hotkey_char, strip_hotkey};
use crate::keys::{BaseKey, Key};

#[derive(Clone, Debug)]
pub struct VItem {
    pub id: String,
    pub label: String,
    pub accel: String,
    pub checked: bool,
    pub separator: bool,
    pub disabled: bool,
    /// Far `MIF_HIDDEN`. Navigation and drawing skip it.
    pub hidden: bool,
}

impl VItem {
    pub fn item(id: &str, label: &str, accel: &str) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            accel: accel.into(),
            checked: false,
            separator: false,
            disabled: false,
            hidden: false,
        }
    }
    pub fn sep() -> Self {
        Self {
            id: String::new(),
            label: String::new(),
            accel: String::new(),
            checked: false,
            separator: true,
            disabled: true,
            hidden: false,
        }
    }
    pub fn check(mut self, on: bool) -> Self {
        self.checked = on;
        self
    }
    pub fn disable(mut self, off: bool) -> Self {
        self.disabled = off;
        self
    }
}

#[derive(Clone, Debug)]
pub struct VMenu {
    pub id: String,
    pub title: String,
    pub items: Vec<VItem>,
    pub cursor: usize,
    pub scroll: usize,
    /// Far mask-group filter. Esc, F10, and Enter clear it instead of closing.
    pub filtered: bool,
    /// `opt.modes` Ins. The edit form id stays `opt.modes.edit` either way.
    pub modes_insert: bool,
    /// `opt.highlight` Ins. The edit form id stays `opt.highlight.edit` either way.
    pub highlight_insert: bool,
    pub(crate) filter_editor: Option<Box<crate::filtermenu::FilterEditor>>,
}

impl VMenu {
    pub fn new(id: &str, title: &str, items: Vec<VItem>) -> Self {
        let mut menu = Self {
            id: id.into(),
            title: title.into(),
            items,
            cursor: 0,
            scroll: 0,
            filtered: false,
            modes_insert: false,
            highlight_insert: false,
            filter_editor: None,
        };
        menu.skip_to_enabled(1);
        menu
    }

    pub fn on_key(&mut self, key: Key) -> WidgetOut {
        if self.id=="panel.info.sections" && !key.ctrl && !key.alt {
            if let BaseKey::Char(c @ ('+'|'-'|'*'))=key.base {
                if let Some(item)=self.items.get(self.cursor).filter(|i|!i.disabled) {
                    return WidgetOut::Done(Done::Pick{menu:self.id.clone(),item:if c=='*' {item.id.clone()} else {format!("{c}:{}",item.id)}});
                }
            }
        }
        if self.filter_editor.is_some() {
            if let Some(cmd) = crate::filtermenu::from_key(key) {
                return WidgetOut::Done(Done::Filter(cmd));
            }
        }
        if self.id == "opt.masks" {
            if let Some(out) = self.mask_groups_key(key) {
                return out;
            }
        }
        if self.id == "opt.modes" {
            if let Some(out) = self.panel_modes_key(key) {
                return out;
            }
        }
        if self.id == "opt.highlight" {
            if let Some(out) = self.highlight_key(key) {
                return out;
            }
        }
        match (key.ctrl, key.alt, key.shift, key.base) {
            (_, _, _, BaseKey::Esc) if !key.ctrl => WidgetOut::Cancel,
            (_, _, _, BaseKey::Up) => {
                self.move_cursor(-1);
                WidgetOut::Stay
            }
            (_, _, _, BaseKey::Down) => {
                self.move_cursor(1);
                WidgetOut::Stay
            }
            (_, _, _, BaseKey::Home) => {
                self.cursor = 0;
                self.skip_to_enabled(1);
                WidgetOut::Stay
            }
            (_, _, _, BaseKey::End) => {
                self.cursor = self.items.len().saturating_sub(1);
                self.skip_to_enabled(-1);
                WidgetOut::Stay
            }
            (_, _, _, BaseKey::Enter) => self.activate(),
            (_, _, _, BaseKey::Char(c)) if !key.ctrl => {
                // Far's mask menu shows '&' literally instead of using it as a hotkey.
                if self.id == "opt.masks" {
                    return WidgetOut::Stay;
                }
                let want = c.to_ascii_lowercase();
                if let Some(i) = self.items.iter().position(|it| {
                    hotkey_char(&it.label) == Some(want)
                        && !it.disabled
                        && !it.separator
                        && !it.hidden
                }) {
                    self.cursor = i;
                    return self.activate();
                }
                WidgetOut::Stay
            }
            _ => WidgetOut::Stay,
        }
    }

    pub fn click(&mut self, row: usize) -> WidgetOut {
        let idx = self.scroll + row;
        if idx < self.items.len()
            && !self.items[idx].separator
            && !self.items[idx].disabled
            && !self.items[idx].hidden
        {
            self.cursor = idx;
            self.activate()
        } else {
            WidgetOut::Stay
        }
    }

    fn activate(&self) -> WidgetOut {
        let Some(item) = self.items.get(self.cursor) else {
            return WidgetOut::Cancel;
        };
        if item.separator || item.disabled || item.hidden {
            return WidgetOut::Stay;
        }
        WidgetOut::Done(Done::Pick {
            menu: self.id.clone(),
            item: item.id.clone(),
        })
    }

    pub(crate) fn move_cursor(&mut self, dir: isize) {
        if self.items.is_empty() {
            return;
        }
        let mut i = self.cursor as isize;
        for _ in 0..self.items.len() {
            i += dir;
            if i < 0 {
                i = self.items.len() as isize - 1;
            }
            if i >= self.items.len() as isize {
                i = 0;
            }
            let it = &self.items[i as usize];
            if !it.separator && !it.disabled && !it.hidden {
                self.cursor = i as usize;
                return;
            }
        }
    }

    fn skip_to_enabled(&mut self, dir: isize) {
        if self.items.is_empty() {
            return;
        }
        if self
            .items
            .get(self.cursor)
            .map(|i| !i.separator && !i.disabled && !i.hidden)
            .unwrap_or(false)
        {
            return;
        }
        self.move_cursor(dir);
    }

    /// Hide rows where `hide` is true. Does not unhide rows that already match.
    pub fn apply_filter(&mut self, hide: &[bool]) {
        for (item, hide) in self.items.iter_mut().zip(hide.iter().copied()) {
            if hide {
                item.hidden = true;
            }
        }
        self.filtered = true;
        self.skip_to_enabled(1);
    }

    /// Replace the rows after a mask-group write. Keeps the filter flag and the cursor index.
    pub fn replace_items(&mut self, items: Vec<VItem>) {
        let cursor = self.cursor;
        self.items = items;
        if self.items.is_empty() {
            self.cursor = 0;
            self.scroll = 0;
            return;
        }
        self.cursor = cursor.min(self.items.len() - 1);
        if self.scroll > self.cursor {
            self.scroll = self.cursor;
        }
        self.skip_to_enabled(1);
    }

    fn mask_groups_key(&mut self, key: Key) -> Option<WidgetOut> {
        let plain = !key.ctrl && !key.alt && !key.shift;
        if self.filtered
            && plain
            && matches!(key.base, BaseKey::Esc | BaseKey::Enter | BaseKey::F(10))
        {
            self.filtered = false;
            for item in &mut self.items {
                item.hidden = false;
            }
            return Some(WidgetOut::Stay);
        }
        // Enter edits. It must not fall through to a pick, which would close the menu.
        if matches!(key.base, BaseKey::Enter) {
            if key.ctrl || key.alt || self.current_id().is_none() {
                return Some(WidgetOut::Stay);
            }
            return Some(WidgetOut::Done(Done::Mask { cmd: MaskCmd::Edit }));
        }
        let cmd = match (key.ctrl, key.alt, key.shift, key.base) {
            (false, false, false, BaseKey::Insert) => MaskCmd::Insert,
            (false, false, false, BaseKey::Delete) => MaskCmd::Delete,
            (false, false, false, BaseKey::F(4)) => MaskCmd::Edit,
            (false, false, false, BaseKey::F(7)) => MaskCmd::Find,
            (true, false, false, BaseKey::Char('r' | 'R')) => MaskCmd::Restore,
            _ => return None,
        };
        if matches!(cmd, MaskCmd::Edit | MaskCmd::Delete) && self.current_id().is_none() {
            return Some(WidgetOut::Stay);
        }
        Some(WidgetOut::Done(Done::Mask { cmd }))
    }

    fn panel_modes_key(&mut self, key: Key) -> Option<WidgetOut> {
        if key.ctrl || key.alt || key.shift {
            return None;
        }
        match key.base {
            BaseKey::Enter | BaseKey::F(4) => {
                if self.current_id().is_none() {
                    return Some(WidgetOut::Stay);
                }
                Some(WidgetOut::Done(Done::Mode { cmd: ModeCmd::Edit }))
            }
            BaseKey::Insert => Some(WidgetOut::Done(Done::Mode {
                cmd: ModeCmd::Insert,
            })),
            BaseKey::Delete => {
                let Some(id) = self.current_id() else {
                    return Some(WidgetOut::Stay);
                };
                if id.starts_with("custom.") {
                    Some(WidgetOut::Done(Done::Mode {
                        cmd: ModeCmd::Delete,
                    }))
                } else {
                    Some(WidgetOut::Stay)
                }
            }
            BaseKey::Char(c) => {
                let want = c.to_ascii_lowercase();
                if let Some(i) = self.items.iter().position(|it| {
                    hotkey_char(&it.label) == Some(want)
                        && !it.disabled
                        && !it.separator
                        && !it.hidden
                }) {
                    self.cursor = i;
                }
                Some(WidgetOut::Stay)
            }
            _ => None,
        }
    }

    fn highlight_key(&mut self, key: Key) -> Option<WidgetOut> {
        if key.ctrl && !key.alt && !key.shift {
            let cmd = match key.base {
                BaseKey::Up => HighlightCmd::Up,
                BaseKey::Down => HighlightCmd::Down,
                _ => return None,
            };
            return Some(WidgetOut::Done(Done::Highlight { cmd }));
        }
        if key.ctrl || key.alt || key.shift {
            return None;
        }
        match key.base {
            BaseKey::Enter | BaseKey::F(4) => {
                if self.current_id().is_none() {
                    return Some(WidgetOut::Stay);
                }
                Some(WidgetOut::Done(Done::Highlight {
                    cmd: HighlightCmd::Edit,
                }))
            }
            BaseKey::Insert => Some(WidgetOut::Done(Done::Highlight {
                cmd: HighlightCmd::Insert,
            })),
            BaseKey::Delete => {
                if self.current_id().is_none() {
                    return Some(WidgetOut::Stay);
                }
                Some(WidgetOut::Done(Done::Highlight {
                    cmd: HighlightCmd::Delete,
                }))
            }
            BaseKey::Char(c) => {
                let want = c.to_ascii_lowercase();
                if let Some(i) = self.items.iter().position(|it| {
                    hotkey_char(&it.label) == Some(want)
                        && !it.disabled
                        && !it.separator
                        && !it.hidden
                }) {
                    self.cursor = i;
                }
                Some(WidgetOut::Stay)
            }
            _ => None,
        }
    }

    fn current_id(&self) -> Option<String> {
        let item = self.items.get(self.cursor)?;
        if item.separator || item.disabled || item.hidden {
            return None;
        }
        Some(item.id.clone())
    }

    pub fn ensure(&mut self, rows: usize) {
        if rows == 0 {
            return;
        }
        if self.cursor < self.scroll {
            self.scroll = self.cursor;
        } else if self.cursor >= self.scroll + rows {
            self.scroll = self.cursor + 1 - rows;
        }
    }
}

#[derive(Clone, Debug)]
pub struct HItem {
    pub id: String,
    pub label: String,
    pub accel: String,
    pub checked: bool,
    pub separator: bool,
    pub disabled: bool,
}

impl HItem {
    pub fn item(id: &str, label: &str, accel: &str) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            accel: accel.into(),
            checked: false,
            separator: false,
            disabled: false,
        }
    }
    pub fn sep() -> Self {
        Self {
            id: String::new(),
            label: String::new(),
            accel: String::new(),
            checked: false,
            separator: true,
            disabled: true,
        }
    }
    pub fn check(mut self, on: bool) -> Self {
        self.checked = on;
        self
    }
}

#[derive(Clone, Debug)]
pub struct HTab {
    pub title: String,
    pub items: Vec<HItem>,
    pub cursor: usize,
}

#[derive(Clone, Debug)]
pub struct HMenu {
    pub tabs: Vec<HTab>,
    pub current: usize,
}

impl HMenu {
    pub fn on_key(&mut self, key: Key) -> WidgetOut {
        match (key.ctrl, key.alt, key.shift, key.base) {
            (_, _, _, BaseKey::Esc) if !key.ctrl => WidgetOut::Cancel,
            (_, _, _, BaseKey::Left) => {
                self.current = if self.current == 0 {
                    self.tabs.len().saturating_sub(1)
                } else {
                    self.current - 1
                };
                WidgetOut::Stay
            }
            (_, _, _, BaseKey::Right) => {
                self.current = (self.current + 1) % self.tabs.len().max(1);
                WidgetOut::Stay
            }
            (_, _, _, BaseKey::Up) => {
                self.move_item(-1);
                WidgetOut::Stay
            }
            (_, _, _, BaseKey::Down) => {
                self.move_item(1);
                WidgetOut::Stay
            }
            (_, _, _, BaseKey::Enter) => self.activate(),
            (_, _, _, BaseKey::Char(c)) => {
                let want = c.to_ascii_lowercase();
                if let Some(tab) = self.tabs.get(self.current) {
                    if let Some(i) = tab.items.iter().position(|it| {
                        hotkey_char(&it.label) == Some(want) && !it.disabled && !it.separator
                    }) {
                        self.tabs[self.current].cursor = i;
                        return self.activate();
                    }
                }
                if let Some(i) = self
                    .tabs
                    .iter()
                    .position(|t| hotkey_char(&t.title) == Some(want))
                {
                    self.current = i;
                }
                WidgetOut::Stay
            }
            _ => WidgetOut::Stay,
        }
    }

    fn move_item(&mut self, dir: isize) {
        let Some(tab) = self.tabs.get_mut(self.current) else {
            return;
        };
        if tab.items.is_empty() {
            return;
        }
        let mut i = tab.cursor as isize;
        for _ in 0..tab.items.len() {
            i += dir;
            if i < 0 {
                i = tab.items.len() as isize - 1;
            }
            if i >= tab.items.len() as isize {
                i = 0;
            }
            let it = &tab.items[i as usize];
            if !it.separator && !it.disabled {
                tab.cursor = i as usize;
                return;
            }
        }
    }

    fn activate(&self) -> WidgetOut {
        let Some(tab) = self.tabs.get(self.current) else {
            return WidgetOut::Cancel;
        };
        let Some(item) = tab.items.get(tab.cursor) else {
            return WidgetOut::Cancel;
        };
        if item.separator || item.disabled {
            return WidgetOut::Stay;
        }
        WidgetOut::Done(Done::Menu {
            id: item.id.clone(),
        })
    }
}

#[derive(Clone, Debug)]
pub enum Field {
    Label(String),
    Edit {
        value: String,
        cursor: usize,
    },
    Check {
        label: String,
        value: bool,
        /// Far `DIF_DISABLE`. Not focusable, and Space does not toggle it.
        disabled: bool,
    },
    /// `value` selects one of `items`. Left and Right change it. No popup.
    Combo {
        label: String,
        value: i64,
        items: Vec<(i64, String)>,
    },
}

#[derive(Clone, Debug)]
pub struct Button {
    pub label: String,
}

#[derive(Clone, Debug)]
pub struct Form {
    pub id: String,
    pub title: String,
    pub warn: bool,
    pub width: u16,
    pub fields: Vec<Field>,
    pub buttons: Vec<Button>,
    /// Index into focusable controls. The button row is the last focus stop.
    pub focus: usize,
    pub button: usize,
}

impl Form {
    pub fn edits(&self) -> Vec<String> {
        self.fields
            .iter()
            .filter_map(|f| match f {
                Field::Edit { value, .. } => Some(value.clone()),
                _ => None,
            })
            .collect()
    }
    pub fn checks(&self) -> Vec<bool> {
        self.fields
            .iter()
            .filter_map(|f| match f {
                Field::Check { value, .. } => Some(*value),
                _ => None,
            })
            .collect()
    }

    pub fn combos(&self) -> Vec<i64> {
        self.fields
            .iter()
            .filter_map(|f| match f {
                Field::Combo { value, .. } => Some(*value),
                _ => None,
            })
            .collect()
    }

    fn focus_count(&self) -> usize {
        let n = self.fields.iter().filter(|f| field_focusable(f)).count();
        if self.buttons.is_empty() {
            n
        } else {
            n + 1
        }
    }

    fn on_buttons(&self) -> bool {
        let n = self.focus_count();
        !self.buttons.is_empty() && self.focus + 1 == n
    }

    pub fn on_key(&mut self, key: Key) -> WidgetOut {
        match key.base {
            BaseKey::Esc if !key.ctrl => return WidgetOut::Cancel,
            BaseKey::Tab if !key.ctrl => {
                let n = self.focus_count().max(1);
                self.focus = (self.focus + 1) % n;
                return WidgetOut::Stay;
            }
            BaseKey::BackTab if !key.ctrl => {
                let n = self.focus_count().max(1);
                self.focus = (self.focus + n - 1) % n;
                return WidgetOut::Stay;
            }
            BaseKey::Enter if !key.ctrl && !key.alt => {
                if self.on_buttons() {
                    return self.submit(self.button);
                }
                if self.focused_is_check() {
                    self.toggle_focused();
                    return WidgetOut::Stay;
                }
                return self.submit(0);
            }
            BaseKey::Left if self.on_buttons() => {
                if self.button > 0 {
                    self.button -= 1;
                }
                return WidgetOut::Stay;
            }
            BaseKey::Right if self.on_buttons() => {
                if self.button + 1 < self.buttons.len() {
                    self.button += 1;
                }
                return WidgetOut::Stay;
            }
            BaseKey::Left | BaseKey::Right if !self.on_buttons() && self.focused_is_combo() => {
                let dir = if matches!(key.base, BaseKey::Left) {
                    -1
                } else {
                    1
                };
                self.step_focused_combo(dir);
                return WidgetOut::Stay;
            }
            BaseKey::Char(' ') if self.focused_is_check() && !key.ctrl => {
                self.toggle_focused();
                return WidgetOut::Stay;
            }
            BaseKey::Char(c) if key.alt || (self.on_buttons() && !key.ctrl) => {
                let want = c.to_ascii_lowercase();
                if let Some(i) = self
                    .buttons
                    .iter()
                    .position(|b| hotkey_char(&b.label) == Some(want))
                {
                    return self.submit(i);
                }
                if let Some(idx) = self.check_index_by_hotkey(want) {
                    self.focus = idx;
                    self.toggle_focused();
                    return WidgetOut::Stay;
                }
                if key.alt {
                    return WidgetOut::Stay;
                }
            }
            _ => {}
        }
        if !self.on_buttons() {
            self.edit_key(key);
        }
        WidgetOut::Stay
    }

    pub fn paste(&mut self, text: &str) {
        if let Some(Field::Edit { value, cursor }) = self.focused_edit_mut() {
            let i = byte_at(value, *cursor);
            value.insert_str(i, text);
            *cursor += text.chars().count();
        }
    }

    fn submit(&mut self, button: usize) -> WidgetOut {
        self.button = button;
        WidgetOut::Done(Done::Form {
            id: self.id.clone(),
            texts: self.edits(),
            checks: self.checks(),
            combos: self.combos(),
            button,
        })
    }

    fn focused_is_check(&self) -> bool {
        self.focused_field()
            .map(|f| matches!(f, Field::Check { .. }))
            .unwrap_or(false)
    }

    fn focused_is_combo(&self) -> bool {
        self.focused_field()
            .map(|f| matches!(f, Field::Combo { .. }))
            .unwrap_or(false)
    }

    fn focused_field(&self) -> Option<&Field> {
        self.fields
            .iter()
            .filter(|f| field_focusable(f))
            .nth(self.focus)
    }

    fn focused_edit_mut(&mut self) -> Option<&mut Field> {
        let focus = self.focus;
        self.fields
            .iter_mut()
            .filter(|f| field_focusable(f))
            .nth(focus)
    }

    fn step_focused_combo(&mut self, dir: isize) {
        let Some(Field::Combo { value, items, .. }) = self.focused_edit_mut() else {
            return;
        };
        if items.is_empty() {
            return;
        }
        let next_value = {
            let current = items
                .iter()
                .position(|(item, _)| item == value)
                .unwrap_or(0);
            let len = items.len() as isize;
            let next = (current as isize + dir).rem_euclid(len) as usize;
            items[next].0
        };
        *value = next_value;
    }

    fn toggle_focused(&mut self) {
        let flipped = match self.focused_edit_mut() {
            Some(Field::Check {
                value, disabled, ..
            }) if !*disabled => {
                *value = !*value;
                true
            }
            _ => false,
        };
        if flipped {
            self.sync_autocomplete_modal();
            self.sync_viewer_save_codepage();
        }
    }

    /// Far `LinkFlags`: a clear ShowList disables ModalList and leaves its value.
    fn sync_autocomplete_modal(&mut self) {
        if self.id != "opt.complete" {
            return;
        }
        let show = crate::lang::msg("MConfigAutoCompleteShowList");
        let modal = crate::lang::msg("MConfigAutoCompleteModalList");
        let show_list = self.fields.iter().find_map(|field| match field {
            Field::Check { label, value, .. } if label == &show => Some(*value),
            _ => None,
        });
        let Some(show_list) = show_list else {
            return;
        };
        for field in &mut self.fields {
            if let Field::Check {
                label, disabled, ..
            } = field
            {
                if label == &modal {
                    *disabled = !show_list;
                }
            }
        }
    }

    /// Checked SavePos forces SaveCodepage on and disables it. Only `opt.viewer`.
    fn sync_viewer_save_codepage(&mut self) {
        if self.id != "opt.viewer" {
            return;
        }
        let save_pos_label = crate::lang::msg("MViewConfigSavePos");
        let save_cp_label = crate::lang::msg("MViewConfigSaveCodepage");
        let save_pos = self.fields.iter().find_map(|field| match field {
            Field::Check { label, value, .. } if label == &save_pos_label => Some(*value),
            _ => None,
        });
        let Some(save_pos) = save_pos else {
            return;
        };
        for field in &mut self.fields {
            if let Field::Check {
                label,
                value,
                disabled,
            } = field
            {
                if label == &save_cp_label {
                    if save_pos {
                        *value = true;
                        *disabled = true;
                    } else {
                        *disabled = false;
                    }
                }
            }
        }
    }

    fn check_index_by_hotkey(&self, want: char) -> Option<usize> {
        let mut n = 0;
        for f in &self.fields {
            match f {
                Field::Check {
                    label, disabled, ..
                } => {
                    if *disabled {
                        continue;
                    }
                    if hotkey_char(label) == Some(want) {
                        return Some(n);
                    }
                    n += 1;
                }
                Field::Edit { .. } | Field::Combo { .. } => n += 1,
                Field::Label(_) => {}
            }
        }
        None
    }

    fn edit_key(&mut self, key: Key) {
        let Some(Field::Edit { value, cursor }) = self.focused_edit_mut() else {
            return;
        };
        match key.base {
            BaseKey::Left => *cursor = cursor.saturating_sub(1),
            BaseKey::Right => {
                if *cursor < value.chars().count() {
                    *cursor += 1;
                }
            }
            BaseKey::Home => *cursor = 0,
            BaseKey::End => *cursor = value.chars().count(),
            BaseKey::Backspace if *cursor > 0 => {
                let c = *cursor - 1;
                let s = byte_at(value, c);
                let e = byte_at(value, c + 1);
                value.replace_range(s..e, "");
                *cursor = c;
            }
            BaseKey::Delete => {
                if *cursor < value.chars().count() {
                    let s = byte_at(value, *cursor);
                    let e = byte_at(value, *cursor + 1);
                    value.replace_range(s..e, "");
                }
            }
            BaseKey::Char(ch) if !key.ctrl && !key.alt => {
                let i = byte_at(value, *cursor);
                value.insert(i, ch);
                *cursor += 1;
            }
            _ => {}
        }
    }
}

fn byte_at(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(i, _)| i)
        .unwrap_or(s.len())
}

#[derive(Clone, Debug)]
pub struct Message {
    pub id: String,
    pub title: String,
    pub lines: Vec<String>,
    pub buttons: Vec<String>,
    pub button: usize,
    pub warn: bool,
}

impl Message {
    pub fn on_key(&mut self, key: Key) -> WidgetOut {
        match key.base {
            BaseKey::Esc if !key.ctrl => WidgetOut::Cancel,
            BaseKey::Left if self.button > 0 => {
                self.button -= 1;
                WidgetOut::Stay
            }
            BaseKey::Right if self.button + 1 < self.buttons.len() => {
                self.button += 1;
                WidgetOut::Stay
            }
            BaseKey::Enter => WidgetOut::Done(Done::Ask {
                id: self.id.clone(),
                button: self.button,
            }),
            BaseKey::Char(c) => {
                let want = c.to_ascii_lowercase();
                if let Some(i) = self
                    .buttons
                    .iter()
                    .position(|b| hotkey_char(b) == Some(want))
                {
                    WidgetOut::Done(Done::Ask {
                        id: self.id.clone(),
                        button: i,
                    })
                } else {
                    WidgetOut::Stay
                }
            }
            _ => WidgetOut::Stay,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Modal {
    Folder(crate::tree::FolderPicker),
    Menu(HMenu),
    List(VMenu),
    Form(Form),
    Ask(Message),
}

impl Modal {
    pub fn on_key(&mut self, key: Key) -> WidgetOut {
        match self {
            Self::Folder(_) => WidgetOut::Stay,
            Self::Menu(m) => m.on_key(key),
            Self::List(m) => m.on_key(key),
            Self::Form(f) => f.on_key(key),
            Self::Ask(m) => m.on_key(key),
        }
    }
    pub fn paste(&mut self, text: &str) {
        if let Self::Form(f) = self {
            f.paste(text);
        }
    }
}

#[derive(Clone, Debug)]
pub enum WidgetOut {
    Stay,
    Cancel,
    Done(Done),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskCmd {
    Insert,
    Edit,
    Delete,
    Restore,
    Find,
}

/// `opt.modes` key. The menu stays open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeCmd {
    Edit,
    Insert,
    Delete,
}

/// `opt.highlight` key. The menu stays open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HighlightCmd {
    Edit,
    Insert,
    Delete,
    Up,
    Down,
}

#[derive(Clone, Debug)]
pub enum Done {
    Filter(crate::filtermenu::Command),
    Pick {
        menu: String,
        item: String,
    },
    Menu {
        id: String,
    },
    Form {
        id: String,
        texts: Vec<String>,
        checks: Vec<bool>,
        combos: Vec<i64>,
        button: usize,
    },
    Ask {
        id: String,
        button: usize,
    },
    /// `opt.masks` key. The menu stays open; the command pushes a form or confirm.
    Mask {
        cmd: MaskCmd,
    },
    /// `opt.modes` key. The menu stays open; the command edits, inserts, or deletes.
    Mode {
        cmd: ModeCmd,
    },
    /// `opt.highlight` key. The menu stays open.
    Highlight {
        cmd: HighlightCmd,
    },
}

pub fn plain(label: &str) -> String {
    strip_hotkey(label)
}

pub(crate) fn field_focusable(field: &Field) -> bool {
    match field {
        Field::Edit { .. } | Field::Combo { .. } => true,
        Field::Check { disabled, .. } => !disabled,
        Field::Label(_) => false,
    }
}

pub fn edit_field(value: impl Into<String>) -> Field {
    let value = value.into();
    let cursor = value.chars().count();
    Field::Edit { value, cursor }
}
