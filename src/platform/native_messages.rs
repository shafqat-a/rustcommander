//! English plugin language files and the synchronous Far Message callback.
use super::{
    console,
    native_plugin::{wide_string, Guid},
};
use crate::{
    keys::{Input, MouseButton, MouseKind},
    widgets::{Done, Message, WidgetOut},
};
use libc::wchar_t;
use std::{
    cell::Cell,
    collections::HashMap,
    ffi::c_void,
    io,
    path::Path,
    sync::{Arc, Mutex, OnceLock, Weak},
    time::Duration,
};

type Strings = Vec<Vec<wchar_t>>;
type Catalogs = Mutex<HashMap<Guid, Weak<Strings>>>;
fn catalogs() -> &'static Catalogs {
    static CATALOGS: OnceLock<Catalogs> = OnceLock::new();
    CATALOGS.get_or_init(Default::default)
}

#[derive(Debug)]
pub(super) struct CatalogLease {
    guid: Guid,
    strings: Arc<Strings>,
}

impl Drop for CatalogLease {
    fn drop(&mut self) {
        let mut all = catalogs().lock().unwrap_or_else(|e| e.into_inner());
        if Arc::strong_count(&self.strings) == 1 {
            all.remove(&self.guid);
        }
    }
}

pub(super) fn register(guid: &Guid, module: &Path) -> CatalogLease {
    let mut all = catalogs().lock().unwrap_or_else(|e| e.into_inner());
    let strings = all.get(guid).and_then(Weak::upgrade).unwrap_or_else(|| {
        let mut files: Vec<_> = module
            .parent()
            .and_then(|p| p.read_dir().ok())
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|s| s.eq_ignore_ascii_case("lng")))
            .collect();
        files.sort_by_key(|p| (p.file_stem() != module.file_stem(), p.clone()));
        let strings = files
            .iter()
            .filter_map(|p| std::fs::read_to_string(p).ok())
            .find_map(|text| {
                let mut lines = text.trim_start_matches('\u{feff}').lines().map(str::trim);
                if !lines.any(|l| {
                    l.split_once('=').is_some_and(|(k, v)| {
                        k.eq_ignore_ascii_case(".Language")
                            && v.split(',')
                                .next()
                                .unwrap_or("")
                                .eq_ignore_ascii_case("English")
                    })
                }) {
                    return None;
                }
                Some(
                    lines
                        .filter_map(crate::lang::language_string)
                        .map(|s| s.chars().map(|c| c as wchar_t).chain(Some(0)).collect())
                        .collect(),
                )
            })
            .unwrap_or_default();
        let strings = Arc::new(strings);
        all.insert(*guid, Arc::downgrade(&strings));
        strings
    });
    CatalogLease {
        guid: *guid,
        strings,
    }
}

pub(super) unsafe extern "C" fn get_msg(id: *const Guid, index: isize) -> *const wchar_t {
    static EMPTY: [wchar_t; 1] = [0];
    if id.is_null() || index < 0 {
        return EMPTY.as_ptr();
    }
    catalogs()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(unsafe { &*id })
        .and_then(Weak::upgrade)
        .and_then(|a| a.get(index as usize).map(|s| s.as_ptr()))
        .unwrap_or(EMPTY.as_ptr())
}

thread_local! {static REDRAW:Cell<bool>=const{Cell::new(false)};}
pub(super) fn request_redraw() { REDRAW.set(true); }
pub fn take_redraw() -> bool {
    REDRAW.replace(false)
}

pub(super) unsafe extern "C" fn message(
    _plugin: *const Guid,
    _id: *const Guid,
    flags: u64,
    _help: *const wchar_t,
    items: *const *const wchar_t,
    count: usize,
    buttons: isize,
) -> isize {
    if items.is_null() || !crossterm::terminal::is_raw_mode_enabled().unwrap_or(false) {
        return -1;
    }
    let mut text: Vec<String> = if flags & 16 != 0 {
        unsafe { wide_string(items.cast()) }
            .lines()
            .map(str::to_owned)
            .collect()
    } else {
        if count < 2 || count > isize::MAX as usize / std::mem::size_of::<*const c_void>() {
            return -1;
        }
        unsafe { std::slice::from_raw_parts(items, count) }
            .iter()
            .map(|p| unsafe { wide_string(*p) })
            .collect()
    };
    if text.is_empty() {
        return -1;
    }
    let title = text.remove(0);
    let preset: &[&str] = match (flags >> 16) & 15 {
        1 => &["&OK"],
        2 => &["&OK", "&Cancel"],
        3 => &["&Abort", "&Retry", "&Ignore"],
        4 => &["&Yes", "&No"],
        5 => &["&Yes", "&No", "&Cancel"],
        6 => &["&Retry", "&Cancel"],
        _ => &[],
    };
    let buttons = if preset.is_empty() {
        let Ok(n) = usize::try_from(buttons) else {
            return -1;
        };
        if n > text.len() {
            return -1;
        }
        text.split_off(text.len() - n)
    } else {
        preset.iter().map(|s| s.to_string()).collect()
    };
    let mut msg = Message {
        id: String::new(),
        title,
        lines: text,
        buttons,
        button: 0,
        warn: flags & 1 != 0,
    };
    REDRAW.set(true);
    run_message(&mut msg).unwrap_or(-1)
}

fn run_message(msg: &mut Message) -> io::Result<isize> {
    use ratatui::{backend::CrosstermBackend, Terminal};
    let mut ui = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let pal = crate::palette::scheme("");
    loop {
        let area = ui
            .draw(|f| crate::draw::draw_message(msg, f.area(), f.buffer_mut(), &pal))?
            .area;
        if msg.buttons.is_empty() {
            return Ok(0);
        }
        match console::poll(Duration::from_secs(1))? {
            Some(Input::Key(key)) => match msg.on_key(key) {
                WidgetOut::Done(Done::Ask { button, .. }) => return Ok(button as isize),
                WidgetOut::Cancel => return Ok(-1),
                _ => {}
            },
            Some(Input::Mouse(m)) if m.kind == MouseKind::Up(MouseButton::Left) => {
                if let Some((i, _)) = msg
                    .layout(area)
                    .1
                    .iter()
                    .find(|(_, r)| r.contains((m.x, m.y).into()))
                {
                    return Ok(*i as isize);
                }
            }
            _ => {}
        }
    }
}
