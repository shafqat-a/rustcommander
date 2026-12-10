use crate::{
    actions::{ask, warn},
    dialog::{DialogBuilder, DialogResult},
    encoding::Encoding,
    platform::{fs, path},
    state::{App, Screen},
    widgets::{Modal, VItem, VMenu},
};
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub(super) struct SaveRequest {
    path: PathBuf,
    after: String,
    encoding: Encoding,
    signature: bool,
    eol: Option<&'static str>,
}

pub(crate) fn save_as(app: &mut App) {
    save_for(app, "");
}

pub(crate) fn save_for(app: &mut App, action: &str) {
    let Some(Screen::Editor(ed)) = app.screens.last() else {
        return;
    };
    let id = if action.is_empty() {
        "saveas".into()
    } else {
        format!("saveas.{action}")
    };
    let mut dialog = DialogBuilder::new(&id, "Save as", 68);
    let filename = ed.path.strip_prefix(app.work_dir()).unwrap_or(&ed.path);
    dialog.history_edit(
        "&File name",
        &filename.to_string_lossy(),
        "NewEdit",
        app.config.dialog.edit_history,
    );
    dialog.separator();
    let combo = dialog.value_combo("&Code page", Encoding::choices(), ed.encoding.id());
    let signature = dialog.checkbox("Add Unicode &signature (BOM)", ed.signature);
    dialog.checkbox_for_choices(combo, signature, |id| {
        Encoding::from_id(id).is_some_and(|e| !e.signature().is_empty())
    });
    dialog.separator_text("Line endings");
    dialog.radio_group(
        &[
            "&Original".into(),
            "&DOS / Windows (CRLF)".into(),
            "&Unix (LF)".into(),
            "&Mac (CR)".into(),
        ],
        Some(0),
    );
    dialog.ok_cancel_with("&Save", "&Cancel");
    app.modal.push(Modal::Dialog(dialog.build()));
}

pub(crate) fn accept_save(app: &mut App, result: DialogResult) {
    let Some(name) = result.texts.first().filter(|p| !p.is_empty()) else {
        return;
    };
    let Some(encoding) = result
        .combo_values
        .first()
        .copied()
        .and_then(Encoding::from_id)
    else {
        return;
    };
    let path = path::parse_user(&app.work_dir(), name);
    let request = SaveRequest {
        after: result.id.strip_prefix("saveas.").unwrap_or("").into(),
        path,
        encoding,
        signature: result.checks.first() == Some(&true),
        eol: match result.radio_selections.first().copied().flatten() {
            Some(1) => Some("\r\n"),
            Some(2) => Some("\n"),
            Some(3) => Some("\r"),
            _ => None,
        },
    };
    let Some(Screen::Editor(ed)) = app.screens.last_mut() else {
        return;
    };
    if (ed.path != request.path && fs::is_file(&request.path))
        || (ed.path == request.path && ed.disk_stamp != fs::editor_stamp(&request.path))
    {
        let message = format!("Overwrite {}?", request.path.display());
        ed.pending_save = Some(request);
        ask(
            app,
            "editor.saveas.overwrite",
            "Save as",
            vec![message],
            &["&Overwrite", "&Cancel"],
            true,
        );
    } else {
        write(app, request);
    }
}

fn write(app: &mut App, request: SaveRequest) {
    let Some(Screen::Editor(ed)) = app.screens.last_mut() else {
        return;
    };
    if let Err(err) = ed.save_formatted(
        request.path,
        request.encoding,
        request.signature,
        request.eol,
    ) {
        warn(app, "Editor", &err);
    } else {
        crate::actions::after_editor_save(app, &request.after);
    }
}

pub(crate) fn encoding(app: &mut App, menu: bool) {
    let Some(Screen::Editor(ed)) = app.screens.last() else {
        return;
    };
    if !menu {
        choose_encoding(app, &ed.encoding.toggle().id().to_string());
        return;
    }
    let mut items: Vec<_> = Encoding::ALL
        .into_iter()
        .map(|page| {
            VItem::item(&page.id().to_string(), page.label(), "").check(page == ed.encoding)
        })
        .collect();
    items.push(VItem::item("detect", "Redetect code page", ""));
    let mut list = VMenu::new("editor.codepage", "Code pages", items);
    list.cursor = Encoding::ALL
        .iter()
        .position(|page| *page == ed.encoding)
        .unwrap_or_default();
    app.modal.push(Modal::List(list));
}

pub(crate) fn choose_encoding(app: &mut App, item: &str) {
    let Some(Screen::Editor(ed)) = app.screens.last_mut() else {
        return;
    };
    let page = if item == "detect" {
        let fallback =
            Encoding::from_id(app.config.editor.default_code_page).unwrap_or(Encoding::Utf8);
        if ed.exists {
            match fs::read_regular_bytes(&ed.path) {
                Ok(bytes) => Encoding::detect(&bytes, fallback).0,
                Err(err) => {
                    warn(app, "Code page", &err.to_string());
                    return;
                }
            }
        } else {
            fallback
        }
    } else if let Some(page) = item.parse().ok().and_then(Encoding::from_id) {
        page
    } else {
        return;
    };
    if ed.encoding == page {
        return;
    }
    if !ed.encoding.is_utf16() && !page.is_utf16() {
        if let Err(err) = ed.reinterpret(page) {
            warn(app, "Code page", &err);
        }
        return;
    }
    if ed.exists && ed.dirty {
        ask(
            app,
            &format!("editor.reload.{}", page.id()),
            "Code page",
            vec!["Reload the file and discard unsaved changes?".into()],
            &["&Reload", "&Cancel"],
            true,
        );
    } else if let Err(err) = ed.reload_encoding(page) {
        warn(app, "Code page", &err);
    }
}

pub(crate) fn answer(app: &mut App, id: &str, button: usize) -> bool {
    if id == "editor.saveas.overwrite" {
        if let Some(Screen::Editor(ed)) = app.screens.last_mut() {
            if let Some(request) = ed.pending_save.take().filter(|_| button == 0) {
                write(app, request);
            }
        }
        return true;
    }
    let Some(page) = id
        .strip_prefix("editor.reload.")
        .and_then(|s| s.parse().ok())
        .and_then(Encoding::from_id)
    else {
        return false;
    };
    if button == 0 {
        if let Some(Screen::Editor(ed)) = app.screens.last_mut() {
            if let Err(err) = ed.reload_encoding(page) {
                warn(app, "Code page", &err);
            }
        }
    }
    true
}
