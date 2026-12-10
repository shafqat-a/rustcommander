//! Owned snapshots keep host queries valid while a native callback is running,
//! including close notifications after a window has left the screen manager.
use crate::{
    editor::{self, Editor},
    state::Screen,
    viewer::Viewer,
    App,
};
use std::{
    cell::RefCell,
    ffi::c_void,
    mem::{offset_of, size_of},
    ptr,
};

#[derive(Clone, Copy)]
#[repr(C)]
struct Mode {
    codepage: usize,
    flags: u64,
    mode: i32,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct ViewerInfo {
    size: usize,
    id: isize,
    tab: isize,
    mode: Mode,
    bytes: i64,
    offset: i64,
    left: i64,
    options: u64,
    width: isize,
    height: isize,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct EditorInfo {
    size: usize,
    id: isize,
    width: isize,
    height: isize,
    lines: isize,
    row: isize,
    column: isize,
    tab_column: isize,
    top: isize,
    left: isize,
    overtype: isize,
    block: isize,
    block_row: isize,
    options: usize,
    tab: isize,
    bookmarks: usize,
    session_bookmarks: usize,
    state: usize,
    codepage: usize,
    window: [i32; 4],
    client: [i32; 4],
}

enum Info {
    Viewer(ViewerInfo),
    Editor(EditorInfo),
}
struct Entry {
    id: isize,
    file: Vec<libc::wchar_t>,
    info: Info,
}
#[derive(Default)]
pub(crate) struct ScreenControls {
    current: Option<isize>,
    entries: Vec<Entry>,
}
thread_local! {static ACTIVE:RefCell<ScreenControls>=RefCell::new(ScreenControls::default());}

impl ScreenControls {
    pub(crate) fn install(app: &App) -> Self {
        let mut next = Self::default();
        if !app.native_plugins.is_empty() {
            for (idx, screen) in app.screens.iter().enumerate() {
                let (id, path, info) = match screen {
                    Screen::Viewer(v) => (v.native_id, &v.path, Info::Viewer(viewer(app, v))),
                    Screen::Editor(e) => (e.native_id, &e.path, Info::Editor(editor(app, e))),
                    _ => continue,
                };
                if app.screens.current_index() == Some(idx) {
                    next.current = Some(id);
                }
                next.entries.push(Entry {
                    id,
                    file: path
                        .to_string_lossy()
                        .chars()
                        .map(|c| c as libc::wchar_t)
                        .chain(Some(0))
                        .collect(),
                    info,
                });
            }
        }
        ACTIVE.replace(next)
    }
    pub(crate) fn restore(self) {
        ACTIVE.replace(self);
    }
}

fn viewer(app: &App, v: &Viewer) -> ViewerInfo {
    let opt = &app.config.viewer;
    ViewerInfo {
        size: size_of::<ViewerInfo>(),
        id: v.native_id,
        tab: v.tab_size as isize,
        mode: Mode {
            codepage: v.encoding.id() as usize,
            flags: v.wrap as u64 | (v.word_wrap as u64) << 1,
            mode: v.display_mode() as i32,
        },
        bytes: v.size as i64,
        offset: v.byte_position() as i64,
        left: v.left as i64,
        options: opt.save_pos as u64
            | (opt.auto_detect_code_page as u64) << 1
            | 4
            | (app.config.show_keybar as u64) << 3,
        width: app.cols.saturating_sub(2) as isize,
        height: app.rows.saturating_sub(4 + app.config.show_keybar as u16) as isize,
    }
}

fn editor(app: &App, e: &Editor) -> EditorInfo {
    let opt = &app.config.editor;
    let client = [
        7,
        1,
        i32::from(app.cols.saturating_sub(2)),
        i32::from(app.rows.saturating_sub(3 + app.config.show_keybar as u16)),
    ];
    let (block, block_row) = e.native_selection();
    EditorInfo {
        size: size_of::<EditorInfo>(),
        id: e.native_id,
        width: (client[2] - client[0] + 1).max(0) as isize,
        height: (client[3] - client[1] + 1).max(0) as isize,
        lines: e.lines.len() as isize,
        row: e.row as isize,
        column: e.col as isize,
        tab_column: e
            .lines
            .get(e.row)
            .map_or(0, |s| editor::cell_at(s, e.col, e.tab)) as isize,
        top: e.top as isize,
        left: e.left as isize,
        overtype: 0,
        block,
        block_row,
        options: (opt.persistent_blocks as usize) << 1
            | (opt.del_removes_blocks as usize) << 2
            | (e.auto_indent as usize) << 3
            | (opt.save_pos as usize) << 4
            | (opt.auto_detect_code_page as usize) << 5
            | (e.signature as usize) << 9
            | 1 << 11
            | (app.config.show_keybar as usize) << 12
            | 1 << 14,
        tab: e.tab as isize,
        bookmarks: 10,
        session_bookmarks: 0,
        state: if e.dirty { 1 } else { 2 },
        codepage: e.encoding.id() as usize,
        window: [
            0,
            0,
            i32::from(app.cols.saturating_sub(1)),
            i32::from(app.rows.saturating_sub(1)),
        ],
        client,
    }
}

pub(super) unsafe fn query(
    editor: bool,
    id: isize,
    command: i32,
    n: isize,
    out: *mut c_void,
) -> isize {
    ACTIVE.with_borrow(|active| {
        let Some(id) = (if id == -1 { active.current } else { Some(id) }) else {
            return 0;
        };
        let Some(entry) = active.entries.iter().find(|e| e.id == id) else {
            return 0;
        };
        if matches!(entry.info, Info::Editor(_)) != editor {
            return 0;
        }
        if command == if editor { 33 } else { 7 } {
            if !out.is_null() && n >= entry.file.len() as isize {
                unsafe {
                    ptr::copy_nonoverlapping(entry.file.as_ptr(), out.cast(), entry.file.len());
                }
            }
            return entry.file.len() as isize;
        }
        if out.is_null() {
            return 0;
        }
        match (&entry.info, command) {
            (Info::Editor(e), 6) => unsafe { copy_info(e, offset_of!(EditorInfo, window), out) },
            (Info::Viewer(v), 0) => unsafe { copy_info(v, size_of::<ViewerInfo>(), out) },
            _ => 0,
        }
    })
}

// StructSize is caller-owned. Earlier Far 3 builds omit the trailing editor rectangles.
unsafe fn copy_info<T>(info: &T, minimum: usize, out: *mut c_void) -> isize {
    let wanted = unsafe { out.cast::<usize>().read() };
    if wanted < minimum {
        return 0;
    }
    let offset = size_of::<usize>();
    unsafe {
        ptr::copy_nonoverlapping(
            (info as *const T).cast::<u8>().add(offset),
            out.cast::<u8>().add(offset),
            wanted.min(size_of::<T>()) - offset,
        );
    }
    1
}
