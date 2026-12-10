//! Menus, dialogs, and message boxes. Behavior follows Far: hotkeys, tab order, Esc cancels.

use crate::interf::{hotkey_char, strip_hotkey};
use crate::keys::{BaseKey, Key};

#[derive(Clone, Debug, PartialEq, Eq)]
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
    pub(crate) fn selectable(&self) -> bool {
        !self.hidden && !self.disabled && !self.separator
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
    /// First visible row, excluding hidden items.
    pub scroll: usize,
    pressed: Option<crate::keys::MouseButton>,
    /// Far mask-group filter. Esc, F10, and Enter clear it instead of closing.
    pub filtered: bool,
    /// `opt.modes` Ins. The edit form id stays `opt.modes.edit` either way.
    pub modes_insert: bool,
    /// `opt.highlight` Ins. The edit form id stays `opt.highlight.edit` either way.
    pub highlight_insert: bool,
    pub(crate) user_page: Option<crate::user_menu::Page>,
    pub(crate) command_records: Vec<crate::command_history::Record>,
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
            pressed: None,
            filtered: false,
            modes_insert: false,
            highlight_insert: false,
            filter_editor: None,
            command_records: Vec::new(),
            user_page: None,
        };
        menu.skip_to_enabled(1);
        menu
    }

    pub fn on_key(&mut self, key: Key) -> WidgetOut {
        self.on_key_with_rows(key, self.visible_count())
    }

    pub(crate) fn on_key_with_rows(&mut self, key: Key, rows: usize) -> WidgetOut {
        self.pressed = None;
        self.ensure(rows);
        let outcome = self.handle_key(key, rows);
        self.ensure(rows);
        outcome
    }

    fn handle_key(&mut self, key: Key, rows: usize) -> WidgetOut {
        let path_action = match (self.id.as_str(), key.ctrl, key.shift, key.alt, key.base) {
            ("history.folder", true, true, false, BaseKey::Enter) => Some(HistoryPathAction::PassiveFolder),
            ("history.folder", false, true, false, BaseKey::Enter) => Some(HistoryPathAction::FolderWithoutHistory),
            ("history.view", false, true, false, BaseKey::Enter) => Some(HistoryPathAction::ViewWithoutHistory),
            ("history.view", false, false, false, BaseKey::F(3)) => Some(HistoryPathAction::View),
            ("history.view", false, false, false, BaseKey::F(4)) => Some(HistoryPathAction::Edit),
            _ => None,
        };
        if let Some(action) = path_action {
            return self.items.get(self.cursor).and_then(|item| item.id.parse().ok())
                .map_or(WidgetOut::Stay, |index| WidgetOut::Done(Done::HistoryPath(action, index)));
        }
        if matches!(self.id.as_str(), "history.cmd" | "history.folder" | "history.view")
            && key.base == BaseKey::Enter && (key.ctrl || key.alt || key.shift)
        {
            if key.ctrl && !key.alt && !key.shift {
                if let Some(item) = self.items.get(self.cursor).filter(|item| !item.disabled && !item.hidden) {
                    return WidgetOut::Done(Done::HistoryDraft(strip_hotkey(&item.label)));
                }
            }
            // Other Far modifiers select a different panel, window, or execution mode.
            // They must not silently execute a command in the foreground.
            return WidgetOut::Stay;
        }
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
        if cfg!(target_os = "linux") && self.id == "usermenu" && !key.ctrl && !key.alt {
            if let Some(page) = self.user_page.as_ref() {
                match key.base {
                    BaseKey::Right if page.submenu_at(self.cursor) => return self.activate(),
                    BaseKey::Left if page.nested => return WidgetOut::Cancel,
                    BaseKey::F(n) if !key.shift => {
                        if let Some(i) = self.items.iter().position(|item| item.accel.eq_ignore_ascii_case(&format!("F{n}"))) {
                            self.cursor = i;
                            return self.activate();
                        }
                    }
                    _ => {}
                }
            }
            match key.base {
                BaseKey::Delete if !key.shift => return WidgetOut::Done(Done::UserMenuDelete),
                BaseKey::Insert if !key.shift => return WidgetOut::Done(Done::UserMenuEdit(true)),
                BaseKey::F(4) => return WidgetOut::Done(Done::UserMenuEdit(false)),
                _ => {}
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
            (false, false, false, BaseKey::PageUp | BaseKey::PageDown) => {
                self.page(key.base == BaseKey::PageDown, rows);
                WidgetOut::Stay
            }
            (_, _, _, BaseKey::Home) | (true, false, false, BaseKey::PageUp) => {
                self.cursor = 0;
                self.skip_to_enabled(1);
                WidgetOut::Stay
            }
            (_, _, _, BaseKey::End) | (true, false, false, BaseKey::PageDown) => {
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

    pub(crate) fn filter_help(&self) -> Option<&'static str> {
        self.filter_editor.as_ref().map(|_| "+ include  - exclude  I/X strong  Ins add  F4 edit  Del remove")
    }

    pub(crate) fn rect(&self, area: ratatui::layout::Rect) -> Option<ratatui::layout::Rect> {
        use unicode_width::UnicodeWidthStr;
        let mut width = self.title.width() + 4;
        for item in self.items.iter().filter(|item| !item.hidden) {
            width = width.max(item.label.width() + item.accel.width() + 6);
        }
        if let Some(help) = self.filter_help() {
            width = width.max(help.width() + 4);
        }
        let width = width.max(20).min(usize::from(area.width.saturating_sub(2))) as u16;
        let height = (self.viewport_rows(area.height) as u16 + 2 + u16::from(self.filter_editor.is_some()))
            .max(3).min(area.height.saturating_sub(2));
        (width >= 4 && height >= 3).then(|| crate::interf::center(area, width, height))
    }

    pub(crate) fn on_mouse(
        &mut self,
        mouse: crate::keys::Mouse,
        area: ratatui::layout::Rect,
        settings: &crate::config::VMenuSettings,
    ) -> Option<BaseKey> {
        use crate::keys::{MouseButton, MouseKind};
        let released = if matches!(mouse.kind, MouseKind::Up(_)) { self.pressed.take() } else { None };
        if matches!(mouse.kind, MouseKind::Down(_)) {
            self.pressed = None;
        }
        let rect = self.rect(area)?;
        if !rect.contains((mouse.x, mouse.y).into()) {
            let action = match mouse.kind {
                MouseKind::Down(MouseButton::Left) => settings.l_btn_click,
                MouseKind::Down(MouseButton::Middle) => settings.m_btn_click,
                MouseKind::Down(MouseButton::Right) => settings.r_btn_click,
                _ => return None,
            };
            return match action {
                crate::config::VMENU_CLICK_APPLY => Some(BaseKey::Enter),
                crate::config::VMENU_CLICK_CANCEL => Some(BaseKey::Esc),
                _ => None,
            };
        }
        let rows = self.viewport_rows(area.height);
        if mouse.x == rect.x || mouse.x == rect.right() - 1 || mouse.y <= rect.y {
            return None;
        }
        let row = usize::from(mouse.y - rect.y - 1);
        if row >= rows {
            return None;
        }
        if mouse.kind == MouseKind::Down(MouseButton::Middle) {
            return Some(BaseKey::Enter);
        }
        self.ensure(rows);
        let index = self.index_at_visual_row(self.scroll + row)?;
        if self.items[index].separator || self.items[index].disabled {
            return None;
        }
        match mouse.kind {
            MouseKind::Down(button @ (MouseButton::Left | MouseButton::Right)) => {
                self.pressed = Some(button);
                self.cursor = index;
            }
            MouseKind::Moved | MouseKind::Drag(MouseButton::Left | MouseButton::Right) => {
                self.cursor = index;
            }
            MouseKind::Up(button) if released == Some(button) => return Some(BaseKey::Enter),
            _ => {}
        }
        None
    }

    pub fn click(&mut self, row: usize) -> WidgetOut {
        if let Some(idx) = self.index_at_visual_row(self.scroll.saturating_add(row))
            .filter(|&idx| !self.items[idx].separator && !self.items[idx].disabled)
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
        if !item.selectable() {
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
            if it.selectable() {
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
            .map(VItem::selectable)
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

    pub(crate) fn visible_count(&self) -> usize {
        self.items.iter().filter(|item| !item.hidden).count()
    }

    pub(crate) fn viewport_rows(&self, height: u16) -> usize {
        usize::from(height.saturating_sub(4 + u16::from(self.filter_editor.is_some())))
            .min(self.visible_count())
    }

    fn visual_row(&self, index: usize) -> usize {
        self.items.iter().take(index).filter(|item| !item.hidden).count()
    }

    fn index_at_visual_row(&self, row: usize) -> Option<usize> {
        self.items.iter().enumerate().filter(|(_, item)| !item.hidden)
            .nth(row).map(|(index, _)| index)
    }

    pub(crate) fn first_visible(&self, rows: usize) -> usize {
        let cursor = self.visual_row(self.cursor);
        self.scroll.min(cursor)
            .max((cursor + 1).saturating_sub(rows))
            .min(self.visible_count().saturating_sub(rows))
    }

    pub fn ensure(&mut self, rows: usize) {
        if rows != 0 {
            self.scroll = self.first_visible(rows);
        }
    }

    fn page(&mut self, down: bool, rows: usize) {
        if rows == 0 {
            return;
        }
        let current = self.visual_row(self.cursor);
        let target = if down {
            current.saturating_add(rows).min(self.visible_count().saturating_sub(1))
        } else {
            current.saturating_sub(rows)
        };
        if let Some(index) = self.index_at_visual_row(target) {
            self.cursor = index;
            self.skip_to_enabled(if down { -1 } else { 1 });
            self.scroll = if down { self.scroll + 1 } else { target };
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
    pub right_active: bool,
    pub submenu_open: bool,
    pub(crate) first_visible: usize,
    pub(crate) pressed: Option<(crate::keys::MouseButton, usize, usize)>,
    pub tabs: Vec<HTab>,
    pub current: usize,
}

impl HMenu {
    pub fn tab_start(&self, index: usize) -> u16 {
        use unicode_width::UnicodeWidthStr;
        self.tabs.iter().take(index).fold(2, |x, tab| {
            x + 4 + UnicodeWidthStr::width(strip_hotkey(&tab.title).as_str()) as u16
        })
    }

    pub fn submenu_rect(&self, area: ratatui::layout::Rect) -> Option<ratatui::layout::Rect> {
        use unicode_width::UnicodeWidthStr;
        if !self.submenu_open || area.width < 4 || area.height < 4 {
            return None;
        }
        let tab = self.tabs.get(self.current)?;
        let width = tab
            .items
            .iter()
            .map(|it| strip_hotkey(&it.label).width() + it.accel.width() + 6)
            .max()
            .unwrap_or(0)
            .max(24)
            .min(usize::from(area.width)) as u16;
        let x = self.tab_start(self.current).min(area.width - width);
        let height = (tab.items.len() as u16 + 2).min(area.height - 1);
        Some(ratatui::layout::Rect::new(
            area.x + x,
            area.y + 1,
            width,
            height,
        ))
    }

    pub fn first_row(&self, height: u16) -> usize {
        let cursor = self.tabs[self.current].cursor;
        self.first_visible
            .min(cursor)
            .max(cursor.saturating_sub(usize::from(height.saturating_sub(3))))
    }

    pub fn on_mouse(
        &mut self,
        mouse: crate::keys::Mouse,
        area: ratatui::layout::Rect,
    ) -> WidgetOut {
        use crate::keys::{MouseButton, MouseKind};
        let down = matches!(
            mouse.kind,
            MouseKind::Down(MouseButton::Left | MouseButton::Right)
        );
        if !mouse.ctrl && !mouse.alt && !mouse.shift {
            match mouse.kind {
                MouseKind::ScrollLeft => return self.on_key_in_area(Key::plain(BaseKey::Left), area),
                MouseKind::ScrollRight => return self.on_key_in_area(Key::plain(BaseKey::Right), area),
                _ => {}
            }
        }
        let tracking = matches!(mouse.kind, MouseKind::Moved | MouseKind::Drag(_));
        if mouse.y == area.y && (down || tracking) {
            self.first_visible = 0;
            self.current = (0..self.tabs.len())
                .rev()
                .find(|&i| mouse.x >= area.x + self.tab_start(i))
                .unwrap_or(0);
            self.submenu_open = true;
            self.pressed = None;
            return WidgetOut::Stay;
        }
        if let Some(rect) = self.submenu_rect(area) {
            if rect.contains((mouse.x, mouse.y).into()) {
                if mouse.x <= rect.x
                    || mouse.x >= rect.right() - 1
                    || mouse.y <= rect.y
                    || mouse.y >= rect.bottom() - 1
                {
                    self.pressed = None;
                    return WidgetOut::Stay;
                }
                self.first_visible = self.first_row(rect.height);
                let row = self.first_visible + usize::from(mouse.y - rect.y - 1);
                let tab = &mut self.tabs[self.current];
                if tab
                    .items
                    .get(row)
                    .is_some_and(|item| !item.disabled && !item.separator)
                {
                    match mouse.kind {
                        MouseKind::Down(btn @ (MouseButton::Left | MouseButton::Right)) => {
                            tab.cursor = row;
                            self.pressed = Some((btn, self.current, row));
                        }
                        MouseKind::Up(btn)
                            if self.pressed.take() == Some((btn, self.current, row)) =>
                        {
                            return self.activate();
                        }
                        MouseKind::Moved | MouseKind::Drag(_) => tab.cursor = row,
                        MouseKind::ScrollUp => self.move_item(-1),
                        MouseKind::ScrollDown => self.move_item(1),
                        _ => {}
                    }
                } else {
                    self.pressed = None;
                }
                return WidgetOut::Stay;
            }
        }
        self.pressed = None;
        if down {
            WidgetOut::Cancel
        } else {
            WidgetOut::Stay
        }
    }

    pub fn on_key(&mut self, key: Key) -> WidgetOut {
        self.on_key_in_area(key, ratatui::layout::Rect::new(0, 0, u16::MAX, u16::MAX))
    }

    pub(crate) fn on_key_in_area(&mut self, key: Key, area: ratatui::layout::Rect) -> WidgetOut {
        self.pressed = None;
        if let Some(rect) = self.submenu_rect(area) {
            self.first_visible = self.first_row(rect.height);
            if !key.ctrl
                && !key.alt
                && !key.shift
                && matches!(key.base, BaseKey::PageUp | BaseKey::PageDown)
            {
                self.page(key.base == BaseKey::PageDown, usize::from(rect.height - 2));
                return WidgetOut::Stay;
            }
        }
        let last = self.tabs.len().saturating_sub(1);
        let previous = self.current;
        let base = match (key.ctrl, key.alt, key.shift, key.base) {
            (true, false, false, BaseKey::PageUp) => BaseKey::Home,
            (true, false, false, BaseKey::PageDown) => BaseKey::End,
            _ => key.base,
        };
        let plain = !key.ctrl && !key.alt && !key.shift;
        if (matches!(base, BaseKey::Left | BaseKey::Right | BaseKey::Tab) && !plain)
            || (matches!(base, BaseKey::Home | BaseKey::End) && (key.alt || key.shift))
        {
            return WidgetOut::Stay;
        }
        match base {
            BaseKey::Esc | BaseKey::F(10) if !key.ctrl => {
                if !self.submenu_open {
                    return WidgetOut::Cancel;
                }
                self.submenu_open = false;
            }
            BaseKey::Left => {
                self.current = if self.current == 0 {
                    last
                } else {
                    self.current - 1
                }
            }
            BaseKey::Right => self.current = (self.current + 1) % self.tabs.len().max(1),
            BaseKey::Tab => {
                self.current = if self.current == 0 || (self.current != last && !self.right_active)
                {
                    last
                } else {
                    0
                };
            }
            BaseKey::Home if !self.submenu_open => self.current = 0,
            BaseKey::End if !self.submenu_open => self.current = last,
            BaseKey::Up | BaseKey::Down | BaseKey::Enter if !self.submenu_open => {
                self.submenu_open = true
            }
            BaseKey::Up => self.move_item(-1),
            BaseKey::Down => self.move_item(1),
            BaseKey::Home => {
                self.tabs[self.current].cursor =
                    self.tabs[self.current].items.len().saturating_sub(1);
                self.move_item(1);
            }
            BaseKey::End => {
                self.tabs[self.current].cursor = 0;
                self.move_item(-1);
            }
            BaseKey::Enter => return self.activate(),
            BaseKey::Char(c) => {
                let want = c.to_ascii_lowercase();
                if self.submenu_open {
                    if let Some(i) = self.tabs[self.current].items.iter().position(|it| {
                        hotkey_char(&it.label) == Some(want) && !it.disabled && !it.separator
                    }) {
                        self.tabs[self.current].cursor = i;
                        return self.activate();
                    }
                } else if let Some(i) = self
                    .tabs
                    .iter()
                    .position(|tab| hotkey_char(&tab.title) == Some(want))
                {
                    self.current = i;
                    self.submenu_open = true;
                }
            }
            _ => {}
        }
        if previous != self.current {
            self.first_visible = 0;
        }
        WidgetOut::Stay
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

    fn page(&mut self, down: bool, rows: usize) {
        let tab = &mut self.tabs[self.current];
        let selectable = |item: &HItem| !item.separator && !item.disabled;
        let count = tab.items.len();
        if count == 0 {
            return;
        }
        let (cursor, first) = if down {
            let target = (tab.cursor + rows).min(count - 1);
            (
                tab.items[..=target].iter().rposition(selectable),
                self.first_visible + 1,
            )
        } else {
            let target = tab.cursor.saturating_sub(rows);
            (
                tab.items[target..].iter().position(selectable).map(|i| target + i),
                target,
            )
        };
        if let Some(cursor) = cursor {
            tab.cursor = cursor;
            self.first_visible = first.min(count.saturating_sub(rows));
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
        if let Some(Field::Check { value, disabled: false, .. }) = self.focused_edit_mut() {
            *value = !*value;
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
    pub(crate) fn layout(&self, area: ratatui::layout::Rect) -> (ratatui::layout::Rect, Vec<(usize, ratatui::layout::Rect)>) {
        use ratatui::layout::Rect;
        use unicode_width::UnicodeWidthStr;
        let widths: Vec<_> = self.buttons.iter().map(|label| strip_hotkey(label).width() + 4).collect();
        let total = widths.iter().sum::<usize>() + widths.len().saturating_sub(1);
        let content = self.lines.iter().map(|s| s.width()).chain([self.title.width(), total]).max().unwrap_or(0);
        let width = (content + 4).max(24).min(usize::from(area.width.saturating_sub(2))) as u16;
        let height = (self.lines.len() + 4).min(usize::from(area.height.saturating_sub(1))) as u16;
        let frame = crate::interf::center(area, width, height);
        let mut buttons = Vec::new();
        if width < 4 || height < 3 { return (frame, buttons); }
        let room = usize::from(width - 2);
        let mut first = 0;
        let mut used = widths.iter().take(self.button + 1).map(|w| w + 1).sum::<usize>().saturating_sub(1);
        while used > room && first < self.button && first < widths.len() {
            used = used.saturating_sub(widths[first] + 1);
            first += 1;
        }
        let mut x = frame.x + 1 + (room.saturating_sub(total) / 2) as u16;
        for (index, width) in widths.into_iter().enumerate().skip(first) {
            if x >= frame.right() - 1 { break; }
            let width = width.min(usize::from(frame.right() - 1 - x)) as u16;
            buttons.push((index, Rect::new(x, frame.bottom() - 2, width, 1)));
            x = x.saturating_add(width).saturating_add(1);
        }
        (frame, buttons)
    }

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
    Help(crate::helptext::Help),
    Folder(crate::tree::FolderPicker),
    Menu(HMenu),
    List(VMenu),
    Form(Form),
    Dialog(crate::dialog::Dialog),
    Ask(Message),
}

impl Modal {
    pub fn on_key(&mut self, key: Key) -> WidgetOut {
        match self {
            Self::Folder(_) | Self::Help(_) => WidgetOut::Stay,
            Self::Menu(m) => m.on_key(key),
            Self::List(m) => m.on_key(key),
            Self::Form(f) => f.on_key(key),
            Self::Dialog(d) => d.on_key(key),
            Self::Ask(m) => m.on_key(key),
        }
    }
    pub fn paste(&mut self, text: &str) {
        match self {
            Self::Form(f) => f.paste(text),
            Self::Dialog(d) => d.paste(text),
            _ => {}
        }
    }
}

#[derive(Clone, Debug)]
pub enum WidgetOut {
    Stay,
    Rejected { title: String, message: String },
    Command(crate::dialog::DialogCommand),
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryPathAction {
    Folder, PassiveFolder, FolderWithoutHistory, View, ViewWithoutHistory, Edit,
}

#[derive(Clone, Debug)]
pub enum Done {
    UserMenuEdit(bool),
    UserMenuDelete,
    HistoryPath(HistoryPathAction, usize),
    HistoryDraft(String),
    Dialog(crate::dialog::DialogResult),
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
