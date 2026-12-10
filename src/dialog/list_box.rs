use crate::{
    keys::{BaseKey, Key},
    widgets::VItem,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListBox {
    // Retain the declaration index while navigating in visible-row coordinates.
    items: Vec<(usize, VItem)>,
    selectable: Vec<usize>,
    cursor: Option<usize>,
    first: usize,
    pub(super) rows: u16,
    keep_open: bool,
}

impl ListBox {
    pub(super) fn new(items: Vec<VItem>, selected: usize, rows: u16, keep_open: bool) -> Self {
        assert!(rows > 0);
        let items: Vec<_> = items
            .into_iter()
            .enumerate()
            .filter(|(_, i)| !i.hidden)
            .collect();
        let selectable = items
            .iter()
            .enumerate()
            .filter_map(|(row, (_, item))| item.selectable().then_some(row))
            .collect();
        let start = items.partition_point(|(index, _)| *index < selected);
        let mut list = Self {
            items,
            selectable,
            cursor: None,
            first: 0,
            rows,
            keep_open,
        };
        list.seek(start, true, false);
        list
    }

    pub fn selection(&self) -> Option<usize> {
        self.cursor.map(|row| self.items[row].0)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn native_position(&self) -> (isize, isize) {
        let top = self
            .items
            .get(self.first_visible(self.rows.into()))
            .map_or(-1, |(i, _)| *i as isize);
        (self.selection().map_or(-1, |i| i as isize), top)
    }
    #[cfg(target_os = "linux")]
    pub(super) fn native_select(&mut self, index: isize, top: isize) {
        let index = index.max(0) as usize;
        let forward = self.selection().is_none_or(|old| index >= old);
        let row = self.items.partition_point(|(id, _)| *id < index);
        let row = if !forward && self.items.get(row).is_none_or(|(id, _)| *id > index) {
            row.saturating_sub(1)
        } else {
            row
        };
        self.seek(row, forward, false);
        if top >= 0 {
            self.first = self.items.partition_point(|(id, _)| *id < top as usize);
        }
        self.first = self.first_visible(self.rows.into());
    }
    fn first_visible(&self, rows: usize) -> usize {
        let pos = self.cursor.unwrap_or(0);
        self.first
            .min(pos)
            .max((pos + 1).saturating_sub(rows))
            .min(self.items.len().saturating_sub(rows))
    }

    fn visible(&self, rows: usize) -> impl Iterator<Item = &(usize, VItem)> {
        self.items.iter().skip(self.first_visible(rows)).take(rows)
    }

    // Far searches in the requested direction first, then wraps or tries the opposite direction.
    fn seek(&mut self, row: usize, forward: bool, wrap: bool) {
        self.cursor = match self.selectable.binary_search(&row) {
            Ok(_) => Some(row),
            Err(at) if forward => self
                .selectable
                .get(at)
                .or_else(|| {
                    if wrap {
                        self.selectable.first()
                    } else {
                        self.selectable.last()
                    }
                })
                .copied(),
            Err(at) => self.selectable[..at]
                .last()
                .or_else(|| {
                    if wrap {
                        self.selectable.last()
                    } else {
                        self.selectable.first()
                    }
                })
                .copied(),
        };
    }

    pub(super) fn step(&mut self, forward: bool, wrap: bool, rows: usize) {
        let Some(pos) = self.cursor else { return };
        self.first = self.first_visible(rows);
        let last = self.items.len() - 1;
        let target = if forward {
            if wrap && pos == last {
                0
            } else {
                (pos + 1).min(last)
            }
        } else if wrap && pos == 0 {
            last
        } else {
            pos.saturating_sub(1)
        };
        self.seek(target, forward, wrap);
        self.first = self.first_visible(rows);
    }

    pub(super) fn click(&mut self, offset: usize, rows: usize) {
        self.first = self.first_visible(rows);
        let row = self.first + offset;
        if self
            .items
            .get(row)
            .is_some_and(|(_, item)| item.selectable())
        {
            self.cursor = Some(row);
        }
    }

    pub(super) fn has_scrollbar(&self, rows: usize) -> bool {
        rows >= 2 && self.items.len() > rows
    }

    fn scrollbar_glyph(&self, row: usize, rows: usize) -> &'static str {
        if row == 0 {
            return "▲";
        }
        if row + 1 == rows {
            return "▼";
        }
        let track = rows - 2;
        let thumb = (rows * track).div_ceil(self.items.len()).clamp(1, track);
        let start = self.first_visible(rows) * (track - thumb) / (self.items.len() - rows);
        if (start..start + thumb).contains(&(row - 1)) {
            "█"
        } else {
            "░"
        }
    }

    pub(super) fn render(
        &self,
        buf: &mut ratatui::buffer::Buffer,
        bounds: ratatui::layout::Rect,
        pal: &crate::palette::Palette,
        enabled: bool,
    ) {
        use crate::interf;
        use unicode_width::UnicodeWidthStr;
        let rows = usize::from(bounds.height);
        let scrollbar = self.has_scrollbar(rows);
        let width = bounds.width.saturating_sub(u16::from(scrollbar));
        for (row, (index, item)) in self.visible(rows).enumerate() {
            let y = bounds.y + row as u16;
            if item.separator {
                interf::hline_single(buf, bounds.x, y, width, pal.dialog_box);
                if !item.label.is_empty() && width > 3 {
                    let text = format!(
                        " {} ",
                        interf::truncate(&item.label, usize::from(width - 2))
                    );
                    let pos = (usize::from(width) - text.width()) / 2;
                    interf::put(buf, bounds.x + pos as u16, y, &text, pal.dialog_box);
                }
            } else {
                let style = if !enabled || item.disabled {
                    pal.dialog_disabled
                } else if self.selection() == Some(*index) {
                    pal.dialog_edit_sel
                } else {
                    pal.dialog
                };
                interf::put_clip(
                    buf,
                    bounds.x,
                    y,
                    width,
                    &interf::pad_fit(&item.label, width.into(), false),
                    style,
                );
            }
            if scrollbar {
                interf::put(
                    buf,
                    bounds.right() - 1,
                    y,
                    self.scrollbar_glyph(row, rows),
                    pal.dialog_box,
                );
            }
        }
    }

    pub(super) fn drag_thumb(&mut self, offset: usize, rows: usize) {
        if !self.has_scrollbar(rows) {
            return;
        }
        let last = self.items.len() - 1;
        let row = (last * offset / rows.saturating_sub(3).max(1)).min(last);
        self.seek(row, row >= self.cursor.unwrap_or(0), false);
        self.first = self.first_visible(rows);
    }

    pub(super) fn on_key(&mut self, key: Key, rows: usize) -> bool {
        use BaseKey::*;
        if key.alt || key.ctrl || key.shift {
            return false;
        }
        let pos = self.cursor.unwrap_or(0);
        self.first = self.first_visible(rows);
        match key.base {
            Home => self.seek(0, true, false),
            End => self.seek(self.items.len().saturating_sub(1), false, false),
            Up | Left => self.step(false, true, rows),
            Down | Right => self.step(true, true, rows),
            PageUp => self.seek(pos.saturating_sub(rows), true, false),
            PageDown => self.seek(
                pos.saturating_add(rows)
                    .min(self.items.len().saturating_sub(1)),
                false,
                false,
            ),
            Enter => return self.keep_open || self.cursor.is_none(),
            _ => return false,
        }
        self.first = self.first_visible(rows);
        true
    }
}
