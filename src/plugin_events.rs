//! Deliver the lifetime and focus transitions produced by one UI operation.
//! Positions in the screen stack can change when an earlier window closes.
use crate::{
    platform::native_events::DialogMessage,
    state::Screen,
    widgets::{Done, Modal, WidgetOut},
    App,
};

#[derive(Clone)]
struct Window {
    editor: bool,
    id: isize,
    path: std::path::PathBuf,
}

impl PartialEq for Window {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Window {
    fn from_screen(screen: &Screen) -> Option<Self> {
        match screen {
            Screen::Editor(e) => Some(Self {
                editor: true,
                id: e.native_id,
                path: e.path.clone(),
            }),
            Screen::Viewer(v) => Some(Self {
                editor: false,
                id: v.native_id,
                path: v.path.clone(),
            }),
            _ => None,
        }
    }
    fn notify(&self, app: &App, event: isize) {
        for plugin in &app.native_plugins {
            plugin.screen_event(self.editor, self.id, &self.path, event);
        }
    }
}

#[derive(Default)]
pub(crate) struct Windows {
    open: Vec<Window>,
    focus: Option<Window>,
    dialogs: Vec<(isize, isize)>,
}

impl Windows {
    pub(crate) fn capture(app: &App) -> Self {
        if app.native_plugins.is_empty() || app.quit {
            return Self::default();
        }
        Self {
            open: app.screens.iter().filter_map(Window::from_screen).collect(),
            focus: if app.modal.is_empty() {
                app.screens.last().and_then(Window::from_screen)
            } else {
                None
            },
            dialogs: app
                .modal
                .iter()
                .filter_map(|m| match m {
                    Modal::Dialog(d) => Some((d.native_id, d.focus().map_or(-1, |i| i.0 as isize))),
                    _ => None,
                })
                .collect(),
        }
    }

    pub(crate) fn notify_changes(self, app: &App) {
        let after = Self::capture(app);
        if self.focus != after.focus {
            if let Some(w) = &self.focus {
                w.notify(app, 7);
            }
        }
        for w in self.open.iter().filter(|w| !after.open.contains(w)) {
            w.notify(app, if w.editor { 3 } else { 1 });
        }
        crate::platform::native_screen_info::ScreenControls::install(app);
        for w in after.open.iter().filter(|w| !self.open.contains(w)) {
            w.notify(app, 0);
        }
        if self.focus != after.focus {
            if let Some(w) = after.focus {
                w.notify(app, 6);
            }
        }
        for (id, focus) in after.dialogs {
            if !self.dialogs.iter().any(|d| d.0 == id) {
                dispatch_dialog(app, id, 4108, focus, 0);
            }
        }
    }
}

fn dispatch_dialog(
    app: &App,
    id: isize,
    message: isize,
    param: isize,
    default_result: isize,
) -> isize {
    let mut data = DialogMessage::new(id, message, param, 0);
    let handled = |phase, message: &mut DialogMessage| {
        app.native_plugins
            .iter()
            .any(|plugin| plugin.dialog_event(phase, message))
    };
    if handled(0, &mut data) {
        return data.result;
    }
    if !handled(1, &mut data) {
        data.result = default_result;
    }
    let normal_result = data.result;
    if handled(2, &mut data) {
        data.result
    } else {
        normal_result
    }
}

pub(crate) fn veto_dialog_close(app: &App, out: &WidgetOut) -> bool {
    let Some(Modal::Dialog(d)) = app.modal.last() else {
        return false;
    };
    let item = match out {
        WidgetOut::Cancel => -1,
        WidgetOut::Done(Done::Dialog(r)) => r.control.0 as isize,
        _ => return false,
    };
    dispatch_dialog(app, d.native_id, 4117, item, 1) == 0
}
