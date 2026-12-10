//! Modal wide-plugin dialog handles. Never hold a RefCell borrow across a
//! plugin callback: dialog procedures can call SendDlgMessage recursively.
use super::{
    console,
    native_plugin::{wide_string, Guid},
};
use crate::{
    dialog::{ButtonRole, Dialog, DialogBuilder},
    keys::Input,
    widgets::{Done, VItem, WidgetOut},
};
use libc::wchar_t;
use std::{
    cell::RefCell, collections::HashMap, ffi::c_void, io, mem::size_of, ptr, rc::Rc, time::Duration,
};

type Handle = *mut c_void;
type Procedure = unsafe extern "C" fn(Handle, isize, isize, *mut c_void) -> isize;
const INVALID: Handle = (-1isize) as Handle;

#[repr(C)]
pub(super) struct RawItem {
    kind: i32,
    x1: isize,
    y1: isize,
    x2: isize,
    y2: isize,
    selected: isize,
    history: *const wchar_t,
    mask: *const wchar_t,
    flags: u64,
    data: *const wchar_t,
    max: usize,
    user: isize,
    reserved: [isize; 2],
}
#[repr(C)]
struct TextData {
    size: usize,
    length: usize,
    ptr: *mut wchar_t,
}
#[repr(C)]
struct RawListItem {
    flags: u64,
    text: *const wchar_t,
    user: isize,
    reserved: isize,
}
#[repr(C)]
struct RawList {
    size: usize,
    count: usize,
    items: *const RawListItem,
}
#[repr(C)]
struct ListPos {
    size: usize,
    selected: isize,
    top: isize,
}

unsafe fn list_items(raw: *const RawList) -> Option<(Vec<VItem>, usize)> {
    if raw.is_null() {
        return Some((Vec::new(), 0));
    }
    let list = unsafe { &*raw };
    if list.size < size_of::<RawList>()
        || list.count > isize::MAX as usize / size_of::<RawListItem>()
    {
        return None;
    }
    if list.count == 0 {
        return Some((Vec::new(), 0));
    }
    if list.items.is_null() {
        return None;
    }
    let mut selected = 0;
    let mut items = Vec::with_capacity(list.count);
    for (i, row) in unsafe { std::slice::from_raw_parts(list.items, list.count) }
        .iter()
        .enumerate()
    {
        let mut item = VItem::item("", &unsafe { wide_string(row.text) }, "");
        if row.flags & 0x10000 != 0 {
            selected = i;
        }
        item.checked = row.flags & 0x20000 != 0;
        item.separator = row.flags & 0x40000 != 0;
        item.disabled = row.flags & 0x180000 != 0;
        item.hidden = row.flags & 0x200000 != 0;
        items.push(item);
    }
    Some((items, selected))
}
struct State {
    dialog: Dialog,
    owner: Guid,
    procedure: Procedure,
    data: Handle,
    exit: Option<isize>,
    running: bool,
    closing: bool,
    max_len: Vec<usize>,
    text_cache: Vec<Vec<wchar_t>>,
    frame: Option<usize>,
}

thread_local! {static HANDLES:RefCell<HashMap<usize,Rc<RefCell<State>>>>=RefCell::new(HashMap::new());}
fn lookup(h: Handle) -> Option<Rc<RefCell<State>>> {
    HANDLES.with_borrow(|m| m.get(&(h as usize)).cloned())
}

