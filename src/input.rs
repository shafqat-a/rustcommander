//! Key and mouse dispatch for the panels, the open screen, and the modal on top.

pub(crate) mod file_scroll;
pub use file_scroll::poll as poll_file_scrollbar;

use ratatui::layout::Rect;

use crate::actions;
use crate::config::SortBy;
use crate::draw;
use crate::editor::EditorOut;
use crate::filelist::view_mode;
use crate::helptext::Topic;
use crate::jobs::{self, Job};
use crate::keys::{BaseKey, Input, Key, KeyGroup, Mouse, MouseButton, MouseKind};
use crate::state::{App, PanelView, Screen, SideId};
use crate::viewer::ViewerOut;
use crate::widgets::{Modal, WidgetOut};

pub fn on_input(app: &mut App, input: Input) {
    #[cfg(target_os = "linux")]
    if let Input::Key(key) = &input {
        if crate::platform::native_macro::recording::process(app, *key) {
            return;
        }
    }
    dispatch_input(app, input);
}

pub fn poll_macro(_app: &mut App) -> bool {
    #[cfg(target_os = "linux")]
    if crate::platform::native_macro::open_requested_editor(_app) { return true; }
    #[cfg(target_os = "linux")]
    if let Some(event) = crate::platform::native_macro::next(_app) {
        let flags = crate::platform::native_macro::playback_flags(_app);
        let previous = std::mem::replace(&mut _app.macro_input, flags);
        dispatch_input(_app, event);
        _app.macro_input = previous;
        return true;
    }
    false
}

fn dispatch_input(app: &mut App, input: Input) {
    if crate::grabber::handle(app,&input){return;}
    #[cfg(target_os = "linux")]
    let before = crate::plugin_events::Windows::capture(app);
    #[cfg(target_os = "linux")]
    let previous_controls = crate::platform::native_screen_info::ScreenControls::install(app);
    let editing = matches!(app.screens.last(),Some(Screen::Editor(_)));
    if !matches!(input, Input::Mouse(_)) {
        app.cmdline.reset_mouse();
        app.pressed_message = None;
        app.file_scroll = None;
        app.pressed_keybar = None;
        app.file_mouse_mark = None;
        app.left.tree.clear_click();
        app.right.tree.clear_click();
        if let Some(Modal::Folder(picker)) = app.modal.last_mut() {
            picker.tree.clear_click();
        }
    }
    match input {
        Input::RightCtrlDigit(slot) => {
            if slot<10 {
                if app.screens.last().is_none() && app.modal.is_empty() && app.active_side().visible {
                    if let Some(Some(dir))=app.config.shortcuts.get(usize::from(slot)).cloned(){app.enter_dir(dir);}
                }else{
                    on_key(app,Key{base:BaseKey::Char(char::from(b'0'+slot)),ctrl:true,alt:false,shift:false});
                }
            }
        }
        Input::FocusChanged => {
            app.group = KeyGroup::Main;
            app.left.files.end_shift_selection();
            app.right.files.end_shift_selection();
        }
        Input::Resize(w, h) => {
            app.cols = w;
            app.rows = h;
            if app.config.width_decrement.is_some() {
                app.config.width_decrement = Some(app.width_decrement(w));
            }
            for height in &mut app.config.height_decrements {
                *height = (*height).min(h.saturating_sub(8));
            }
            let rows = draw::layout(app, Rect::new(0, 0, w, h)).cmd.y.saturating_sub(3).max(1);
            for screen in app.screens.iter_mut() {
                if let Screen::Find(find) = screen { find.ensure_visible(usize::from(rows)); }
            }
            ensure_panel_cursors_visible(app);
            for modal in &mut app.modal {
                match modal {
                    Modal::Folder(picker) => picker.tree.ensure(picker.height(h)),
                    Modal::Dialog(dialog) => dialog.resize(Rect::new(0, 0, w, h)),
                    _ => {}
                }
            }
        }
        Input::Paste(text) => paste(app, &text),
        Input::Mouse(mouse) => {
            if app.config.use_mouse {
                on_mouse(app, mouse);
            }
        }
        Input::Key(key) => on_key(app, key),
    }
    crate::tree::sync_panels(app);
    if editing && app.screens.last().is_none() { crate::auxpanel::invalidate(app); }
    crate::auxpanel::refresh(app);
    #[cfg(target_os = "linux")]
    {
        crate::helptext::expand_macros(app);
        before.notify_changes(app);
        previous_controls.restore();
    }
}

fn pop_cancelled_modal(app: &mut App) {
    let source_prompt = match app.modal.pop() {
        #[cfg(target_os="linux")]
        Some(Modal::List(menu)) if menu.id=="plugins.analyse" => {app.archive_probes=None; false}
        Some(Modal::Dialog(d)) => {
            #[cfg(target_os="linux")]
            if d.id == "macro.settings" {
                app.macro_recording = None;
            }
            if d.id == "describe" { app.pending_description = None; }
            if let Some(Modal::List(menu)) = app.modal.last_mut() {
                match (d.id.as_str(), menu.id.as_str()) {
                    ("opt.modes.edit", "opt.modes") => menu.modes_insert = false,
                    ("opt.highlight.edit", "opt.highlight") => menu.highlight_insert = false,
                    _ => {}
                }
            }
            matches!(d.id.as_str(), "copy" | "move")
        }
        #[cfg(target_os="linux")]
        Some(Modal::Ask(m)) if matches!(m.id.as_str(),"macro.assign"|"macro.replace") => {
            app.macro_recording=None; false
        }
        Some(Modal::Ask(ask)) if ask.id == "delete.job" => {
            if let Some(Job::Delete(d)) = app.job.as_mut() { d.respond(usize::MAX); }
            false
        }
        Some(Modal::Ask(ask)) => matches!(ask.id.as_str(), "delete" | "wipe" | "tree.delete.permanent"),
        _ => false,
    };
    if source_prompt {
        app.pending_delete = None;
        app.pending_tree_target = None;
        app.current_transfer = None;
    }
}

fn on_key(app: &mut App, key: Key) {
    if key.base == BaseKey::ModifierReleasedShift {
        app.left.files.end_shift_selection();
        app.right.files.end_shift_selection();
    }
    let mut ctrl = key.ctrl;
    let mut alt = key.alt;
    let mut shift = key.shift;
    match key.base {
        BaseKey::ModifierCtrl => ctrl = true,
        BaseKey::ModifierAlt => alt = true,
        BaseKey::ModifierShift => shift = true,
        BaseKey::ModifierReleasedCtrl => ctrl = false,
        BaseKey::ModifierReleasedAlt => alt = false,
        BaseKey::ModifierReleasedShift => shift = false,
        _ => {}
    }
    app.group = KeyGroup::from_mods(ctrl, alt, shift);
    if key.is_modifier_only() {
        return;
    }

    if key.alt && !key.ctrl && !key.shift && key.base==BaseKey::F(9) {
        actions::run_menu(app,"video");return;
    }

    #[cfg(target_os = "linux")]
    if crate::actions::hotplug_key(app,key){return;}
    #[cfg(target_os = "linux")]
    if crate::plugin_menu::shortcut(app,key) { return; }
    if matches!(app.modal.last(), Some(Modal::Help(_))) {
        help_key(app, key);
        return;
    }

    if key==Key::plain(BaseKey::F(1)) {
        if let Some(help)=app.modal.last().and_then(|m|crate::helptext::modal_topic(m,&app.config.language.help)){
            app.modal.push(Modal::Help(help));return;
        }
    }
    if let Some(Modal::Menu(menu)) = app.modal.last() {
        if key == Key::plain(BaseKey::F(1)) {
            let topic = if !menu.submenu_open { Topic::Menus } else {
                match menu.current {
                    1 => Topic::FilesMenu,
                    2 => Topic::CommandsMenu,
                    3 => Topic::OptionsMenu,
                    _ => Topic::LeftRightMenu,
                }
            };
            app.modal.push(Modal::Help(crate::helptext::Help::localized(topic,&app.config.language.help)));
            return;
        }
        if key.base == BaseKey::F(9) && key.alt && !key.ctrl && !key.shift {
            actions::run_menu(app, "video");
            return;
        }
    }

    #[cfg(target_os = "linux")]
    if app.modal.is_empty() && matches!(app.screens.last(), Some(Screen::Editor(_)))
        && app.plugin_keys_allowed() && app.native_plugins.iter().any(|p| p.editor_input(key)) {
        return;
    }

    if crate::command_history::handle_key(app, key) { return; }
    if key.ctrl && !key.alt && matches!(key.base, BaseKey::Char('c') | BaseKey::Char('C'))
        && (app.job.is_some() || !matches!(app.screens.last(),Some(Screen::Editor(_)))) {
        if app.job.is_some() {
            cancel_job(app);
        }
        return;
    }

    if crate::tree::modal_key(app, key) {
        return;
    }

    if let Some(modal) = app.modal.last_mut() {
        let out = match modal {
            Modal::Dialog(dialog) => dialog.on_key_in_area(key, Rect::new(0, 0, app.cols, app.rows), &app.config.cmdline.word_dividers),
            Modal::Menu(menu) => menu.on_key_in_area(key, Rect::new(0, 0, app.cols, app.rows)),
            Modal::List(menu) => menu.on_key_with_rows(key, menu.viewport_rows(app.rows)),
            _ => modal.on_key(key),
        };
        #[cfg(target_os = "linux")]
        if crate::plugin_events::veto_dialog_close(app, &out) { return; }
        #[cfg(target_os = "linux")]
        if crate::file_attributes::finish(app, &out) { return; }
        match out {
            WidgetOut::Rejected { title, message } => actions::warn(app, &title, &message),
            WidgetOut::Stay => {}
            WidgetOut::Command(crate::dialog::DialogCommand::HighlightColors) => crate::dialog::highlight::components(app),
            WidgetOut::Command(crate::dialog::DialogCommand::HighlightColor(i)) => crate::dialog::highlight::open(app, i),
            WidgetOut::Command(crate::dialog::DialogCommand::EditHistory(key)) => crate::dialog::history::open(app, key),
            WidgetOut::Command(crate::dialog::DialogCommand::EditCopyFilters) => {
                crate::filtermenu::open_area(app, crate::filefilterparams::FilterArea::Copy);
            }
            WidgetOut::Command(crate::dialog::DialogCommand::ChooseFolder) => {
                crate::tree::open_picker(app, crate::tree::PickerRoot::Active);
            }
            WidgetOut::Cancel => {
                if matches!(app.modal.last(), Some(Modal::Ask(ask)) if ask.id == "link.error") {
                    app.pending_links = None;
                }
                if matches!(app.modal.last(), Some(Modal::Ask(ask)) if ask.id == "mkdir.error") {
                    app.modal.pop();
                    crate::mkdir::resume(app, 3);
                    return;
                }
                if matches!(app.modal.last(), Some(Modal::Ask(ask)) if ask.id == "describe.readonly")
                    || matches!(app.modal.last(), Some(Modal::Dialog(form)) if form.id == "describe")
                {
                    app.pending_description = None;
                }
                if matches!(app.modal.last(), Some(Modal::Ask(ask)) if ask.id == "job.diz.readonly") {
                    app.pending_job_descriptions = None;
                }
                let overwrite =
                    matches!(app.modal.last(), Some(Modal::Ask(ask)) if ask.id == "overwrite");
                pop_cancelled_modal(app);
                if overwrite {
                    if let Some(Job::Transfer(t)) = app.job.as_mut() {
                        jobs::resolve_conflict(t, jobs::OverwriteChoice::Cancel);
                    }
                }
            }
            WidgetOut::Done(done) => {
                if let Some(error) = crate::filtermenu::validation_error(&app.config.mask_groups, &done) {
                    actions::warn(app,"File filters",&error);
                    return;
                }
                if let crate::widgets::Done::Pick { menu, item } = &done {
                    if menu == "usermenu" && item.parse().ok().is_some_and(|i| crate::user_menu::choose(app, i)) { return; }
                }
                // Mask-group, panel-mode, and highlight keys keep the menu.
                if matches!(
                    done,
                    crate::widgets::Done::Mask { .. }
                        | crate::widgets::Done::Mode { .. }
                        | crate::widgets::Done::Highlight { .. }
                        | crate::widgets::Done::UserMenuDelete
                        | crate::widgets::Done::UserMenuEdit(_)
                        | crate::widgets::Done::Filter(_)
                ) {
                    actions::on_done(app, done);
                    return;
                }
                app.modal.pop();
                actions::on_done(app, done);
            }
        }
        return;
    }

    if app.job.is_some() && matches!(key.base, BaseKey::Esc) && !key.ctrl {
        cancel_job(app);
        return;
    }

    if app.screens.last().is_none() {
        panel_key(app, key);
    } else {
        let _ = screen_key(app, key);
    }
}

fn screen_key(app: &mut App, key: Key) -> bool {
    if crate::poscache::bookmark_key(app,key) { return true; }
    // Returns false when the key should fall through. Most keys are consumed.
    if key.base == BaseKey::F(10) && key.ctrl && !key.shift && !key.alt {
        let path = match app.screens.last() {
            Some(Screen::Editor(ed)) if !ed.temporary_source => Some(ed.path.clone()),
            Some(Screen::Viewer(viewer)) if !viewer.temporary_source => Some(viewer.path.clone()),
            Some(Screen::Editor(_) | Screen::Viewer(_)) => return true,
            _ => None,
        };
        if let Some(path) = path {
            app.go_to_file(&path);
            return true;
        }
    }
    match key.base {
        BaseKey::F(12) if !key.ctrl && !key.alt && !key.shift => {
            app.modal.push(Modal::List(crate::menus::screen_menu(app)));
            return true;
        }
        BaseKey::F(1) if !key.ctrl && !key.alt && !key.shift => {
            if matches!(app.screens.last(), Some(Screen::Help(_))) {return help_key(app,key)}
            let topic = crate::state::screen_topic(app.screens.last());
            actions::help(app, topic);
            return true;
        }
        _ => {}
    }
    match app.screens.last() {
        Some(Screen::Viewer(_)) => viewer_key(app, key),
        Some(Screen::Editor(_)) => editor_key(app, key),
        Some(Screen::Help(_)) => help_key(app, key),
        Some(Screen::Find(_)) => find_key(app, key),
        None => false,
    }
}

