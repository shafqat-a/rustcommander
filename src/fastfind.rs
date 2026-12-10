//! Incremental name matching in displayed panel order (fastfind.cpp).
use crate::{
    keys::{BaseKey, Key},
    state::{App, PanelView},
};
fn find(app: &mut App, query: &str, repeat: bool, back: bool) -> bool {
    let files = &mut app.active_side_mut().files;
    let count = files.view.len();
    if count == 0 {
        return false;
    }
    let pattern = query.to_lowercase();
    let wildcard = pattern.contains(['*', '?']);
    let mask = wildcard.then(|| crate::filemasks::Mask::new(&format!("{pattern}*")));
    for n in 0..count {
        let d = (n + usize::from(repeat)) % count;
        let pos = if back {
            (files.cursor + count - d) % count
        } else {
            (files.cursor + d) % count
        };
        let entry = &files.entries[files.view[pos]];
        let name = entry.info.name.to_lowercase();
        if !entry.is_up
            && mask.as_ref().map_or_else(
                || name.starts_with(&pattern),
                |m| m.matches(&name, entry.info.is_dir),
            )
        {
            files.cursor = pos;
            crate::input::ensure_active_file_visible(app);
            return true;
        }
    }
    false
}

pub(crate) fn append(app: &mut App, text: &str) {
    for c in text.chars().take_while(|c| !c.is_control()) {
        if (app.fast.is_empty() && c == '"') || (c == '*' && app.fast.ends_with('*')) {
            continue;
        }
        let mut query = app.fast.clone();
        query.push(c);
        if !find(app, &query, false, false) {
            break;
        }
        app.fast = query;
    }
}

pub(crate) fn key(app: &mut App, k: Key) -> bool {
    if !app.active_side().visible || app.active_side().view != PanelView::Files {
        return false;
    }
    if app.fast.is_empty() {
        if let BaseKey::Char(c) = k.base {
            if k.alt && !k.ctrl && !c.is_control() {
                append(app, &c.to_string());
                return true;
            }
        }
        return false;
    }
    match k.base {
        BaseKey::Enter if k.ctrl && !k.alt => {
            let query = app.fast.clone();
            find(app, &query, true, k.shift);
        }
        BaseKey::Char('v' | 'V') if k.ctrl => {
            if let Ok(s) = crate::platform::clipboard::get_text() {
                append(app, &s);
            }
        }
        BaseKey::Insert if k.shift => {
            if let Ok(s) = crate::platform::clipboard::get_text() {
                append(app, &s);
            }
        }
        BaseKey::Char('y' | 'Y') if k.ctrl => app.fast.clear(),
        BaseKey::Char(c) if !k.ctrl => append(app, &c.to_string()),
        BaseKey::Backspace => {
            app.fast.pop();
        }
        BaseKey::Esc | BaseKey::F(10) => app.fast.clear(),
        _ => {
            app.fast.clear();
            return false;
        }
    }
    true
}