pub(super) unsafe extern "C" fn init(
    plugin: *const Guid,
    _id: *const Guid,
    x1: isize,
    y1: isize,
    x2: isize,
    y2: isize,
    _help: *const wchar_t,
    items: *const RawItem,
    count: usize,
    _reserved: isize,
    flags: u64,
    procedure: Option<Procedure>,
    data: Handle,
) -> Handle {
    if plugin.is_null()
        || items.is_null()
        || count == 0
        || count > isize::MAX as usize / size_of::<RawItem>()
        || flags & 0x20 != 0
        || x2 < 0
        || y2 < 0
        || x2 < x1
        || y2 < y1
    {
        return INVALID;
    }
    let rows = unsafe { std::slice::from_raw_parts(items, count) };
    let title = rows
        .iter()
        .find(|i| matches!(i.kind, 2 | 3))
        .map(|r| unsafe { wide_string(r.data) })
        .unwrap_or_default();
    let width = if x1 < 0 {
        x2
    } else {
        x2.saturating_sub(x1).saturating_add(1)
    }
    .clamp(1, u16::MAX as isize) as u16;
    let mut builder = DialogBuilder::new("plugin.dialog", &title, width);
    let mut initial_focus = None;
    let mut radio_ids = Vec::new().into_iter();
    for (i, row) in rows.iter().enumerate() {
        let text = unsafe { wide_string(row.data) };
        if row.flags & 0x30000000 != 0 {
            return INVALID;
        } // hidden and read-only need separate widgets
        let id = match row.kind {
            0 => builder.label(&text),
            2 | 3 => builder.label(""),
            4 => builder.edit("", &text),
            7 => builder.button(&text, ButtonRole::Accept),
            8 => builder.checkbox(&text, row.selected != 0),
            9 => {
                if radio_ids.len() == 0 {
                    let count = 1 + rows[i + 1..]
                        .iter()
                        .take_while(|r| r.kind == 9 && r.flags & 0x400 == 0)
                        .count();
                    let group = &rows[i..i + count];
                    let labels = group
                        .iter()
                        .map(|r| unsafe { wide_string(r.data) })
                        .collect::<Vec<_>>();
                    radio_ids = builder
                        .radio_group(&labels, group.iter().position(|r| r.selected != 0))
                        .into_iter();
                }
                radio_ids.next().unwrap()
            }
            11 => {
                let Some((items, selected)) =
                    (unsafe { list_items(row.selected as *const RawList) })
                else {
                    return INVALID;
                };
                let height = row
                    .y2
                    .saturating_sub(row.y1)
                    .saturating_add(1)
                    .clamp(1, u16::MAX as isize);
                builder.list_box_items(items, selected, height as u16, row.flags & 0x4000000 != 0)
            }
            _ => return INVALID,
        };
        if row.flags & (1 << 31) != 0 {
            builder.set_disabled(id, true);
        }
        if row.kind == 7 && row.flags & (1u64 << 32) != 0 {
            builder.set_default(id);
        }
        if row.flags & (1u64 << 33) != 0 {
            initial_focus = Some(id.0);
        }
    }
    let mut dialog = builder.build();
    if let Some(index) = initial_focus {
        dialog.native_focus(index);
    }
    let handle = dialog.native_id as usize;
    let state = State {
        dialog,
        owner: unsafe { *plugin },
        procedure: procedure.unwrap_or(def_proc),
        data,
        exit: None,
        running: false,
        closing: false,
        max_len: rows.iter().map(|r| r.max).collect(),
        text_cache: vec![Vec::new(); count],
        frame: rows.iter().position(|r| matches!(r.kind, 2 | 3)),
    };
    HANDLES.with_borrow_mut(|m| m.insert(handle, Rc::new(RefCell::new(state))));
    handle as Handle
}

pub(super) unsafe extern "C" fn def_proc(
    _h: Handle,
    msg: isize,
    _item: isize,
    p: *mut c_void,
) -> isize {
    match msg {
        4097 | 4110 | 4117 => 1,
        4109 => -1,
        4106 => p as isize,
        _ => 0,
    }
}

fn close(h: Handle, s: &RefCell<State>, item: isize) -> isize {
    let callback = {
        let mut state = s.borrow_mut();
        if state.closing || state.exit.is_some() {
            return 0;
        }
        state.closing = true;
        state.procedure
    };
    let result = unsafe { callback(h, 4117, item, ptr::null_mut()) };
    let mut state = s.borrow_mut();
    state.closing = false;
    if result != 0 {
        state.exit = Some(item);
    }
    isize::from(result != 0)
}

fn notify_list(
    h: Handle,
    cell: &RefCell<State>,
    i: usize,
    old: (isize, isize),
    new: isize,
) -> isize {
    if new != old.0 {
        let proc = cell.borrow().procedure;
        if unsafe { proc(h, 4110, i as isize, new as Handle) } == 0 {
            return cell
                .borrow_mut()
                .dialog
                .native_list_select(i, old)
                .unwrap_or(-1);
        }
    }
    new
}