fn viewer_key(app: &mut App, key: Key) -> bool {
    if let Some(Screen::Viewer(v))=app.screens.last_mut() {v.set_width(usize::from(app.cols.saturating_sub(2)));}
    let rows = crate::draw::layout(app,ratatui::layout::Rect::new(0,0,app.cols,app.rows)).cmd.y.saturating_sub(3) as usize;
    match (key.ctrl, key.alt, key.shift, key.base) {
        (false, false, false, BaseKey::F(7)) => actions::search_dialog(app),
        (false,false,true,BaseKey::F(4))=>actions::viewer_menu(app,false),
        (false,false,true,BaseKey::F(8))=>actions::viewer_menu(app,true),
        (false, false, true, BaseKey::F(7)) | (false,false,false,BaseKey::Char(' ')) | (false,true,false,BaseKey::F(7)) => {
            if let Some(Screen::Viewer(v))=app.screens.last_mut(){v.search_direction(key.alt);}
        }
        (false, true, false, BaseKey::F(8)) => actions::goto_dialog(app),
        (false, false, false, BaseKey::Char('+')) => switch_view_file(app, true),
        (false, false, false, BaseKey::Char('-')) => switch_view_file(app, false),
        _ => {
            let out = match app.screens.last_mut() {
                Some(Screen::Viewer(v)) => v.on_key(key, rows),
                _ => return true,
            };
            match out {
                ViewerOut::Stay => {}
                ViewerOut::Close => {
                    crate::poscache::save_current(app);
                    app.screens.pop();
                }
                ViewerOut::Edit => actions::switch_to_editor(app),
                ViewerOut::Help => actions::help(app, Topic::Viewer),
                ViewerOut::Message(text) => app.modal.push(message("Viewer", text)),
            }
        }
    }
    true
}

fn editor_key(app: &mut App, key: Key) -> bool {
    let rows = app.rows.saturating_sub(3) as usize;
    match (key.ctrl, key.alt, key.shift, key.base) {
        (false, false, false, BaseKey::F(7)) => actions::search_dialog(app),
        (false, false, true, BaseKey::F(7)) | (false, true, false, BaseKey::F(7)) => {
            if let Some(Screen::Editor(e)) = app.screens.last_mut() {
                if !e.find_direction(key.alt, true) { actions::warn(app, "Search", "Text not found"); }
            }
        }
        (true, false, false, BaseKey::F(7)) => actions::replace_dialog(app),
        (false, false, shift, BaseKey::F(8)) => crate::editor::file_dialogs::encoding(app, shift),
        (false, false, true, BaseKey::F(2)) => actions::save_as_dialog(app),
        (false,false,false,BaseKey::F(2)) if actions::confirm_editor_change(app,"save") => {},
        _ => {
            let out = match app.screens.last_mut() {
                Some(Screen::Editor(e)) => e.on_key(key, rows),
                _ => return true,
            };
            match out {
                EditorOut::Stay | EditorOut::Saved => {}
                EditorOut::Close => {
                    crate::poscache::save_current(app);
                    app.screens.pop();
                    app.refresh_both();
                }
                EditorOut::View => actions::request_editor_view(app),
                EditorOut::Help => actions::help(app, Topic::Editor),
                EditorOut::AskSave => {
                    app.modal.push(Modal::Ask(crate::widgets::Message {
                        id: "editor.save".into(),
                        title: "Save".into(),
                        lines: vec!["Save changes?".into()],
                        buttons: vec!["&Save".into(), "&Don't save".into(), "&Cancel".into()],
                        button: 0,
                        warn: true,
                    }));
                }
                EditorOut::Message(text) => app.modal.push(message("Editor", text)),
            }
        }
    }
    if let Some(Screen::Editor(ed)) = app.screens.last_mut() {
        ed.ensure_visible(rows.saturating_sub(2).max(1));
        ed.fit_horizontal(usize::from(app.cols.saturating_sub(8)));
    }
    true
}

fn help_scroll(app: &mut App, f: impl FnOnce(&mut crate::helptext::Help)) {
    if let Some(Modal::Help(help)) = app.modal.last_mut() {
        f(help);
    } else if let Some(Screen::Help(help)) = app.screens.last_mut() {
        f(help);
    }
}

fn help_link(app: &mut App, click: Option<(usize, usize, usize)>) {
    let mut target = None;
    help_scroll(app, |help| {
        target = match click {
            Some((row, column, width)) => help.click(row, column, width),
            None => help.follow(),
        };
    });
    if let Some(url) = target {
        match app.config.help_url_rule {
            0 => {}
            1 => actions::open_help_url(app, &url),
            _ => actions::ask(
                app,
                &format!("help.url:{url}"),
                "Open help link",
                vec![url],
                &["&Open", "&Cancel"],
                false,
            ),
        }
    }
}

fn help_key(app: &mut App, key: Key) -> bool {
    if key == Key::plain(BaseKey::F(5)) {
        app.config.fullscreen_help = !app.config.fullscreen_help;
    }
    let rect = draw::help_rect(app, Rect::new(0, 0, app.cols, app.rows));
    let rows = rect.height.saturating_sub(4) as usize;
    let width = rect.width.saturating_sub(4) as usize;
    match key.base {
        BaseKey::Esc | BaseKey::F(3) | BaseKey::F(10) if !key.ctrl => {
            if matches!(app.modal.last(), Some(Modal::Help(_))) {
                app.modal.pop();
                if let Some(Modal::Folder(picker)) = app.modal.last_mut() {
                    picker.tree.ensure(picker.height(app.rows));
                }
            } else {
                app.screens.pop();
            }
        }
        BaseKey::Tab | BaseKey::BackTab | BaseKey::Left | BaseKey::Right => {
            let back = key.shift || matches!(key.base, BaseKey::BackTab | BaseKey::Left);
            help_scroll(app, |h| h.next(back, width, rows));
        }
        BaseKey::F(5) => help_scroll(app, |h| {
            h.scroll = h.scroll.min(h.rows(width).len().saturating_sub(rows))
        }),
        BaseKey::F(1) if key == Key::plain(BaseKey::F(1)) => help_scroll(app, |h| h.help_on_help()),
        BaseKey::Enter => help_link(app, None),
        BaseKey::Backspace => help_scroll(app, |h| h.back()),
        BaseKey::F(1) if key.alt => help_scroll(app, |h| h.back()),
        BaseKey::F(1) if key.shift => help_scroll(app, |h| h.contents()),
        #[cfg(target_os = "linux")]
        BaseKey::F(2) if key.shift && !key.alt && !key.ctrl => {
            let modules = app.native_plugins.clone();
            let language = app.config.language.help.clone();
            help_scroll(app, |h| h.plugin_index(&modules, &language));
        }
        BaseKey::F(7) => {
            let mut query = String::new();
            help_scroll(app, |h| query.clone_from(&h.query));
            actions::help_search(app, &query);
        }
        BaseKey::Home
        | BaseKey::End
        | BaseKey::PageDown
        | BaseKey::PageUp
        | BaseKey::Up
        | BaseKey::Down => help_scroll(app, |h| {
            let max = h.rows(width).len().saturating_sub(rows.max(1));
            h.scroll = match key.base {
                BaseKey::Home => 0,
                BaseKey::End => max,
                BaseKey::Up => h.scroll.saturating_sub(1),
                BaseKey::Down => (h.scroll + 1).min(max),
                BaseKey::PageUp => h.scroll.saturating_sub(rows.max(1)),
                _ => (h.scroll + rows.max(1)).min(max),
            };
        }),
        _ => {}
    }
    true
}

fn find_key(app: &mut App, key: Key) -> bool {
    let area = Rect::new(0, 0, app.cols, app.rows);
    let rows = draw::layout(app, area).cmd.y.saturating_sub(3).max(1) as usize;
    match (key.ctrl, key.alt, key.shift, key.base) {
        (false, false, false, BaseKey::Esc | BaseKey::F(10)) => {
            if matches!(app.screens.last(), Some(Screen::Find(s)) if s.scanning) {
                app.job = None;
            }
            app.screens.pop();
        }
        (false, false, false, base @ (BaseKey::Home | BaseKey::End | BaseKey::Up | BaseKey::Down | BaseKey::PageUp | BaseKey::PageDown)) => {
            if let Some(Screen::Find(find)) = app.screens.last_mut() {
                match base {
                    BaseKey::Home => find.cursor = 0,
                    BaseKey::End => find.cursor = find.hits.len().saturating_sub(1),
                    BaseKey::Up => find.move_by(-1),
                    BaseKey::Down => find.move_by(1),
                    BaseKey::PageUp => find.move_by(-(rows as isize)),
                    BaseKey::PageDown => find.move_by(rows as isize),
                    _ => unreachable!(),
                }
                find.ensure_visible(rows);
            }
        }
        (_, _, _, BaseKey::F(3)) => {
            let hit = match app.screens.last() {
                Some(Screen::Find(find)) => find
                    .hits
                    .get(find.cursor)
                    .cloned(),
                _ => None,
            };
            if let Some(hit) = hit.filter(|h|!h.is_dir) {
                #[cfg(target_os="linux")]
                if crate::findfile::archive::view(app,&hit){return true;}
                if let Ok(v) = actions::configured_viewer(app, &hit.path) {
                    app.screens.push(Screen::Viewer(v));
                }
            }
        }
        (_, _, _, BaseKey::Enter) => {
            let hit = match app.screens.last() {
                Some(Screen::Find(find)) => find.hits.get(find.cursor).cloned(),
                _ => None,
            };
            if let Some(hit) = hit {
                #[cfg(target_os="linux")]
                if crate::findfile::archive::locate(app,&hit){ensure_active_file_visible(app);return true;}
                if !crate::platform::fs::exists(&hit.path) { return true; }
                if app.active_side().view != PanelView::Files && app.side(app.active.other()).view == PanelView::Files {
                    app.active = app.active.other();
                }
                app.active_side_mut().restore_files();
                app.active_side_mut().visible = true;
                if !matches!(&app.active_side().files.place, crate::filelist::Place::Dir(p) if *p == hit.dir) {
                    app.enter_dir(hit.dir);
                }
                app.active_side_mut().files.position_on(&hit.name);
                ensure_active_file_visible(app);
                if matches!(app.screens.last(), Some(Screen::Find(s)) if s.scanning) {
                    app.job = None;
                }
                app.screens.pop();
            }
        }
        _ => {}
    }
    true
}

fn switch_view_file(app: &mut App, next: bool) {
    let Some(path) = actions::adjacent_file(app, next) else {
        return;
    };
    match actions::configured_viewer(app,&path) {
        Ok(mut viewer) => {
            crate::poscache::save_current(app);
            if let Some(Screen::Viewer(previous))=app.screens.last_mut() {
                viewer.names=std::mem::take(&mut previous.names);
                *previous=viewer;
            }
            app.remember_view(&path);
            if let Some(name)=path.file_name(){app.active_side_mut().files.position_on(&name.to_string_lossy());}
        }
        Err(error)=>actions::warn(app,"Viewer",&error),
    }
}

