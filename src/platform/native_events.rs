//! Notification payloads from the wide Far plugin ABI (plugin.hpp).
use super::native_plugin::NativePlugin;
use std::{cell::RefCell, ffi::c_void, mem::size_of, path::Path, ptr};

struct ControlContext {
    window: isize,
    editor: bool,
    filename: Vec<libc::wchar_t>,
}
thread_local! { static CONTEXT: RefCell<Option<ControlContext>> = const {RefCell::new(None)}; }

unsafe fn get_filename(
    editor: bool,
    window: isize,
    command: i32,
    capacity: isize,
    buffer: *mut c_void,
) -> isize {
    let result =
        unsafe { super::native_screen_info::query(editor, window, command, capacity, buffer) };
    if result != 0 || command != if editor { 33 } else { 7 } {
        return result;
    }
    CONTEXT.with_borrow(|ctx| {
        let Some(c) = ctx else { return 0 };
        if c.editor != editor || (window != -1 && window != c.window) {
            return 0;
        }
        let count = c.filename.len();
        if !buffer.is_null() && capacity >= count as isize {
            // Far accepts a writable array of at least Param1 wide characters.
            unsafe {
                ptr::copy_nonoverlapping(c.filename.as_ptr(), buffer.cast(), count);
            }
        }
        count as isize
    })
}

pub(crate) unsafe extern "C" fn editor_control(
    id: isize,
    command: i32,
    capacity: isize,
    out: *mut c_void,
) -> isize {
    unsafe { get_filename(true, id, command, capacity, out) }
}
pub(crate) unsafe extern "C" fn viewer_control(
    id: isize,
    command: i32,
    capacity: isize,
    out: *mut c_void,
) -> isize {
    unsafe { get_filename(false, id, command, capacity, out) }
}

#[repr(C)]
struct ScreenEvent {
    size: usize,
    event: isize,
    param: *mut c_void,
    window_id: isize,
    instance: *mut c_void,
}

#[repr(C)]
pub(crate) struct DialogMessage {
    size: usize,
    handle: *mut c_void,
    message: isize,
    param1: isize,
    param2: *mut c_void,
    pub result: isize,
}

impl DialogMessage {
    pub(crate) fn new(handle: isize, message: isize, param1: isize, result: isize) -> Self {
        Self {
            size: size_of::<Self>(),
            handle: handle as *mut _,
            message,
            param1,
            param2: ptr::null_mut(),
            result,
        }
    }
}

#[repr(C)]
struct DialogEvent {
    size: usize,
    event: isize,
    param: *mut DialogMessage,
    instance: *mut c_void,
}

#[repr(C)]
struct SaveFile {
    size: usize,
    filename: *const libc::wchar_t,
    eol: *const libc::wchar_t,
    codepage: usize,
}

fn wide(value: &str) -> Vec<libc::wchar_t> {
    value
        .chars()
        .map(|c| c as libc::wchar_t)
        .chain(Some(0))
        .collect()
}

impl NativePlugin {
    pub(crate) fn editor_save(
        &self,
        id: isize,
        current: &Path,
        path: &Path,
        eol: &str,
        codepage: i64,
    ) {
        let name = wide(&path.to_string_lossy());
        let eol = wide(eol);
        let mut payload = SaveFile {
            size: size_of::<SaveFile>(),
            filename: name.as_ptr(),
            eol: eol.as_ptr(),
            codepage: codepage as usize,
        };
        self.send_screen_event(true, id, current, 1, (&mut payload as *mut SaveFile).cast());
    }

    pub(crate) fn editor_input(&self, key: crate::keys::Key) -> bool {
        use super::native_panel::{key_record, InputRecord};
        #[repr(C)]
        struct Input {
            size: usize,
            record: InputRecord,
            instance: *mut c_void,
        }
        type Callback = unsafe extern "C" fn(*const Input) -> isize;
        unsafe {
            self.symbol::<Callback>(b"ProcessEditorInputW\0")
                .is_some_and(|call| {
                    call(&Input {
                        size: size_of::<Input>(),
                        record: key_record(key),
                        instance: self.instance(),
                    }) != 0
                })
        }
    }

    pub(crate) fn screen_event(&self, editor: bool, window_id: isize, path: &Path, event: isize) {
        self.send_screen_event(editor, window_id, path, event, ptr::null_mut());
    }

    fn send_screen_event(
        &self,
        editor: bool,
        window_id: isize,
        path: &Path,
        event: isize,
        param: *mut c_void,
    ) {
        let name: &[u8] = if editor {
            b"ProcessEditorEventW\0"
        } else {
            b"ProcessViewerEventW\0"
        };
        type Callback = unsafe extern "C" fn(*const ScreenEvent) -> isize;
        // Both exports receive identically laid out structures. The module and
        // payload remain live until the synchronous callback returns.
        unsafe {
            if let Some(call) = self.symbol::<Callback>(name) {
                let filename = path
                    .to_string_lossy()
                    .chars()
                    .map(|c| c as libc::wchar_t)
                    .chain(Some(0))
                    .collect();
                let old = CONTEXT.replace(Some(ControlContext {
                    editor,
                    window: window_id,
                    filename,
                }));
                call(&ScreenEvent {
                    size: size_of::<ScreenEvent>(),
                    event,
                    param,
                    window_id,
                    instance: self.instance(),
                });
                CONTEXT.replace(old);
            }
        }
    }

    pub(crate) fn dialog_event(&self, event: isize, param: &mut DialogMessage) -> bool {
        type Callback = unsafe extern "C" fn(*const DialogEvent) -> isize;
        unsafe {
            self.symbol::<Callback>(b"ProcessDialogEventW\0")
                .is_some_and(|call| {
                    call(&DialogEvent {
                        size: size_of::<DialogEvent>(),
                        event,
                        param,
                        instance: self.instance(),
                    }) != 0
                })
        }
    }
}
