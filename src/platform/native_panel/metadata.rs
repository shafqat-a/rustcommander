//! Copy the panel state once before a native input callback. The returned
//! FarPanelDirectory points only into the plugin's caller-owned buffer.
use super::{string, NativePanel, PanelInfo};
use crate::{
    filelist::Place,
    state::{PanelView, SideId},
    App,
};
use std::{ffi::c_void, mem::size_of, ptr};

pub(super) struct Metadata {
    pub info: PanelInfo,
    directory: Vec<i32>,
    file: Vec<i32>,
    data: Vec<i32>,
    format: Vec<i32>,
    prefix: Vec<i32>,
}

fn wide(text: &str) -> Vec<i32> {
    text.chars().map(|c| c as i32).chain(Some(0)).collect()
}

impl Metadata {
    pub fn capture(app: &App, id: SideId, panel: Option<&NativePanel>) -> Self {
        let side = app.side(id);
        let files = &side.files;
        let rect = crate::draw::layout(app, ratatui::layout::Rect::new(0, 0, app.cols, app.rows))
            .panel(id)
            .unwrap_or_default();
        let open = panel.map(NativePanel::info);
        let flags = open.as_ref().map_or(0, |o| o.flags);
        let opts = &files.opt;
        let mut bits = 0;
        for (enabled, bit) in [
            (opts.show_hidden, 1),
            (app.config.panel.highlight && flags & 4 == 0, 2),
            (opts.reverse, 4),
            (opts.group_sort, 8),
            (opts.selected_first, 16),
            (panel.is_none() || flags & 32 != 0, 32),
            (id == SideId::Left, 128),
            (opts.dirs_first, 256),
            (flags & 0x10000 != 0, 512),
            (panel.is_some(), 0x800),
            (side.visible, 0x1000),
            (id == app.active, 0x2000),
            (opts.short_names, 0x4000),
            (flags & 0x40000 != 0, 0x8000),
        ] {
            if enabled {
                bits |= bit;
            }
        }
        let file_panel = side.view == PanelView::Files;
        let marked = files.selected_count();
        let selected = if marked == 0 {
            usize::from(files.current().is_some_and(|e| !e.is_up))
        } else {
            marked
        };
        let info = PanelInfo {
            size: size_of::<PanelInfo>(),
            handle: panel.map_or(ptr::null_mut(), |p| p.handle.as_ptr()),
            guid: panel.map_or([0; 16], |p| p.plugin.guid),
            flags: bits,
            items: if file_panel { files.view.len() } else { 0 },
            selected: if file_panel { selected } else { 0 },
            rect: [
                rect.x.into(),
                rect.y.into(),
                i32::from(rect.right()) - 1,
                i32::from(rect.bottom()) - 1,
            ],
            current: if file_panel { files.cursor } else { 0 },
            top: if file_panel { files.scroll } else { 0 },
            view: files.mode.into(),
            panel_type: match side.view {
                PanelView::Tree => 1,
                PanelView::Quick => 2,
                PanelView::Info => 3,
                _ => 0,
            },
            sort: opts.sort as i32 + 1,
        };
        let directory = if let Some(open) = &open {
            unsafe { string(open.dir) }
        } else if side.view == PanelView::Tree {
            side.tree
                .current()
                .map_or_else(String::new, |r| r.path.to_string_lossy().into_owned())
        } else {
            match &files.place {
                Place::Dir(p) => p.to_string_lossy().into_owned(),
                Place::Archive { prefix, .. } => prefix.clone(),
                _ => String::new(),
            }
        };
        Self {
            info,
            directory: wide(&directory),
            file: wide(
                &open
                    .as_ref()
                    .map_or_else(String::new, |o| unsafe { string(o.host_file) }),
            ),
            data: wide(
                &open
                    .as_ref()
                    .map_or_else(String::new, |o| unsafe { string(o.shortcut) }),
            ),
            format: wide(
                &open
                    .as_ref()
                    .map_or_else(String::new, |o| unsafe { string(o.format) }),
            ),
            prefix: wide(panel.map_or("", |p| &p.plugin.command_prefix)),
        }
    }

    pub unsafe fn query(&self, cmd: i32, capacity: isize, out: *mut c_void) -> isize {
        #[repr(C)]
        struct Directory {
            size: usize,
            name: *const i32,
            param: *const i32,
            guid: [u8; 16],
            file: *const i32,
        }
        let capacity = usize::try_from(capacity).unwrap_or(0);
        match cmd {
            1 => {
                if out.is_null() || unsafe { *out.cast::<usize>() } < size_of::<PanelInfo>() {
                    return 0;
                }
                unsafe { out.cast::<PanelInfo>().write(self.info) };
                1
            }
            17 => 1,
            20 => isize::from(self.info.flags & 0x2000 != 0),
            24 => {
                let required = size_of::<Directory>()
                    + (self.directory.len() + self.file.len() + self.data.len()) * size_of::<i32>();
                if capacity >= required
                    && !out.is_null()
                    && unsafe { *out.cast::<usize>() } >= size_of::<Directory>()
                {
                    unsafe {
                        let mut next = out.cast::<Directory>().add(1).cast::<i32>();
                        let mut copy = |s: &[i32]| {
                            let start = next;
                            ptr::copy_nonoverlapping(s.as_ptr(), start, s.len());
                            next = next.add(s.len());
                            start
                        };
                        let name = copy(&self.directory);
                        let file = copy(&self.file);
                        let param = copy(&self.data);
                        out.cast::<Directory>().write(Directory {
                            size: size_of::<Directory>(),
                            name,
                            param,
                            file,
                            guid: self.info.guid,
                        });
                    }
                }
                required as isize
            }
            31 | 32 | 34 => {
                let value = match cmd {
                    31 => &self.format,
                    32 => &self.file,
                    _ => &self.prefix,
                };
                if capacity > 0 && !out.is_null() {
                    let n = (capacity - 1).min(value.len() - 1);
                    unsafe {
                        ptr::copy_nonoverlapping(value.as_ptr(), out.cast::<i32>(), n);
                        out.cast::<i32>().add(n).write(0);
                    }
                }
                value.len() as isize
            }
            _ => 0,
        }
    }
}
