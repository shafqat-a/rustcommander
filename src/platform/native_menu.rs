//! Synchronous wide menu callback used by LuaFar. Item and break-key arrays
//! remain owned by the plugin until the callback returns.
use super::{
    console,
    native_panel::key_record,
    native_plugin::{wide_string, Guid},
};
use crate::{
    keys::{Input, Key},
    widgets::{Done, VItem, VMenu, WidgetOut},
};
use ratatui::{backend::CrosstermBackend, layout::Rect, Terminal};
use std::{io, time::Duration};

#[repr(C)]
#[derive(Copy, Clone, PartialEq, Eq)]
pub(super) struct FarKey {
    code: u16,
    modifiers: u32,
}
#[repr(C)]
pub(super) struct Item {
    flags: u64,
    text: *const i32,
    accel: FarKey,
    user_data: isize,
    reserved: [isize; 2],
}

pub(super) unsafe extern "C" fn menu(
    _plugin: *const Guid,
    _id: *const Guid,
    _x: isize,
    _y: isize,
    height: isize,
    flags: u64,
    title: *const i32,
    _bottom: *const i32,
    _help: *const i32,
    breaks: *const FarKey,
    break_code: *mut isize,
    items: *const Item,
    count: usize,
) -> isize {
    if !break_code.is_null() {
        unsafe { *break_code = -1 };
    }
    if count == 0 || items.is_null() || !crossterm::terminal::is_raw_mode_enabled().unwrap_or(false)
    {
        return -1;
    }
    let items = unsafe { std::slice::from_raw_parts(items, count) };
    let mut rows = Vec::with_capacity(count);
    for (index, item) in items.iter().enumerate() {
        let mut label = unsafe { wide_string(item.text) };
        if flags & 1 != 0 {
            label = label.replace('&', "&&");
        }
        let mut row = VItem::item(&index.to_string(), &label, "");
        row.separator = item.flags & 0x40000 != 0;
        row.disabled = item.flags & 0x180000 != 0;
        row.checked = item.flags & 0x20000 != 0;
        row.hidden = item.flags & 0x200000 != 0;
        rows.push(row);
    }
    let mut list = VMenu::new("native.menu", &unsafe { wide_string(title) }, rows);
    if let Some(i) = items
        .iter()
        .enumerate()
        .position(|(i, item)| item.flags & 0x10000 != 0 && list.items[i].selectable())
    {
        list.cursor = i;
    }
    let mut keys = Vec::new();
    if !breaks.is_null() {
        let mut it = breaks;
        while unsafe { (*it).code != 0 } {
            keys.push(unsafe { *it });
            it = unsafe { it.add(1) };
        }
    }
    super::native_messages::request_redraw();
    let result = run(&mut list, height, &keys).unwrap_or(None);
    match result {
        Some((index, matched)) => {
            if let Some(k) = matched {
                if !break_code.is_null() {
                    unsafe { *break_code = k as isize };
                }
            }
            index as isize
        }
        None => -1,
    }
}
fn run(
    list: &mut VMenu,
    height: isize,
    breaks: &[FarKey],
) -> io::Result<Option<(usize, Option<usize>)>> {
    let mut ui = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let palette = crate::palette::scheme("");
    loop {
        let mut area = Rect::default();
        ui.draw(|f| {
            area = f.area();
            if height > 0 {
                let max = (height as usize)
                    .saturating_add(4)
                    .min(area.height as usize) as u16;
                area.y += (area.height - max) / 2;
                area.height = max;
            }
            crate::draw::draw_vmenu(list, area, f.buffer_mut(), &palette);
        })?;
        let key = match console::poll(Duration::from_secs(1))? {
            Some(Input::Key(key)) => key,
            Some(Input::Mouse(mouse)) => {
                let Some(base) = list.on_mouse(mouse, area, &Default::default()) else {
                    continue;
                };
                Key::plain(base)
            }
            _ => continue,
        };
        let record = key_record(key);
        if let Some(i) = breaks
            .iter()
            .position(|k| k.code == record.virtual_key && k.modifiers == record.modifiers)
        {
            return Ok(Some((list.cursor, Some(i))));
        }
        match list.on_key_with_rows(key, list.viewport_rows(area.height)) {
            WidgetOut::Done(Done::Pick { .. }) => return Ok(Some((list.cursor, None))),
            WidgetOut::Cancel => return Ok(None),
            _ => {}
        }
    }
}
