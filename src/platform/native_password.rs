//! FIB_PASSWORD InputBox. Only masking characters reach the terminal renderer.
use super::{
    console, native_messages,
    native_plugin::{wide_string, Guid},
};
use crate::{
    keys::{BaseKey, Input},
    widgets::Message,
};
use libc::wchar_t;
use std::{io, time::Duration};

pub(super) unsafe extern "C" fn input_box(
    _plugin: *const Guid,
    _id: *const Guid,
    title: *const wchar_t,
    prompt: *const wchar_t,
    _history: *const wchar_t,
    initial: *const wchar_t,
    out: *mut wchar_t,
    size: usize,
    _help: *const wchar_t,
    flags: u64,
) -> isize {
    if flags & 2 == 0
        || out.is_null()
        || size == 0
        || size > isize::MAX as usize / size_of::<wchar_t>()
        || !crossterm::terminal::is_raw_mode_enabled().unwrap_or(false)
    {
        return 0;
    }
    let mut len = 0;
    if !initial.is_null() {
        while len + 1 < size && unsafe { *initial.add(len) } != 0 {
            len += 1;
        }
        // Far permits using the same storage for the initial text and result.
        unsafe {
            std::ptr::copy(initial, out, len);
        }
    }
    let data = unsafe { std::slice::from_raw_parts_mut(out, size) };
    data[len] = 0;
    let mut msg = Message {
        id: String::new(),
        title: unsafe { wide_string(title) },
        lines: vec![unsafe { wide_string(prompt) }, String::new()],
        buttons: vec!["Enter to accept".into(), "Esc to cancel".into()],
        button: 0,
        warn: false,
    };
    native_messages::request_redraw();
    if prompt_password(&mut msg, data, len, flags & 1 != 0).unwrap_or(false) {
        return 1;
    }
    unsafe {
        libc::explicit_bzero(out.cast(), std::mem::size_of_val(data));
    }
    0
}

fn prompt_password(
    msg: &mut Message,
    data: &mut [wchar_t],
    mut len: usize,
    allow_empty: bool,
) -> io::Result<bool> {
    use ratatui::{backend::CrosstermBackend, Terminal};
    let mut ui = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let palette = crate::palette::scheme("");
    loop {
        msg.lines[1] = "*".repeat(len.min(40));
        ui.draw(|f| crate::draw::draw_message(msg, f.area(), f.buffer_mut(), &palette))?;
        match console::poll(Duration::from_secs(1))? {
            Some(Input::Key(k)) => match k.base {
                BaseKey::Esc => return Ok(false),
                BaseKey::Enter if allow_empty || len > 0 => return Ok(true),
                BaseKey::Backspace if len > 0 => {
                    len -= 1;
                    data[len] = 0;
                }
                BaseKey::Char(c) if !k.ctrl && !k.alt => append(data, &mut len, c),
                _ => {}
            },
            Some(Input::Paste(mut text)) => {
                for c in text.chars() {
                    append(data, &mut len, c);
                }
                unsafe {
                    libc::explicit_bzero(text.as_mut_ptr().cast(), text.len());
                }
            }
            _ => {}
        }
    }
}

fn append(data: &mut [wchar_t], len: &mut usize, c: char) {
    if !c.is_control() && *len + 1 < data.len() {
        data[*len] = c as wchar_t;
        *len += 1;
        data[*len] = 0;
    }
}