fn notify_radio(
    h: Handle,
    cell: &RefCell<State>,
    i: usize,
    old: Option<usize>,
    clear: bool,
) -> isize {
    let proc = cell.borrow().procedure;
    let previous = old.unwrap_or(i);
    if unsafe { proc(h, 4097, previous as isize, ptr::null_mut()) } == 0
        || unsafe { proc(h, 4097, i as isize, usize::from(!clear) as Handle) } == 0
    {
        cell.borrow_mut()
            .dialog
            .native_radio_select(previous, old.is_none());
        return previous as isize;
    }
    i as isize
}

pub(super) unsafe extern "C" fn send(h: Handle, msg: isize, item: isize, p: *mut c_void) -> isize {
    let Some(cell) = lookup(h) else {
        return if msg == 18 { -1 } else { 0 };
    };
    if msg == 1 {
        let item = if item == -1 {
            cell.borrow().dialog.focus().map_or(-1, |i| i.0 as isize)
        } else {
            item
        };
        return close(h, &cell, item);
    }
    let mut s = cell.borrow_mut();
    let i = item as usize;
    match msg {
        4 => s.data as isize,
        11 => std::mem::replace(&mut s.data, p) as isize,
        13 => isize::from(s.dialog.native_focus(i)),
        18 => s.dialog.focus().map_or(-1, |i| i.0 as isize),
        25 if s.dialog.native_radio(i).is_some() => {
            isize::from(s.dialog.native_radio(i).unwrap().1)
        }
        26 if s.dialog.native_radio(i).is_some() => {
            let clear = p as usize == 2;
            let old = s.dialog.native_radio_select(i, clear);
            drop(s);
            notify_radio(h, &cell, i, old, clear)
        }
        30 => {
            let Some((selected, top)) = s.dialog.native_list_position(i) else {
                return -1;
            };
            if let Some(pos) =
                unsafe { p.cast::<ListPos>().as_mut() }.filter(|p| p.size >= size_of::<ListPos>())
            {
                (pos.selected, pos.top) = (selected, top);
            }
            selected
        }
        31 => {
            let Some(pos) = (unsafe { p.cast::<ListPos>().as_ref() })
                .filter(|p| p.size >= size_of::<ListPos>())
            else {
                return -1;
            };
            let Some(old) = s.dialog.native_list_position(i) else {
                return -1;
            };
            let new = s
                .dialog
                .native_list_select(i, (pos.selected, pos.top))
                .unwrap();
            drop(s);
            notify_list(h, &cell, i, old, new)
        }
        25 | 26 => s
            .dialog
            .native_check(i, (msg == 26).then_some(!p.is_null()))
            .map_or(0, isize::from),
        7 | 63 => {
            let Some(text) = (if Some(i) == s.frame {
                Some(s.dialog.title.as_str())
            } else {
                s.dialog.native_text(i)
            }) else {
                return 0;
            };
            let mut wide: Vec<_> = text.chars().map(|c| c as wchar_t).collect();
            let mut len = wide.len();
            if msg == 63 {
                wide.push(0);
                s.text_cache[i] = wide;
                return s.text_cache[i].as_ptr() as isize;
            }
            if let Some(out) = unsafe { p.cast::<TextData>().as_mut() } {
                if out.size < size_of::<TextData>() {
                    return 0;
                }
                if out.length == 0 {
                    out.length = len;
                } else {
                    len = len.min(out.length);
                }
                if !out.ptr.is_null() {
                    unsafe {
                        ptr::copy_nonoverlapping(wide.as_ptr(), out.ptr, len);
                        *out.ptr.add(len) = 0;
                    }
                }
            }
            len as isize
        }
        15 | 22 => {
            let mut text = if msg == 22 {
                unsafe { wide_string(p.cast()) }
            } else {
                let Some(input) = (unsafe { p.cast::<TextData>().as_ref() }) else {
                    return 0;
                };
                if input.size < size_of::<TextData>() {
                    return 0;
                }
                if input.length == 0 {
                    String::new()
                } else {
                    if input.ptr.is_null()
                        || input.length > isize::MAX as usize / size_of::<wchar_t>()
                    {
                        return 0;
                    }
                    unsafe { std::slice::from_raw_parts(input.ptr, input.length) }
                        .iter()
                        .map(|&c| char::from_u32(c as u32).unwrap_or(char::REPLACEMENT_CHARACTER))
                        .collect()
                }
            };
            let Some(&limit) = s.max_len.get(i) else {
                return 0;
            };
            if limit > 0 {
                if let Some((end, _)) = text.char_indices().nth(limit) {
                    text.truncate(end);
                }
            }
            if Some(i) == s.frame {
                s.dialog.title.clone_from(&text);
            } else {
                s.dialog.native_set_text(i, &text);
            }
            text.chars().count() as isize
        }
        _ => 0,
    }
}

