//! Native panel callbacks using the wide Far API layouts in plugin.hpp.
pub(crate) mod archive_transfer;
pub(crate) mod transfer;
mod metadata;
use super::native_plugin::{wide_string as string, NativePlugin};
use crate::{
    filelist::provider::{PanelItem, PanelListing, PanelProvider},
    keys::{BaseKey, Key},
};
use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::c_void,
    mem::size_of,
    ptr::{self, NonNull},
    rc::Rc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct InputRecord {
    event_type: u16,
    reserved: u16,
    key_down: i32,
    repeat: u16,
    pub(super) virtual_key: u16,
    scan: u16,
    character: u16,
    pub(super) modifiers: u32,
}

pub(crate) fn key_record(key: Key) -> InputRecord {
    use BaseKey::*;
    let vk = match key.base {
        Char(c) if c.is_ascii_alphanumeric() || c == ' ' => c.to_ascii_uppercase() as u16,
        Char(_) => 0,
        F(n) => 0x6f + u16::from(n),
        Up => 0x26,
        Down => 0x28,
        Left => 0x25,
        Right => 0x27,
        Home => 0x24,
        End => 0x23,
        PageUp => 0x21,
        PageDown => 0x22,
        Enter => 13,
        Esc => 27,
        Tab | BackTab => 9,
        Backspace => 8,
        Delete => 0x2e,
        Insert => 0x2d,
        Numpad0 => 0x60,
        KeypadBegin => 0x0c,
        ModifierCtrl | ModifierReleasedCtrl => 0x11,
        ModifierShift | ModifierReleasedShift => 0x10,
        ModifierAlt | ModifierReleasedAlt => 0x12,
    };
    let character = match key.base {
        Char(c) => u16::try_from(c as u32).unwrap_or(0),
        Enter => 13,
        Tab | BackTab => 9,
        Backspace => 8,
        Esc => 27,
        _ => 0,
    };
    InputRecord {
        event_type: 1,
        key_down: (!matches!(
            key.base,
            ModifierReleasedCtrl | ModifierReleasedAlt | ModifierReleasedShift
        )) as i32,
        repeat: 1,
        virtual_key: vk,
        character,
        modifiers: u32::from(key.alt) * 2 | u32::from(key.ctrl) * 8 | u32::from(key.shift) * 16,
        ..Default::default()
    }
}

