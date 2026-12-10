//! Far's OPEN_LUAMACRO protocol. Inputs and outputs live across one synchronous
//! plugin call. The UI dispatches yielded keys before resuming the Lua coroutine.
mod keys;
mod plugin_call;
pub(crate) mod recording;
use super::native_plugin::{wide_string, Guid, NativePlugin};
use crate::{
    keys::{Input, Key},
    state::{PanelView, Screen, Side},
    widgets::Modal,
    App,
};
use std::{cell::RefCell, ffi::c_void, mem::size_of, ptr};

pub(crate) const ID: Guid = [
    200, 239, 187, 78, 132, 32, 127, 75, 148, 192, 105, 44, 225, 54, 137, 77,
];
#[repr(C)]
#[derive(Copy, Clone)]
union Data {
    integer: i64,
    number: f64,
    string: *const i32,
    pair: [usize; 2],
    pointer: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Value {
    kind: i32,
    data: Data,
}
impl Value {
    fn number(n: impl Into<f64>) -> Self {
        Self {
            kind: 3,
            data: Data { number: n.into() },
        }
    }
    fn boolean(v: bool) -> Self {
        Self {
            kind: 4,
            data: Data { integer: v as i64 },
        }
    }
    fn text(s: &[i32]) -> Self {
        Self {
            kind: 2,
            data: Data { string: s.as_ptr() },
        }
    }
    fn int(self) -> i64 {
        unsafe {
            match self.kind {
                3 => self.data.number as i64,
                1 | 4 => self.data.integer,
                _ => 0,
            }
        }
    }
    unsafe fn string(self) -> String {
        if self.kind == 2 {
            unsafe { wide_string(self.data.string) }
        } else {
            String::new()
        }
    }
}
fn wide(s: &str) -> Vec<i32> {
    s.chars().map(|c| c as i32).chain(Some(0)).collect()
}
#[repr(C)]
struct Call {
    size: usize,
    count: usize,
    values: *const Value,
    callback: Option<unsafe extern "C" fn(*mut c_void, *const Value, usize)>,
    context: *mut c_void,
}
#[repr(C)]
struct Return {
    kind: isize,
    count: usize,
    values: *const Value,
}
#[repr(C)]
struct Open {
    kind: i32,
    data: *mut Call,
    result: Return,
}
#[repr(C)]
pub(super) struct Private {
    size: usize,
    call: unsafe extern "C" fn(isize, *mut Call) -> isize,
}
pub(super) static PRIVATE: Private = Private {
    size: size_of::<Private>(),
    call: call_far,
};
fn call(plugin: &NativePlugin, kind: i32, args: &[Value]) -> Option<Return> {
    let mut call = Call {
        size: size_of::<Call>(),
        count: args.len(),
        values: args.as_ptr(),
        callback: None,
        context: ptr::null_mut(),
    };
    let mut open = Open {
        kind,
        data: &mut call,
        result: Return {
            kind: 0,
            count: 0,
            values: ptr::null(),
        },
    };
    plugin.open(100, &ID, (&mut open as *mut Open) as isize)?;
    Some(open.result)
}
#[derive(Default)]
struct Panel {
    file: String,
    path: String,
    selected: usize,
    plugin: bool,
    folder: bool,
}
impl Panel {
    fn read(s: &Side, path: std::path::PathBuf) -> Self {
        Self {
            file: s
                .files
                .current()
                .map(|e| e.info.name.clone())
                .unwrap_or_default(),
            path: path.to_string_lossy().into_owned(),
            selected: s.files.real_selected_count(),
            plugin: s.files.is_provider(),
            folder: s.files.current().is_some_and(|e| e.info.is_dir),
        }
    }
}
#[derive(Default)]
struct Context {
    plugins: Vec<std::rc::Weak<NativePlugin>>,
    area: i32,
    width: u16,
    height: u16,
    cmd: String,
    ev_mark: bool,
    active: Panel,
    passive: Panel,
}
thread_local! {static CONTEXT:RefCell<Context>=RefCell::new(Context::default());}
fn area(app: &App) -> i32 {
    if app.grabber.is_some() {
        return 17;
    }
    if !app.fast.is_empty() && app.modal.is_empty() && app.screens.last().is_none() {
        return 5;
    }
    match app.modal.last() {
        Some(Modal::Dialog(_) | Modal::Form(_) | Modal::Ask(_)) => 4,
        Some(Modal::Menu(_)) => 7,
        Some(Modal::Help(_)) => 9,
        Some(Modal::Folder(_)) => 13,
        Some(Modal::List(l)) => match l.id.as_str() {
            "drive.left" | "drive.right" => 6,
            "usermenu" => 14,
            _ => 8,
        },
        None => match app.screens.last() {
            Some(Screen::Viewer(_)) => 2,
            Some(Screen::Editor(_)) => 3,
            Some(Screen::Help(_)) => 9,
            Some(Screen::Find(_)) => 4,
            None => match app.active_side().view {
                PanelView::Info => 10,
                PanelView::Quick => 11,
                PanelView::Tree => 12,
                _ => 1,
            },
        },
    }
}
pub(crate) fn prepare(app: &App) -> Option<&NativePlugin> {
    let plugin = app.native_plugins.iter().find(|p| p.guid == ID)?;
    CONTEXT.replace(Context{plugins:app.native_plugins.iter().map(std::rc::Rc::downgrade).collect(),area:area(app), width:app.cols, height:app.rows,cmd:app.cmdline.text.clone(),
        ev_mark:match app.modal.last() {
            Some(Modal::Dialog(d)) => d.items().any(|(id,item)| Some(id)==d.focus()
                && matches!(&item.control, crate::dialog::Control::Edit(edit) if edit.selection().is_some())),
            Some(_) => false,
            None => match app.screens.last() {
                Some(Screen::Editor(e)) => e.native_selection().0!=0,
                None => app.cmdline.selection().is_some(),
                _ => false
            }
        },
        active:Panel::read(app.active_side(),app.work_dir()),passive:Panel::read(app.side(app.active.other()),app.other_dir())});
    Some(plugin)
}
impl Context {
    fn check(&self, mut flags: u32) -> bool {
        if matches!(self.area, 2..=4) {
            flags &= !0xf00;
        }
        if !matches!(self.area, 1..=4) {
            flags &= !0xc0;
        }
        if self.active.file.is_empty() {
            flags &= !0x50000;
        }
        if self.passive.file.is_empty() {
            flags &= !0xa0000;
        }
        let required = [
            (0x10, self.cmd.is_empty()),
            (0x20, !self.cmd.is_empty()),
            (0x40, self.ev_mark),
            (0x80, !self.ev_mark),
            (0x100, self.active.selected > 0),
            (0x200, self.passive.selected > 0),
            (0x400, self.active.selected == 0),
            (0x800, self.passive.selected == 0),
            (0x1000, self.active.plugin),
            (0x2000, self.passive.plugin),
            (0x4000, !self.active.plugin),
            (0x8000, !self.passive.plugin),
            (0x10000, !self.active.folder),
            (0x20000, !self.passive.folder),
            (0x40000, self.active.folder),
            (0x80000, self.passive.folder),
        ];
        required.iter().all(|(f, test)| flags & f == 0 || *test)
    }
}
unsafe extern "C" fn call_far(code: isize, raw: *mut Call) -> isize {
    let Some(call) = (unsafe { raw.as_ref() }) else {
        return 0;
    };
    let args = if call.count == 0 {
        &[][..]
    } else if call.values.is_null() {
        return 0;
    } else {
        unsafe { std::slice::from_raw_parts(call.values, call.count) }
    };
    if code==0x80c4f {return plugin_call::dispatch(call,args);}
    let arg = |i: usize| args.get(i).copied().unwrap_or(Value::boolean(false));
    CONTEXT.with_borrow(|ctx| {
        let text;
        let v = match code {
            0 | 0x80805 => Value::number(ctx.area),
            0x80800 => Value::number(ctx.width),
            0x80801 => Value::number(ctx.height),
            0x80432 => Value::boolean(ctx.cmd.is_empty()),
            0x8083d => {
                text = wide(&ctx.cmd);
                Value::text(&text)
            }
            0x80806 | 0x80807 | 0x8080a | 0x8080b => {
                text = wide(match code {
                    0x80806 => &ctx.active.file,
                    0x80807 => &ctx.passive.file,
                    0x8080a => &ctx.active.path,
                    _ => &ctx.passive.path,
                });
                Value::text(&text)
            }
            0x80808 => Value::number(ctx.active.selected as f64),
            0x80809 => Value::number(ctx.passive.selected as f64),
            0x80c64 => Value::boolean(ctx.check(arg(1).int() as u32)),
            0x80c65 => Value::number(0),
            0x80c68 => match arg(0).int() {
                9 => {
                    Value::number(keys::parse(&unsafe { arg(1).string() }).map_or(-1.0, f64::from))
                }
                10 => {
                    text = wide(
                        &keys::decode(arg(1).int() as u32)
                            .and_then(keys::encode)
                            .map(|v| v.0)
                            .unwrap_or_default(),
                    );
                    Value::text(&text)
                }
                1..=8 => Value::number(0),
                _ => return 0,
            },
            _ => return 0,
        };
        if let Some(cb) = call.callback {
            unsafe { cb(call.context, &v, 1) };
        }
        1
    })
}
pub(super) unsafe extern "C" fn control(
    _id: *const Guid,
    cmd: i32,
    _p: isize,
    _data: *mut c_void,
) -> isize {
    if cmd == 6 {
        CONTEXT.with_borrow(|c| c.area as isize)
    } else {
        0
    }
}
/// Enumerate help bindings with the reset/advance protocol used by KeyMacro::GetMacroKeyInfo.
pub(crate) fn help_bindings(plugin: &NativePlugin, area: &str) -> Vec<(String, String)> {
    let area = wide(area);
    let mut bindings = Vec::new();
    loop {
        let Some(result) = call(
            plugin,
            2,
            &[Value::text(&area), Value::boolean(bindings.is_empty())],
        ) else {
            break;
        };
        if result.count < 2 || result.values.is_null() {
            break;
        }
        // Copy the two values before advancing the plugin's enumeration.
        unsafe {
            bindings.push(((*result.values).string(), (*result.values.add(1)).string()));
        }
    }
    bindings
}
pub(crate) fn save(app: &App) {
    if let Some(plugin) = prepare(app) {
        call(plugin, 3, &[]);
    }
}

pub(crate) fn load(app: &App) {
    if let Some(plugin) = prepare(app) {
        call(
            plugin,
            1,
            &[
                Value::boolean(true),
                Value::boolean(false),
                Value::number(0),
            ],
        );
        call(plugin, 7, &[]);
    }
}
pub(crate) fn post(app: &App, key: Key) -> bool {
    let Some(plugin) = prepare(app) else {
        return false;
    };
    let Some((name, code)) = keys::encode(key) else {
        return false;
    };
    let before = super::native_screen_info::ScreenControls::install(app);
    let matched = call(
        plugin,
        12,
        &[
            Value::number(10),
            Value::number(area(app)),
            Value::text(&wide(&name)),
            Value::number(code),
        ],
    )
    .is_some();
    before.restore();
    matched
}
thread_local! {static EDITOR_REQUEST: RefCell<Option<(std::path::PathBuf,usize)>>=const{RefCell::new(None)};}
pub(super) unsafe extern "C" fn open_editor(path:*const i32,_title:*const i32,_x1:isize,_y1:isize,_x2:isize,_y2:isize,flags:u64,line:isize,_col:isize,_cp:usize)->isize {
    if path.is_null() || flags & 1==0 {return 0;}
    let path=std::path::PathBuf::from(unsafe{wide_string(path)});
    if !path.is_file(){return 0;}
    EDITOR_REQUEST.replace(Some((path,line.max(1) as usize-1)));
    2
}
pub(crate) fn open_requested_editor(app:&mut App)->bool {
    let Some((path,row))=EDITOR_REQUEST.take() else{return false;};
    crate::actions::edit_path(app,&path);
    if let Some(Screen::Editor(e))=app.screens.last_mut(){
        if e.path==path {e.row=row.min(e.lines.len().saturating_sub(1));e.col=0;e.ensure_visible(usize::from(app.rows.saturating_sub(5)).max(1));}
    }
    true
}
pub(crate) fn playback_flags(app: &App) -> crate::state::MacroInput {
    const MCT_KEYMACRO: i32 = 12;
    const OP_ISEXECUTING: i32 = 1;
    const OP_HISTORYDISABLEMASK: i32 = 3;
    let Some(plugin) = app.native_plugins.iter().find(|p| p.guid == ID) else {
        return Default::default();
    };
    let state = call(plugin, MCT_KEYMACRO, &[Value::number(OP_ISEXECUTING)])
        .map_or(0, |ret| ret.kind);
    let history_mask = if state == 0 {
        0
    } else {
        call(plugin, MCT_KEYMACRO, &[Value::number(OP_HISTORYDISABLEMASK), Value::boolean(false)])
            .map_or(0, |ret| ret.kind as u8)
    };
    crate::state::MacroInput { history_mask, skip_plugin_keys: state == 1 }
}

pub(crate) fn next(app: &App) -> Option<Input> {
    let p = prepare(app)?;
    let before = super::native_screen_info::ScreenControls::install(app);
    let result = call(p, 12, &[Value::number(9), Value::boolean(false)]);
    before.restore();
    let r = result?;
    if r.values.is_null() {
        return None;
    }
    match r.kind {
        3 if r.count >= 2 => {
            keys::decode(unsafe { (*r.values.add(1)).int() } as u32).map(Input::Key)
        }
        4 if r.count >= 1 => Some(Input::Paste(unsafe { (*r.values).string() })),
        _ => None,
    }
}