pub(super) unsafe extern "C" fn run(h: Handle) -> isize {
    let Some(cell) = lookup(h) else { return -1 };
    let (proc, focus, data) = {
        let mut state = cell.borrow_mut();
        if state.running {
            return -1;
        }
        state.running = true;
        (
            state.procedure,
            state.dialog.focus().map_or(-1, |i| i.0 as isize),
            state.data,
        )
    };
    unsafe {
        proc(h, 4108, focus, data);
    }
    let exit = cell.borrow().exit;
    let result = exit.unwrap_or_else(|| {
        if !crossterm::terminal::is_raw_mode_enabled().unwrap_or(false) {
            return -1;
        }
        super::native_messages::request_redraw();
        interact(h, &cell).unwrap_or(-1)
    });
    cell.borrow_mut().running = false;
    result
}

// Capture declaration indices before dispatch. List rows can be hidden, and a mouse
// event can change a control that did not have focus when dispatch began.
fn input_state(dialog: &Dialog) -> (Vec<(usize, (isize, isize))>, Vec<(usize, usize)>) {
    let mut lists = Vec::new();
    let mut radios = Vec::new();
    for (id, _) in dialog.items() {
        if let Some(pos) = dialog.native_list_position(id.0) {
            lists.push((id.0, pos));
        }
        if let Some((group, true)) = dialog.native_radio(id.0) {
            radios.push((group, id.0));
        }
    }
    (lists, radios)
}

fn interact(h: Handle, s: &RefCell<State>) -> io::Result<isize> {
    use ratatui::{backend::CrosstermBackend, Terminal};
    let mut ui = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let palette = crate::palette::scheme("");
    loop {
        let area = ui
            .draw(|f| {
                crate::dialog::render(&s.borrow().dialog, f.area(), f.buffer_mut(), &palette)
            })?
            .area;
        let Some(input) = console::poll(Duration::from_secs(1))? else {
            continue;
        };
        let (old_lists, old_radios) = input_state(&s.borrow().dialog);
        let out = match input {
            Input::Key(k) => {
                s.borrow_mut()
                    .dialog
                    .on_key_in_area(k, area, crate::config::DEFAULT_WORD_DIVIDERS)
            }
            Input::Paste(text) => {
                s.borrow_mut().dialog.paste(&text);
                WidgetOut::Stay
            }
            Input::Mouse(m) => s.borrow_mut().dialog.on_mouse(m, area, 0),
            _ => WidgetOut::Stay,
        };
        let (lists, radios) = input_state(&s.borrow().dialog);
        for ((index, old), (_, new)) in old_lists.into_iter().zip(lists) {
            if old.0 != new.0 {
                notify_list(h, s, index, old, new.0);
            }
        }
        for (group, index) in radios {
            let old = old_radios
                .iter()
                .find(|(g, _)| *g == group)
                .map(|(_, i)| *i);
            if old != Some(index) {
                notify_radio(h, s, index, old, false);
            }
        }
        match out {
            WidgetOut::Done(Done::Dialog(r)) => {
                close(h, s, r.control.0 as isize);
            }
            WidgetOut::Cancel => {
                close(h, s, -1);
            }
            _ => {}
        }
        if let Some(exit) = s.borrow().exit {
            return Ok(exit);
        }
    }
}
pub(super) unsafe extern "C" fn free(h: Handle) {
    HANDLES.with_borrow_mut(|m| {
        if m.get(&(h as usize)).is_some_and(|s| !s.borrow().running) {
            m.remove(&(h as usize));
        }
    });
}
pub(super) fn release_owner(owner: &Guid) {
    HANDLES.with_borrow_mut(|m| m.retain(|_, s| s.borrow().owner != *owner));
}