#[repr(C)]
struct PanelInput {
    size: usize,
    handle: *mut c_void,
    rec: InputRecord,
    instance: *mut c_void,
}
#[repr(C)]
struct PanelEvent {
    size: usize,
    event: isize,
    param: *mut c_void,
    handle: *mut c_void,
    instance: *mut c_void,
}
#[repr(C)]
struct CloseInfo {
    size: usize,
    handle: *mut c_void,
    instance: *mut c_void,
}
#[repr(C)]
struct FindData {
    size: usize,
    handle: *mut c_void,
    items: *mut RawItem,
    count: usize,
    mode: u64,
    instance: *mut c_void,
}
#[repr(C)]
struct FreeFindData {
    size: usize,
    handle: *mut c_void,
    items: *mut RawItem,
    count: usize,
    instance: *mut c_void,
}
#[repr(C)]
struct FreeInfo {
    size: usize,
    handle: *mut c_void,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct UserData {
    data: *mut c_void,
    free: Option<unsafe extern "C" fn(*mut c_void, *const FreeInfo)>,
}
#[repr(C)]
struct RawItem {
    times: [[u32; 2]; 4],
    size: u64,
    allocation: u64,
    name: *const i32,
    alt: *const i32,
    description: *const i32,
    owner: *const i32,
    custom: *const *const i32,
    columns: usize,
    flags: u64,
    user: UserData,
    attributes: usize,
    links: usize,
    crc: usize,
    reserved: [isize; 2],
}
#[repr(C)]
struct OpenPanelInfo {
    size: usize,
    handle: *mut c_void,
    flags: u64,
    host_file: *const i32,
    dir: *const i32,
    format: *const i32,
    title: *const i32,
    lines: *const c_void,
    line_count: usize,
    descriptions: *const c_void,
    description_count: usize,
    modes: *const c_void,
    mode_count: usize,
    start_mode: isize,
    start_sort: i32,
    sort_order: isize,
    keybar: *const c_void,
    shortcut: *const i32,
    free_size: u64,
    user: UserData,
    instance: *mut c_void,
}
#[repr(C)]
struct DirectoryInfo {
    size: usize,
    handle: *mut c_void,
    dir: *const i32,
    reserved: isize,
    mode: u64,
    user: UserData,
    instance: *mut c_void,
}

fn timestamp(parts: [u32; 2]) -> Option<SystemTime> {
    let ticks = u64::from(parts[0]) | (u64::from(parts[1]) << 32);
    if ticks == 0 {
        return None;
    }
    let epoch = UNIX_EPOCH.checked_sub(Duration::from_secs(11644473600))?;
    epoch.checked_add(Duration::new(
        ticks / 10_000_000,
        ((ticks % 10_000_000) * 100) as u32,
    ))
}

pub struct NativePanel {
    archive_backing: Option<Rc<transfer::Document>>,
    operation_mode: u64,
    plugin: Rc<NativePlugin>,
    handle: NonNull<c_void>,
    title: String,
    transfer_rows: RefCell<HashMap<u64, Rc<transfer::TransferRow>>>,
    user_data: RefCell<HashMap<u64, UserData>>,
    item_ids: RefCell<HashMap<(String, usize), u64>>,
}
impl std::fmt::Debug for NativePanel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NativePanel")
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}
impl NativePanel {
    pub(crate) fn new(plugin: Rc<NativePlugin>, handle: NonNull<c_void>) -> Self {
        Self::new_in_mode(plugin, handle, 0)
    }
    pub(crate) fn keep_archive_backing(&mut self, backing: Option<Rc<transfer::Document>>) {
        if let Some(path) = backing.as_ref().and_then(|doc| doc.archive_member.as_ref()) {
            self.title = format!("{}: {}", self.plugin.title, path.display());
        }
        self.archive_backing = backing;
    }
    fn archive_display_path(&self) -> Option<std::path::PathBuf> {
        self.archive_backing.as_ref().and_then(|doc| doc.archive_member.clone()).or_else(|| self.archive_path())
    }
    fn check_writable_backing(&self) -> Result<(), String> {
        if self.archive_backing.is_some() {
            return Err("Nested archives are read-only. Extract the archive to edit it or use Save As for the current file.".into());
        }
        Ok(())
    }
    pub(crate) fn current_directory(&self) -> String {
        unsafe { string(self.info().dir) }
    }
    pub(crate) fn new_in_mode(
        plugin: Rc<NativePlugin>,
        handle: NonNull<c_void>,
        operation_mode: u64,
    ) -> Self {
        let mut panel = Self {
            operation_mode,
            archive_backing: None,
            title: plugin.title.clone(),
            plugin,
            handle,
            transfer_rows: Default::default(),
            user_data: Default::default(),
            item_ids: Default::default(),
        };
        let info = panel.info();
        let title = unsafe { string(info.title) };
        if !title.is_empty() {
            panel.title = title;
        }
        panel
    }
    pub(crate) fn uses_real_names(&self) -> bool {
        self.info().flags & 0x20 != 0
    }

    /// Real-name providers can delegate F7 to the ordinary filesystem dialog.
    pub(crate) fn filesystem_mkdir(&self) -> bool {
        let flags = self.info().flags;
        flags & 0x20 != 0
            && (flags & 0x4000 != 0
                || unsafe {
                    self.plugin
                        .symbol::<*const ()>(b"MakeDirectoryW\0")
                        .is_none()
                })
    }
    pub(crate) fn make_directory(&self) -> Result<Option<String>, String> {
        #[repr(C)]
        struct MakeDirectory {
            size: usize,
            panel: *mut c_void,
            name: *const i32,
            mode: u64,
            instance: *mut c_void,
        }
        let empty = [0];
        let mut info = MakeDirectory {
            size: size_of::<MakeDirectory>(),
            panel: self.handle.as_ptr(),
            name: empty.as_ptr(),
            mode: 0,
            instance: self.plugin.instance(),
        };
        unsafe {
            let Some(call) = self
                .plugin
                .symbol::<unsafe extern "C" fn(*mut MakeDirectory) -> isize>(b"MakeDirectoryW\0")
            else {
                return Ok(None);
            };
            match call(&mut info) {
                0 => Err(string(info.name)),
                1 => Ok(Some(string(info.name))),
                _ => Ok(None),
            }
        }
    }