fn panel_key(app: &mut App, key: Key) {
    if app.active_side().view == PanelView::Files && app.active_side().visible {
        if let crate::filelist::Place::Provider(provider) = app.active_side().files.place.clone() {
            if app.plugin_keys_allowed() && provider.process_key(app,key) { return; }
        }
    }
    if !matches!(key.base, BaseKey::Char(' ') if key.ctrl)
        && !(key.base == BaseKey::Tab && !app.left.visible && !app.right.visible)
    {
        app.complete.clear();
    }
    let history_end = key.ctrl && !key.shift && !key.alt && key.base == BaseKey::End;
    if !history_end {
        app.cmdline.end_completion();
    }
    if key.ctrl && key.shift && !key.alt && matches!(key.base, BaseKey::Char('s' | 'S'))
        && app.active_side().visible
        && [&app.left, &app.right].iter().any(|side| side.visible
            && matches!(side.view, PanelView::Files | PanelView::Info | PanelView::Quick))
    {
        app.config.panel.show_bytes = !app.config.panel.show_bytes;
        return;
    }
    if !app.fast.is_empty() && crate::fastfind::key(app, key) { return; }
    if crate::auxpanel::handle_key(app,key) {return;}
    let page = panel_page(app);
    if !key.shift { app.active_side_mut().files.end_shift_selection(); }
    if command_edit_key(app, key) {
        return;
    }
    if crate::tree::panel_key(app, key, page) {
        return;
    }
    match (key.ctrl, key.alt, key.shift, key.base) {
        (false, false, false, BaseKey::F(1)) => actions::help(app, Topic::Main),
        (false, false, false, BaseKey::F(2)) => actions::user_menu(app),
        (false, alt, false, BaseKey::F(3)) => actions::panel_document(app, false, alt),
        (false, alt, false, BaseKey::F(4)) => actions::panel_document(app, true, alt),
        (true, false, true, BaseKey::F(3)) => actions::view(app),
        (true, false, true, BaseKey::F(4)) => actions::edit(app, false),
        (false, false, true, BaseKey::F(4)) => actions::edit(app, true),
        (false, false, true, BaseKey::F(5)) => actions::transfer_current(app, false),
        (false, false, true, BaseKey::F(6)) => actions::transfer_current(app, true),
        (false, false, false, BaseKey::F(5)) => actions::run_menu(app, "copy"),
        (false, false, false, BaseKey::F(6)) => actions::run_menu(app, "move"),
        (false, true, false, BaseKey::F(6)) => actions::run_menu(app, "link"),
        (false, false, false, BaseKey::F(7)) => actions::run_menu(app, "mkdir"),
        (false, true, false, BaseKey::F(7)) => actions::run_menu(app, "find"),
        (false, false, false, BaseKey::F(8)) | (false, false, true, BaseKey::F(8)) => {
            actions::run_menu(app, "delete")
        }
        (false, false, true, BaseKey::Delete) if app.active_side().view == PanelView::Tree => {
            actions::run_menu(app, "tree.delete.permanent")
        }
        (false, true, false, BaseKey::Delete) => actions::run_menu(app, "wipe"),
        (false, false, false, BaseKey::F(9)) => actions::menu_bar(app),
        (false, false, true, BaseKey::F(9)) => actions::run_menu(app, "save"),
        (false, false, false, BaseKey::F(10)) => actions::quit_ask(app),
        (false, false, true, BaseKey::F(10)) => actions::last_menu_bar(app),
        (false, false, false, BaseKey::F(11)) => actions::run_menu(app, "plugins"),
        (false, false, false, BaseKey::F(12)) => actions::run_menu(app, "screens"),
        (false, true, false, BaseKey::F(1)) => app
            .modal
            .push(Modal::List(crate::menus::app_drive_menu(app, SideId::Left))),
        (false, true, false, BaseKey::F(2)) => app
            .modal
            .push(Modal::List(crate::menus::app_drive_menu(app, SideId::Right))),
        (false, true, false, BaseKey::F(8)) => actions::run_menu(app, "history"),
        (false, true, false, BaseKey::F(9)) => actions::run_menu(app, "video"),
        (false, true, false, BaseKey::F(10)) => actions::run_menu(app, "findfolder"),
        (false, true, false, BaseKey::F(11)) => actions::run_menu(app, "viewhs"),
        (false, true, false, BaseKey::F(12)) => actions::run_menu(app, "foldhs"),
        (true, false, false, BaseKey::F(1)) => actions::run_menu(app, "left.toggle"),
        (true, false, false, BaseKey::F(2)) => actions::run_menu(app, "right.toggle"),
        (true, false, false, BaseKey::F(3)) => app.set_sort(SortBy::Name),
        (true, false, false, BaseKey::F(4)) => app.set_sort(SortBy::Ext),
        (true, false, false, BaseKey::F(5)) => app.set_sort(SortBy::Write),
        (true, false, false, BaseKey::F(6)) => app.set_sort(SortBy::Size),
        (true, false, false, BaseKey::F(7)) => app.set_sort(SortBy::Unsorted),
        (true, false, false, BaseKey::F(8)) => app.set_sort(SortBy::Create),
        (true, false, false, BaseKey::F(9)) => app.set_sort(SortBy::Access),
        (true, false, false, BaseKey::F(10)) => app.set_sort(SortBy::Description),
        (true, false, false, BaseKey::F(11)) => app.set_sort(SortBy::Owner),
        (true, false, false, BaseKey::F(12)) => {
            app.modal.push(Modal::List(crate::menus::sort_menu(app)))
        }
        (false, false, true, BaseKey::F(1)) => actions::run_menu(app, "add"),
        (false, false, true, BaseKey::F(2)) => actions::run_menu(app, "extract"),
        (false, false, true, BaseKey::F(3)) => actions::run_menu(app, "arc"),
        (false, false, true, BaseKey::F(11)) => {
            let files = &mut app.active_side_mut().files;
            files.opt.group_sort = !files.opt.group_sort;
            files.rebuild_view();
        }
        (false, false, true, BaseKey::F(12)) => {
            let files = &mut app.active_side_mut().files;
            files.set_selected_first_mode(!files.opt.selected_first);
        }
        (true, false, false, BaseKey::Char('u') | BaseKey::Char('U')) => {
            actions::run_menu(app, "swap")
        }
        (true, false, false, BaseKey::Char('o') | BaseKey::Char('O')) => {
            actions::run_menu(app, "togglepanels")
        }
        (true, false, false, BaseKey::Char('p') | BaseKey::Char('P')) => {
            if app.active_side().visible {
                app.toggle_panel(app.active.other());
            }
        }
        (true, false, false, BaseKey::Char('r') | BaseKey::Char('R')) => {
            app.active_side_mut().files.reload(None)
        }
        (true, false, false, BaseKey::Char('m') | BaseKey::Char('M')) => {
            actions::run_menu(app, "restore")
        }
        (true, false, false, BaseKey::Char('h') | BaseKey::Char('H')) => {
            let files = &mut app.active_side_mut().files;
            files.opt.show_hidden = !files.opt.show_hidden;
            files.reload(None);
        }
        (true, false, false, BaseKey::Char('n') | BaseKey::Char('N')) => {
            let files = &mut app.active_side_mut().files;
            files.opt.short_names = !files.opt.short_names;
        }
        (true, false, false, BaseKey::Char('l') | BaseKey::Char('L')) => actions::toggle_auxiliary(app, PanelView::Info),
        (true, false, false, BaseKey::Char('q') | BaseKey::Char('Q')) => actions::toggle_auxiliary(app, PanelView::Quick),
        (true, false, false, BaseKey::Char('t') | BaseKey::Char('T')) => actions::toggle_auxiliary(app, PanelView::Tree),
        (true, false, false, BaseKey::Char('b') | BaseKey::Char('B')) => {
            app.config.show_keybar = !app.config.show_keybar;
            app.config.interface.key_bar = app.config.show_keybar;
            ensure_panel_cursors_visible(app);
        }
        (true, false, false, BaseKey::Char('a') | BaseKey::Char('A')) => {
            actions::run_menu(app, "attr")
        }
        (true, false, false, BaseKey::Char('g') | BaseKey::Char('G')) => {
            actions::run_menu(app, "apply")
        }
        (true, false, false, BaseKey::Char('z') | BaseKey::Char('Z')) => {
            actions::run_menu(app, "describe")
        }
        (true, false, false, BaseKey::Char('i') | BaseKey::Char('I')) => {
            actions::run_menu(app, "filter")
        }
        (true, false, false, BaseKey::Char('w') | BaseKey::Char('W')) => {
            actions::run_menu(app, "procs")
        }
        (true, false, false, BaseKey::Char('e') | BaseKey::Char('E')) => history_step(app, true),
        (true, false, false, BaseKey::Char('x') | BaseKey::Char('X')) => history_step(app, false),
        (true, false, false, BaseKey::Char('y') | BaseKey::Char('Y')) => app.cmdline.clear(),
        (true, false, false, BaseKey::Char('\\') | BaseKey::Char('|'))
        | (true, false, false, BaseKey::Char('/')) => {
            app.go_root();
        }
        (true, false, false, BaseKey::PageUp) => app.go_parent(),
        (true, false, false, BaseKey::Char(c @ '0'..='9')) => {
            let mode = view_mode(crate::filelist::mode_from_digit(
                c.to_digit(10).unwrap_or(3) as u8,
            ))
            .id;
            app.active_side_mut().files.set_view_mode(mode);
            app.active_side_mut().restore_files();
            ensure_active_file_visible(app);
        }
        (true, false, false, base @ (BaseKey::Left | BaseKey::Right))
            if app.cmdline.is_empty() && (app.left.visible || app.right.visible) => {
            app.resize_width(if base == BaseKey::Left { 1 } else { -1 });
            ensure_panel_cursors_visible(app);
        }
        (true, false, active_only, base @ (BaseKey::Up | BaseKey::Down)) => {
            app.resize_height(base == BaseKey::Up, active_only);
            ensure_panel_cursors_visible(app);
        }
        (true, false, false, BaseKey::KeypadBegin) => {
            app.config.width_decrement = Some(0);
            ensure_panel_cursors_visible(app);
        }
        (true, true, false, BaseKey::KeypadBegin) => {
            app.config.height_decrements = [0; 2];
            ensure_panel_cursors_visible(app);
        }
        (true, false, false, BaseKey::Enter) => insert_name(app, false),
        (true, false, false, BaseKey::Char('f') | BaseKey::Char('F')) => insert_name(app, true),
        (true,false,true,BaseKey::Char(c @ '0'..='9'))=>{
            if let crate::filelist::Place::Dir(dir)=&app.active_side().files.place {
                let dir=dir.clone();
                app.config.shortcuts.resize(10,None);
                app.config.shortcuts[c.to_digit(10).unwrap() as usize]=Some(dir);
            }
        }
        (true, false, false, BaseKey::Char(' ')) => complete(app),
        (false, false, false, BaseKey::Tab) => {
            if !app.left.visible && !app.right.visible && app.config.tab_complete && !app.cmdline.is_empty() {
                complete(app);
            } else {
                app.focus_other_panel();
            }
        }
        (false, false, false, BaseKey::BackTab) => {
            app.focus_other_panel();
        }
        (false, false, false, BaseKey::Esc) => {
            if !app.fast.is_empty() {
                app.fast.clear();
            } else if !app.cmdline.is_empty() {
                app.cmdline.clear();
            } else if app.screens.last().is_none() && app.active_side().view != PanelView::Files {
                app.active_side_mut().restore_files();
            }
        }
        (true, false, false, BaseKey::PageDown) => actions::alternate_open(app),
        (false, false, false, BaseKey::Enter) if !app.cmdline.is_empty() => {
            actions::execute_cmdline(app);
        }
        (false, false, false, BaseKey::Enter) => {
            if app.active_side().view == PanelView::Procs {
                if let Some(proc) = app.active_side().procs.current().cloned() {
                    app.modal.push(message(
                        "Process",
                        format!(
                            "{} pid {} user {} mem {}",
                            proc.name,
                            proc.pid,
                            proc.user,
                            crate::interf::thousands(proc.memory)
                        ),
                    ));
                }
            } else {
                actions::execute_cmdline(app);
            }
        }
        (false, false, false, BaseKey::Up | BaseKey::Down) if !app.left.visible && !app.right.visible => {
            history_step(app, key.base == BaseKey::Up);
        }
        (false, false, false, BaseKey::Up) => move_panel(app, -1, page),
        (false, false, false, BaseKey::Down) => move_panel(app, 1, page),
        (false, false, true, BaseKey::Up) => shift_move_panel(app, -1, 1, false),
        (false, false, true, BaseKey::Down) => shift_move_panel(app, 1, 1, false),
        (false, false, true, BaseKey::Home) => {
            let steps = app.active_side().files.cursor;
            shift_move_panel(app, -1, steps, true);
        }
        (false, false, true, BaseKey::End) => {
            let files = &app.active_side().files;
            let steps = files.len_view().saturating_sub(files.cursor + 1);
            shift_move_panel(app, 1, steps, true);
        }
        (false, false, true, BaseKey::PageUp) => shift_move_panel(app, -1, page.saturating_mul(panel_stripes(app)).saturating_sub(1), false),
        (false, false, true, BaseKey::PageDown) => shift_move_panel(app, 1, page.saturating_mul(panel_stripes(app)).saturating_sub(1), false),
        (false, false, true, BaseKey::Left | BaseKey::Right) => {
            let delta = if key.base == BaseKey::Left { -1 } else { 1 };
            if panel_stripes(app) > 1 {
                shift_move_panel(app, delta, page, true);
            } else if app.cmdline.is_empty() {
                shift_move_panel(app, delta, page.saturating_sub(1), false);
            }
        }
        (false, false, false, BaseKey::PageUp) => page_panel(app, page, false),
        (false, false, false, BaseKey::PageDown) => page_panel(app, page, true),
        (false, false, false, BaseKey::Home) => {
            if app.cmdline.is_empty() {
                jump_ends(app, true);
            } else {
                app.cmdline.cursor = 0;
            }
        }
        (false, false, false, BaseKey::End) => {
            if app.cmdline.is_empty() {
                jump_ends(app, false);
            } else {
                app.cmdline.cursor = app.cmdline.text.chars().count();
            }
        }
        (false, false, false, BaseKey::Left) => {
            if app.active_side().view == PanelView::Files
                && panel_stripes(app) > 1
                && app.cmdline.is_empty()
            {
                let rows = page.max(1);
                app.active_side_mut().files.move_by(-(rows as isize));
                ensure_active_file_visible(app);
            } else {
                app.cmdline.left();
            }
        }
        (false, false, false, BaseKey::Right) => {
            if app.active_side().view == PanelView::Files
                && panel_stripes(app) > 1
                && app.cmdline.is_empty()
            {
                let rows = page.max(1);
                app.active_side_mut().files.move_by(rows as isize);
                ensure_active_file_visible(app);
            } else {
                app.cmdline.right();
            }
        }
        (false, false, false, BaseKey::Insert | BaseKey::Numpad0) => {
            app.active_side_mut().files.insert_selection();
            ensure_active_file_visible(app);
        }
        (false, false, true, BaseKey::Char('+')) if app.cmdline.is_empty() => {
            let folders = app.config.select_folders;
            app.active_side_mut().files.select_all(folders);
        }
        (false, false, true, BaseKey::Char('-')) if app.cmdline.is_empty() => {
            let files = &mut app.active_side_mut().files;
            files.save_selection();
            files.clear_selection();
        }
        (true, false, false, BaseKey::Char('+') | BaseKey::Char('-')) if app.cmdline.is_empty() => {
            let folders = app.config.select_folders;
            app.active_side_mut().files.select_current_extension(key.base == BaseKey::Char('+'), folders);
        }
        (false, true, false, BaseKey::Char('+') | BaseKey::Char('-')) if app.cmdline.is_empty() => {
            let folders = app.config.select_folders;
            app.active_side_mut().files.select_current_basename(key.base == BaseKey::Char('+'), folders);
        }
        (true, false, false, BaseKey::Char('*')) if app.cmdline.is_empty() => {
            app.active_side_mut().files.invert_selection_mode(true, true);
        }
        (false, true, false, BaseKey::Char('*')) if app.cmdline.is_empty() => {
            app.active_side_mut().files.invert_selection_mode(false, false);
        }
        (false, false, false, BaseKey::Delete) if app.cmdline.is_empty() => {
            if app.active_side().view == PanelView::Procs {
                actions::kill_proc_ask(app);
            } else if app.active_side().view != PanelView::Tree {
                actions::run_menu(app, "delete");
            }
        }
        (false, false, false, BaseKey::Backspace) => {
            if !app.cmdline.is_empty() {
                app.cmdline.backspace();
            }
        }
        (false, false, false, BaseKey::Delete) => app.cmdline.delete(),
        (false, false, false, BaseKey::Char('+')) if app.cmdline.is_empty() => {
            actions::run_menu(app, "select")
        }
        (false, false, false, BaseKey::Char('-')) if app.cmdline.is_empty() => {
            actions::run_menu(app, "unselect")
        }
        (false, false, false, BaseKey::Char('*')) if app.cmdline.is_empty() => {
            actions::run_menu(app, "invert")
        }
        (false, false, _, BaseKey::Char(c)) => {
            app.fast.clear();
            insert_command_text(app, &c.to_string());
        }
        (false, true, _, BaseKey::Char(_)) => {
            crate::fastfind::key(app, key);
        }
        _ => {}
    }
}

fn page_panel(app: &mut App, rows: usize, down: bool) {
    if matches!(app.active_side().view, PanelView::Files) {
        app.fast.clear();
        let capacity = rows.saturating_mul(panel_stripes(app));
        app.active_side_mut().files.page(capacity, down);
    } else {
        let step = rows.max(1) as isize;
        move_panel(app, if down { step } else { -step }, rows);
    }
}

fn move_panel(app: &mut App, delta: isize, page: usize) {
    app.fast.clear();
    match app.active_side().view {
        PanelView::Files | PanelView::Info | PanelView::Quick => {
            app.active_side_mut().files.move_by(delta);
            let visible = page.max(1) * panel_stripes(app);
            app.active_side_mut().files.ensure_visible(visible);
        }
        PanelView::Tree => {
            crate::tree::scroll_panel(app, delta, page);
        }
        PanelView::Procs => {
            app.active_side_mut().procs.move_by(delta);
        }
    }
}

