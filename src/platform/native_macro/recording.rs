//! Capture physical keys, then submit Far's MCT_RECORDEDMACRO request.
use super::{area, call, keys, prepare, wide, Value, ID};
use crate::{
    actions,
    keys::{BaseKey, Key},
    widgets::Modal,
    App,
};

#[derive(Debug, Clone)]
pub(crate) struct Recording {
    area: i32,
    special: bool,
    show_settings: bool,
    keys: Vec<String>,
    binding: Option<String>,
    assigning: bool,
}
impl Recording {
    pub(crate) fn skips_plugin_keys(&self) -> bool {
        self.special && !self.assigning
    }
}
pub(crate) fn active(app: &App) -> bool {
    app.macro_recording.as_ref().is_some_and(|r| !r.assigning)
}

pub(crate) fn process(app: &mut App, key: Key) -> bool {
    if key.is_modifier_only() {
        return false;
    }
    let toggle = key.ctrl
        && !key.alt
        && (key.base == BaseKey::Char('.') || key.shift && key.base == BaseKey::Char('>'));
    if app.macro_recording.is_none() {
        if !toggle {
            return super::post(app, key);
        }
        if !app.native_plugins.iter().any(|p| p.guid == ID) {
            return false;
        }
        app.macro_recording = Some(Recording {
            area: area(app),
            special: key.shift,
            show_settings: false,
            keys: Vec::new(),
            binding: None,
            assigning: false,
        });
        return true;
    }
    let recording = app.macro_recording.as_mut().unwrap();
    if recording.assigning {
        if matches!(app.modal.last(),Some(Modal::Ask(m)) if m.id=="macro.assign")
            && key != Key::plain(BaseKey::Enter)
            && key != Key::plain(BaseKey::Esc)
            && key != Key::plain(BaseKey::Tab)
            && key != Key::plain(BaseKey::BackTab)
        {
            if let Some((name, _)) = keys::encode(key) {
                recording.binding = Some(name.clone());
                if let Some(Modal::Ask(m)) = app.modal.last_mut() {
                    m.lines = vec![format!("Macro key: {name}")];
                }
            }
            return true;
        }
        return false;
    }
    if toggle {
        recording.assigning = true;
        recording.show_settings = key.shift;
        actions::ask(
            app,
            "macro.assign",
            "Assign macro key",
            vec!["Press the key to assign, then press Enter.".into()],
            &["&Assign", "&Cancel"],
            false,
        );
        return true;
    }
    if let Some((name, _)) = keys::encode(key) {
        recording.keys.push(name);
    }
    false
}

pub(crate) fn accept(app: &mut App, id: &str, button: usize) {
    let Some(recording) = app.macro_recording.take() else {
        return;
    };
    let Some(binding) = &recording.binding else {
        return;
    };
    if button != 0 {
        return;
    }
    let Some(plugin) = prepare(app) else {
        return;
    };
    let name = wide(binding);
    let where_ = Value::number(recording.area);
    if id == "macro.assign" {
        let existing = call(
            plugin,
            4,
            &[where_, Value::text(&name), Value::boolean(true)],
        );
        if existing.is_some_and(|r| r.count >= 5) {
            let verb = if recording.keys.is_empty() {
                "Delete"
            } else {
                "Replace"
            };
            let msg = format!("{verb} the macro bound to {binding}?");
            app.macro_recording = Some(recording);
            actions::ask(
                app,
                "macro.replace",
                "Assign macro key",
                vec![msg],
                &["&Yes", "&No"],
                true,
            );
            return;
        }
    }
    let code = if recording.keys.is_empty() {
        String::new()
    } else {
        format!(
            "Keys(\"{}\")",
            recording
                .keys
                .join(" ")
                .replace('\\', "\\\\")
                .replace('"', "\\\"")
        )
    };
    if recording.show_settings && !code.is_empty() {
        let dialog = settings(binding, &code, app.config.dialog.edit_history);
        app.macro_recording = Some(recording);
        app.modal.push(Modal::Dialog(dialog));
    } else {
        store(app, &recording, &code, "", 0);
    }
}

fn store(app: &App, recording: &Recording, code: &str, description: &str, flags: u32) {
    let Some(plugin) = prepare(app) else {
        return;
    };
    let Some(binding) = recording.binding.as_deref() else {
        return;
    };
    let flags = flags | if recording.special { 2 } else { 0 };
    call(
        plugin,
        5,
        &[
            Value::number(recording.area),
            Value::text(&wide(binding)),
            Value::text(&wide(code)),
            Value::number(flags),
            Value::text(&wide(description)),
        ],
    );
    if app.config.auto_save {
        call(plugin, 3, &[]);
    }
}