    fn info(&self) -> OpenPanelInfo {
        // Null pointers, zero flags and default sort order implement Far's optional export defaults.
        let mut info: OpenPanelInfo = unsafe { std::mem::zeroed() };
        info.size = size_of::<OpenPanelInfo>();
        info.handle = self.handle.as_ptr();
        info.instance = self.plugin.instance();
        unsafe {
            if let Some(call) = self
                .plugin
                .symbol::<unsafe extern "C" fn(*mut OpenPanelInfo)>(b"GetOpenPanelInfoW\0")
            {
                call(&mut info);
            }
        }
        info
    }
    fn release_items(&self, items: HashMap<u64, UserData>) {
        let info = FreeInfo {
            size: size_of::<FreeInfo>(),
            handle: self.handle.as_ptr(),
        };
        for user in items.into_values() {
            if let Some(free) = user.free {
                unsafe {
                    free(user.data, &info);
                }
            }
        }
    }
}
impl PanelProvider for NativePanel {
    fn native_panel(&self) -> Option<&NativePanel> {
        Some(self)
    }
    fn title(&self) -> &str {
        &self.title
    }
    fn listing(&self) -> Result<PanelListing, String> {
        let add_parent = self.info().flags & 8 != 0;
        let mut data = FindData {
            size: size_of::<FindData>(),
            handle: self.handle.as_ptr(),
            items: ptr::null_mut(),
            count: 0,
            mode: self.operation_mode,
            instance: self.plugin.instance(),
        };
        unsafe {
            let get = self
                .plugin
                .symbol::<unsafe extern "C" fn(*mut FindData) -> isize>(b"GetFindDataW\0")
                .ok_or("Plugin has no GetFindDataW")?;
            if get(&mut data) == 0 {
                return Err("Plugin declined to list this panel".into());
            }
            let mut users = HashMap::new();
            let result = if data.count > isize::MAX as usize / size_of::<RawItem>()
                || (data.count != 0 && data.items.is_null())
            {
                Err("Plugin returned invalid panel item storage".into())
            } else {
                let raw = if data.count == 0 {
                    &[]
                } else {
                    std::slice::from_raw_parts(data.items, data.count)
                };
                let mut occurrences = HashMap::new();
                let previous = self.item_ids.take();
                let mut ids = HashMap::new();
                let mut transfer_rows = HashMap::new();
                let mut items = Vec::with_capacity(raw.len());
                for r in raw {
                    let name = string(r.name);
                    // Far can enumerate duplicate names. Use the ordinal among
                    // identical names so unrelated insertions preserve selections.
                    let ordinal = occurrences.entry(name.clone()).or_insert(0usize);
                    let identity = (name.clone(), *ordinal);
                    *ordinal += 1;
                    let key = previous
                        .get(&identity)
                        .copied()
                        .unwrap_or_else(crate::filelist::new_item_id);
                    ids.insert(identity, key);
                    users.insert(key, r.user);
                    transfer_rows.insert(key, Rc::new(transfer::TransferRow::copy(r)));
                    let mut item = PanelItem::new(key, name);
                    item.description = string(r.description);
                    item.selected = r.flags & 0x40000000 != 0;
                    let i = &mut item.info;
                    i.alt_name = string(r.alt);
                    i.size = r.size;
                    i.allocation_size = r.allocation;
                    [i.created, i.accessed, i.written, i.changed] = r.times.map(timestamp);
                    i.is_dir = r.attributes & 16 != 0;
                    i.is_symlink = r.attributes & 0x400 != 0;
                    i.attributes.directory = i.is_dir;
                    i.attributes.hidden = r.attributes & 2 != 0;
                    i.attributes.system = r.attributes & 4 != 0;
                    i.attributes.read_only = r.attributes & 1 != 0;
                    i.attributes.archive = r.attributes & 32 != 0;
                    i.attributes.owner = string(r.owner);
                    i.attributes.nlink = r.links as u64;
                    items.push(item);
                }
                self.transfer_rows.replace(transfer_rows);
                self.item_ids.replace(ids);
                Ok(PanelListing { add_parent, items })
            };
            if let Some(free) = self
                .plugin
                .symbol::<unsafe extern "C" fn(*const FreeFindData)>(b"FreeFindDataW\0")
            {
                free(&FreeFindData {
                    size: size_of::<FreeFindData>(),
                    handle: self.handle.as_ptr(),
                    items: data.items,
                    count: data.count,
                    instance: self.plugin.instance(),
                });
            }
            if result.is_ok() {
                self.release_items(self.user_data.replace(users));
            }
            result
        }
    }
    fn selection_changed(&self, _keys: &[u64]) {}
    fn process_key(&self, app: &mut crate::App, key: Key) -> bool {
        let info = PanelInput {
            size: size_of::<PanelInput>(),
            handle: self.handle.as_ptr(),
            rec: key_record(key),
            instance: self.plugin.instance(),
        };
        let Some(call) = (unsafe {
            self.plugin
                .symbol::<unsafe extern "C" fn(*const PanelInput) -> isize>(b"ProcessPanelInputW\0")
        }) else {
            return false;
        };
        let context = PanelContext::capture(app, self);
        let old = CONTEXT.replace(Some(context));
        let handled = unsafe { call(&info) } != 0;
        if let Some(context) = CONTEXT.replace(old) {
            if context.saved {
                app.active_side_mut().files.save_selection();
            }
            if context.changed {
                let mut selected = context.rows.into_iter();
                app.active_side_mut()
                    .files
                    .select_visible_by(|_| selected.by_ref().find_map(|s| s).unwrap_or(false));
            }
            if let Some(keep_selection) = context.refresh {
                app.active_side_mut()
                    .files
                    .reload_with_selection(None, keep_selection);
            }
            if let Some((cursor, top)) = context.redraw {
                let files = &mut app.active_side_mut().files;
                files.cursor = cursor.min(files.view.len().saturating_sub(1));
                files.scroll = top.min(files.cursor);
                crate::input::ensure_file_visible(app, app.active);
            }
        }
        handled
    }
    fn set_directory(&self, name: &str, key: Option<u64>) -> bool {
        let dir: Vec<i32> = name.chars().map(|c| c as i32).chain(Some(0)).collect();
        let user = key
            .and_then(|k| self.user_data.borrow().get(&k).copied())
            .unwrap_or_default();
        let info = DirectoryInfo {
            size: size_of::<DirectoryInfo>(),
            handle: self.handle.as_ptr(),
            dir: dir.as_ptr(),
            reserved: 0,
            mode: self.operation_mode,
            user,
            instance: self.plugin.instance(),
        };
        let changed = unsafe {
            self.plugin
                .symbol::<unsafe extern "C" fn(*const DirectoryInfo) -> isize>(b"SetDirectoryW\0")
                .is_some_and(|call| call(&info) != 0)
        };
        if changed {
            self.item_ids.borrow_mut().clear();
        }
        changed
    }
    fn veto_close(&self) -> bool {
        let info = PanelEvent {
            size: size_of::<PanelEvent>(),
            event: 3,
            param: ptr::null_mut(),
            handle: self.handle.as_ptr(),
            instance: self.plugin.instance(),
        };
        unsafe {
            self.plugin
                .symbol::<unsafe extern "C" fn(*const PanelEvent) -> isize>(b"ProcessPanelEventW\0")
                .is_some_and(|call| call(&info) != 0)
        }
    }
    fn has_parent_directory(&self) -> bool {
        !unsafe { string(self.info().dir) }
            .trim_matches(['/', '\\'])
            .is_empty()
    }
}
impl Drop for NativePanel {
    fn drop(&mut self) {
        self.release_items(self.user_data.take());
        self.plugin.close_panel(self.handle);
    }
}
impl NativePlugin {
    pub(crate) fn close_panel(&self, handle: NonNull<c_void>) {
        let info = CloseInfo {
            size: size_of::<CloseInfo>(),
            handle: handle.as_ptr(),
            instance: self.instance(),
        };
        unsafe {
            if let Some(close) =
                self.symbol::<unsafe extern "C" fn(*const CloseInfo)>(b"ClosePanelW\0")
            {
                close(&info);
            }
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct PanelInfo {
    size: usize,
    handle: *mut c_void,
    guid: [u8; 16],
    flags: u64,
    items: usize,
    selected: usize,
    rect: [i32; 4],
    current: usize,
    top: usize,
    view: isize,
    panel_type: i32,
    sort: i32,
}

// Keep plugin code outside any borrow of the real FileList. Apply the resulting
// marks after the callback returns, since selected-first sorting can move rows.
struct PanelContext {
    active: metadata::Metadata,
    passive: metadata::Metadata,
    rows: Vec<Option<bool>>,
    items: Vec<Option<(Rc<transfer::TransferRow>, UserData)>>,
    changed: bool,
    saved: bool,
    refresh: Option<bool>,
    redraw: Option<(usize, usize)>,
}
thread_local! {static CONTEXT:RefCell<Option<PanelContext>>=const{RefCell::new(None)};}
impl PanelContext {
    fn capture(app: &crate::App, panel: &NativePanel) -> Self {
        let files = &app.active_side().files;
        let other = app.active.other();
        let side = app.side(other);
        let passive = match (&side.files.place, side.view) {
            (crate::filelist::Place::Provider(p),crate::state::PanelView::Files) => p.native_panel(),
            _ => None,
        };
        Self {
            active: metadata::Metadata::capture(app,app.active,Some(panel)),
            passive: metadata::Metadata::capture(app,other,passive),
            items: {
                let storage = panel.transfer_rows.borrow();
                let users = panel.user_data.borrow();
                files
                    .view
                    .iter()
                    .map(|&i| {
                        let key = files.entries[i].provider.as_ref()?.key;
                        Some((
                            storage.get(&key)?.clone(),
                            users.get(&key).copied().unwrap_or_default(),
                        ))
                    })
                    .collect()
            },
            rows: files
                .view
                .iter()
                .map(|&i| {
                    let e = &files.entries[i];
                    (!e.is_up).then_some(e.selected)
                })
                .collect(),
            changed: false,
            saved: false,
            refresh: None,
            redraw: None,
        }
    }
}

pub(crate) unsafe extern "C" fn panel_control(
    handle: *mut c_void,
    command: i32,
    param: isize,
    data: *mut c_void,
) -> isize {
    CONTEXT.with_borrow_mut(|slot| {
        let Some(c) = slot else {
            return 0;
        };
        if handle as isize == -2 || (!handle.is_null() && handle == c.passive.info.handle && handle != c.active.info.handle) {
            return unsafe {c.passive.query(command,param,data)};
        }
        if handle != c.active.info.handle && handle as isize != -1 {
            return 0;
        }
        match command {
            1 => {
                if data.is_null() || unsafe { *data.cast::<usize>() } < size_of::<PanelInfo>() {
                    return 0;
                }
                let mut info = c.active.info;
                let count = c.rows.iter().filter(|r| **r == Some(true)).count();
                info.selected = if count == 0 {
                    usize::from(c.rows.get(info.current).is_some_and(Option::is_some))
                } else {
                    count
                };
                unsafe {
                    data.cast::<PanelInfo>().write(info);
                }
            }
            2 => c.refresh = Some(param != 0),
            3 => {
                #[repr(C)]
                struct Redraw {
                    size: usize,
                    current: usize,
                    top: usize,
                }
                if !data.is_null() && unsafe { *data.cast::<usize>() } >= size_of::<Redraw>() {
                    let r = unsafe { &*data.cast::<Redraw>() };
                    c.active.info.current = r.current;
                    c.active.info.top = r.top;
                    c.redraw = Some((r.current, r.top));
                }
            }
            6 => {
                if let Some(Some(mark)) = c.rows.get_mut(param as usize) {
                    *mark = !data.is_null();
                    c.changed = true;
                }
            }
            21..=23 => {
                let index = match command {
                    21 => Some(param as usize),
                    22 => {
                        let mut marked = c
                            .rows
                            .iter()
                            .enumerate()
                            .filter_map(|(i, b)| (*b == Some(true)).then_some(i));
                        if marked.clone().next().is_some() {
                            marked.nth(param as usize)
                        } else {
                            (param == 0).then_some(c.active.info.current)
                        }
                    }
                    _ => Some(c.active.info.current),
                };
                let Some(index) = index else { return 0 };
                let Some(Some((row, user))) = c.items.get(index) else {
                    return 0;
                };
                return unsafe { row.copy_to_caller(data, *user, c.rows[index] == Some(true)) };
            }
            24 | 31 | 32 | 34 => return unsafe {c.active.query(command,param,data)},
            17 | 20 | 28 => {}
            27 => c.saved = true,
            29 => {
                if let Some(mark) = c
                    .rows
                    .iter_mut()
                    .filter(|r| **r == Some(true))
                    .nth(param as usize)
                {
                    *mark = Some(false);
                    c.changed = true;
                }
            }
            _ => return 0,
        }
        1
    })
}