fn shift_move_panel(app: &mut App, delta: isize, steps: usize, include_final: bool) {
    app.active_side_mut().files.move_selection_range(delta, steps, include_final);
    ensure_active_file_visible(app);
}

fn jump_ends(app: &mut App, home: bool) {
    match app.active_side().view {
        PanelView::Tree => {
            let n = app.active_side().tree.rows.len();
            if n > 0 {
                app.active_side_mut().tree.cursor = if home { 0 } else { n - 1 };
            }
        }
        PanelView::Procs => {
            let n = app.active_side().procs.rows.len();
            if n > 0 {
                app.active_side_mut().procs.cursor = if home { 0 } else { n - 1 };
            }
        }
        _ => {
            let n = app.active_side().files.len_view();
            if n > 0 {
                app.active_side_mut().files.cursor = if home { 0 } else { n - 1 };
                ensure_active_file_visible(app);
            }
        }
    }
}

fn command_edit_key(app: &mut App, key: Key) -> bool {
    let hidden = !app.left.visible && !app.right.visible;
    if hidden && key.ctrl && !key.alt && !key.shift && matches!(key.base, BaseKey::Char('u' | 'U')) {
        app.cmdline.clear_mark();
        return true;
    }
    if key.ctrl && !key.alt && !key.shift && key.base == BaseKey::End
        && app.cmdline.cursor == app.cmdline.text.chars().count()
    {
        app.cmdline.complete_from_history(&app.config.history_cmd);
        return true;
    }
    if !hidden && app.cmdline.is_empty() {
        return false;
    }
    if key.ctrl && !key.alt && !key.shift && matches!(key.base, BaseKey::Delete | BaseKey::Backspace) {
        if app.config.cmdline.del_removes_blocks && app.cmdline.remove_marked_text() { return true; }
        if !app.config.cmdline.edit_block { app.cmdline.clear_mark(); }
        app.cmdline.delete_word(key.base == BaseKey::Backspace, &app.config.cmdline.word_dividers);
        return true;
    }
    let arrows = matches!(key.base, BaseKey::Left | BaseKey::Right);
    let ends = matches!(key.base, BaseKey::Home | BaseKey::End);
    let edit_move = if key.shift {
        (key.alt || key.ctrl || hidden || (arrows && panel_stripes(app) == 1)) && (arrows || ends)
    } else {
        !key.alt && (arrows || ends)
    };
    if edit_move {
        let edit = &mut app.cmdline;
        let before = edit.cursor;
        match key.base {
            BaseKey::Left | BaseKey::Right if key.ctrl => {
                edit.move_word(key.base == BaseKey::Right, &app.config.cmdline.word_dividers);
            }
            BaseKey::Left => edit.left(),
            BaseKey::Right => edit.right(),
            BaseKey::Home => edit.cursor = 0,
            BaseKey::End => edit.cursor = edit.text.chars().count(),
            _ => unreachable!(),
        }
        if key.shift {
            edit.extend_mark(before);
        } else if !app.config.cmdline.edit_block {
            edit.clear_mark();
        }
        return true;
    }
    if !key.alt && !key.ctrl && !key.shift && matches!(key.base, BaseKey::Backspace | BaseKey::Delete) {
        if app.config.cmdline.del_removes_blocks && app.cmdline.remove_marked_text() {
            return true;
        }
        if !app.config.cmdline.edit_block {
            app.cmdline.clear_mark();
        }
    }
    false
}

pub(crate) fn insert_command_text(app: &mut App, text: &str) {
    if !app.config.cmdline.edit_block {
        app.cmdline.remove_marked_text();
    }
    app.cmdline.insert(text);
}

fn history_step(app: &mut App, older: bool) {
    app.cmdline.step_history(&app.config.history_cmd, older);
}

fn insert_name(app: &mut App, full: bool) {
    let Some(entry) = app.active_side().files.current() else {
        return;
    };
    if entry.is_up {
        return;
    }
    let text = if full {
        if let Some(data) = &entry.provider {
            let Some(path) = &data.virtual_path else { return };
            path.clone()
        } else {
            entry.info.path.to_string_lossy().to_string()
        }
    } else {
        entry.info.name.clone()
    };
    let text = if app.config.quote_names {
        crate::platform::path::quote_if_needed(&text)
    } else {
        text
    };
    insert_command_text(app, &format!("{text} "));
}

fn complete(app: &mut App) {
    if app.complete.is_empty() {
        let prefix = app.cmdline.text.clone();
        let token = prefix
            .split_whitespace()
            .last()
            .unwrap_or("")
            .trim_matches('"')
            .to_ascii_lowercase();
        let mut hits = Vec::new();
        for &idx in &app.active_side().files.view {
            let name = app.active_side().files.entries[idx].info.name.clone();
            if name.to_ascii_lowercase().starts_with(&token) {
                hits.push(name);
            }
        }
        app.complete = hits;
        app.complete_at = 0;
    }
    if app.complete.is_empty() {
        return;
    }
    let name = app.complete[app.complete_at % app.complete.len()].clone();
    app.complete_at += 1;
    if let Some(pos) = app.cmdline.text.rfind(|c: char| c.is_whitespace()) {
        let keep = app.cmdline.text[..=pos].to_string();
        app.cmdline.clear();
        app.cmdline.insert(&keep);
    } else {
        app.cmdline.clear();
    }
    let quoted = if app.config.quote_names {
        crate::platform::path::quote_if_needed(&name)
    } else {
        name
    };
    app.cmdline.insert(&quoted);
}

fn paste(app: &mut App, text: &str) {
    if !app.fast.is_empty() && app.modal.is_empty() && app.screens.last().is_none(){crate::fastfind::append(app,text);return;}
    if let Some(modal) = app.modal.last_mut() {
        modal.paste(text);
        return;
    }
    if let Some(Screen::Editor(ed)) = app.screens.last_mut() {
        ed.insert_text(text);
        ed.ensure_visible(usize::from(app.rows.saturating_sub(5)).max(1));
        ed.fit_horizontal(usize::from(app.cols.saturating_sub(8)));
        return;
    }
    if app.screens.last().is_none() {
        insert_command_text(app, text);
    }
}

fn on_mouse(app: &mut App, mouse: Mouse) {
    if matches!(mouse.kind, MouseKind::Down(_) | MouseKind::Up(_)) {
        app.file_mouse_mark = None;
        app.file_scroll = None;
    }
    if matches!(mouse.kind, MouseKind::Up(_)) {
        app.left.tree.release_arrow();
        app.right.tree.release_arrow();
        if let Some(Modal::Folder(picker)) = app.modal.last_mut() {
            picker.tree.release_arrow();
        }
    }
    let area = Rect {
        x: 0,
        y: 0,
        width: app.cols,
        height: app.rows,
    };
    let regions = draw::layout(app, area);
    if !app.modal.is_empty() && !matches!(app.modal.last(), Some(Modal::Folder(_) | Modal::Help(_))) {
        app.pressed_keybar = None;
        let outcome = match app.modal.last_mut() {
            Some(Modal::Menu(menu)) => menu.on_mouse(mouse, area),
            Some(Modal::List(menu)) => {
                if let Some(base) = menu.on_mouse(mouse, area, &app.config.vmenu) {
                    on_key(app, Key::plain(base));
                }
                return;
            }
            Some(Modal::Ask(message)) => {
                let (frame, buttons) = message.layout(area);
                let hit = buttons.into_iter().find(|(_, r)| in_rect(mouse, *r)).map(|(index, _)| index);
                let action = match mouse.kind {
                    MouseKind::Down(button) if !in_rect(mouse, frame) => {
                        app.pressed_message = None;
                        match button {
                            MouseButton::Left if app.config.dialog.mouse_button & 1 != 0 => Some(BaseKey::Esc),
                            MouseButton::Right if app.config.dialog.mouse_button & 2 != 0 => Some(BaseKey::Enter),
                            _ => None,
                        }
                    }
                    MouseKind::Down(MouseButton::Left) => {
                        app.pressed_message = hit.map(|index| {
                            message.button = index;
                            (message.id.clone(), index)
                        });
                        None
                    }
                    MouseKind::Up(MouseButton::Left) => {
                        let pressed = app.pressed_message.take();
                        hit.filter(|&index| pressed.as_ref().is_some_and(|(id, i)| id == &message.id && *i == index))
                            .map(|_| BaseKey::Enter)
                    }
                    _ => None,
                };
                if let Some(key) = action { on_key(app, Key::plain(key)); }
                return;
            }
            Some(Modal::Dialog(dialog)) => {
                dialog.on_mouse(mouse, area, app.config.dialog.mouse_button)
            }
            _ => return,
        };
        #[cfg(target_os = "linux")]
        if crate::plugin_events::veto_dialog_close(app, &outcome) { return; }
        #[cfg(target_os = "linux")]
        if crate::file_attributes::finish(app, &outcome) { return; }
        match outcome {
            WidgetOut::Rejected { title, message } => actions::warn(app, &title, &message),
            WidgetOut::Stay => {}
            WidgetOut::Command(crate::dialog::DialogCommand::HighlightColors) => crate::dialog::highlight::components(app),
            WidgetOut::Command(crate::dialog::DialogCommand::HighlightColor(i)) => crate::dialog::highlight::open(app, i),
            WidgetOut::Command(crate::dialog::DialogCommand::EditHistory(key)) => crate::dialog::history::open(app, key),
            WidgetOut::Command(crate::dialog::DialogCommand::EditCopyFilters) => {
                crate::filtermenu::open_area(app, crate::filefilterparams::FilterArea::Copy);
            }
            WidgetOut::Command(crate::dialog::DialogCommand::ChooseFolder) => {
                crate::tree::open_picker(app, crate::tree::PickerRoot::Active);
            }
            WidgetOut::Cancel => pop_cancelled_modal(app),
            WidgetOut::Done(done) => {
                if let Some(error) = crate::filtermenu::validation_error(&app.config.mask_groups, &done) {
                    actions::warn(app, "File filters", &error);
                    return;
                }
                app.modal.pop();
                actions::on_done(app, done);
            }
        }
        return;
    }
    if app.modal.is_empty() && app.screens.is_empty() && mouse.y == 0 && !app.config.panel.column_titles {
        if let MouseKind::Down(button) = mouse.kind {
            for id in [app.active, app.active.other()] {
                let Some(rect) = regions.panel(id).filter(|rect| in_rect(mouse, *rect)) else { continue };
                match app.side(id).view {
                    PanelView::Files if app.config.panel.sort_mode && mouse.x == rect.x + 1 => {
                        if button == MouseButton::Left {
                            app.modal.push(Modal::List(crate::menus::app_drive_menu(app, id)));
                        } else {
                            actions::open_sort_for(app, id);
                        }
                        return;
                    }
                    PanelView::Tree if button != MouseButton::Middle => {
                        crate::tree::panel_mouse(app, id, rect, mouse);
                        return;
                    }
                    PanelView::Info => {
                        app.active = id;
                        return;
                    }
                    PanelView::Quick => app.active = id,
                    _ => {}
                }
            }
        }
    }
    if app.modal.is_empty() && app.screens.is_empty() && mouse.kind == MouseKind::Down(MouseButton::Middle) {
        on_key(
            app,
            Key {
                base: BaseKey::Enter,
                ctrl: mouse.ctrl,
                alt: mouse.alt,
                shift: mouse.shift,
            },
        );
        return;
    }
    let hit = regions.keybar.filter(|r| in_rect(mouse, *r)).and_then(|r| {
        let x = mouse.x - r.x;
        crate::keys::keybar::cells(r.width)
            .into_iter()
            .find(|cell| x >= cell.start && x < cell.end)
            .map(|cell| cell.number)
    });
    match mouse.kind {
        MouseKind::Down(button @ (MouseButton::Left | MouseButton::Right)) => {
            app.pressed_keybar = hit.map(|n| {
                (
                    button,
                    Key {
                        base: BaseKey::F(n),
                        ctrl: mouse.ctrl,
                        alt: mouse.alt || button == MouseButton::Right,
                        shift: mouse.shift,
                    },
                )
            });
            if hit.is_some() {
                return;
            }
        }
        MouseKind::Up(button) => {
            if let Some((pressed, key)) = app.pressed_keybar.take() {
                if pressed == button && hit == key.f() {
                    on_key(app, key);
                }
                return;
            }
        }
        MouseKind::Drag(_) if app.pressed_keybar.is_some() => return,
        _ => {}
    }
    if matches!(app.modal.last(),Some(Modal::Help(_))) || (app.modal.is_empty() && matches!(app.screens.last(),Some(Screen::Help(_)))) {
        let rect = draw::help_rect(app, Rect::new(0,0,app.cols,app.rows));
        let content = rect.inner(ratatui::layout::Margin {horizontal:2, vertical:2});
        match mouse.kind {
            MouseKind::Up(MouseButton::Left) if in_rect(mouse,content) =>
                help_link(app,Some((usize::from(mouse.y-content.y),usize::from(mouse.x-content.x),usize::from(content.width)))),
            MouseKind::ScrollDown=>{help_key(app,Key::plain(BaseKey::Down));}
            MouseKind::ScrollUp=>{help_key(app,Key::plain(BaseKey::Up));}
            _=>{}
        }
        return;
    }
    if app.modal.is_empty() && hit.is_none() && mouse.y>0 && mouse.y<regions.cmd.y.saturating_sub(2) {
        if let Some(Screen::Editor(ed))=app.screens.last_mut(){
            ed.mouse(mouse,usize::from(regions.cmd.y.saturating_sub(3)),usize::from(app.cols.saturating_sub(8)));
            return;
        }
    }
    if crate::tree::picker_mouse(app, mouse) || app.screens.last().is_some() || hit.is_some() { return; }
    if mouse.kind == MouseKind::Down(MouseButton::Left)
        && mouse.y == regions.cmd.y && mouse.x == regions.cmd.right().saturating_sub(1)
    {
        actions::run_menu(app, "history");
        return;
    }
    if mouse.y == regions.cmd.y && matches!(mouse.kind,
        MouseKind::Down(MouseButton::Left | MouseButton::Right)
            | MouseKind::Drag(MouseButton::Left | MouseButton::Right))
    {
        let (_, field) = draw::command_field(app, regions.cmd);
        if in_rect(mouse, field) {
            app.cmdline.point(usize::from(mouse.x - field.x), usize::from(field.width),
                mouse.kind == MouseKind::Down(MouseButton::Left),
                app.config.cmdline.edit_block, &app.config.cmdline.word_dividers);
        }
        return;
    }
    if mouse.y != regions.cmd.y && matches!(mouse.kind, MouseKind::Down(_)) {
        app.cmdline.reset_mouse();
    }
    let panel_hit = [app.active, app.active.other()].into_iter().find_map(|side| {
        regions.panel(side).filter(|rect| in_rect(mouse, *rect)).map(|rect| (side, rect))
    });
    if file_scroll::input(app, mouse, &regions, panel_hit) { return; }
    if let MouseKind::Down(button @ (MouseButton::Left | MouseButton::Right)) = mouse.kind {
        let header = u16::from(app.config.panel.column_titles);
        if let Some((id, rect)) = panel_hit {
            if app.side(id).view == PanelView::Info && mouse.x > rect.x && mouse.x + 1 < rect.right()
                && mouse.y > rect.y && mouse.y + 1 < rect.bottom()
            {
                let inside = mouse.x > rect.x + 2 && mouse.x.saturating_add(3) < rect.right()
                    && mouse.y.saturating_add(3) < rect.bottom();
                crate::auxpanel::info_press(app, id, usize::from(mouse.y - rect.y - 1),
                    button == MouseButton::Left, inside);
                return;
            }
            if app.config.panel.sort_mode
                && app.side(id).view == PanelView::Files
                && mouse.y == rect.y + header
                && mouse.x > rect.x
                && mouse.x < rect.x + 2 + header
            {
                if button == MouseButton::Left {
                    app.modal.push(Modal::List(crate::menus::app_drive_menu(app, id)));
                } else {
                    actions::open_sort_for(app, id);
                }
                return;
            }
        }
    }
    if mouse.y == 0
        && matches!(
            mouse.kind,
            MouseKind::Down(MouseButton::Left | MouseButton::Right)
        )
    {
        if mouse.x == 0 {
            app.toggle_panels();
        } else {
            let mut menu = crate::menus::main_menu(app);
            menu.on_mouse(mouse, area);
            app.modal.push(Modal::Menu(menu));
        }
        return;
    }
    if let Some((side, rect)) = panel_hit {
        if app.side(side).view == PanelView::Tree && !matches!(mouse.kind,
            MouseKind::ScrollUp | MouseKind::ScrollDown | MouseKind::ScrollLeft | MouseKind::ScrollRight)
        {
            app.side_mut(side.other()).tree.clear_click();
            crate::tree::panel_mouse(app, side, rect, mouse);
            return;
        }
    }
    app.left.tree.clear_click();
    app.right.tree.clear_click();
    match mouse.kind {
        MouseKind::ScrollUp | MouseKind::ScrollDown if !app.left.visible && !app.right.visible => {
            history_step(app, mouse.kind == MouseKind::ScrollUp);
        }
        MouseKind::ScrollUp | MouseKind::ScrollDown if app.active_side().view == PanelView::Tree => {
            let height = if app.active == SideId::Left { regions.left } else { regions.right }
                .map_or(1, |rect| rect.height.saturating_sub(3) as usize);
            app.active_side_mut().tree.wheel(mouse, height);
        }
        MouseKind::ScrollUp | MouseKind::ScrollDown if app.active_side().view == PanelView::Files => {
            let rows = panel_page(app).saturating_mul(panel_stripes(app));
            let step = if mouse.alt { 1 } else { 3 };
            let delta = if mouse.kind == MouseKind::ScrollUp { -step } else { step };
            app.fast.clear();
            app.active_side_mut().files.scroll_by(delta, rows);
        }
        MouseKind::ScrollUp => move_panel(app, -3, panel_page(app)),
        MouseKind::ScrollDown => move_panel(app, 3, panel_page(app)),
        MouseKind::Down(MouseButton::Left | MouseButton::Right) | MouseKind::Drag(MouseButton::Right) => {
            if let Some((side, rect)) = panel_hit {
                if mouse.kind == MouseKind::Drag(MouseButton::Right)
                    && !app.file_mouse_mark.is_some_and(|(owner, _)| owner == side)
                {
                    return;
                }
                app.active = side;
                click_panel(app, rect, mouse);
            }
        }
        _ => {}
    }
}

