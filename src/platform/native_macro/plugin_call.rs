//! Forward Plugin.Call and Plugin.SyncCall to OpenW(OPEN_FROMMACRO).
use super::{Call, Value, CONTEXT};
use crate::platform::native_plugin::Guid;
use std::{
    mem::size_of,
    ptr::{self, NonNull},
};

#[repr(C)]
struct OpenMacroInfo {
    size: usize,
    count: usize,
    values: *const Value,
}

fn guid(s: &str) -> Option<Guid> {
    let s = s
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(s);
    if s.len() != 36 || !s.is_ascii() {
        return None;
    }
    let mut bytes = [0; 16];
    let mut offset = 0;
    for (i, byte) in bytes.iter_mut().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            if s.as_bytes()[offset] != b'-' {
                return None;
            }
            offset += 1;
        }
        let digits = &s[offset..offset + 2];
        if !digits.as_bytes().iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
        *byte = u8::from_str_radix(digits, 16).ok()?;
        offset += 2;
    }
    bytes[..4].reverse();
    bytes[4..6].reverse();
    bytes[6..8].reverse();
    Some(bytes)
}

pub(super) fn dispatch(call: &Call, args: &[Value]) -> isize {
    let Some(receive) = call.callback else {
        return 0;
    };
    let send = |v: Value| unsafe { receive(call.context, &v, 1) };
    let target = match args {
        [mode, name, ..] if mode.kind == 4 && name.kind == 2 => guid(&unsafe { name.string() }),
        _ => None,
    };
    // Drop the context borrow before entering another native module.
    let target = target.and_then(|id| {
        CONTEXT.with_borrow(|ctx| {
            ctx.plugins
                .iter()
                .filter_map(|p| p.upgrade())
                .find(|p| p.guid == id)
        })
    });
    let Some(plugin) = target else {
        send(Value::boolean(false));
        return 1;
    };
    let values = &args[2..];
    let data = OpenMacroInfo {
        size: size_of::<OpenMacroInfo>(),
        count: values.len(),
        values: if values.is_empty() {
            ptr::null()
        } else {
            values.as_ptr()
        },
    };
    let Some(raw) = plugin.open_raw(11, &[0; 16], (&data as *const OpenMacroInfo) as isize) else {
        send(Value::boolean(false));
        return 1;
    };
    let address = raw.as_ptr() as usize;
    if address <= 0xffff || address > isize::MAX as usize {
        send(Value::boolean(true));
        return 1;
    }
    // Far's non-sentinel result is a FarMacroCall owned by the target module.
    let result = unsafe { raw.cast::<Call>().as_ref() };
    if result.size < size_of::<Call>() {
        send(Value::boolean(false));
        return 1;
    }
    let valid =
        result.count <= i32::MAX as usize && (result.count == 0 || !result.values.is_null());
    let panel = valid && result.count != 0 && unsafe { (*result.values).kind == 9 };
    let panel_handle = if panel {
        NonNull::new(unsafe { (*result.values).data.pointer })
    } else {
        None
    };
    if valid && !panel {
        send(Value {
            kind: 6,
            data: super::Data {
                pointer: raw.as_ptr(),
            },
        });
    } else {
        send(Value::boolean(false));
    }
    if let Some(release) = result.callback {
        unsafe { release(result.context, result.values, result.count) };
    }
    if let Some(handle) = panel_handle {
        plugin.close_panel(handle);
    }
    1
}