// Positive and negative flags for each three-state control in macro.cpp.
const PANEL_FLAGS: [[(u32, u32); 3]; 2] = [
    [(0x1000, 0x4000), (0x40000, 0x10000), (0x100, 0x400)],
    [(0x2000, 0x8000), (0x80000, 0x20000), (0x200, 0x800)],
];

fn panel_settings(b: &mut crate::dialog::DialogBuilder, label: &str) {
    use crate::lang::msg;
    let enabled = b.checkbox(&msg(label), false);
    for text in [
        "MMacroSettingsPluginPanel",
        "MMacroSettingsFolders",
        "MMacroSettingsSelectionPresent",
    ] {
        let row = b.three_state_checkbox(&msg(text), None);
        b.indent(row, 2);
        b.link_disable(enabled, row);
    }
}

fn settings(key: &str, code: &str, history: bool) -> crate::dialog::Dialog {
    use crate::{
        dialog::{Control, DialogBuilder},
        lang::msg,
    };
    let mut b = DialogBuilder::new(
        "macro.settings",
        &msg("MMacroSettingsTitle").replace("{0}", key),
        73,
    );
    let seq = b.history_edit(
        &msg("MMacroSettingsSequence"),
        code,
        "MacroSequence",
        history,
    );
    b.history_edit(
        &msg("MMacroSettingsDescription"),
        "",
        "MacroDescription",
        history,
    );
    b.separator();
    b.checkbox(&msg("MMacroSettingsEnableOutput"), false);
    b.checkbox(&msg("MMacroSettingsRunAfterStart"), false);
    b.separator();
    b.columns(
        |b| panel_settings(b, "MMacroSettingsActivePanel"),
        |b| panel_settings(b, "MMacroSettingsPassivePanel"),
    );
    b.separator();
    b.three_state_checkbox(&msg("MMacroSettingsCommandLine"), None);
    b.three_state_checkbox(&msg("MMacroSettingsSelectionBlockPresent"), None);
    b.separator();
    b.ok_cancel();
    b.on_close(move |dialog, target| {
        if target.is_none() {
            return Ok(());
        }
        let code = dialog
            .items()
            .find_map(|(id, item)| match &item.control {
                Control::Edit(edit) if id == seq => Some(edit.text.as_str()),
                _ => None,
            })
            .unwrap_or_default();
        let plugin = super::CONTEXT.with_borrow(|c| {
            c.plugins
                .iter()
                .filter_map(|p| p.upgrade())
                .find(|p| p.guid == ID)
        });
        if !code.is_empty()
            && plugin.is_some_and(|p| {
                call(
                    &p,
                    0,
                    &[
                        Value::text(&wide("lua")),
                        Value::text(&wide(code)),
                        Value::boolean(true),
                        Value::boolean(true),
                    ],
                )
                .is_some_and(|r| r.kind == 0)
            })
        {
            Ok(())
        } else {
            Err("Invalid Lua macro sequence".into())
        }
    });
    b.build()
}

pub(crate) fn settings_done(app: &mut App, r: crate::dialog::DialogResult) {
    let Some(recording) = app.macro_recording.take() else {
        return;
    };
    let [code, description] = r.texts.as_slice() else {
        return;
    };
    let [output, start, active, passive] = r.checks.as_slice() else {
        return;
    };
    if r.three_state_checks.len() != 8 {
        return;
    }
    let selected = |i: usize, (yes, no)| match r.three_state_checks[i] {
        Some(true) => yes,
        Some(false) => no,
        None => 0,
    };
    let mut flags = u32::from(*output) | (u32::from(*start) << 3);
    for (panel, enable) in [*active, *passive].into_iter().enumerate() {
        if enable {
            for (i, pair) in PANEL_FLAGS[panel].iter().enumerate() {
                flags |= selected(3 * panel + i, *pair);
            }
        }
    }
    flags |= selected(6, (0x10, 0x20)) | selected(7, (0x40, 0x80));
    store(app, &recording, code, description, flags);
    if app.config.dialog.edit_history && app.history_allowed(crate::state::HistoryKind::Dialog) {
        if let Some(db) = app
            .config
            .live_history_db
            .as_ref()
            .and_then(|p| crate::configdb::ConfigDb::open_at(p).ok())
        {
            for (key, value) in [("MacroSequence", code), ("MacroDescription", description)] {
                if !value.is_empty() {
                    let _ = db.save_dialog_history(key, value);
                }
            }
        }
    }
}