fn click_panel(app: &mut App, rect: Rect, mouse: Mouse) {
    if app.active_side().view != PanelView::Files {
        return;
    }
    let header = draw::file_first_row(rect, &app.config.panel);
    if mouse.y < header || mouse.y >= header + draw::file_rows(rect, &app.config.panel) as u16 {
        return;
    }
    let row = (mouse.y - header) as usize;
    let inner_h = draw::file_rows(rect, &app.config.panel);
    let files = &mut app.active_side_mut().files;
    let layout = files
        .panel_mode()
        .layout(rect.width.saturating_sub(2) as usize);
    let x = mouse.x.saturating_sub(rect.x + 1) as usize;
    if let Some((column, _)) = layout
        .columns
        .iter()
        .enumerate()
        .find(|(_, (_, left, width))| x >= *left && x < *left + *width + 1)
    {
        let stripe = column / layout.columns_per_stripe;
        let idx = files.scroll + stripe * inner_h + row;
        if idx < files.len_view() {
            files.cursor = idx;
            if let Some(selected) = files.current().filter(|entry| !entry.is_up).map(|entry| entry.selected) {
                if mouse.kind == MouseKind::Down(MouseButton::Right) {
                    files.toggle_select(true);
                    app.file_mouse_mark = Some((app.active, !selected));
                } else if mouse.kind == MouseKind::Drag(MouseButton::Right)
                    && app.file_mouse_mark.is_some_and(|(_, mark)| mark != selected)
                {
                    app.active_side_mut().files.toggle_select(true);
                }
            }
        }
    }
}

fn in_rect(mouse: Mouse, rect: Rect) -> bool {
    mouse.x >= rect.x
        && mouse.y >= rect.y
        && mouse.x < rect.x + rect.width
        && mouse.y < rect.y + rect.height
}

pub(crate) fn panel_page(app: &App) -> usize {
    let key = if app.config.show_keybar { 1 } else { 0 };
    let gap = app.config.height_decrements[app.active as usize].min(app.rows.saturating_sub(8));
    let height = app.rows.saturating_sub(key + 1 + gap + u16::from(app.config.interface.show_menu_bar));
    if app.active_side().view == PanelView::Files {
        draw::file_rows(Rect::new(0, 0, app.cols, height), &app.config.panel)
    } else if app.active_side().view == PanelView::Tree {
        height.saturating_sub(3) as usize
    } else {
        height.saturating_sub(4) as usize
    }
}

fn panel_stripes(app: &App) -> usize {
    let area = Rect::new(0, 0, app.cols, app.rows);
    let regions = draw::layout(app, area);
    let rect = match app.active {
        SideId::Left => regions.left,
        SideId::Right => regions.right,
    };
    rect.map(|r| {
        app.active_side()
            .files
            .columns_count(r.width.saturating_sub(2) as usize)
    })
    .unwrap_or(1)
}

pub(crate) fn ensure_panel_cursors_visible(app: &mut App) {
    ensure_file_visible(app, SideId::Left);
    ensure_file_visible(app, SideId::Right);
}

pub(crate) fn ensure_active_file_visible(app: &mut App) {
    ensure_file_visible(app, app.active);
}

pub(crate) fn ensure_file_visible(app: &mut App, side: SideId) {
    if app.cols < 20 || app.rows < 6 {
        return;
    }
    let area = Rect::new(0, 0, app.cols, app.rows);
    let regions = draw::layout(app, area);
    let rect = match side {
        SideId::Left => regions.left,
        SideId::Right => regions.right,
    };
    if let Some(rect) = rect {
        if app.side(side).view == PanelView::Tree {
            app.side_mut(side).tree.ensure(rect.height.saturating_sub(3) as usize);
            return;
        }
        let rows = draw::file_rows(rect, &app.config.panel).max(1);
        let stripes = app
            .side(side)
            .files
            .columns_count(rect.width.saturating_sub(2) as usize);
        app.side_mut(side).files.ensure_visible(rows * stripes);
    }
}

#[cfg(test)]
mod mode_tests {
    use super::*;
    use crate::platform::{env, fs};

    #[test]
    fn page_keys_move_both_cursor_and_top_by_a_full_painted_page_less_one() {
        let dir = fs::TestScratchDir::new();
        for i in 0..76 { fs::write_bytes(&dir.file(&format!("item{i:02}")), b"x").unwrap(); }
        let mut app = App::fresh(dir.0.clone(), dir.0.clone());
        app.cols = 90;
        app.rows = 15;
        app.right.visible = false;
        for mode in [1, 2, 3] {
            app.left.files.set_view_mode(mode);
            let capacity = panel_page(&app) * panel_stripes(&app);
            let step = capacity - 1;
            app.left.files.cursor = 3;
            app.left.files.scroll = 1;
            on_input(&mut app, Input::Key(Key::plain(BaseKey::PageDown)));
            assert_eq!((app.left.files.cursor, app.left.files.scroll), (3 + step, 1 + step));
            on_input(&mut app, Input::Key(Key::plain(BaseKey::PageUp)));
            assert_eq!((app.left.files.cursor, app.left.files.scroll), (3, 1));
            for _ in 0..14 { on_input(&mut app, Input::Key(Key::plain(BaseKey::PageDown))); }
            let len = app.left.files.len_view();
            assert_eq!((app.left.files.cursor, app.left.files.scroll), (len - 1, len - capacity));
            on_input(&mut app, Input::Resize(90, 20));
            let larger = panel_page(&app) * panel_stripes(&app);
            assert_eq!(app.left.files.scroll, len - larger);
            on_input(&mut app, Input::Resize(90, 15));
        }
    }

    #[test]
    fn shift_page_uses_all_painted_stripes_and_keeps_cursor_visible() {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = env::temp_dir().join(format!("rc-selection-page-{n}"));
        fs::create_dir(&dir).unwrap();
        for i in 0..60 { fs::write_bytes(&dir.join(format!("item{i:02}")), b"x").unwrap(); }
        let mut app = App::fresh(dir.clone(), dir.clone());
        app.cols = 90;
        app.rows = 15;
        app.right.visible = false;
        app.left.files.set_view_mode(1);
        app.left.files.position_on("item00");
        assert_eq!(panel_page(&app), 8);
        assert_eq!(panel_stripes(&app), 3);
        on_input(&mut app, Input::Key(Key { base: BaseKey::PageDown, ctrl: false, alt: false, shift: true }));
        assert_eq!(app.left.files.current().unwrap().info.name, "item23");
        assert_eq!(app.left.files.real_selected_count(), 23);
        assert!(app.left.files.cursor >= app.left.files.scroll);
        assert!(app.left.files.cursor < app.left.files.scroll + 24);
        app.left.files.clear_selection();
        app.left.files.set_view_mode(2);
        app.left.files.position_on("item23");
        on_input(&mut app, Input::Key(Key::plain(BaseKey::ModifierReleasedShift)));
        assert_eq!(panel_stripes(&app), 2);
        on_input(&mut app, Input::Key(Key { base: BaseKey::PageUp, ctrl: false, alt: false, shift: true }));
        assert_eq!(app.left.files.current().unwrap().info.name, "item08");
        assert_eq!(app.left.files.real_selected_count(), 15);
        assert!(app.left.files.cursor < app.left.files.scroll + 16);
        fs::remove_tree(&dir).unwrap();
    }

    #[test]
    fn shift_horizontal_uses_stripe_height_then_single_stripe_page() {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = env::temp_dir().join(format!("rc-selection-horizontal-{n}"));
        fs::create_dir(&dir).unwrap();
        for i in 0..60 { fs::write_bytes(&dir.join(format!("item{i:02}")), b"x").unwrap(); }
        let mut app = App::fresh(dir.clone(), dir.clone());
        app.cols = 90;
        app.rows = 15;
        app.right.visible = false;
        app.left.files.set_view_mode(1);
        app.left.files.position_on("item00");
        let shift_right = Key { base: BaseKey::Right, ctrl: false, alt: false, shift: true };
        on_input(&mut app, Input::Key(shift_right));
        assert_eq!(app.left.files.current().unwrap().info.name, "item08");
        assert_eq!(app.left.files.real_selected_count(), 9);
        on_input(&mut app, Input::Key(shift_right));
        assert_eq!(app.left.files.current().unwrap().info.name, "item16");
        assert_eq!(app.left.files.real_selected_count(), 17);
        on_input(&mut app, Input::Key(Key::plain(BaseKey::ModifierReleasedShift)));
        on_input(&mut app, Input::Key(Key { base: BaseKey::Left, ctrl: false, alt: false, shift: true }));
        assert_eq!(app.left.files.current().unwrap().info.name, "item08");
        assert_eq!(app.left.files.real_selected_count(), 8);
        app.left.files.clear_selection();
        app.left.files.set_view_mode(3);
        app.left.files.position_on("item00");
        on_input(&mut app, Input::Key(Key::plain(BaseKey::ModifierReleasedShift)));
        on_input(&mut app, Input::Key(shift_right));
        assert_eq!(app.left.files.current().unwrap().info.name, "item07");
        assert_eq!(app.left.files.real_selected_count(), 7);
        fs::remove_tree(&dir).unwrap();
    }

    #[test]
    fn shift_end_and_home_keep_selected_cursor_in_viewport() {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = env::temp_dir().join(format!("rc-selection-ends-{n}"));
        fs::create_dir(&dir).unwrap();
        for i in 0..60 { fs::write_bytes(&dir.join(format!("item{i:02}")), b"x").unwrap(); }
        let mut app = App::fresh(dir.clone(), dir.clone());
        app.cols = 90;
        app.rows = 15;
        app.right.visible = false;
        app.left.files.set_view_mode(2);
        app.left.files.position_on("item00");
        let key = |base| Input::Key(Key { base, ctrl: false, alt: false, shift: true });
        on_input(&mut app, key(BaseKey::End));
        assert_eq!(app.left.files.current().unwrap().info.name, "item59");
        assert!(app.left.files.cursor >= app.left.files.scroll);
        assert!(app.left.files.cursor < app.left.files.scroll + 16);
        on_input(&mut app, key(BaseKey::Home));
        assert_eq!(app.left.files.current().unwrap().info.name, "..");
        assert!(app.left.files.cursor >= app.left.files.scroll);
        assert!(app.left.files.cursor < app.left.files.scroll + 16);
        fs::remove_tree(&dir).unwrap();
    }

    #[test]
    fn mouse_and_navigation_use_the_rendered_stripe_address() {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("rc-mode-input-{n}"));
        fs::create_dir(&dir).unwrap();
        for i in 0..40 {
            fs::write_bytes(&dir.join(format!("item{i:02}")), b"x").unwrap();
        }
        let mut app = App::fresh(dir.clone(), dir.clone());
        app.cols = 90;
        app.rows = 15;
        app.right.visible = false;
        for mode in [1, 2] {
            app.left.files.set_view_mode(mode);
            app.left.files.scroll = 0;
            let rect = draw::layout(&app, Rect::new(0, 0, app.cols, app.rows))
                .left
                .unwrap();
            let rows = rect.height as usize - 5;
            let layout = app.left.files.panel_mode().layout(rect.width as usize - 2);
            let second_x = rect.x + 1 + layout.columns[layout.columns_per_stripe].1 as u16;
            click_panel(
                &mut app,
                rect,
                Mouse {
                    ctrl: false, alt: false, shift: false,
                    x: second_x,
                    y: rect.y + 2,
                    kind: MouseKind::Down(MouseButton::Left),
                },
            );
            assert_eq!(app.left.files.cursor, rows, "mode {mode}");
            move_panel(&mut app, (rows * layout.stripes) as isize, rows);
            assert!(app.left.files.cursor >= app.left.files.scroll);
            assert!(app.left.files.cursor < app.left.files.scroll + rows * layout.stripes);
        }
        fs::remove_tree(&dir).unwrap();
    }

    #[test]
    fn switching_from_brief_to_full_keeps_current_item_visible() {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("rc-mode-switch-{n}"));
        fs::create_dir(&dir).unwrap();
        for i in 0..40 {
            fs::write_bytes(&dir.join(format!("item{i:02}")), b"x").unwrap();
        }
        let mut app = App::fresh(dir.clone(), dir.clone());
        app.cols = 90;
        app.rows = 15;
        app.right.visible = false;
        app.left.files.set_view_mode(1);
        app.left.files.position_on("item20");
        let selected = app.left.files.current().unwrap().info.name.clone();
        on_input(
            &mut app,
            crate::keys::Input::Key(Key {
                base: BaseKey::Char('3'),
                ctrl: true,
                alt: false,
                shift: false,
            }),
        );
        assert_eq!(app.left.files.current().unwrap().info.name, selected);
        let rows = panel_page(&app);
        assert!(app.left.files.cursor >= app.left.files.scroll);
        assert!(app.left.files.cursor < app.left.files.scroll + rows * panel_stripes(&app));
        fs::remove_tree(&dir).unwrap();
    }

    #[test]
    fn horizontal_keys_end_and_resize_keep_cursor_in_painted_stripes() {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("rc-mode-viewport-{n}"));
        fs::create_dir(&dir).unwrap();
        for i in 0..60 {
            fs::write_bytes(&dir.join(format!("item{i:02}")), b"x").unwrap();
        }
        let mut app = App::fresh(dir.clone(), dir.clone());
        app.cols = 90;
        app.rows = 15;
        app.right.visible = false;
        app.left.files.set_view_mode(2);
        let visible = |app: &App| {
            let rect = draw::layout(app, Rect::new(0, 0, app.cols, app.rows))
                .left
                .unwrap();
            let rows = draw::file_rows(rect, &app.config.panel);
            let stripes = app
                .left
                .files
                .columns_count(rect.width.saturating_sub(2) as usize);
            app.left.files.cursor >= app.left.files.scroll
                && app.left.files.cursor < app.left.files.scroll + rows * stripes
        };
        let key = |base| {
            Input::Key(Key {
                base,
                ctrl: false,
                alt: false,
                shift: false,
            })
        };
        for _ in 0..3 {
            on_input(&mut app, key(BaseKey::Right));
        }
        assert!(visible(&app), "Right moved past the visible stripes");
        on_input(&mut app, key(BaseKey::End));
        assert!(visible(&app), "End moved past the visible stripes");
        on_input(&mut app, Input::Resize(35, 9));
        assert!(visible(&app), "resize left the cursor outside the viewport");
        fs::remove_tree(&dir).unwrap();
    }

    #[test]
    fn resizing_both_panels_through_tiny_widths_is_safe() {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("rc-mode-tiny-resize-{n}"));
        fs::create_dir(&dir).unwrap();
        for i in 0..40 {
            fs::write_bytes(&dir.join(format!("item{i:02}")), b"x").unwrap();
        }
        let mut app = App::fresh(dir.clone(), dir.clone());
        assert!(app.left.visible && app.right.visible);
        app.left.files.cursor = 30;
        for width in [0, 10, 15, 90] {
            on_input(&mut app, Input::Resize(width, 20));
            let bounds = Rect::new(0, 0, width, 20);
            let regions = draw::layout(&app, bounds);
            for rect in [regions.left, regions.right].into_iter().flatten() {
                assert!(rect.x + rect.width <= width, "width {width}: {rect:?}");
            }
        }
        let rect = draw::layout(&app, Rect::new(0, 0, app.cols, app.rows))
            .left
            .unwrap();
        let capacity = draw::file_rows(rect, &app.config.panel)
            * app.left.files.columns_count(rect.width.saturating_sub(2) as usize);
        assert!(app.left.files.cursor >= app.left.files.scroll);
        assert!(app.left.files.cursor < app.left.files.scroll + capacity);
        fs::remove_tree(&dir).unwrap();
    }
}

fn message(title: &str, text: String) -> Modal {
    Modal::Ask(crate::widgets::Message {
        id: "info".into(),
        title: title.into(),
        lines: text.lines().map(|s| s.to_string()).collect(),
        buttons: vec!["&Ok".into()],
        button: 0,
        warn: false,
    })
}

fn cancel_job(app: &mut App) {
    if let Some(job) = app.job.as_mut() {
        match job {
            Job::Transfer(t) => t.cancel = true,
            Job::Delete(d) => d.cancel = true,
            Job::Find(f) => f.cancel = true,
            Job::Count(c) => c.cancel = true,
        }
    }
}

#[cfg(test)]
mod command_history_tests {
    use super::*;
    use crate::platform::fs::TestScratchDir;

    #[cfg(target_os = "linux")]
    #[test]
    fn prompt_color_segments_render_without_consuming_edit_cells() {
        use ratatui::{buffer::Buffer, style::{Color, Modifier}};
        let scratch = TestScratchDir::new();
        let mut app = App::fresh(scratch.0.clone(), scratch.0.clone());
        app.config.cmdline.use_prompt_format = true;
        app.config.cmdline.prompt_format = "(T123456::bold)界X()$H$G".into();
        let area = Rect::new(0, 0, 100, 30);
        let y = draw::layout(&app, area).cmd.y;
        let mut buf = Buffer::empty(area);
        draw::render(&app, area, &mut buf);
        assert_eq!(buf[(0,y)].symbol(), "界");
        assert_eq!(buf[(0,y)].fg, Color::Rgb(0x12, 0x34, 0x56));
        assert!(buf[(0,y)].modifier.contains(Modifier::BOLD));
        assert_eq!(buf[(2,y)].symbol(), ">");
        assert!(!buf[(2,y)].modifier.contains(Modifier::BOLD));
    }

    #[test]
    fn command_history_lock_delete_clear_and_folder_info_follow_the_active_profile() {
        for persistent in [false, true] {
            let scratch = TestScratchDir::new();
            let mut app = App::fresh(scratch.0.clone(), scratch.0.clone());
            let db = scratch.0.join("test.db");
            app.config.live_history_db = Some(db.clone());
            app.config.system.save_history = persistent;
            for command in ["first", "keep"] {
                app.config.remember_command(command, &scratch.0).unwrap();
            }
            actions::run_menu(&mut app, "history");
            on_input(&mut app, Input::Key(Key::plain(BaseKey::F(3))));
            assert!(matches!(app.modal.last(), Some(Modal::Ask(m)) if m.lines.iter().any(|l| l.contains(scratch.0.to_str().unwrap()))));
            on_input(&mut app, Input::Key(Key::plain(BaseKey::Enter)));
            on_input(&mut app, Input::Key(Key::plain(BaseKey::Insert)));
            on_input(&mut app, Input::Key(Key { shift: true, ..Key::plain(BaseKey::Delete) }));
            assert!(matches!(app.modal.last(), Some(Modal::List(m)) if m.items[0].checked && m.items.len() == 2));
            on_input(&mut app, Input::Key(Key::plain(BaseKey::Delete)));
            assert!(matches!(app.modal.last(), Some(Modal::Ask(m)) if m.id == "history.cmd.clear"));
            on_input(&mut app, Input::Key(Key::plain(BaseKey::Enter)));
            assert_eq!(app.config.history_cmd, ["keep"]);
            if persistent {
                assert_eq!(crate::configdb::ConfigDb::open_at(&db).unwrap().command_history().unwrap(), ["keep"]);
            } else { assert!(!db.exists()); }
        }
    }

    #[test]
    fn control_delete_and_backspace_use_configured_command_boundaries() {
        let scratch = TestScratchDir::new();
        let mut app = App::fresh(scratch.0.clone(), scratch.0.clone());
        app.config.cmdline.word_dividers = "|".into();
        app.cmdline.insert("écho|λ two");
        let ctrl = |base| Input::Key(Key { ctrl: true, ..Key::plain(base) });
        on_input(&mut app, ctrl(BaseKey::Backspace));
        assert_eq!(app.cmdline.text, "écho|λ ");
        on_input(&mut app, Input::Key(Key::plain(BaseKey::Home)));
        on_input(&mut app, ctrl(BaseKey::Delete));
        assert_eq!(app.cmdline.text, "|λ ");
        assert_eq!(app.cmdline.cursor, 0);
    }

    #[test]
    fn internal_directory_commands_update_panels_and_preserve_compound_shell_commands() {
        let scratch = TestScratchDir::new();
        let root = &scratch.0;
        let nested = root.join("nested & quoted");
        crate::platform::fs::create_dir(&nested).unwrap();
        let mut app = App::fresh(root.clone(), root.clone());
        let submit = |app: &mut App, text: &str| {
            app.cmdline.insert(text);
            on_input(app, Input::Key(Key::plain(BaseKey::Enter)));
        };
        submit(&mut app, "PuShD 'nested & quoted'");
        assert_eq!(app.work_dir(), nested);
        assert!(app.shell.is_none());
        submit(&mut app, "popd");
        assert_eq!(app.work_dir(), *root);
        submit(&mut app, "CD \"nested & quoted\"");
        assert_eq!(app.work_dir(), nested);
        submit(&mut app, "cd .. && pwd");
        let shell = app.shell.take().unwrap();
        assert_eq!(shell.cwd, nested);
        assert_eq!(shell.line, "cd .. && pwd");
        submit(&mut app, "chdir ..");
        assert_eq!(app.work_dir(), *root);
    }

    #[test]
    fn history_and_hidden_panel_keys_restore_typed_draft() {
        let scratch = TestScratchDir::new();
        let dir = &scratch.0;
        let mut app = App::fresh(dir.clone(), dir.clone());
        app.config.history_cmd = vec!["newest".into(), "oldest".into()];
        app.cmdline.insert("ébauche");
        on_input(&mut app, Input::Key(Key::plain(BaseKey::Up)));
        assert_eq!(app.cmdline.text, "ébauche");
        app.left.visible = false;
        app.right.visible = false;
        on_input(&mut app, Input::Key(Key::plain(BaseKey::Up)));
        assert_eq!(app.cmdline.text, "newest");
        on_input(&mut app, Input::Mouse(Mouse { x: 0, y: 0, kind: MouseKind::ScrollUp, ctrl: false, alt: false, shift: false }));
        assert_eq!(app.cmdline.text, "oldest");
        on_input(&mut app, Input::Key(Key::plain(BaseKey::Down)));
        let newer = Key { base: BaseKey::Char('x'), ctrl: true, alt: false, shift: false };
        on_input(&mut app, Input::Key(newer));
        assert_eq!(app.cmdline.text, "ébauche");
        assert_eq!(app.cmdline.cursor, 7);
    }

    #[test]
    fn ctrl_end_cycles_matching_history_and_selects_the_completed_suffix() {
        let dir = TestScratchDir::new();
        let mut app = App::fresh(dir.0.clone(), dir.0.clone());
        app.config.history_cmd = ["é", "Écho new", "other", "écho old"].map(String::from).to_vec();
        app.cmdline.insert("é");
        let end = Key { ctrl: true, ..Key::plain(BaseKey::End) };
        for expected in ["Écho new", "écho old", "Écho new"] {
            on_input(&mut app, Input::Key(end));
            assert_eq!(app.cmdline.text, expected);
            assert_eq!(app.cmdline.selection(), Some(1..8));
        }
        on_input(&mut app, Input::Paste("lan".into()));
        assert_eq!(app.cmdline.text, "Élan");
        on_input(&mut app, Input::Key(Key::plain(BaseKey::Home)));
        on_input(&mut app, Input::Key(end));
        assert_eq!(app.cmdline.cursor, 4);
        on_input(&mut app, Input::Key(end));
        assert_eq!(app.cmdline.text, "Élan");
        assert_eq!(app.cmdline.selection(), None);
    }

    #[test]
    fn clicking_the_command_line_history_arrow_opens_history_with_the_draft_intact() {
        let dir = TestScratchDir::new();
        let mut app = App::fresh(dir.0.clone(), dir.0.clone());
        app.config.history_cmd = vec!["previous".into()];
        app.cmdline.insert("unfinished");
        for show_keybar in [true, false] {
            app.config.show_keybar = show_keybar;
            let area = Rect::new(0, 0, app.cols, app.rows);
            let row = draw::layout(&app, area).cmd;
            let arrow = (row.right() - 1, row.y);
            let mut buf = ratatui::buffer::Buffer::empty(area);
            draw::render(&app, area, &mut buf);
            assert_eq!(buf[arrow].symbol(), "↑");
            on_input(&mut app, Input::Mouse(Mouse {
                x: arrow.0, y: arrow.1, kind: MouseKind::Down(MouseButton::Left),
                ctrl: false, alt: false, shift: false,
            }));
            assert!(matches!(app.modal.last(), Some(Modal::List(menu)) if menu.id == "history.cmd"));
            on_input(&mut app, Input::Key(Key::plain(BaseKey::Esc)));
            assert_eq!(app.cmdline.text, "unfinished");
        }
    }

    #[test]
    fn a_long_prompt_and_history_match_keep_the_caret_and_completion_visible() {
        let dir = TestScratchDir::new();
        let mut app = App::fresh(dir.0.clone(), dir.0.clone());
        app.config.cmdline.use_prompt_format = true;
        app.config.cmdline.prompt_format = "p".repeat(80);
        app.cmdline.insert("go");
        app.config.history_cmd = vec![format!("go{}終", "x".repeat(80))];
        on_input(&mut app, Input::Key(Key { ctrl: true, ..Key::plain(BaseKey::End) }));
        let area = Rect::new(0, 0, 40, 14);
        let row = draw::layout(&app, area).cmd.y;
        let mut buf = ratatui::buffer::Buffer::empty(area);
        draw::render(&app, area, &mut buf);
        assert_eq!(buf[(36, row)].symbol(), "終");
        assert_eq!(buf[(36, row)].style().bg, app.config.palette().cmdline_sel.bg);
        assert_eq!(buf[(38, row)].style().bg, app.config.palette().cmdline_sel.bg);
        assert_eq!(buf[(39, row)].symbol(), "↑");
        on_input(&mut app, Input::Key(Key::plain(BaseKey::Home)));
        draw::render(&app, area, &mut buf);
        assert_eq!(buf[(19, row)].symbol(), "g");
    }

    #[test]
    fn prompt_width_directive_reserves_its_percentage_of_the_command_row() {
        let dir = TestScratchDir::new();
        let mut app = App::fresh(dir.0.clone(), dir.0.clone());
        app.config.cmdline.use_prompt_format = true;
        app.cmdline.insert("X");
        let area = Rect::new(0, 0, 41, 12);
        let row = draw::layout(&app, area).cmd.y;
        for (percent, x) in [(25, 10), (0, 20), (1, 2), (999, 38)] {
            app.config.cmdline.prompt_format = format!("$#{percent}{}", "p".repeat(80));
            let mut buf = ratatui::buffer::Buffer::empty(area);
            draw::render(&app, area, &mut buf);
            assert_eq!(buf[(x, row)].symbol(), "X", "width {percent}");
        }
    }

    #[test]
    fn shifted_printable_input_reaches_command_history_with_its_original_case() {
        let dir = TestScratchDir::new();
        let mut app = App::fresh(dir.0.clone(), dir.0.clone());
        for ch in "Mix_É!".chars() {
            let key = Key { shift: ch.is_uppercase() || ch == '!', ..Key::char(ch) };
            on_input(&mut app, Input::Key(key));
        }
        assert_eq!(app.cmdline.text, "Mix_É!");
        on_input(&mut app, Input::Key(Key::plain(BaseKey::Enter)));
        assert_eq!(app.config.history_cmd.first().unwrap(), "Mix_É!");
    }

    #[test]
    fn command_mouse_uses_displayed_cells_and_selects_a_word_or_line() {
        let dir = TestScratchDir::new();
        let mut app = App::fresh(dir.0.clone(), dir.0.clone());
        app.config.cmdline.use_prompt_format = true;
        app.config.cmdline.prompt_format = ">".into();
        on_input(&mut app, Input::Resize(30, 12));
        app.cmdline.insert("01234567890123456789 alpha/界é tail");
        let row = draw::layout(&app, Rect::new(0, 0, 30, 12)).cmd.y;
        let mut buf = ratatui::buffer::Buffer::empty(Rect::new(0, 0, 30, 12));
        draw::render(&app, Rect::new(0, 0, 30, 12), &mut buf);
        let wide_x = (0..30).find(|&x| buf[(x, row)].symbol() == "界").unwrap();
        let click = |app: &mut App, x, button| {
            for kind in [MouseKind::Down(button), MouseKind::Up(button)] {
                on_input(app, Input::Mouse(Mouse { x, y: row, kind,
                    ctrl: false, shift: false, alt: false }));
            }
        };
        click(&mut app, wide_x + 1, MouseButton::Left);
        assert_eq!(app.cmdline.cursor, 27);
        assert_eq!(app.cmdline.selection(), None);
        click(&mut app, wide_x + 1, MouseButton::Left);
        assert_eq!(app.cmdline.selection(), Some(27..29));
        click(&mut app, wide_x + 1, MouseButton::Left);
        assert_eq!(app.cmdline.selection(), Some(0..34));
        click(&mut app, wide_x, MouseButton::Right);
        assert_eq!(app.cmdline.selection(), None);
        assert_eq!(app.cmdline.cursor, 27);
    }

    #[test]
    fn panel_name_insertion_replaces_the_marked_command_suffix() {
        let dir = TestScratchDir::new();
        crate::platform::fs::write_bytes(&dir.0.join("résumé file"), b"").unwrap();
        let mut app = App::fresh(dir.0.clone(), dir.0.clone());
        app.left.files.position_on("résumé file");
        app.config.quote_names = true;
        app.config.history_cmd = vec!["cat old".into()];
        app.cmdline.insert("cat ");
        let ctrl = |base| Input::Key(Key { ctrl: true, ..Key::plain(base) });
        on_input(&mut app, ctrl(BaseKey::End));
        on_input(&mut app, ctrl(BaseKey::Enter));
        assert_eq!(app.cmdline.text, "cat \"résumé file\" ");
        assert!(app.cmdline.selection().is_none());
    }

    #[test]
    fn command_word_keys_respect_unicode_and_configured_dividers() {
        let scratch = TestScratchDir::new();
        let mut app = App::fresh(scratch.0.clone(), scratch.0.clone());
        let key = |base| Input::Key(Key { base, ctrl: true, alt: false, shift: false });
        app.cmdline.insert("é/aβ c");
        let split = app.width_decrement(app.cols);
        on_input(&mut app, key(BaseKey::Left));
        assert_eq!(app.cmdline.cursor, 5);
        on_input(&mut app, key(BaseKey::Left));
        assert_eq!(app.cmdline.cursor, 2);
        on_input(&mut app, key(BaseKey::Left));
        assert_eq!(app.cmdline.cursor, 0);
        on_input(&mut app, key(BaseKey::Right));
        assert_eq!(app.cmdline.cursor, 1);
        let db = crate::configdb::ConfigDb::open_at(&scratch.file("words.db")).unwrap();
        db.set_string("System", "WordDiv", "|").unwrap();
        app.config.cmdline = crate::config::CmdlineSettings::load(&db);
        app.cmdline.cursor = 0;
        on_input(&mut app, key(BaseKey::Right));
        assert_eq!(app.cmdline.cursor, 5);
        app.left.visible = false;
        app.right.visible = false;
        app.cmdline.clear();
        on_input(&mut app, key(BaseKey::Left));
        assert_eq!(app.width_decrement(app.cols), split);
    }

    #[test]
    fn command_edit_block_keys_replace_or_keep_marked_text() {
        let scratch = TestScratchDir::new();
        let mut app = App::fresh(scratch.0.clone(), scratch.0.clone());
        let mark = |base| Input::Key(Key { base, ctrl: false, alt: true, shift: true });
        app.cmdline.insert("Aβé");
        on_input(&mut app, mark(BaseKey::Left));
        on_input(&mut app, mark(BaseKey::Left));
        app.config.cmdline.use_prompt_format = true;
        app.config.cmdline.prompt_format = "$g".into();
        let area = Rect::new(0, 0, 90, 25);
        let mut buffer = ratatui::buffer::Buffer::empty(area);
        draw::render(&app, area, &mut buffer);
        let y = draw::layout(&app, area).cmd.y;
        assert_eq!(buffer[(3, y)].symbol(), "é");
        assert_eq!(buffer[(3, y)].style().bg, app.config.palette().cmdline_sel.bg);
        on_input(&mut app, Input::Paste("界".into()));
        assert_eq!(app.cmdline.text, "A界");
        app.config.cmdline.edit_block = true;
        on_input(&mut app, mark(BaseKey::Home));
        on_input(&mut app, Input::Key(Key::plain(BaseKey::End)));
        on_input(&mut app, Input::Key(Key::plain(BaseKey::Backspace)));
        assert!(app.cmdline.is_empty());
        app.cmdline.insert("one two");
        on_input(&mut app, mark(BaseKey::Home));
        app.left.visible = false;
        app.right.visible = false;
        on_input(&mut app, Input::Key(Key { base: BaseKey::Char('u'), ctrl: true, alt: false, shift: false }));
        on_input(&mut app, Input::Key(Key::plain(BaseKey::Delete)));
        assert_eq!(app.cmdline.text, "ne two");

    }

    #[test]
    fn typed_command_takes_precedence_on_tree_panel() {
        let scratch = TestScratchDir::new();
        let dir = &scratch.0;
        let mut app = App::fresh(dir.clone(), dir.clone());
        app.active_side_mut().view = PanelView::Tree;
        app.cmdline.insert("pwd");
        on_input(&mut app, Input::Key(Key::plain(BaseKey::Enter)));
        let shell = app.shell.as_ref().expect("typed command should reach the user screen");
        assert_eq!(shell.line, "pwd");
        assert_eq!(&shell.cwd, dir);
        assert_eq!(app.active_side().view, PanelView::Tree);
    }
}

#[cfg(test)]
mod panel_shell_tests;

#[cfg(test)]
mod screen_switch_tests {
    use super::*;
    use crate::platform::fs::{self, TestScratchDir};

    fn press(app: &mut App, base: BaseKey) {
        on_input(app, Input::Key(Key::plain(base)));
    }

    fn switch(app: &mut App, row: BaseKey) {
        press(app, BaseKey::F(12));
        press(app, row);
        press(app, BaseKey::Enter);
    }

    #[test]
    fn window_menu_identifies_documents_with_the_same_name() {
        let left = TestScratchDir::new();
        let right = TestScratchDir::new();
        let name = "same&name";
        let editor = left.file(name);
        let viewer = right.file(name);
        fs::write_bytes(&editor, b"left").unwrap();
        fs::write_bytes(&viewer, b"right").unwrap();
        let mut app = App::fresh(left.0.clone(), right.0.clone());
        app.left.files.position_on(name);
        press(&mut app, BaseKey::F(4));
        on_input(&mut app, Input::Paste("change ".into()));
        switch(&mut app, BaseKey::Home);
        press(&mut app, BaseKey::Tab);
        app.right.files.position_on(name);
        press(&mut app, BaseKey::F(3));
        press(&mut app, BaseKey::F(12));
        let Some(Modal::List(menu)) = app.modal.last() else { panic!("expected window menu") };
        assert_eq!(menu.cursor, 2);
        for (item, kind, path, dirty) in [
            (&menu.items[0], "Panels", &viewer, false),
            (&menu.items[1], "Edit", &editor, true),
            (&menu.items[2], "View", &viewer, false),
        ] {
            let label = crate::interf::strip_hotkey(&item.label);
            assert!(label.contains(kind), "{label}");
            assert!(label.ends_with(path.to_str().unwrap()), "{label}");
            assert_eq!(label.contains("* "), dirty);
        }
    }

    #[test]
    fn window_menu_preserves_editor_buffer_when_panels_are_activated() {
        let root = TestScratchDir::new();
        let path = root.file("draft.txt");
        fs::write_bytes(&path, b"tail").unwrap();
        let mut app = App::fresh(root.0.clone(), root.0.clone());
        app.left.files.position_on("draft.txt");
        press(&mut app, BaseKey::F(4));
        on_input(&mut app, Input::Paste("one ".into()));
        switch(&mut app, BaseKey::Home);
        press(&mut app, BaseKey::F(12));
        let Modal::List(menu) = app.modal.last().unwrap() else { panic!("expected window menu") };
        assert_eq!(menu.items.len(), 2);
        assert_eq!(menu.items[1].label.matches('*').count(), 1);
        press(&mut app, BaseKey::End);
        press(&mut app, BaseKey::Enter);
        on_input(&mut app, Input::Paste("two ".into()));
        assert_eq!(fs::read_bytes(&path).unwrap(), b"tail");
        press(&mut app, BaseKey::F(2));
        assert_eq!(fs::read_bytes(&path).unwrap(), b"one two tail");
    }

    #[test]
    fn f6_preserves_dirty_editor_on_cancel_and_failed_switch() {
        let root = TestScratchDir::new();
        let path = root.file("draft");
        fs::write_bytes(&path, b"original").unwrap();
        let mut app = App::fresh(root.0.clone(), root.0.clone());
        app.left.files.position_on("draft");
        press(&mut app, BaseKey::F(4));
        on_input(&mut app, Input::Paste("new ".into()));
        press(&mut app, BaseKey::F(6));
        assert!(matches!(app.modal.last(), Some(Modal::Ask(_))));
        press(&mut app, BaseKey::Esc);
        assert!(matches!(app.screens.last(), Some(Screen::Editor(ed)) if ed.dirty && ed.col == 4));
        assert_eq!(fs::read_bytes(&path).unwrap(), b"original");
        press(&mut app, BaseKey::F(6));
        press(&mut app, BaseKey::Enter);
        assert!(matches!(app.screens.last(), Some(Screen::Viewer(_))));
        assert_eq!(fs::read_bytes(&path).unwrap(), b"new original");

        // File switching preserves embedded NUL characters.
        fs::write_bytes(&path, b"a\0b").unwrap();
        press(&mut app, BaseKey::F(6));
        assert!(matches!(app.screens.last(), Some(Screen::Editor(ed)) if ed.lines[0] == "a\0b"));
    }

    #[test]
    fn f6_discard_views_disk_and_new_editor_saves_before_view() {
        let root = TestScratchDir::new();
        let path = root.file("draft");
        let mut app = App::fresh(root.0.clone(), root.0.clone());
        actions::edit_path(&mut app, &path);
        on_input(&mut app, Input::Paste("first".into()));
        press(&mut app, BaseKey::F(6));
        assert_eq!(fs::read_bytes(&path).unwrap(), b"first");
        press(&mut app, BaseKey::F(6));
        on_input(&mut app, Input::Paste("unsaved".into()));
        press(&mut app, BaseKey::F(6));
        press(&mut app, BaseKey::Right);
        press(&mut app, BaseKey::Enter);
        assert!(matches!(app.screens.last(), Some(Screen::Viewer(v)) if v.lines[0] == "first"));
        assert_eq!(fs::read_bytes(&path).unwrap(), b"first");
    }

    #[test]
    fn f6_missing_or_replaced_file_keeps_the_current_screen() {
        let root = TestScratchDir::new();
        let path = root.file("switch.txt");
        fs::write_bytes(&path, b"disk").unwrap();
        let mut app = App::fresh(root.0.clone(), root.0.clone());
        app.left.files.position_on("switch.txt");
        press(&mut app, BaseKey::F(3));
        fs::remove_file(&path).unwrap();
        press(&mut app, BaseKey::F(6));
        assert!(matches!(app.screens.last(), Some(Screen::Viewer(_))));
        assert!(!app.modal.is_empty());
        press(&mut app, BaseKey::Enter);
        fs::write_bytes(&path, b"again").unwrap();
        press(&mut app, BaseKey::F(6));
        on_input(&mut app, Input::Paste("keep ".into()));
        fs::remove_file(&path).unwrap();
        press(&mut app, BaseKey::F(6));
        press(&mut app, BaseKey::Esc);
        assert!(!path.exists());
        assert!(matches!(app.screens.last(), Some(Screen::Editor(ed)) if ed.dirty));
        press(&mut app, BaseKey::F(6));
        fs::create_dir(&path).unwrap();
        press(&mut app, BaseKey::Enter);
        assert!(matches!(app.screens.last(), Some(Screen::Editor(ed)) if ed.dirty));
        assert!(!app.modal.is_empty());
    }

    #[test]
    fn ctrl_f10_locates_open_file_on_existing_panel_without_losing_marks() {
        let left = TestScratchDir::new();
        let right = TestScratchDir::new();
        for name in ["keep", "target"] { fs::write_bytes(&right.file(name), b"x").unwrap(); }
        let mut app = App::fresh(left.0.clone(), right.0.clone());
        app.right.files.select_mask("keep", true, false);
        app.right.files.position_on("keep");
        actions::edit_path(&mut app, &right.file("target"));
        on_input(&mut app, Input::Paste("draft".into()));
        let locate = Input::Key(Key { base: BaseKey::F(10), ctrl: true, alt: false, shift: false });
        on_input(&mut app, locate.clone());
        assert!(matches!(app.screens.last(), Some(Screen::Editor(ed)) if ed.dirty));
        assert_eq!(app.active, SideId::Right);
        assert_eq!(app.right.files.current().unwrap().info.name, "target");
        assert!(app.right.files.is_selected_name("keep"));
        switch(&mut app, BaseKey::Home);
        actions::open_viewer(&mut app, &right.file("target"));
        app.right.files.position_on("keep");
        on_input(&mut app, locate);
        assert!(matches!(app.screens.last(), Some(Screen::Viewer(_))));
        assert_eq!(app.right.files.current().unwrap().info.name, "target");
        assert!(app.right.files.is_selected_name("keep"));
    }

    #[test]
    fn ctrl_f10_avoids_temporary_paths_and_tracks_a_successful_save_as() {
        let root = TestScratchDir::new();
        let temporary = TestScratchDir::new();
        let source = temporary.file("member");
        let saved = root.file("saved-member");
        fs::write_bytes(&source, b"member").unwrap();
        fs::write_bytes(&root.file("other"), b"x").unwrap();
        let mut app = App::fresh(root.0.clone(), root.0.clone());
        app.left.files.position_on("other");
        actions::edit_path(&mut app, &source);
        let Some(Screen::Editor(ed)) = app.screens.last_mut() else { panic!() };
        ed.temporary_source = true;
        let key = Input::Key(Key { base: BaseKey::F(10), ctrl: true, alt: false, shift: false });
        on_input(&mut app, key.clone());
        assert_eq!(app.left.files.current().unwrap().info.name, "other");
        let Some(Screen::Editor(ed)) = app.screens.last_mut() else { panic!() };
        assert!(ed.save_as(root.0.clone()).is_err());
        assert_eq!(ed.path, source);
        ed.save_as(saved).unwrap();
        on_input(&mut app, key);
        assert_eq!(app.left.files.current().unwrap().info.name, "saved-member");
    }

    #[test]
    fn failed_editor_backup_preserves_original_and_editable_buffer() {
        let root = TestScratchDir::new();
        let path = root.file("notes");
        let backup = root.file("notes.bak");
        fs::write_bytes(&path, b"original").unwrap();
        fs::hard_link(&path, &backup).unwrap();
        let mut app = App::fresh(root.0.clone(), root.0.clone());
        app.config.editor_backup = true;
        actions::edit_path(&mut app, &path);
        on_input(&mut app, Input::Paste("draft ".into()));
        press(&mut app, BaseKey::F(2));
        assert!(!app.modal.is_empty());
        assert!(matches!(app.screens.last(), Some(Screen::Editor(ed)) if ed.dirty));
        assert_eq!(fs::read_bytes(&path).unwrap(), b"original");
        assert_eq!(fs::read_bytes(&backup).unwrap(), b"original");
    }

    #[test]
    fn quitting_panels_checks_hidden_editors_for_unsaved_work() {
        let root = TestScratchDir::new();
        let path = root.file("unsaved.txt");
        fs::write_bytes(&path, b"original").unwrap();
        let mut app = App::fresh(root.0.clone(), root.0.clone());
        app.config.confirm_quit = false;
        app.config.auto_save = false;
        app.left.files.position_on("unsaved.txt");
        press(&mut app, BaseKey::F(4));
        on_input(&mut app, Input::Paste("draft ".into()));
        switch(&mut app, BaseKey::Home);
        press(&mut app, BaseKey::F(10));
        assert!(!app.quit);
        assert!(matches!(app.modal.last(), Some(Modal::Ask(_))));
        press(&mut app, BaseKey::Esc);
        assert!(matches!(app.screens.last(), Some(Screen::Editor(e)) if e.dirty));
        assert_eq!(fs::read_bytes(&path).unwrap(), b"original");
        switch(&mut app, BaseKey::Home);
        press(&mut app, BaseKey::F(10));
        press(&mut app, BaseKey::Enter);
        assert!(app.quit);
        assert_eq!(fs::read_bytes(&path).unwrap(), b"draft original");
    }
}

#[cfg(test)]
mod keybar_tests;

#[cfg(test)]
mod history_activation_tests {
    use super::*;

    fn key(app: &mut App, base: BaseKey, ctrl: bool, alt: bool) {
        on_input(app, Input::Key(Key { base, ctrl, alt, shift: false }));
    }

    #[test]
    fn command_history_enter_runs_and_ctrl_enter_restores_literal_draft() {
        let dir = crate::platform::fs::TestScratchDir::new();
        let mut app = App::fresh(dir.0.clone(), dir.0.clone());
        app.config.history_cmd.push("printf 'A&B'".into());
        for run in [false, true] {
            key(&mut app, BaseKey::F(8), false, true);
            let Some(Modal::List(menu)) = app.modal.last() else { panic!("expected command history") };
            assert_eq!(crate::interf::strip_hotkey(&menu.items[menu.cursor].label), "printf 'A&B'");
            key(&mut app, BaseKey::Char('b'), false, false);
            assert!(matches!(app.modal.last(), Some(Modal::List(_))));
            key(&mut app, BaseKey::Enter, !run, false);
            if run {
                let cmd = app.shell.take().unwrap();
                assert_eq!(cmd.line, "printf 'A&B'");
                assert_eq!(cmd.cwd, dir.0);
                assert!(app.cmdline.text.is_empty());
            } else {
                assert!(app.shell.is_none());
                assert_eq!(app.cmdline.text, "printf 'A&B'");
            }
        }
    }

    #[test]
    fn ctrl_enter_on_path_histories_replaces_draft_without_changing_panel_or_screen() {
        let dir = crate::platform::fs::TestScratchDir::new();
        let other = crate::platform::fs::TestScratchDir::new();
        let mut app = App::fresh(dir.0.clone(), other.0.clone());
        let missing = other.file("missing & file");
        app.config.history_view.push(missing.clone());
        app.config.history_folder.push(other.0.clone());
        for (f, path) in [(11, missing), (12, other.0.clone())] {
            app.cmdline.insert("old");
            key(&mut app, BaseKey::F(f), false, true);
            key(&mut app, BaseKey::Enter, true, false);
            assert_eq!(app.cmdline.text, path.to_string_lossy());
            assert_eq!(app.work_dir(), dir.0);
            assert!(app.screens.is_empty() && app.shell.is_none());
        }
    }

    #[cfg(unix)]
    #[test]
    fn path_history_opens_raw_names_in_viewer_or_editor_and_passive_panel() {
        use std::os::unix::ffi::OsStrExt;
        let dir = crate::platform::fs::TestScratchDir::new();
        let other = crate::platform::fs::TestScratchDir::new();
        let folder = other.0.join(std::ffi::OsStr::from_bytes(b"raw-\xff"));
        let file = folder.join("entry");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(&file, b"remembered").unwrap();
        let mut app = App::fresh(dir.0.clone(), other.0.clone());
        app.config.history_folder.push(folder.clone());
        app.config.history_view.push(file.clone());
        key(&mut app, BaseKey::F(12), false, true);
        on_input(&mut app, Input::Key(Key { base: BaseKey::Enter, ctrl: true, alt: false, shift: true }));
        assert_eq!(app.active, SideId::Left);
        assert!(matches!(&app.right.files.place, crate::filelist::Place::Dir(path) if path == &folder));
        for shortcut in [BaseKey::F(3), BaseKey::F(4)] {
            key(&mut app, BaseKey::F(11), false, true);
            key(&mut app, shortcut, false, false);
            match app.screens.last() {
                Some(Screen::Viewer(v)) if shortcut == BaseKey::F(3) => assert_eq!(v.path, file),
                Some(Screen::Editor(e)) if shortcut == BaseKey::F(4) => assert_eq!(e.path, file),
                _ => panic!("history key did not open its document"),
            };
            key(&mut app, BaseKey::F(10), false, false);
        }
    }
}

#[cfg(test)]
mod position_tests {
    use super::*;
    use crate::platform::fs::TestScratchDir;

    fn bookmark(app: &mut App, digit: char, store: bool) {
        let mut key = Key::char(digit);
        key.ctrl = true;
        key.shift = store;
        on_input(app, Input::Key(key));
    }

    #[test]
    fn editor_bookmarks_and_last_cursor_round_trip_independently_by_exact_path() {
        let dir = TestScratchDir::new();
        for name in ["report", "Report"] {
            std::fs::write(dir.file(name), "zero\none\ntwo\nthree").unwrap();
        }
        let mut app = App::fresh(dir.0.clone(), dir.0.clone());
        app.config.live_history_db = Some(dir.file("far.db"));
        app.left.files.position_on("report");
        let press = |app: &mut App, base| on_input(app, Input::Key(Key::plain(base)));
        press(&mut app, BaseKey::F(4));
        press(&mut app, BaseKey::Down);
        press(&mut app, BaseKey::Right);
        bookmark(&mut app, '7', true);
        press(&mut app, BaseKey::Down);
        press(&mut app, BaseKey::F(10));
        press(&mut app, BaseKey::F(4));
        assert!(matches!(app.screens.last(), Some(Screen::Editor(ed)) if (ed.row,ed.col)==(2,1)));
        bookmark(&mut app, '7', false);
        assert!(matches!(app.screens.last(), Some(Screen::Editor(ed)) if (ed.row,ed.col)==(1,1)));
        press(&mut app, BaseKey::F(10));
        app.left.files.position_on("Report");
        press(&mut app, BaseKey::F(4));
        bookmark(&mut app, '7', false);
        assert!(matches!(app.screens.last(), Some(Screen::Editor(ed)) if (ed.row,ed.col)==(0,0)));
        press(&mut app, BaseKey::F(10));
        app.config.editor.save_pos = false;
        app.left.files.position_on("report");
        press(&mut app, BaseKey::F(4));
        assert!(matches!(app.screens.last(), Some(Screen::Editor(ed)) if ed.row == 0));
        bookmark(&mut app, '7', false);
        assert!(matches!(app.screens.last(), Some(Screen::Editor(ed)) if (ed.row,ed.col)==(1,1)));
    }

    #[test]
    fn viewer_bookmark_and_top_position_survive_closing_the_viewer() {
        let dir = TestScratchDir::new();
        std::fs::write(dir.file("text"), (0..100).map(|n| format!("line {n}\n")).collect::<String>()).unwrap();
        let mut app = App::fresh(dir.0.clone(), dir.0.clone());
        app.config.live_history_db = Some(dir.file("far.db"));
        app.left.files.position_on("text");
        let press = |app: &mut App, base| on_input(app, Input::Key(Key::plain(base)));
        press(&mut app, BaseKey::F(3));
        press(&mut app, BaseKey::Down);
        bookmark(&mut app, '9', true);
        press(&mut app, BaseKey::Down);
        press(&mut app, BaseKey::F(10));
        press(&mut app, BaseKey::F(3));
        assert!(matches!(app.screens.last(), Some(Screen::Viewer(v)) if v.top == 2));
        bookmark(&mut app, '9', false);
        assert!(matches!(app.screens.last(), Some(Screen::Viewer(v)) if v.top == 1));
    }
}

#[cfg(test)]
mod position_edit_tests {
    use super::*;
    use crate::platform::fs::TestScratchDir;

    fn key(app: &mut App, base: BaseKey, ctrl: bool, shift: bool) {
        on_input(app, Input::Key(Key {base,ctrl,shift,alt:false}));
    }

    #[test]
    fn numbered_bookmark_tracks_line_splits_and_undo_without_changing_file_text() {
        let scratch = TestScratchDir::new();
        std::fs::write(scratch.file("test"), b"one\ntwo\nthree").unwrap();
        let mut app=App::fresh(scratch.0.clone(),scratch.0.clone());
        app.left.files.position_on("test");
        key(&mut app, BaseKey::F(4), false,false);
        key(&mut app, BaseKey::Down,false,false);
        key(&mut app, BaseKey::Char('4'),true,true);
        key(&mut app, BaseKey::Enter,false,false);
        key(&mut app, BaseKey::Home,true,false);
        key(&mut app, BaseKey::Char('4'),true,false);
        assert!(matches!(app.screens.last(),Some(Screen::Editor(ed)) if ed.row==2 && ed.lines[ed.row]=="two"));
        key(&mut app, BaseKey::Char('z'),true,false);
        key(&mut app, BaseKey::Char('4'),true,false);
        assert!(matches!(app.screens.last(),Some(Screen::Editor(ed)) if ed.row==1 && ed.lines[ed.row]=="two"));
    }

    #[test]
    fn f6_transfers_top_line_through_multibyte_text_and_mixed_line_endings() {
        let scratch=TestScratchDir::new();
        let text=(0..100).map(|n| format!("α {n}{}", if n%2==0 {"\r\n"} else {"\n"})).collect::<String>();
        std::fs::write(scratch.file("source"),text).unwrap();
        let mut app=App::fresh(scratch.0.clone(),scratch.0.clone());
        app.left.files.position_on("source");
        key(&mut app,BaseKey::F(3),false,false);
        for _ in 0..7 {key(&mut app,BaseKey::Down,false,false);}
        key(&mut app,BaseKey::F(6),false,false);
        assert!(matches!(app.screens.last(),Some(Screen::Editor(ed)) if ed.row==7 && ed.top==7));
        if let Some(Screen::Editor(ed))=app.screens.last_mut(){ed.row=14;ed.top=11;}
        key(&mut app,BaseKey::F(6),false,false);
        assert!(matches!(app.screens.last(),Some(Screen::Viewer(v)) if v.top==11));
    }
}
