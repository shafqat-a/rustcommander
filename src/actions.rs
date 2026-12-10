//! Commands behind Far's keys and menus. Dialogs collect input; jobs do the work.

use std::path::{Path, PathBuf};

use crate::archive;
use crate::config::{self, SortBy};
use crate::dizlist::FlushOutcome;
use crate::editor::Editor;
use crate::encoding::Encoding;
use crate::filelist::{self, Entry, FileList, Place};
use crate::findfile::FindQuery;
use crate::helptext::{Help, Topic};
use crate::jobs::{self, Job, OverwriteChoice};
use crate::menus;
use crate::platform::{self, fs};
use crate::state::{App, PanelView, PendingDescription, Screen, ShellCmd, SideId};
use crate::viewer::Viewer;
use crate::widgets::{
    Done, HighlightCmd, HistoryPathAction, Message, Modal, ModeCmd, VItem, VMenu,
};

#[cfg(not(target_os = "linux"))]
use crate::widgets::{edit_field, Button, Field, Form};

pub fn menu_bar(app: &mut App) {
    app.modal.push(Modal::Menu(menus::main_menu(app)));
}

pub fn last_menu_bar(app: &mut App) {
    let mut menu = menus::main_menu(app);
    if let Some(id) = &app.last_menu {
        for (i, tab) in menu.tabs.iter_mut().enumerate() {
            if let Some(row) = tab
                .items
                .iter()
                .position(|item| &item.id == id && !item.disabled)
            {
                menu.current = i;
                tab.cursor = row;
                break;
            }
        }
    }
    menu.submenu_open = true;
    app.modal.push(Modal::Menu(menu));
}

fn save_panel_mode_and_refresh(
    app: &mut App,
    db: &crate::configdb::ConfigDb,
    slot: config::PanelModeSlot,
    mode: &config::PanelMode,
) -> std::io::Result<()> {
    config::save_panel_mode(db, slot, mode)?;
    if matches!(slot, config::PanelModeSlot::Predefined(_)) {
        app.config.panel_modes = (0..10)
            .map(|id| config::load_panel_mode(db, config::PanelModeSlot::Predefined(id)))
            .collect();
        app.left.files.opt.panel_modes = app.config.panel_modes.clone();
        app.right.files.opt.panel_modes = app.config.panel_modes.clone();
        crate::input::ensure_file_visible(app, SideId::Left);
        crate::input::ensure_file_visible(app, SideId::Right);
    }
    Ok(())
}

#[cfg(test)]
mod mode_live_tests {
    use super::*;
    use crate::configdb::ConfigDb;
    use crate::platform::{env, fs};

    #[test]
    fn live_group_edits_recompile_both_panels_and_keep_other_profiles_isolated() {
        use crate::filefilterparams::{FilterArea, FileFilterParams, FFF_INCLUDE, DEFAULT_SORT_GROUP};
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = env::temp_dir().join(format!("rc-live-masks-{stamp}"));
        let files = dir.join("files");
        std::fs::create_dir_all(&files).unwrap();
        for name in ["a.old", "z.new"] { std::fs::write(files.join(name), []).unwrap(); }
        let db = ConfigDb::open_at(&dir.join("primary.db")).unwrap();
        let other_db = ConfigDb::open_at(&dir.join("other.db")).unwrap();
        let mut app = App::fresh(files.clone(), files.clone());
        let mut other = App::fresh(files.clone(), files);
        config::insert_mask_group(&other_db, "mine", "*.old").unwrap();
        refresh_mask_groups(&mut other, &other_db).unwrap();
        let mut rule = FileFilterParams::default();
        rule.set_mask(true, "<mine>");
        rule.set_flags(FilterArea::PanelLeft, FFF_INCLUDE);
        rule.set_flags(FilterArea::PanelRight, FFF_INCLUDE);
        std::sync::Arc::make_mut(&mut app.config.panel_filters).rules.push(rule.clone());
        rule.sort_group = 7;
        app.config.sort_group_rules = vec![rule];
        let highlight = config::HighlightRule { mask: "<mine>".into(), ..Default::default() };
        for (pattern, visible) in [("*.old", "a.old"), ("*.new", "z.new")] {
            config::insert_mask_group(&db, "mine", pattern).unwrap();
            refresh_mask_groups(&mut app, &db).unwrap();
            let highlighted = highlight.filter_params_with_groups(&app.config.mask_groups);
            let now = std::time::SystemTime::now();
            for side in [&mut app.left, &mut app.right] {
                let list = &mut side.files;
                list.opt.group_sort = true;
                list.rebuild_view();
                let names: Vec<_> = list.view.iter().map(|&i| &list.entries[i])
                    .filter(|e| !e.is_up).map(|e| e.info.name.as_str()).collect();
                assert_eq!(names, [visible]);
                for entry in list.entries.iter().filter(|e| !e.is_up) {
                    let file = crate::filefilterparams::FilterFile::from_file_info(&entry.info);
                    let matches = file.name == visible;
                    assert_eq!(highlighted.file_in_filter(&file, now), matches);
                    assert_eq!(entry.sort_group, if matches { 7 } else { DEFAULT_SORT_GROUP });
                }
            }
        }
        assert!(other.left.files.select_mask("<mine>", true, false));
        let marked: Vec<_> = other.left.files.entries.iter().filter(|e| e.selected).map(|e| &e.info.name).collect();
        assert_eq!(marked, ["a.old"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn update_highlighting_after_save_refreshes_both_panels_and_keeps_selection() {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = env::temp_dir().join(format!("rc-highlight-update-{stamp}"));
        let left = dir.join("left");
        let right = dir.join("right");
        for root in [&left, &right] {
            fs::create_dir(root).unwrap();
            fs::write_bytes(&root.join("keep"), b"x").unwrap();
        }
        let db = ConfigDb::open_at(&dir.join("far.db")).unwrap();
        let mut app = App::fresh(left.clone(), right.clone());
        for side in [&mut app.left, &mut app.right] {
            side.files.position_on("keep");
            side.files.toggle_select(true);
        }
        for root in [&left, &right] {
            fs::write_bytes(&root.join("new.log"), b"x").unwrap();
        }
        let rule = config::HighlightRule::from_form(&["*.log".into(), "!".into(), "12".into()], &[false]);
        save_highlights_and_refresh(&mut app, &db, vec![rule]).unwrap();
        assert_eq!(app.config.highlights[0].mark, "!");
        for side in [&app.left, &app.right] {
            assert!(side.files.entries.iter().any(|entry| entry.info.name == "new.log"));
            assert!(side.files.current().unwrap().selected);
        }
        drop(db);
        let reopened = ConfigDb::open_at(&dir.join("far.db")).unwrap();
        assert_eq!(config::load_highlights(&reopened).unwrap().unwrap()[0].mark, "!");
        drop(reopened);
        fs::remove_tree(&dir).unwrap();
    }

    #[test]
    fn saving_predefined_mode_updates_both_live_panels_and_viewports() {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("rc-live-mode-{n}"));
        fs::create_dir(&dir).unwrap();
        for i in 0..40 {
            fs::write_bytes(&dir.join(format!("item{i:02}")), b"x").unwrap();
        }
        let db = ConfigDb::open_at(&dir.join("test.db")).unwrap();
        let mut app = App::fresh(dir.clone(), dir.clone());
        app.cols = 90;
        app.rows = 15;
        app.left.files.mode = 3;
        app.right.files.mode = 3;
        app.left.files.cursor = 30;
        app.right.files.cursor = 30;
        let mode = config::PanelMode::from_form(
            &[
                String::new(),
                "N,N".into(),
                String::new(),
                "N".into(),
                String::new(),
            ],
            &[true, false, false, false, false, false],
        );
        save_panel_mode_and_refresh(&mut app, &db, config::PanelModeSlot::Predefined(3), &mode)
            .unwrap();
        assert_eq!(app.config.panel_modes[3].column_titles, "N,N");
        assert_eq!(app.left.files.panel_mode().columns.len(), 2);
        assert_eq!(app.right.files.panel_mode().columns.len(), 2);
        assert!(app.left.files.panel_mode().full_screen);
        assert!(app.right.files.panel_mode().full_screen);
        let rect = crate::draw::layout(&app, ratatui::layout::Rect::new(0, 0, app.cols, app.rows))
            .left
            .unwrap();
        let rows = crate::draw::file_rows(rect, &app.config.panel);
        let stripes = app
            .left
            .files
            .columns_count(rect.width.saturating_sub(2) as usize);
        assert!(app.left.files.cursor >= app.left.files.scroll);
        assert!(app.left.files.cursor < app.left.files.scroll + rows * stripes);
        fs::remove_tree(&dir).unwrap();
    }
}

pub fn run_menu(app: &mut App, id: &str) {
    // These commands still require a file-list source.
    if app.active_side().view == PanelView::Tree && matches!(id,
        "add" | "extract" | "apply" | "describe"
    ) {
        return;
    }
    if let Some(rest) = id.strip_prefix("left.") {
        panel_cmd(app, SideId::Left, rest);
        return;
    }
    if let Some(rest) = id.strip_prefix("right.") {
        panel_cmd(app, SideId::Right, rest);
        return;
    }
    match id {
        "view" => panel_document(app, false, false),
        "edit" => panel_document(app, true, false),
        "copy" => transfer_dialog(app, false),
        "move" => transfer_dialog(app, true),
        "link" => crate::links::open(app),
        "mkdir" => crate::mkdir::open(app),
        "delete" => delete_dialog(app, DeleteMode::Configured),
        "tree.delete.permanent" if app.active_side().view == PanelView::Tree => delete_dialog(app, DeleteMode::Permanent),
        "wipe" => delete_dialog(app, DeleteMode::Wipe),
        "add" => add_archive_dialog(app),
        "extract" => extract_selected(app),
        "arc" => app.modal.push(Modal::List(archive_menu())),
        #[cfg(target_os = "linux")]
        "attr" => crate::file_attributes::open(app),
        #[cfg(not(target_os = "linux"))]
        "attr" => attr_dialog(app),
        "apply" => apply_dialog(app),
        "describe" => describe_dialog(app),
        "select" => select_dialog(app, true),
        "unselect" => select_dialog(app, false),
        "invert" => {
            let folders = app.config.select_folders;
            app.active_side_mut().files.invert_selection(folders);
        }
        "restore" => {
            app.active_side_mut().files.restore_previous_selection();
        }
        "find" => find_dialog(app),
        "history" => crate::command_history::open(app),
        "video" => app.toggle_video(),
        "findfolder" => crate::tree::open_picker(app, crate::tree::PickerRoot::Active),
        "viewhs" => app.modal.push(Modal::List(menus::path_menu(
            "history.view",
            "View history",
            &app.config.history_view,
        ))),
        "foldhs" => app.modal.push(Modal::List(menus::path_menu(
            "history.folder",
            "Folder history",
            &app.config.history_folder,
        ))),
        "swap" => {
            if app.left.visible || app.right.visible {
                std::mem::swap(&mut app.left, &mut app.right);
                app.active = app.active.other();
                crate::filtermenu::swap_panels(app);
            }
        }
        "togglepanels" => app.toggle_panels(),
        "compare" => compare(app, false),
        "usermenu" => edit_user_menu(app),
        "assoc" => assoc_menu(app),
        "shortcuts" => shortcut_menu(app),
        "filter" => crate::filtermenu::open(app),
        "plugins" => app.modal.push(Modal::List(menus::plugin_menu(app))),
        "screens" => app.modal.push(Modal::List(menus::screen_menu(app))),
        "procs" => open_procs(app, app.active),
        "hotplug" => hotplug(app),
        "restore-size" => {
            app.config.width_decrement = Some(0);
            app.config.height_decrements = [0; 2];
            crate::input::ensure_panel_cursors_visible(app);
        }
        "save" => match app.save() {
            Ok(()) => info(app, "Save setup", "Setup saved."),
            Err(err) => warn(app, "Save setup", &err),
        },
        "opt.system" => system_settings(app),
        "opt.panel" => panel_settings(app),
        "opt.tree" => tree_settings(app),
        "opt.interface" => interface_settings(app),
        "opt.language" => language_menu(app),
        #[cfg(target_os = "linux")]
        "opt.plugcfg" if !app.native_plugins.is_empty() => crate::plugin_menu::configuration(app),
        "opt.plugcfg" | "plugins.builtins" => flags(
            app,
            "opt.plugcfg",
            "Plugins",
            vec![
                ("&Temporary panel", app.config.plugin_temp),
                ("&Process list", app.config.plugin_proc),
                ("&Hello sample", app.config.plugin_hello),
            ],
        ),
        "opt.plugman" => plugins_manager_settings(app),
        "opt.dialog" => dialog_settings(app),
        "opt.vmenu" => vmenu_settings(app),
        "opt.cmdline" => cmdline_settings(app),
        "opt.complete" => autocomplete_settings(app),
        "opt.info" => info_panel_settings(app),
        "opt.masks" => mask_groups_menu(app),
        "opt.confirm" => confirmations_settings(app),
        "opt.modes" => open_panel_modes(app),
        "opt.desc" => diz_settings(app),
        "opt.folderinfo" => folder_info_settings(app),
        "opt.viewer" => viewer_settings(app),
        "opt.editor" => editor_settings(app),
        "opt.codepage" => code_page_menu(app),
        "opt.colors" => color_menu(app),
        "opt.highlight" => open_highlight(app),
        other => info(app, "Command", &format!("{other} is not available.")),
    }
}

fn panel_cmd(app: &mut App, side: SideId, cmd: &str) {
    if let Some(digit) = cmd.strip_prefix("mode.") {
        if let Ok(d) = digit.parse::<u8>() {
            let mode = filelist::mode_from_digit(d);
            let panel = app.side_mut(side);
            panel.files.set_view_mode(mode);
            panel.restore_files();
            crate::input::ensure_file_visible(app, side);
        }
        return;
    }
    match cmd {
        "info" => app.side_mut(side).change_view(PanelView::Info),
        "tree" => open_tree(app, side),
        "quick" => app.side_mut(side).change_view(PanelView::Quick),
        "sort" => open_sort_for(app, side),
        "longnames" => {
            let files = &mut app.side_mut(side).files;
            files.opt.short_names = !files.opt.short_names;
        }
        "toggle" => app.toggle_panel(side),
        "reread" => app.side_mut(side).files.reload(None),
        "drive" => app.modal.push(Modal::List(menus::app_drive_menu(app, side))),
        _ => {}
    }
}

pub fn toggle_auxiliary(app: &mut App, view: PanelView) {
    if !app.active_side().visible || (view == PanelView::Tree && app.config.tree.turn_off_completely) {
        return;
    }
    let id = if app.active_side().view == view { app.active } else { app.active.other() };
    if app.side(id).view == view {
        app.side_mut(id).restore_files();
    } else if view == PanelView::Tree {
        open_tree(app, id);
        if app.side(id).view != PanelView::Tree { return; }
    } else {
        app.side_mut(id).change_view(view);
    }
    app.side_mut(id).visible = true;
    crate::input::ensure_file_visible(app, id);
}

fn open_tree(app: &mut App, side: SideId) {
    crate::tree::open_panel(app, side);
}

fn open_procs(app: &mut App, side: SideId) {
    let list = crate::state::ProcList::load();
    let panel = app.side_mut(side);
    panel.change_view(PanelView::Procs);
    if panel.view == PanelView::Procs { panel.procs = list; }
}

pub(crate) fn panel_document(app: &mut App, editor: bool, alternate: bool) {
    let side = app.active_side();
    if side.view == PanelView::Files && matches!(side.files.place, Place::Dir(_)) {
        if let Some(entry) = side.files.current().filter(|e| e.is_file_target() && !e.info.is_dir).cloned() {
            let action = match (editor, alternate) {
                (false, false) => FileAction::View, (false, true) => FileAction::AlternateView,
                (true, false) => FileAction::Edit, (true, true) => FileAction::AlternateEdit,
            };
            if open_associations(app, &entry, action) { return; }
        }
        let (external, template) = if editor {
            (app.config.editor.use_external_editor, &app.config.editor.external_editor_name)
        } else {
            (app.config.viewer.use_external_viewer, &app.config.viewer.external_viewer_name)
        };
        if external != alternate && !template.trim().is_empty() {
            if let Some(entry) = app.active_side().files.current().filter(|e| e.is_file_target() && !e.info.is_dir) {
                let template = template.clone();
                queue_current_command(app, &template, entry.clone());
                return;
            }
        }
    }
    if editor {
        edit(app, false);
    } else {
        view(app);
    }
}

#[cfg(target_os="linux")]
fn open_native_document(app: &mut App, entry: &Entry, edit: bool) -> bool {
    use crate::platform::native_panel::transfer::Document;
    if let Place::Provider(p) = &app.active_side().files.place {
        if !entry.is_up
            && !entry.info.is_dir
            && p.native_panel()
                .is_some_and(|panel| panel.uses_real_names())
        {
            let path = Path::new(&entry.info.name);
            if path.is_absolute() {
                if edit {
                    open_editor(app, path);
                } else {
                    open_viewer(app, path);
                }
                return true;
            }
        }
    }
    let Some(result) = Document::extract(&app.active_side().files.place, entry, edit) else {
        return false;
    };
    let screen = result.and_then(|doc| {
        if edit {
            let mut ed = configured_editor(app, &doc.path, true, None)?;
            ed.plugin_document = Some(doc);
            Ok(Screen::Editor(ed))
        } else {
            let mut viewer = make_viewer(app, &doc.path)?;
            viewer.temporary_source = true;
            viewer.plugin_document = Some(doc);
            Ok(Screen::Viewer(viewer))
        }
    });
    match screen {
        Ok(screen) => app.screens.push(screen),
        Err(error) => warn(app, if edit { "Editor" } else { "Viewer" }, &error),
    }
    true
}

pub fn view(app: &mut App) {
    if app.active_side().view == PanelView::Tree { return; }
    let Some(entry) = app.active_side().files.current().cloned() else {
        return;
    };
    #[cfg(target_os="linux")]
    if open_native_document(app,&entry,false) {return;}
    if !entry.is_file_target() {
        return;
    }
    if entry.info.is_dir && entry.inner.is_none() {
        let mut count=jobs::plan_count(entry.info.path.clone());
        count.stats.follow_links=app.config.system.scan_junction;
        app.job=Some(Job::Count(count));
        return;
    }
    if entry.inner.is_some() {
        if let Some(path) = materialize(&entry) {
            match make_viewer(app, &path) {
                Ok(mut viewer) => {
                    viewer.temporary_source = true;
                    app.screens.push(Screen::Viewer(viewer));
                }
                Err(error) => warn(app, "Viewer", &error),
            }
        }
        return;
    }
    open_viewer(app, &entry.info.path);
    let files=&app.active_side().files;
    let names=files.view.iter().map(|&i| &files.entries[i])
        .filter(|e|e.is_file_target() && !e.info.is_dir && e.inner.is_none())
        .map(|e|e.info.path.clone()).collect();
    if let Some(Screen::Viewer(v))=app.screens.last_mut() {v.names=names;}
}

pub(crate) fn open_viewer(app: &mut App, path: &Path) {
    match configured_viewer(app, path) {
        Ok(v) => {
            app.remember_view(path);
            app.screens.push(Screen::Viewer(v));
        }
        Err(err) => warn(app, "Viewer", &err),
    }
}

pub fn edit(app: &mut App, create: bool) {
    if app.active_side().view == PanelView::Tree || (create && app.active_side().files.is_provider()) {
        return;
    }
    if create {
        let mut dialog = crate::dialog::DialogBuilder::new("newfile", "New file", 60);
        dialog.history_edit("&File name", "", "NewEdit", app.config.dialog.edit_history);
        let mut pages = vec![(-1, "Default".into())];
        pages.extend(Encoding::choices());
        dialog.value_combo("&Code page", pages, -1);
        dialog.ok_cancel_with("&Edit", "&Cancel");
        app.modal.push(Modal::Dialog(dialog.build()));
        return;
    }
    let Some(entry) = app.active_side().files.current().cloned() else {
        return;
    };
    if entry.is_up || entry.info.is_dir {
        return;
    }
    #[cfg(target_os="linux")]
    if open_native_document(app,&entry,true) {return;}
    if app.active_side().files.is_provider() {return;}
    if entry.inner.is_some() {
        if let Some(path) = materialize(&entry) {
            match configured_editor(app, &path, true, None) {
                Ok(mut editor) => {
                    editor.temporary_source = true;
                    app.screens.push(Screen::Editor(editor));
                }
                Err(error) => warn(app, "Editor", &error),
            }
        }
        return;
    }
    open_editor(app, &entry.info.path);
}

fn open_new_editor(app: &mut App, path: &Path, page: Option<Encoding>) {
    if !path.as_os_str().is_empty() && app.config.editor.use_external_editor && !app.config.editor.external_editor_name.trim().is_empty() {
        let command = app.config.editor.external_editor_name.clone();
        let directory = path.parent().map(Path::to_owned).unwrap_or_else(|| app.work_dir());
        if !fs::is_dir(&directory) || fs::is_dir(path) {
            warn(app, "Editor", "Enter a file name in a directory.");
            return;
        }
        queue_document_command(app, &command, path, directory);
    } else {
        match configured_editor(app, path, false, page) {
            Ok(ed) => app.screens.push(Screen::Editor(ed)),
            Err(err) => warn(app, "Editor", &err),
        }
    }
}

pub fn edit_path(app: &mut App, path: &Path) {
    open_editor(app, path);
}

fn open_editor(app: &mut App, path: &Path) {
    match configured_editor(app, path, false, None) {
        Ok(ed) => app.screens.push(Screen::Editor(ed)),
        Err(err) => warn(app, "Editor", &err),
    }
}

fn configured_editor(app: &App, path: &Path, temporary: bool, explicit: Option<Encoding>) -> Result<Editor, String> {
    let cached = if temporary || path.as_os_str().is_empty() { None } else {
        crate::poscache::editor_codepage(app, path).and_then(Encoding::from_id)
    };
    let settings = &app.config.editor;
    let override_page = explicit.or(cached);
    let mut editor = Editor::open_encoded(
        path, editor_tab_width(settings.tab_size), app.config.editor_backup, settings.auto_indent,
        override_page.or_else(|| Encoding::from_id(settings.default_code_page)),
        settings.auto_detect_code_page, override_page,
    )?;
    editor.configure_editing(settings);
    #[cfg(target_os = "linux")]
    { editor.native_plugins.clone_from(&app.native_plugins); }
    editor.temporary_source = temporary;
    if !temporary && !path.as_os_str().is_empty() { crate::poscache::restore_editor(app, &mut editor); }
    Ok(editor)
}

pub(crate) fn switch_to_editor(app: &mut App) {
    let Some(Screen::Viewer(viewer)) = app.screens.last() else { return };
    if !fs::is_file(&viewer.path) {
        warn(app, "Editor", "The file is missing or is not a regular file.");
        return;
    }
    let temporary_source = viewer.temporary_source;
    let byte = viewer.byte_position();
    let result = configured_editor(app, &viewer.path, temporary_source, Some(viewer.encoding));
    match result {
        Ok(mut editor) => {
            #[cfg(target_os="linux")]
            {editor.plugin_document.clone_from(&viewer.plugin_document);}
            editor.seek_view_position(byte);
            crate::poscache::save_current(app);
            *app.screens.last_mut().unwrap() = Screen::Editor(editor);
        }
        Err(error) => warn(app, "Editor", &error),
    }
}

pub(crate) fn request_editor_view(app: &mut App) {
    let Some(Screen::Editor(editor)) = app.screens.last() else { return };
    if editor.path.as_os_str().is_empty() { crate::editor::file_dialogs::save_for(app, "view"); return; }
    let present = fs::exists(&editor.path);
    if present && !fs::is_file(&editor.path) {
        warn(app, "Editor", "Cannot switch to a non-regular file.");
    } else if editor.exists && !present {
        ask(app, "editor.view.recreate", "Editor", vec!["The file is missing. Save it again?".into()],
            &["&Save", "&Cancel"], true);
    } else if !editor.exists && present {
        ask(app, "editor.view", "Editor", vec!["Another file was created at this path. Save changes over it?".into()],
            &["&Save", "&Don't save", "&Cancel"], true);
    } else if editor.dirty && editor.exists {
        ask(app, "editor.view", "Editor", vec!["Save changes before switching to the viewer?".into()],
            &["&Save", "&Don't save", "&Cancel"], true);
    } else {
        switch_to_viewer(app, !editor.exists);
    }
}

fn switch_to_viewer(app: &mut App, save: bool) {
    let Some(Screen::Editor(editor)) = app.screens.last_mut() else { return };
    if fs::exists(&editor.path) && !fs::is_file(&editor.path) {
        warn(app, "Editor", "The path no longer refers to a regular file.");
        return;
    }
    if save {
        if let Err(error) = editor.save() {
            warn(app, "Editor", &error);
            return;
        }
    }
    let pos = editor.view_position();
    let encoding = editor.encoding;
    let path = editor.path.clone();
    let temporary_source = editor.temporary_source;
    #[cfg(target_os="linux")]
    let plugin_document=editor.plugin_document.clone();
    let result=if temporary_source {make_viewer(app,&path)} else {configured_viewer(app,&path)};
    match result {
        Ok(mut viewer) => {
            if let Err(error) = viewer.set_encoding(encoding) { warn(app,"Viewer",&error); return; }
            viewer.seek_byte(pos);
            viewer.temporary_source = temporary_source;
            #[cfg(target_os="linux")]
            {viewer.plugin_document=plugin_document;}
            crate::poscache::save_current(app);
            *app.screens.last_mut().unwrap() = Screen::Viewer(viewer);
            if save { app.refresh_both(); }
        }
        Err(error) => warn(app, "Viewer", &error),
    }
}

fn editor_tab_width(tab_size: i64) -> usize {
    usize::try_from(tab_size).unwrap_or(0).max(1)
}

fn materialize(entry: &Entry) -> Option<PathBuf> {
    let inner = entry.inner.clone()?;
    let dest = platform::env::temp_dir().join(format!("rc-view-{}", entry.info.name));
    archive::extract_one(&entry.info.path, &inner, &dest).ok()?;
    Some(dest)
}

fn operation_targets(app: &mut App, destructive: bool) -> Vec<Entry> {
    app.pending_tree_target = None;
    if app.active_side().view != PanelView::Tree {
        return app.active_side_mut().files.job_targets();
    }
    match crate::tree::OperationTarget::capture(app, destructive) {
        Ok(Some(target)) => {
            let entry = target.entry.clone();
            app.pending_tree_target = Some(target);
            vec![entry]
        }
        Ok(None) => Vec::new(),
        Err(err) => {
            warn(app, "Tree", &err.to_string());
            Vec::new()
        }
    }
}

fn confirmed_targets(app: &mut App) -> Option<(Vec<Entry>, Option<crate::tree::OperationTarget>)> {
    if app.active_side().view == PanelView::Tree {
        let target = app.pending_tree_target.take()?;
        Some((vec![target.entry.clone()], Some(target)))
    } else {
        Some((app.active_side_mut().files.job_targets(), None))
    }
}

#[cfg(target_os = "linux")]
fn archive_selection(app: &mut App) -> Vec<Entry> {
    let files = &mut app.active_side_mut().files;
    files.reset_selection(false);
    let mut entries = Vec::new();
    while let Some(entry) = files.next_selected() {
        if !entry.is_up && entry.provider.is_some() { entries.push(entry.clone()); }
    }
    entries
}

pub fn transfer_dialog(app: &mut App, moving: bool) {
    #[cfg(target_os = "linux")]
    if !moving && app.active_side().view == PanelView::Files
        && matches!(app.side(app.active.other()).files.place, Place::Dir(_))
        && matches!(&app.active_side().files.place, Place::Provider(p) if p.native_panel().and_then(|n| n.archive_path()).is_some())
    {
        let entries = archive_selection(app);
        if !entries.is_empty() {
            let prompt = if entries.len() == 1 { format!("Extract {} to", entries[0].info.name) }
                else { format!("Extract {} items to", entries.len()) };
            let dest = platform::path::display(&app.other_dir());
            app.modal.push(Modal::Dialog(text_dialog("archive.extract", "Extract", &prompt, &dest, "&Extract", "&Cancel")));
        }
        return;
    }
    #[cfg(target_os = "linux")]
    if !moving
        && matches!(app.active_side().files.place, Place::Dir(_))
        && app.active_side().view == PanelView::Files
        && matches!(&app.side(app.active.other()).files.place, Place::Provider(p) if p.native_panel().is_some())
    {
        let targets = app.active_side_mut().files.job_targets();
        if !targets.is_empty() {
            let passive = &app.side(app.active.other()).files;
            let mut lines = vec![format!("Copy {} item(s) to {}?", targets.len(), passive.place.title())];
            if matches!(&passive.place, Place::Provider(p) if p.native_panel().and_then(|n| n.archive_path()).is_some())
                && targets.iter().any(|source| passive.entries.iter().any(|dst| dst.info.name == source.info.name))
            {
                lines.push("Existing archive members with matching names will be replaced.".into());
            }
            ask(app, "plugin.put", "Copy to plugin panel", lines, &["&Copy", "&Cancel"], false);
        }
        return;
    }
    if (app.active_side().view != PanelView::Tree && app.active_side().files.is_provider())
        || app.side(app.active.other()).files.is_provider()
    {
        return;
    }
    app.current_transfer = None;
    let targets = operation_targets(app, moving);
    if targets.is_empty() {
        return;
    }
    let dest = platform::path::display(&app.other_dir());
    let dest = if !moving && dest.contains([',', ';']) {
        format!("\"{dest}\"")
    } else {
        dest
    };
    show_transfer_dialog(app, moving, &targets, &dest);
}

pub(crate) fn transfer_current(app: &mut App, moving: bool) {
    let side = app.active_side_mut();
    if side.view != PanelView::Files || !matches!(side.files.place, Place::Dir(_)) { return; }
    side.files.reset_selection(true);
    let Some(entry) = side.files.next_selected().filter(|entry| entry.is_file_target()).cloned() else {
        return;
    };
    let identity = match platform::fs_move::Source::capture(&entry.info.path) {
        Ok(source) => source,
        Err(error) => { warn(app, "File operation", &error.to_string()); return; }
    };
    let dest = if !moving && entry.info.name.contains([',', ';']) {
        format!("\"{}\"", entry.info.name)
    } else {
        entry.info.name.clone()
    };
    app.pending_tree_target = None;
    app.current_transfer = Some(crate::state::CurrentTransferSource { entry: entry.clone(), identity, side: app.active });
    show_transfer_dialog(app, moving, std::slice::from_ref(&entry), &dest);
}

fn show_transfer_dialog(app: &mut App, moving: bool, targets: &[Entry], dest: &str) {
    let title = if moving { "Rename or move" } else { "Copy" };
    let id = if moving { "move" } else { "copy" };
    let prompt = if targets.len() == 1 {
        format!(
            "{} \"{}\" to",
            if moving { "Move" } else { "Copy" },
            app.pending_tree_target.as_ref().map(|t| platform::path::display(&t.entry.info.path)).unwrap_or_else(|| targets[0].info.name.clone())
        )
    } else {
        format!(
            "{} {} items to",
            if moving { "Move" } else { "Copy" },
            targets.len()
        )
    };
    let mut dialog = crate::dialog::DialogBuilder::new(id, title, 60);
    dialog.label(&prompt.replace('&', "&&"));
    dialog.history_edit("", dest, "Copy", app.config.dialog.edit_history);
    dialog.checkbox("Follow &symbolic links", false);
    let multi = dialog.checkbox(&crate::lang::msg("MCopyMultiActions"), !moving && app.config.multi_copy);
    dialog.set_disabled(multi, moving);
    let filter = dialog.checkbox(&crate::lang::msg("MCopyUseFilter"), false);
    dialog.set_disabled(filter, targets.len() == 1 && !targets[0].info.is_dir);
    crate::tree::destination_buttons(
        &mut dialog,
        !app.config.tree.turn_off_completely,
        Some(filter),
        if moving { "&Move" } else { "&Copy" },
        "&Cancel",
    );
    app.modal.push(Modal::Dialog(dialog.build()));
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum DeleteMode {
    Configured,
    Permanent,
    Wipe,
}

fn delete_dialog(app: &mut App, mode: DeleteMode) {
    app.pending_delete = None;
    #[cfg(target_os = "linux")]
    if let Place::Provider(provider) = &app.active_side().files.place {
        if let Some(panel) = provider.native_panel() {
            let files = &app.active_side().files;
            let mut keys: Vec<_> = files
                .view
                .iter()
                .map(|&i| &files.entries[i])
                .filter(|e| e.selected)
                .filter_map(|e| e.provider.as_ref().map(|p| p.key))
                .collect();
            if keys.is_empty() {
                keys.extend(
                    files
                        .current()
                        .and_then(|e| e.provider.as_ref())
                        .map(|p| p.key),
                );
            }
            let result = panel.delete_keys(&keys);
            app.active_side_mut().files.reload(None);
            if let Err(msg) = result {
                warn(app, "Plugin panel", &msg);
            }
        }
        return;
    }
    let wipe = mode == DeleteMode::Wipe;
    let targets = operation_targets(app, true);
    if targets.is_empty() {
        return;
    }
    if app.active_side().view != PanelView::Tree && app.active_side().files.place.is_temp() {
        remove_from_temp(app, targets);
        return;
    }
    let recycle = mode == DeleteMode::Configured && app.config.use_trash;
    let verb = if wipe {
        "Wipe"
    } else if recycle {
        "Recycle"
    } else {
        "Delete"
    };
    let mut lines = vec![format!("{verb} {} item(s)?", targets.len())];
    let limit = usize::from(app.rows / 2).clamp(1, 10).min(targets.len());
    let visible = if targets.len() == limit + 1 {
        targets.len()
    } else {
        limit
    };
    for entry in targets.iter().take(visible) {
        lines.push(if app.active_side().view == PanelView::Tree {
            platform::path::display(&entry.info.path)
        } else {
            entry.info.name.clone()
        });
    }
    if targets.len() > visible {
        lines.push(format!("… and {} more", targets.len() - visible));
    }
    if targets.len() == 1 {
        if let Some(target) = &targets[0].info.link_target {
            lines.push(format!("Link target: {target}"));
        }
    }
    if wipe {
        lines.push("Wipe overwrites file data before removal.".into());
    } else if recycle {
        lines.push("Items go to the trash folder.".into());
    }
    if app.config.confirm_delete {
        let job = jobs::plan_delete(&targets, wipe, recycle);
        app.pending_delete = Some((targets, job));
        ask(
            app,
            match mode {
                DeleteMode::Wipe => "wipe",
                DeleteMode::Configured => "delete",
                DeleteMode::Permanent => "tree.delete.permanent",
            },
            if wipe { "Wipe" } else { "Delete" },
            lines,
            &[
                if wipe {
                    "&Wipe"
                } else if recycle {
                    "&Recycle"
                } else {
                    "&Delete"
                },
                "&Cancel",
            ],
            !recycle,
        );
    } else {
        start_delete(app, mode);
    }
}

fn select_dialog(app: &mut App, select: bool) {
    app.modal.push(Modal::Dialog(text_dialog(
        if select { "select" } else { "unselect" },
        if select { "Select" } else { "Unselect" },
        "File mask",
        "*.*",
        if select { "&Select" } else { "&Unselect" },
        "&Cancel",
    )));
}

fn find_dialog(app: &mut App) {
    if app.job.is_some() {
        if let Some(index) = app.screens.iter().position(|s| matches!(s, Screen::Find(f) if f.scanning)) {
            app.screens.activate(Some(index));
        }
        return;
    }
    if app.active_side().files.is_provider() {
        return;
    }
    let dir = platform::path::display(&app.work_dir());
    let mut dialog = crate::dialog::DialogBuilder::new("find", "Find file", 64);
    let last = app.last_find.as_ref();
    dialog.edit("A file mask", last.map_or("*.*", |q| q.mask.as_str()));
    dialog.edit("Containing text", last.map_or("", |q| q.text.as_str()));
    dialog.edit("Search in", &dir);
    dialog.checkbox("&Case sensitive", last.is_some_and(|q| q.case_sensitive));
    dialog.checkbox("Search in &archives", last.is_some_and(|q| q.archives));
    dialog.checkbox("Find &folders", app.config.find_file.folders);
    dialog.checkbox("Follow symbolic &links", app.config.find_file.links);
    dialog.combo("Search area", crate::findfile::SCOPES.iter().map(|s| s.to_string()).collect(), app.config.find_file.scope);
    dialog.checkbox("&Not containing", app.config.find_file.not_containing);
    dialog.ok_cancel_with("&Search", "&Cancel");
    let groups = app.config.mask_groups.clone();
    dialog.on_close(move |draft, accept| {
        let mask = draft.first_edit_text().unwrap_or_default();
        if accept.is_some() && !mask.trim().is_empty()
            && !crate::filemasks::FileMasks::new().set_with_groups(mask, &groups) {
            return Err("Enter a valid file mask.".into());
        }
        Ok(())
    });
    app.modal.push(Modal::Dialog(dialog.build()));
}

fn apply_dialog(app: &mut App) {
    if app.active_side().files.is_provider() {
        return;
    }
    let mut dialog = crate::dialog::DialogBuilder::new("apply", "Apply command", 68);
    dialog.history_edit(
        "Command  (!.! name  ! stem  !@! list  !! literal !)",
        &app.last_apply_command,
        "ApplyCmd",
        app.config.dialog.edit_history,
    );
    dialog.ok_cancel_with("&Apply", "&Cancel");
    app.modal.push(Modal::Dialog(dialog.build()));
}

fn describe_dialog(app: &mut App) {
    let side = app.active;
    let files = &mut app.side_mut(side).files;
    let Place::Dir(dir) = files.place.clone() else {
        return;
    };
    let entries = files.job_targets();
    if entries.is_empty() {
        return;
    }
    files.save_selection();
    app.pending_description = Some(PendingDescription {
        side,
        dir,
        entries: entries.into(),
        text: None,
    });
    next_description_dialog(app);
}

fn next_description_dialog(app: &mut App) {
    let Some(pending) = app.pending_description.as_ref() else {
        return;
    };
    let Some(entry) = pending.entries.front() else {
        app.pending_description = None;
        return;
    };
    // Explicit edits must load the previous text even with panel description reads disabled.
    let mut diz = crate::dizlist::DizList::new();
    if let Err(err) = diz.read(
        &pending.dir,
        None,
        &app.side(pending.side).files.opt.diz,
        true,
    ) {
        app.pending_description = None;
        warn(app, "Describe", &err.to_string());
        return;
    }
    let previous = diz.get(
        &entry.info.name,
        &entry.info.alt_name,
        entry.info.size as i64,
    );
    app.modal.push(Modal::Dialog(text_dialog(
        "describe",
        "Describe",
        &format!("Description of {}", entry.info.name),
        previous.unwrap_or_default(),
        "&Save",
        "&Cancel",
    )));
}

fn save_pending_description(app: &mut App, confirmed: bool) {
    let Some(mut pending) = app.pending_description.take() else {
        return;
    };
    let (Some(text), Some(entry)) = (pending.text.as_deref(), pending.entries.front()) else {
        return;
    };
    let files = &mut app.side_mut(pending.side).files;
    if !matches!(&files.place, Place::Dir(path) if path == &pending.dir) {
        warn(app, "Describe", "The description directory changed");
        return;
    }
    match files.edit_description(&entry.info.name, &entry.info.alt_name, text, |_| confirmed) {
        Ok(FlushOutcome::Declined) => {
            app.pending_description = Some(pending);
            ask(
                app,
                "describe.readonly",
                "Describe",
                vec!["Description file is read-only. Update it?".into()],
                &["&Yes", "&No"],
                true,
            );
        }
        Ok(_) => {
            files.clear_completed_item(entry.selection_item());
            pending.entries.pop_front();
            pending.text = None;
            app.pending_description = Some(pending);
            next_description_dialog(app);
        }
        Err(err) => warn(app, "Describe", &err),
    }
}

#[cfg(not(target_os = "linux"))]
fn attr_dialog(app: &mut App) {
    if app.active_side().view == PanelView::Tree { return; }
    let Some(entry) = current_file(app) else {
        return;
    };
    let a = &entry.info.attributes;
    app.modal.push(Modal::Form(Form {
        id: "attr".into(),
        title: "Attributes".into(),
        warn: false,
        width: 48,
        fields: vec![
            Field::Label(entry.info.name.clone()),
            Field::Label(format!("Mode  {:o}", a.mode)),
            edit_field(format!("{:o}", a.mode)),
            Field::Check {
                label: "&Read only".into(),
                value: a.read_only,
                disabled: false,
            },
            Field::Check {
                label: "&Hidden".into(),
                value: a.hidden,
                disabled: false,
            },
            Field::Check {
                label: "&System".into(),
                value: a.system,
                disabled: false,
            },
            Field::Check {
                label: "&Archive".into(),
                value: a.archive,
                disabled: false,
            },
        ],
        buttons: vec![
            Button {
                label: "&Set".into(),
            },
            Button {
                label: "&Cancel".into(),
            },
        ],
        focus: 0,
        button: 0,
    }));
}

fn add_archive_dialog(app: &mut App) {
    if app.left.files.is_provider() || app.right.files.is_provider() {
        return;
    }
    let name = "archive.zip".to_string();
    let dest = platform::path::display(&app.other_dir().join(name));
    app.modal.push(Modal::Dialog(text_dialog(
        "zipadd",
        "Add to archive",
        "Zip file",
        &dest,
        "&Add",
        "&Cancel",
    )));
}

fn archive_menu() -> VMenu {
    VMenu::new(
        "arc.menu",
        "Archive commands",
        vec![
            VItem::item("add", "&Add to zip", "Shift+F1"),
            VItem::item("extract", "&Extract", "Shift+F2"),
            VItem::item("test", "&Test archive", ""),
        ],
    )
}

fn editor_settings(app: &mut App) {
    let editor = &app.config.editor;
    let mut dialog =
        crate::dialog::DialogBuilder::new("opt.editor", &crate::lang::msg("MEditConfigTitle"), 76);
    dialog.checkbox(
        &crate::lang::msg("MEditConfigEditorF4"),
        editor.use_external_editor,
    );
    dialog.label(&crate::lang::msg("MEditConfigEditorCommand"));
    dialog.edit("", &editor.external_editor_name);
    dialog.separator_text(&crate::lang::msg("MEditConfigInternal"));
    dialog.label(&crate::lang::msg("MEditConfigExpandTabsTitle"));
    dialog.value_combo("", config::expand_tabs_items(), editor.expand_tabs);
    dialog.columns(
        |dialog| {
            dialog.checkbox(
                &crate::lang::msg("MEditConfigPersistentBlocks"),
                editor.persistent_blocks,
            );
            dialog.checkbox(
                &crate::lang::msg("MEditConfigDelRemovesBlocks"),
                editor.del_removes_blocks,
            );
            dialog.checkbox(&crate::lang::msg("MEditConfigAutoIndent"), editor.auto_indent);
            dialog.edit("", &editor.tab_size.to_string());
            dialog.label(&crate::lang::msg("MEditConfigTabSize"));
            dialog.checkbox(&crate::lang::msg("MEditShowWhiteSpace"), editor.show_white_space);
        },
        |dialog| {
            dialog.checkbox(
                &crate::lang::msg("MEditCursorBeyondEnd"),
                editor.cursor_beyond_eol,
            );
            dialog.checkbox(&crate::lang::msg("MEditConfigSelFound"), editor.search_sel_found);
            dialog.checkbox(
                &crate::lang::msg("MEditConfigCursorAtEnd"),
                editor.search_cursor_at_end,
            );
            dialog.checkbox(&crate::lang::msg("MEditConfigScrollbar"), editor.show_scroll_bar);
            dialog.checkbox(
                &crate::lang::msg("MEditConfigLineNumbers"),
                editor.show_line_numbers,
            );
        },
    );
    dialog.separator();
    dialog.checkbox(&crate::lang::msg("MEditConfigSavePos"), editor.save_pos);
    dialog.checkbox(
        &crate::lang::msg("MEditConfigSaveShortPos"),
        editor.save_short_pos,
    );
    dialog.checkbox(&crate::lang::msg("MEditShareWrite"), editor.edit_opened_for_write);
    dialog.checkbox(
        &crate::lang::msg("MEditLockROFileModification"),
        config::read_only_on(editor.read_only_lock, config::READ_ONLY_LOCK_MODIFY),
    );
    dialog.checkbox(
        &crate::lang::msg("MEditWarningBeforeOpenROFile"),
        config::read_only_on(editor.read_only_lock, config::READ_ONLY_LOCK_WARN),
    );
    dialog.checkbox(
        &crate::lang::msg("MEditAutoDetectCodePage"),
        editor.auto_detect_code_page,
    );
    dialog.label(&crate::lang::msg("MEditConfigDefaultCodePage"));
    dialog.edit("", &editor.default_code_page.to_string());
    dialog.ok_cancel_with("&Ok", "&Cancel");
    app.modal.push(Modal::Dialog(dialog.build()));
}

fn color_menu(app: &mut App) {
    let scheme = app.config.color_scheme.clone();
    let mut items = Vec::new();
    for row in crate::colors::top_groups() {
        let crate::colors::Row::Group { msg, id } = row else {
            continue;
        };
        items.push(VItem::item(id, &crate::lang::msg(msg), ""));
    }
    items.push(VItem::sep());
    let item = |id: &str, label: &str| VItem::item(id, label, "").check(scheme == id);
    items.push(item("default", "&Default (Far)"));
    items.push(item("black", "&Black"));
    items.push(item("midnight", "&Midnight"));
    items.push(item("white", "&White"));
    app.modal.push(Modal::List(VMenu::new(
        "colors",
        &crate::lang::msg("MSetColorGroupsTitle"),
        items,
    )));
}

fn color_group_menu(id: &str) -> Option<VMenu> {
    let (title, rows) = crate::colors::group(id)?;
    let mut items = Vec::new();
    for row in rows {
        match row {
            crate::colors::Row::Leaf { msg, name } => {
                items.push(VItem::item(
                    &format!("name:{name}"),
                    &crate::lang::msg(msg),
                    "",
                ));
            }
            crate::colors::Row::Group { msg, id } => {
                items.push(VItem::item(id, &crate::lang::msg(msg), ""));
            }
        }
    }
    Some(VMenu::new(
        "colors.group",
        &crate::lang::msg(title),
        items,
    ))
}

fn color_edit_form(app: &App, name: &str) -> crate::dialog::Dialog {
    let stored = crate::configdb::ConfigDb::open()
        .ok()
        .and_then(|db| db.get_color(name));
    let (fg, bg) = crate::colors::shown_indexes(stored.as_deref(), &app.config.color_scheme, name);
    let title = crate::colors::leaf_msg(name)
        .map(crate::lang::msg)
        .unwrap_or_else(|| crate::lang::msg("MSetColorTitle"));
    let mut dialog = crate::dialog::DialogBuilder::new(&format!("colors.edit:{name}"), &title, 40);
    dialog.label(&crate::lang::msg("MSetColorForeground"));
    dialog.edit("", &fg.to_string());
    dialog.label(&crate::lang::msg("MSetColorBackground"));
    dialog.edit("", &bg.to_string());
    dialog.ok_cancel_with("&Ok", "&Cancel");
    dialog.build()
}

fn apply_color_edit(app: &mut App, name: &str, texts: &[String]) {
    let fg = parse_color_index(texts.first().map(String::as_str).unwrap_or(""));
    let bg = parse_color_index(texts.get(1).map(String::as_str).unwrap_or(""));
    if let Ok(db) = crate::configdb::ConfigDb::open() {
        let _ = app.config.set_color_index(&db, name, fg, bg);
    }
}

fn parse_color_index(text: &str) -> i64 {
    text.trim().parse().unwrap_or(0)
}

fn color_pick(app: &mut App, item: &str) {
    if crate::colors::is_scheme(item) {
        match crate::configdb::ConfigDb::open() {
            Ok(db) => {
                let _ = app.config.choose_color_scheme(&db, item);
            }
            Err(_) => app.config.color_scheme = item.to_string(),
        }
        return;
    }
    if let Some(menu) = color_group_menu(item) {
        app.modal.push(Modal::List(menu));
    }
}

fn color_group_pick(app: &mut App, item: &str) {
    if let Some(name) = item.strip_prefix("name:") {
        app.modal.push(Modal::Dialog(color_edit_form(app, name)));
        return;
    }
    if let Some(menu) = color_group_menu(item) {
        app.modal.push(Modal::List(menu));
    }
}

fn open_highlight(app: &mut App) {
    app.modal
        .push(Modal::List(highlight_rules_menu(&app.config.highlights)));
}

pub(crate) fn highlight_rules_menu(rules: &[config::HighlightRule]) -> VMenu {
    VMenu::new(
        "opt.highlight",
        &crate::lang::msg("MHighlightTitle"),
        highlight_items(rules),
    )
}

pub(crate) fn highlight_form(rule: &config::HighlightRule) -> crate::dialog::Dialog {
    let mut dialog =
        crate::dialog::DialogBuilder::new("opt.highlight.edit", &crate::lang::msg("MFileHilightTitle"), 76);
    dialog.label(&crate::lang::msg("MFileFilterMatchMask"));
    dialog.edit("", &rule.mask);
    dialog.label(&crate::lang::msg("MHighlightMark"));
    let mark = dialog.edit("", &rule.mark);
    dialog.label(&crate::lang::msg("MSetColorForeground"));
    let fg = dialog.edit("", &rule.fg.to_string());
    dialog.highlight_preview(rule, mark, fg);
    dialog.checkbox(
        &crate::lang::msg("MHighlightContinueProcessing"),
        rule.continue_processing,
    );
    dialog.ok_cancel();
    dialog.button("&Colors…", crate::dialog::ButtonRole::Command(crate::dialog::DialogCommand::HighlightColors));
    dialog.build()
}

fn highlight_items(rules: &[config::HighlightRule]) -> Vec<VItem> {
    rules
        .iter()
        .enumerate()
        .map(|(index, rule)| {
            let label = if rule.title.is_empty() { &rule.mask } else { &rule.title };
            VItem::item(&index.to_string(), &label.replace('&', "&&"), "")
        })
        .collect()
}

fn highlight_command(app: &mut App, cmd: HighlightCmd) {
    match cmd {
        HighlightCmd::Insert => {
            if let Some(menu) = highlight_menu_mut(app) {
                menu.highlight_insert = true;
            }
            app.modal
                .push(Modal::Dialog(highlight_form(&config::HighlightRule::default())));
        }
        HighlightCmd::Edit => {
            if let Some(menu) = highlight_menu_mut(app) {
                menu.highlight_insert = false;
            }
            let Some(index) = selected_highlight(app) else {
                return;
            };
            let rule = app
                .config
                .highlights
                .get(index)
                .cloned()
                .unwrap_or_default();
            app.modal.push(Modal::Dialog(highlight_form(&rule)));
        }
        HighlightCmd::Delete => {
            let Some(index) = selected_highlight(app) else {
                return;
            };
            let mut rules = app.config.highlights.clone();
            if index >= rules.len() {
                return;
            }
            rules.remove(index);
            let cursor = if rules.is_empty() {
                0
            } else {
                index.min(rules.len() - 1)
            };
            store_highlights(app, rules, cursor);
        }
        HighlightCmd::Up => move_highlight(app, -1),
        HighlightCmd::Down => move_highlight(app, 1),
    }
}

fn apply_highlight_edit(app: &mut App, texts: &[String], checks: &[bool], colors: Option<crate::filefilterparams::HighlightColors>) {
    let insert = highlight_menu(app).is_some_and(|menu| menu.highlight_insert);
    let rule = config::HighlightRule::from_form(texts, checks);
    let mut rules = app.config.highlights.clone();
    let cursor = if insert {
        let at = highlight_menu(app)
            .map(|menu| menu.cursor)
            .unwrap_or(rules.len())
            .min(rules.len());
        rules.insert(at, rule);
        at
    } else if let Some(index) = selected_highlight(app) {
        if index >= rules.len() {
            if let Some(menu) = highlight_menu_mut(app) {
                menu.highlight_insert = false;
            }
            return;
        }
        rules[index].apply_form(texts, checks);
        index
    } else {
        if let Some(menu) = highlight_menu_mut(app) {
            menu.highlight_insert = false;
        }
        return;
    };
    if let Some(colors) = colors {
        rules[cursor].colors = colors;
        rules[cursor].legacy_fg = false;
    }
    store_highlights(app, rules, cursor);
}

fn move_highlight(app: &mut App, dir: isize) {
    let Some(index) = selected_highlight(app) else {
        return;
    };
    let mut rules = app.config.highlights.clone();
    if index >= rules.len() {
        return;
    }
    let other = if dir < 0 {
        if index == 0 {
            return;
        }
        index - 1
    } else if index + 1 >= rules.len() {
        return;
    } else {
        index + 1
    };
    rules.swap(index, other);
    store_highlights(app, rules, other);
}

fn save_highlights_and_refresh(
    app: &mut App,
    db: &crate::configdb::ConfigDb,
    rules: Vec<config::HighlightRule>,
) -> std::io::Result<()> {
    config::save_highlights(db, &rules)?;
    app.config.highlights = rules;
    app.refresh_both();
    Ok(())
}

fn store_highlights(app: &mut App, rules: Vec<config::HighlightRule>, cursor: usize) {
    let saved =
        crate::configdb::ConfigDb::open().and_then(|db| save_highlights_and_refresh(app, &db, rules));
    if saved.is_ok() {
        let items = highlight_items(&app.config.highlights);
        if let Some(menu) = highlight_menu_mut(app) {
            menu.replace_items(items);
            if menu.items.is_empty() {
                menu.cursor = 0;
            } else if cursor < menu.items.len() {
                menu.cursor = cursor;
            }
        }
    }
    if let Some(menu) = highlight_menu_mut(app) {
        menu.highlight_insert = false;
    }
}

fn highlight_menu(app: &App) -> Option<&VMenu> {
    app.modal.iter().find_map(|modal| match modal {
        Modal::List(menu) if menu.id == "opt.highlight" => Some(menu),
        _ => None,
    })
}

fn highlight_menu_mut(app: &mut App) -> Option<&mut VMenu> {
    app.modal.iter_mut().find_map(|modal| match modal {
        Modal::List(menu) if menu.id == "opt.highlight" => Some(menu),
        _ => None,
    })
}

fn selected_highlight(app: &App) -> Option<usize> {
    let menu = highlight_menu(app)?;
    let item = menu.items.get(menu.cursor)?;
    if item.separator || item.disabled || item.hidden || item.id.is_empty() {
        return None;
    }
    item.id.parse().ok()
}

#[derive(Clone, Copy)]
#[repr(usize)]
enum FileAction { Execute, AlternateExecute, View, AlternateView, Edit, AlternateEdit }
const FILE_ACTION_LABELS: [&str; 6] = ["Execute (Enter)", "Alternate execute (Ctrl+PgDn)", "View (F3)", "Alternate view (Alt+F3)", "Edit (F4)", "Alternate edit (Alt+F4)"];

fn update_association(app: &mut App, index: Option<usize>, new: Option<config::Association>) {
    if let Some(path) = &app.config.live_history_db {
        let existing = index.and_then(|i| app.config.associations.get(i)).and_then(|a| a.db_id);
        match crate::configdb::ConfigDb::open_at(path).and_then(|db| db.change_association(existing, new.as_ref())) {
            Ok(items) => app.config.associations = items,
            Err(err) => warn(app, "File associations", &err.to_string()),
        }
    } else if let Some(association) = new {
        if let Some(old) = index.and_then(|i| app.config.associations.get_mut(i)) { *old = association; }
        else { app.config.associations.push(association); }
    } else { app.config.associations.clear(); }
}

fn association_dialog(app: &mut App, index: Option<usize>) {
    let id = index.map_or_else(|| "assoc.add".into(), |i| format!("assoc.edit.{i}"));
    let assoc = index.and_then(|i| app.config.associations.get(i)).cloned()
        .unwrap_or_else(|| config::Association { mask: "*.*".into(), command: "echo !.!".into(), ..Default::default() });
    let mut dialog = crate::dialog::DialogBuilder::new(&id, "Association", 64);
    dialog.edit("&Mask", &assoc.mask);
    dialog.edit("&Description", &assoc.description);
    for (i, command) in assoc.commands().iter().enumerate() {
        let enabled = dialog.checkbox(FILE_ACTION_LABELS[i], !assoc.disabled[i]);
        let field = dialog.edit("", command);
        dialog.link_disable(enabled, field);
    }
    dialog.ok_cancel_with(if index.is_some() { "&Save" } else { "&Add" }, "&Cancel");
    let groups = app.config.mask_groups.clone();
    dialog.on_close(move |draft, accept| {
        if accept.is_some() && !crate::filemasks::FileMasks::new()
            .set_with_groups(draft.first_edit_text().unwrap_or_default(), &groups) {
            return Err("Enter a valid file mask.".into());
        }
        Ok(())
    });
    app.modal.push(Modal::Dialog(dialog.build()));
}

fn assoc_menu(app: &mut App) {
    let mut items: Vec<VItem> = app
        .config
        .associations
        .iter()
        .enumerate()
        .map(|(i, a)| VItem::item(&format!("{i}"), &format!("{}  {}", a.mask, if a.description.is_empty() {&a.command} else {&a.description}), ""))
        .collect();
    items.push(VItem::sep());
    items.push(VItem::item("add", "&Add association", ""));
    items.push(VItem::item("clear", "&Clear", ""));
    app.modal
        .push(Modal::List(VMenu::new("assoc", "File associations", items)));
}

fn shortcut_menu(app: &mut App) {
    let mut items = Vec::new();
    for i in 0..10 {
        let label = match app.config.shortcuts.get(i).and_then(|s| s.clone()) {
            Some(p) => format!("{i}  {}", platform::path::display(&p)),
            None => format!("{i}  (not set)"),
        };
        items.push(VItem::item(&format!("go.{i}"), &label, ""));
    }
    items.push(VItem::sep());
    items.push(VItem::item("set", "&Assign current folder to a slot", ""));
    app.modal.push(Modal::List(VMenu::new(
        "shortcuts",
        "Folder shortcuts",
        items,
    )));
}

fn hotplug(app: &mut App) {
    #[cfg(target_os="linux")]
    let mut items: Vec<_> = platform::hotplug::devices().into_iter()
        .map(|d|VItem::item(&d.key,&d.label,"Del")).collect();
    #[cfg(not(target_os="linux"))]
    let mut items = Vec::new();
    #[cfg(not(target_os="linux"))]
    for vol in fs::volumes() {
        if matches!(
            vol.kind,
            fs::VolumeKind::Removable | fs::VolumeKind::CdRom | fs::VolumeKind::Remote
        ) {
            let label = format!("{}  {}", vol.name, vol.kind.label());
            let id = platform::path::display(&vol.root);
            items.push(VItem::item(&id, &label, ""));
        }
    }
    if items.is_empty() {
        items.push(VItem::item("", "No removable volumes", "").disable(true));
    }
    app.modal
        .push(Modal::List(VMenu::new("hotplug", "Hotplug", items)));
}

#[cfg(target_os="linux")]
pub(crate) fn hotplug_key(app:&mut App,key:crate::keys::Key)->bool {
    use crate::keys::BaseKey;
    let Some(Modal::List(menu))=app.modal.last() else{return false};
    if menu.id!="hotplug"{return false;}
    if key.ctrl && !key.alt && matches!(key.base,BaseKey::Char('r'|'R')){
        app.modal.pop();hotplug(app);return true;
    }
    if key!=crate::keys::Key::plain(BaseKey::Delete){return false;}
    if let Some(row)=menu.items.get(menu.cursor).filter(|i|!i.disabled) {
        let key=row.id.clone();
        if app.config.confirmations.remove_hot_plug {
            ask(app,&format!("hotplug.remove:{key}"),"Remove device",vec![format!("Safely remove {}?",row.label)],&["&Remove","&Cancel"],true);
        }else{remove_device(app,&key);}
    }
    true
}
#[cfg(target_os="linux")]
fn remove_device(app:&mut App,key:&str){
    let result=platform::hotplug::remove(key);
    if matches!(app.modal.last(),Some(Modal::List(m)) if m.id=="hotplug"){app.modal.pop();hotplug(app);}
    if let Err(e)=result{warn(app,"Remove device",&e.to_string());}
}

pub fn help(app: &mut App, topic: Topic) {
    app.screens.push(Screen::Help(Help::localized(topic,&app.config.language.help)));
}

pub fn quit_ask(app: &mut App) {
    if app.config.confirm_quit {
        ask(
            app,
            "quit",
            "Quit",
            vec!["Do you want to quit rustcommander?".into()],
            &["&Yes", "&No"],
            false,
        );
    } else {
        finish_quit(app);
    }
}

fn finish_quit(app: &mut App) {
    if let Some(index) = app.screens.iter().rposition(|screen| matches!(screen, Screen::Editor(e) if e.dirty)) {
        app.screens.activate(Some(index));
        let title = app.screens.last().unwrap().title();
        ask(app, "quit.editor", "Save", vec![format!("Save changes to {title}?")],
            &["&Save", "&Don't save", "&Cancel"], true);
        return;
    }
    if app.config.auto_save {
        let _ = app.save();
    }
    if let Some(path) = &app.config.live_history_db {
        if let Err(error) = crate::configdb::ConfigDb::open_at(path).and_then(|db| db.compact_history()) {
            // Quitting must still work when a profile becomes read-only.
            eprintln!("History cleanup failed: {error}");
        }
    }
    crate::poscache::finish(app);
    app.quit = true;
}

pub fn on_done(app: &mut App, done: Done) {
    match done {
        #[cfg(target_os="linux")]
        Done::Dialog(result) if result.id=="macro.settings" => crate::platform::native_macro::recording::settings_done(app,result),
        Done::Dialog(result) if matches!(result.id.as_str(), "copy" | "move") => {
            if let Some(dest) = result.texts.first() { crate::dialog::history::remember_copy(app, dest); }
            on_form(app, &result.id, &result.texts, &result.checks, &[])
        }
        Done::UserMenuDelete => crate::user_menu::delete(app, false),
        Done::UserMenuEdit(insert) => crate::user_menu::edit(app, insert),
        Done::Dialog(result) if result.id == "usermenu.item" => crate::user_menu::refresh(app),
        Done::Dialog(result) if result.id == "transfer.rename" => {
            if let Some(Job::Transfer(t)) = app.job.as_mut() {
                match jobs::rename_conflict(t, &result.texts[0], result.checks[0]) {
                    Err(err) => warn(app, "Rename", &err),
                    Ok(()) if app.config.dialog.edit_history && app.history_allowed(crate::state::HistoryKind::Dialog) => {
                        if let Some(db) = app
                            .config
                            .live_history_db
                            .as_ref()
                            .and_then(|p| crate::configdb::ConfigDb::open_at(p).ok())
                        {
                            let _ = db.save_dialog_history("CopyAskOverwrite", &result.texts[0]);
                        }
                    }
                    Ok(()) => {}
                }
            }
        }
        Done::Dialog(result) if result.id == "saveas" || result.id.starts_with("saveas.") => crate::editor::file_dialogs::accept_save(app, result),
        Done::Dialog(result) if result.id == "link" => crate::links::submit(app, result),
        Done::Dialog(result) if result.id == "opt.highlight.edit" =>
            apply_highlight_edit(app, &result.texts, &result.checks, result.highlight_colors),
        Done::Dialog(result) if result.id.starts_with("highlight.color.") =>
            crate::dialog::highlight::accept(app, result),
        Done::Dialog(result) if result.id == "opt.desc" => {
            let mode = result.radio_selections[0].map(|index| index as i64);
            on_form(app, &result.id, &result.texts, &result.checks, mode.as_slice());
        }
        Done::Dialog(result) if result.id == "opt.system" => apply_system_settings(app, result),
        Done::Dialog(result) if result.id == "mkdir" => crate::mkdir::submit(app, result),
        Done::Dialog(result) => on_form(app, &result.id, &result.texts, &result.checks, &result.combo_values),
        Done::Menu { id } => {
            app.last_menu = Some(id.clone());
            run_menu(app, &id);
        }
        Done::HistoryPath(action, index) => open_history_path(app, action, index),
        Done::HistoryDraft(text) => {
            app.cmdline.clear();
            app.cmdline.insert(&text);
        }
        Done::Pick { menu, item } => on_pick(app, &menu, &item),
        Done::Ask { id, button } => on_ask(app, &id, button),
        Done::Mask { cmd } => mask_group_command(app, cmd),
        Done::Mode { cmd } => panel_mode_command(app, cmd),
        Done::Filter(cmd) => crate::filtermenu::command(app, cmd),
        Done::Highlight { cmd } => highlight_command(app, cmd),
        Done::Form {
            id,
            texts,
            checks,
            combos,
            button,
        } => {
            if button != 0 {
                if matches!(id.as_str(), "copy" | "move") { app.pending_tree_target = None; }
                if id == "describe" {
                    app.pending_description = None;
                }
                if id == "opt.modes.edit" {
                    if let Some(menu) = modes_menu_mut(app) {
                        menu.modes_insert = false;
                    }
                }
                if id == "opt.highlight.edit" {
                    if let Some(menu) = highlight_menu_mut(app) {
                        menu.highlight_insert = false;
                    }
                }
                return;
            }
            on_form(app, &id, &texts, &checks, &combos);
        }
    }
}


fn open_history_path(app: &mut App, action: HistoryPathAction, index: usize) {
    use HistoryPathAction::*;
    let folder = matches!(action, Folder | PassiveFolder | FolderWithoutHistory);
    let history = if folder { &app.config.history_folder } else { &app.config.history_view };
    let Some(path) = history.get(index).cloned() else { return };
    let available = if folder { fs::is_dir(&path) } else { fs::is_file(&path) };
    if !available {
        run_menu(app, if folder { "foldhs" } else { "viewhs" });
        if let Some(Modal::List(menu)) = app.modal.last_mut() { menu.cursor = index; }
        warn(app, "History", &format!("Cannot open {}", path.display()));
        return;
    }
    match action {
        Folder | FolderWithoutHistory => app.change_dir(path, action == Folder),
        PassiveFolder if app.side(app.active.other()).view == PanelView::Tree => {
            if crate::tree::set_cur_dir(app, app.active.other(), &path) {
                app.push_folder_history(path);
            }
        }
        PassiveFolder => open_on_side(app, app.active.other(), path),
        Edit => open_editor(app, &path),
        View => open_viewer(app, &path),
        ViewWithoutHistory => match configured_viewer(app, &path) {
            Ok(viewer) => app.screens.push(Screen::Viewer(viewer)),
            Err(error) => warn(app, "Viewer", &error),
        },
    }
}

fn on_pick(app: &mut App, menu: &str, item: &str) {
    match menu {
        "editor.codepage" => crate::editor::file_dialogs::choose_encoding(app, item),
        "highlight.components" => { if let Ok(index) = item.parse() { crate::dialog::highlight::open(app, index); } },
        "dialog.edit.history" => crate::dialog::history::accept(app, item),
        "panel.info.sections" => {
            let (mode, index) = match item.split_once(':') {
                Some(("+", id)) => (Some(true), id),
                Some(("-", id)) => (Some(false), id),
                _ => (None, item),
            };
            crate::auxpanel::set_section(app, index, mode);
        }
        "sort" => sort_pick(app, app.active, item),
        "sort.left" => sort_pick(app, SideId::Left, item),
        "sort.right" => sort_pick(app, SideId::Right, item),
        #[cfg(target_os = "linux")]
        "drive.left" | "drive.right" if item.starts_with("native.") => crate::plugin_menu::choose(app,menu,item),
        "drive.left" => open_on_side(app, SideId::Left, PathBuf::from(item)),
        "drive.right" => open_on_side(app, SideId::Right, PathBuf::from(item)),
        #[cfg(target_os = "linux")]
        "plugins.prefix" => crate::plugin_menu::prefix_pick(app,item),
        #[cfg(target_os="linux")]
        "plugins.analyse" => crate::plugin_menu::analysis_pick(app,item),
        "history.cmd" => {
            app.cmdline.clear();
            app.cmdline.insert(item);
            execute_cmdline(app);
        }
        "history.folder" | "history.view" => {
            if let Ok(index) = item.parse() {
                let action = if menu == "history.folder" { HistoryPathAction::Folder } else { HistoryPathAction::View };
                open_history_path(app, action, index);
            }
        }
        "hotplug" => {
            let path = PathBuf::from(item);
            if fs::is_dir(&path) {
                app.enter_dir(path);
            }
        }
        "screens" => screen_pick(app, item),
        #[cfg(target_os = "linux")]
        "plugins" | "plugins.configure" if item.starts_with("native.") => crate::plugin_menu::choose(app, menu, item),
        #[cfg(target_os = "linux")]
        "plugins.configure" if item=="builtins" => run_menu(app,"plugins.builtins"),
        "plugins" => plugin_pick(app, item),
        "association.run" => {
            let command = item.split_once(':').and_then(|(i, action)| {
                let assoc = app.config.associations.get(i.parse::<usize>().ok()?)?;
                assoc.commands().get(action.parse::<usize>().ok()?).map(|s| s.to_string())
            });
            if let (Some(template), Some(entry)) = (command, current_file(app)) {
                queue_current_command(app, &template, entry);
            }
        }
        "usermenu" => {
            if let Ok(i) = item.parse::<usize>() {
                if let Some(cmd) = app.config.user_menu.get(i).map(|u| u.command.clone()) {
                    run_user_command(app, cmd);
                }
            }
        }
        "modes" => {
            if let Some(d) = item.strip_prefix("mode.") {
                if let Ok(n) = d.parse::<u8>() {
                    app.active_side_mut().files.set_view_mode(filelist::mode_from_digit(n));
                    app.active_side_mut().restore_files();
                    crate::input::ensure_active_file_visible(app);
                }
            }
        }
        "colors" => color_pick(app, item),
        "colors.group" => color_group_pick(app, item),
        "opt.language" => {
            if app.config.language.choose(item) {
                if let Ok(db) = crate::configdb::ConfigDb::open() {
                    app.config.keybar_labels = crate::keys::keybar::CustomLabels::load(&db, &app.config.language.main);
                    let _ = app.config.write_language(&db);
                }
            }
        }
        "viewer.mode" | "viewer.encoding" => {
            if let (Some(Screen::Viewer(v)), Ok(id))=(app.screens.last_mut(),item.parse::<i64>()) {
                if menu=="viewer.mode" {v.set_display_mode(id);}
                else if let Some(enc)=crate::encoding::Encoding::from_id(id) {
                    if let Err(e)=v.set_encoding(enc){warn(app,"Viewer",&e);}
                }
            }
        }
        "opt.codepage" => {
            if app.config.choose_code_page(item) {
                if let Ok(db) = crate::configdb::ConfigDb::open() {
                    let _ = app.config.write_default_code_pages(&db);
                }
            }
        }
        "assoc" => match item {
            "add" => association_dialog(app, None),
            "clear" => update_association(app, None, None),
            _ => if let Ok(index) = item.parse::<usize>() { association_dialog(app, Some(index)); },
        },
        "shortcuts" => {
            if let Some(n) = item.strip_prefix("go.") {
                if let Ok(i) = n.parse::<usize>() {
                    if let Some(Some(path)) = app.config.shortcuts.get(i).cloned() {
                        app.enter_dir(path);
                    }
                }
            } else if item == "set" {
                app.modal.push(Modal::Dialog(text_dialog(
                    "shortcut.set",
                    "Assign shortcut",
                    "Slot 0-9",
                    "0",
                    "&Set",
                    "&Cancel",
                )));
            }
        }
        "arc.menu" => match item {
            "add" => add_archive_dialog(app),
            "extract" => extract_selected(app),
            "test" => test_archive(app),
            _ => {}
        },
        _ => {}
    }
}

pub fn open_sort_for(app: &mut App, side: SideId) {
    let mut menu = menus::sort_menu_for(app, side);
    menu.id = match side {
        SideId::Left => "sort.left",
        SideId::Right => "sort.right",
    }
    .into();
    app.modal.push(Modal::List(menu));
}

fn sort_pick(app: &mut App, side: SideId, item: &str) {
    let mode = match item {
        "name" => Some(SortBy::Name), "nameonly" => Some(SortBy::NameOnly),
        "ext" => Some(SortBy::Ext), "write" => Some(SortBy::Write),
        "create" => Some(SortBy::Create), "access" => Some(SortBy::Access),
        "change" => Some(SortBy::Change), "size" => Some(SortBy::Size),
        "unsorted" => Some(SortBy::Unsorted), "description" => Some(SortBy::Description),
        "owner" => Some(SortBy::Owner), "allocation" => Some(SortBy::Allocation),
        "links" => Some(SortBy::Links), "streams" => Some(SortBy::Streams),
        "streamssize" => Some(SortBy::StreamsSize), _ => None,
    };
    if let Some(mode) = mode {
        app.set_panel_sort(side, mode);
        return;
    }
    match item {
        "reverse" => {
            let files = &mut app.side_mut(side).files;
            files.change_sort_order(!files.opt.reverse);
        }
        "dirs" => {
            let files = &mut app.side_mut(side).files;
            files.change_directories_first(!files.opt.dirs_first);
        }
        "selected" => {
            let files = &mut app.side_mut(side).files;
            files.set_selected_first_mode(!files.opt.selected_first);
        }
        "groups" => {
            let files = &mut app.side_mut(side).files;
            files.opt.group_sort = !files.opt.group_sort;
            files.rebuild_view();
        }
        _ => {}
    }
}

fn screen_pick(app: &mut App, item: &str) {
    if item == "panels" {
        app.screens.activate(None);
    } else if let Some(index) = item.strip_prefix("screen.").and_then(|id| id.parse().ok()) {
        app.screens.activate(Some(index));
    }
}

fn plugin_pick(app: &mut App, item: &str) {
    match item {
        "hello" => info(app, "Hello", "Hello from the plugin list.\nPlugins are commands registered beside the panels, the same idea as Far's F11 menu."),
        "tmp.open" => {
            let items = app.temp_items.clone();
            let side = app.active_side_mut();
            let opt = side.files.opt.clone();
            let mode = side.files.mode;
            side.files = FileList::open(Place::Temp { title: "Temporary panel".into(), items }, opt, mode);
            side.change_view(PanelView::Files);
        }
        "tmp.add" => {
            if app.active_side().view == PanelView::Tree { return; }
            let extra: Vec<PathBuf> = app.active_side_mut().files.job_targets().into_iter().map(|e| e.info.path).collect();
            for path in extra {
                if !app.temp_items.contains(&path) {
                    app.temp_items.push(path);
                }
            }
            info(app, "Temporary panel", &format!("{} path(s) on the temporary panel.", app.temp_items.len()));
        }
        "tmp.clear" => {
            app.temp_items.clear();
            if app.active_side().files.place.is_temp() {
                let side = app.active_side_mut();
                let opt = side.files.opt.clone();
                let mode = side.files.mode;
                side.files = FileList::open(Place::Temp { title: "Temporary panel".into(), items: Vec::new() }, opt, mode);
            }
        }
        "proc" => open_procs(app, app.active),
        "arc" => app.modal.push(Modal::List(archive_menu())),
        _ => {}
    }
}

pub(crate) fn confirm_editor_change(app: &mut App, action: &str) -> bool {
    let Some(Screen::Editor(ed)) = app.screens.last() else { return false };
    if ed.path.as_os_str().is_empty() {
        crate::editor::file_dialogs::save_for(app, action);
        return true;
    }
    if ed.disk_stamp == fs::editor_stamp(&ed.path) { return false; }
    ask(app, &format!("editor.force.{action}"), "Save",
        vec![format!("{} changed on disk. Save over it?", ed.path.display())],
        &["&Save", "&Cancel"], true);
    true
}

fn prompt_editor_replacement(app:&mut App){
    let Some(Screen::Editor(e))=app.screens.last_mut() else{return};
    e.ensure_visible(usize::from(app.rows.saturating_sub(5)).max(1));
    e.fit_horizontal(usize::from(app.cols.saturating_sub(8)));
    let Some((found, replacement)) = e.replacement_preview() else { return; };
    let lines=vec![format!("Replace “{found}” with “{replacement}”?")];
    ask(app,"editor.replace.match","Replace",lines,&["&Replace","Replace &all","&Skip","&Cancel"],false);
}
pub(crate) fn after_editor_save(app: &mut App, action: &str) {
    match action {
        "view" => switch_to_viewer(app, false),
        "editor.save" | "quit.editor" => {
            crate::poscache::save_current(app);
            app.screens.pop();
            app.refresh_both();
            if action == "quit.editor" { finish_quit(app); }
        }
        _ => {}
    }
}

pub(crate) fn open_help_url(app: &mut App, url: &str) {
    if let Err(error) = crate::platform::process::open_help_url(url) {
        warn(app,"Open help link",&error.to_string());
    }
}
fn on_ask(app: &mut App, id: &str, button: usize) {
    if let Some(url) = id.strip_prefix("help.url:") {
        if button == 0 {open_help_url(app,url)}
        return;
    }
    #[cfg(target_os="linux")]
    if matches!(id, "macro.assign" | "macro.replace") {
        crate::platform::native_macro::recording::accept(app,id,button);
        return;
    }
    if id=="editor.replace.match" {
        if let Some(Screen::Editor(ed))=app.screens.last_mut(){
            if ed.answer_replacement(button){prompt_editor_replacement(app);}
        }
        return;
    }
    if crate::editor::file_dialogs::answer(app, id, button) { return; }
    if let Some(action) = id.strip_prefix("editor.force.") {
        if button != 0 { return; }
        let Some(Screen::Editor(ed)) = app.screens.last_mut() else { return };
        ed.disk_stamp = fs::editor_stamp(&ed.path);
        match action {
            "save" => if let Err(err) = ed.save() { warn(app,"Editor",&err); },
            "view" => switch_to_viewer(app,true),
            "editor.save" | "quit.editor" => on_ask(app,action,0),
            _ => {}
        }
        return;
    }
    if id == "delete.job" {
        if let Some(Job::Delete(d)) = app.job.as_mut() { d.respond(button); }
        return;
    }
    #[cfg(target_os="linux")]
    if let Some(device)=id.strip_prefix("hotplug.remove:"){
        if button==0{remove_device(app,device);}return;
    }
    match id {
        "editor.new.directory" => {
            if let Some((path, page)) = app.pending_editor_path.take().filter(|_| button == 0) {
                match fs::create_dir(path.parent().unwrap()) {
                    Ok(()) => open_new_editor(app, &path, page),
                    Err(err) => warn(app, "New file", &err.to_string()),
                }
            }
        }
        "history.cmd.clear" if button == 0 => crate::command_history::clear(app),
        "link.error" => crate::links::resume(app, button),
        "mkdir.error" => crate::mkdir::resume(app, button),
        "panel.filter.delete" if button == 0 => crate::filtermenu::delete(app),
        "job.diz.readonly" => {
            if let Some((updates, path)) = app.pending_job_descriptions.take() {
                if button == 0 {
                    flush_job_descriptions(app, updates, Some(&path));
                }
                app.refresh_both();
            }
        }
        "describe.readonly" => {
            if button == 0 {
                save_pending_description(app, true);
            } else {
                app.pending_description = None;
            }
        }
        "usermenu.delete" if button == 0 => crate::user_menu::delete(app, true),
        #[cfg(target_os = "linux")]
        "plugin.put" if button == 0 => {
            let entries = app.active_side_mut().files.job_targets();
            if let (Place::Dir(dir), Place::Provider(p)) = (
                &app.active_side().files.place,
                &app.side(app.active.other()).files.place,
            ) {
                if let Some(panel) = p.native_panel() {
                    let result = panel.put_disk_items(dir, &entries);
                    app.passive_side_mut().files.reload(None);
                    if let Err(msg) = result {
                        warn(app, "Plugin panel", &msg);
                    }
                }
            }
        }
        "quit" if button == 0 => finish_quit(app),
        "delete" if button == 0 => start_delete(app, DeleteMode::Configured),
        "wipe" if button == 0 => start_delete(app, DeleteMode::Wipe),
        "tree.delete.permanent" if button == 0 => start_delete(app, DeleteMode::Permanent),
        "delete" | "wipe" | "tree.delete.permanent" => {
            app.pending_tree_target = None;
            app.pending_delete = None;
        }
        "editor.view" if button <= 1 => { if button != 0 || !confirm_editor_change(app,"view") { switch_to_viewer(app,button == 0); } },
        "editor.view.recreate" if button == 0 => switch_to_viewer(app, true),
        "editor.save" | "quit.editor" => {
            if button > 1 { return; }
            if button == 0 {
                if confirm_editor_change(app,id) { return; }
                let saved = match app.screens.last_mut() {
                    Some(Screen::Editor(ed)) => ed.save(),
                    _ => Ok(()),
                };
                if let Err(err) = saved {
                    warn(app, "Editor", &err);
                    return;
                }
                crate::poscache::save_current(app);
                app.screens.pop();
                app.refresh_both();
            } else if button == 1 {
                crate::poscache::save_current(app);
                app.screens.pop();
            }
            if id == "quit.editor" {
                finish_quit(app);
            }
        }
        "overwrite" => {
            if button == 4 {
                if let Some(Job::Transfer(t)) = &app.job {
                    if let Some(name) = jobs::rename_suggestion(t) {
                        use crate::lang::msg;
                        let mut d = crate::dialog::DialogBuilder::new(
                            "transfer.rename",
                            &msg("MCopyRenameTitle"),
                            76,
                        );
                        d.history_edit(&msg("MCopyRenameText"), &platform::path::display(&name), "CopyAskOverwrite", app.config.dialog.edit_history);
                        d.checkbox(&msg("MCopyRememberChoice"), false);
                        d.ok_cancel();
                        app.modal.push(Modal::Dialog(d.build()));
                    }
                }
                return;
            }
            let choice = match button {
                0 => OverwriteChoice::Overwrite,
                1 => OverwriteChoice::All,
                2 => OverwriteChoice::Skip,
                3 => OverwriteChoice::SkipAll,
                5 => OverwriteChoice::Append,
                6 => OverwriteChoice::AppendAll,
                _ => OverwriteChoice::Cancel,
            };
            if let Some(Job::Transfer(t)) = app.job.as_mut() {
                jobs::resolve_conflict(t, choice);
            }
        }
        "opt.masks.delete" if button == 0 => {
            if let Some(name) = selected_mask_name(app) {
                change_mask_groups(app, |db| config::delete_mask_group(db, &name));
            }
        }
        "opt.masks.restore" if button == 0 => {
            change_mask_groups(app, config::restore_mask_groups);
        }
        "proc.kill" if button == 0 => {
            if let Some(pid) = app.active_side().procs.current().map(|p| p.pid) {
                if let Err(err) = platform::process::terminate(pid) {
                    warn(app, "Process", &err.to_string());
                } else {
                    open_procs(app, app.active);
                }
            }
        }
        _ => {}
    }
}

fn on_form(app: &mut App, id: &str, texts: &[String], checks: &[bool], combos: &[i64]) {
    let tree_transfer = app.active_side().view == PanelView::Tree && matches!(id, "copy" | "move");
    if app.active_side().files.is_provider() && !tree_transfer
        && matches!(id, "copy" | "move" | "mkdir" | "newfile" | "zipadd" | "link" | "apply" | "attr" | "find")
    {
        return;
    }
    if let Some(name) = id.strip_prefix("colors.edit:") {
        apply_color_edit(app, name, texts);
        return;
    }
    match id {
        #[cfg(target_os = "linux")]
        "archive.extract" => {
            let entries = archive_selection(app);
            if entries.is_empty() { return; }
            let Place::Provider(provider) = &app.active_side().files.place else { return; };
            let Some(panel) = provider.native_panel() else { return; };
            let dest = texts.first().map(String::as_str).unwrap_or("");
            match jobs::plan_native_extract(panel, entries, dest, &app.other_dir()) {
                Ok(mut job) => {
                    if !app.config.confirm_overwrite { job.policy = jobs::Policy::Overwrite; }
                    app.job = Some(Job::Transfer(job));
                }
                Err(error) => warn(app, "Extract", &error),
            }
        }
        "copy" | "move" => {
            let dest = texts.first().map(|s| s.as_str()).unwrap_or("");
            let follow = checks.first().copied().unwrap_or(false);
            let moving = id == "move";
            let single = app.current_transfer.take();
            let current_only = single.is_some();
            let (targets, tree_target, base, source_side) = if let Some(source) = single {
                if let Err(error) = source.identity.check(true) {
                    warn(app, "File operation", &error.to_string());
                    return;
                }
                let Some(base) = source.entry.info.path.parent().map(Path::to_owned) else { return };
                (vec![source.entry], None, base, source.side)
            } else {
                if app.side(app.active.other()).files.is_provider() { return; }
                let Some((targets, tree_target)) = confirmed_targets(app) else { return };
                let base = tree_target.as_ref().map(|target| target.entry.info.path.clone()).unwrap_or_else(|| app.work_dir());
                (targets, tree_target, base, app.active)
            };
            let multiple = !moving && checks.get(1).copied().unwrap_or(false);
            if !moving { app.config.multi_copy = multiple; }
            let destinations = crate::mkdir::names(&platform::env::expand_percent(dest), multiple);
            if current_only && destinations.iter().any(|name| name == &targets[0].info.name) {
                warn(app, "File operation", "Source and destination are the same.");
                return;
            }
            match jobs::plan_destinations(&targets, destinations, &base, moving, follow) {
                Ok(mut job) => {
                    job.current_only = current_only;
                    if checks.get(2) == Some(&true) {
                        job.enable_filter(app.config.panel_filters.clone());
                    }
                    if app.config.interface.copy_show_total { job.enable_totals(); }
                    if tree_target.is_none() {
                        job.track_descriptions(&app.side(source_side).files, &targets);
                    }
                    job.tree_target = tree_target;
                    if !app.config.confirm_overwrite {
                        job.policy = jobs::Policy::Overwrite;
                    }
                    app.job = Some(Job::Transfer(job));
                }
                Err(err) => warn(app, "Copy", &err),
            }
        }
        "select" | "unselect" => {
            let mask = texts.first().cloned().unwrap_or_else(|| "*.*".into());
            let folders = app.config.select_folders;
            app.active_side_mut()
                .files
                .select_mask(&mask, id == "select", folders);
        }
        "find" => {
            let mask = texts.first().filter(|s| !s.trim().is_empty()).cloned().unwrap_or_else(|| "*".into());
            let text = texts.get(1).cloned().unwrap_or_default();
            let root = texts
                .get(2)
                .map(|s| platform::path::parse_user(&app.work_dir(), s))
                .unwrap_or_else(|| app.work_dir());
            let query = FindQuery {
                mask,
                text,
                root,
                case_sensitive: checks.first().copied().unwrap_or(false),
                archives: checks.get(1).copied().unwrap_or(false),
            };
            app.config.find_file.not_containing = checks.get(4).copied().unwrap_or(false);
            app.config.find_file.folders = checks.get(2).copied().unwrap_or(true);
            app.config.find_file.links = checks.get(3).copied().unwrap_or(true);
            app.config.find_file.scope = combos.first().and_then(|v| usize::try_from(*v).ok()).filter(|v| *v < crate::findfile::SCOPES.len()).unwrap_or(4);
            crate::findfile::start(app, query);
        }
        "panel.filter.new" | "panel.filter.edit" => crate::filtermenu::submit(app, id, texts, checks, combos),
        "apply" => {
            let tmpl = texts.first().cloned().unwrap_or_default();
            let keep_history=app.history_allowed(crate::state::HistoryKind::Dialog);
            if keep_history {app.last_apply_command.clone_from(&tmpl);}
            if keep_history && app.config.dialog.edit_history && !tmpl.is_empty() {
                if let Some(path) = &app.config.live_history_db {
                    if let Err(error) = crate::configdb::ConfigDb::open_at(path)
                        .and_then(|db| db.save_dialog_history("ApplyCmd", &tmpl)) {
                        warn(app, "Command history", &error.to_string());
                    }
                }
            }
            let targets = app.active_side_mut().files.job_targets();
            let cwd = app.work_dir();
            let paths: Vec<_> = targets.iter().map(|entry| entry.info.path.clone()).collect();
            if !paths.is_empty() && !tmpl.trim().is_empty() {
                app.active_side_mut().files.save_selection();
                queue_file_commands(app, targets.iter().map(|entry| (entry.info.path.as_path(), Some(entry), tmpl.as_str())), &paths, cwd, true);
            }
        }
        "describe" => {
            let text = texts.first().cloned().unwrap_or_default();
            if let Some(pending) = app.pending_description.as_mut() {
                pending.text = Some(text);
                save_pending_description(app, false);
            }
        }
        #[cfg(not(target_os = "linux"))]
        "attr" => {
            let Some(path) = current_file(app).map(|e| e.info.path.clone()) else {
                return;
            };
            let mut attr = fs::metadata(&path)
                .map(|m| m.attributes)
                .unwrap_or_default();
            if let Some(mode) = texts
                .first()
                .and_then(|s| u32::from_str_radix(s.trim(), 8).ok())
            {
                attr.mode = mode;
            }
            attr.read_only = checks.first().copied().unwrap_or(attr.read_only);
            attr.hidden = checks.get(1).copied().unwrap_or(attr.hidden);
            attr.system = checks.get(2).copied().unwrap_or(attr.system);
            attr.archive = checks.get(3).copied().unwrap_or(attr.archive);
            if let Err(err) = platform::security::apply(&path, &attr) {
                warn(app, "Attributes", &err.to_string());
            }
            app.active_side_mut().files.reload(None);
        }
        "zipadd" => {
            let dest = texts
                .first()
                .map(|s| platform::path::parse_user(&app.work_dir(), s))
                .unwrap_or_default();
            let targets = app.active_side_mut().files.job_targets();
            app.job = Some(Job::Transfer(jobs::plan_zip_add(&targets, &dest)));
        }
        "newfile" => {
            let name = texts.first().map(|s| s.trim()).unwrap_or("");
            let name = name.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(name);
            let path = if name.is_empty() { PathBuf::new() } else { app.work_dir().join(platform::path::typed_path(name)) };
            let page = combos.first().copied().and_then(Encoding::from_id);
            if let Some(parent) = path.parent().filter(|dir| !fs::exists(dir)) {
                let question = format!("Create the directory {}?", parent.display());
                app.pending_editor_path = Some((path, page));
                ask(app, "editor.new.directory", "New file", vec![question], &["&Create", "&Cancel"], false);
            } else {
                open_new_editor(app, &path, page);
            }
        }
        "opt.panel" => {
            app.config.panel.apply_form(texts, checks);
            apply_panel_flags(app);
            if let Ok(db) = crate::configdb::ConfigDb::open() {
                let _ = app.config.write_panel(&db);
            }
        }
        "opt.tree" => {
            app.config.tree.apply_form(texts, checks);
            if let Ok(db) = crate::configdb::ConfigDb::open() {
                let _ = app.config.write_tree(&db);
            }
        }
        "opt.interface" => {
            app.config.interface.apply_form(texts, checks);
            app.config.show_clock = app.config.interface.clock;
            app.config.show_keybar = app.config.interface.key_bar;
            app.config.use_mouse = app.config.interface.mouse;
            if app.config.interface.set_icon {
                let _ = platform::set_console_icon(
                    app.config.interface.icon_index,
                    app.config.interface.set_admin_icon,
                );
            }
            if let Ok(db) = crate::configdb::ConfigDb::open() {
                let _ = app.config.write_interface(&db);
            }
        }
        "opt.plugcfg" => {
            app.config.plugin_temp = checks.first().copied().unwrap_or(true);
            app.config.plugin_proc = checks.get(1).copied().unwrap_or(true);
            app.config.plugin_hello = checks.get(2).copied().unwrap_or(true);
        }
        "opt.plugman" => {
            app.config.plugins_manager.apply_form(texts, checks);
            if app.config.plugins_manager.oem_plugins_support {
                let _ = platform::apply_oem_plugins();
            }
            if let Ok(db) = crate::configdb::ConfigDb::open() {
                let _ = app.config.write_plugins_manager(&db);
            }
        }
        "opt.dialog" => {
            app.config.dialog.apply_form(texts, checks);
            if let Ok(db) = crate::configdb::ConfigDb::open() {
                let _ = app.config.write_dialog(&db);
            }
        }
        "opt.vmenu" => {
            app.config.vmenu.apply_form(combos);
            if let Ok(db) = crate::configdb::ConfigDb::open() {
                let _ = app.config.write_vmenu(&db);
            }
        }
        "opt.cmdline" => {
            app.config.cmdline.apply_form(texts, checks);
            if let Ok(db) = crate::configdb::ConfigDb::open() {
                let _ = app.config.write_cmdline(&db);
            }
        }
        "opt.complete" => {
            app.config.autocomplete.apply_form(checks);
            if let Ok(db) = crate::configdb::ConfigDb::open() {
                let _ = app.config.write_autocomplete(&db);
            }
        }
        "opt.info" => {
            app.config.info_panel.apply_form(checks, combos);
            if let Ok(db) = crate::configdb::ConfigDb::open() {
                let _ = app.config.write_info_panel(&db);
            }
        }
        "opt.masks.insert" | "opt.masks.edit" => {
            let name = texts.first().map(String::as_str).unwrap_or("");
            let value = texts.get(1).map(String::as_str).unwrap_or("");
            let old = if id == "opt.masks.edit" {
                selected_mask_name(app)
            } else {
                None
            };
            change_mask_groups(app, |db| {
                if let Some(old) = old.as_deref().filter(|old| *old != name) {
                    config::delete_mask_group(db, old)?;
                }
                config::insert_mask_group(db, name, value)
            });
        }
        "opt.masks.find" => apply_mask_filter(app, texts.first().map(String::as_str).unwrap_or("")),
        "opt.confirm" => {
            app.config.apply_confirmations(checks);
            if let Ok(db) = crate::configdb::ConfigDb::open() {
                let _ = app.config.write_confirmations(&db);
            }
        }
        "opt.modes.edit" => {
            let insert = modes_menu(app).is_some_and(|menu| menu.modes_insert);
            let mode = config::PanelMode::from_form(texts, checks);
            let cursor = modes_menu(app).map(|menu| menu.cursor);
            if let Ok(db) = crate::configdb::ConfigDb::open() {
                let saved = if insert {
                    config::custom_modes(&db).and_then(|modes| {
                        save_panel_mode_and_refresh(
                            app,
                            &db,
                            config::PanelModeSlot::Custom(modes.len()),
                            &mode,
                        )
                    })
                } else if let Some(slot) = selected_mode_slot(app) {
                    save_panel_mode_and_refresh(app, &db, slot, &mode)
                } else {
                    Ok(())
                };
                // A failed write is ignored. Leave the open menu as it was.
                if saved.is_ok() {
                    let items = panel_mode_items(Some(&db));
                    if let Some(menu) = modes_menu_mut(app) {
                        menu.replace_items(items);
                        if insert && !menu.items.is_empty() {
                            menu.cursor = menu.items.len() - 1;
                        } else if let Some(cursor) = cursor {
                            if cursor < menu.items.len() {
                                menu.cursor = cursor;
                            }
                        }
                    }
                }
            }
            if let Some(menu) = modes_menu_mut(app) {
                menu.modes_insert = false;
            }
        }
        "opt.desc" => {
            app.config.diz.apply_form(texts, checks, combos);
            if let Ok(db) = crate::configdb::ConfigDb::open() {
                let _ = app.config.write_diz(&db);
            }
            app.apply_shared_flags();
            app.refresh_both();
        }
        "opt.folderinfo" => {
            app.config.system.apply_folder_info(texts);
            if let Ok(db) = crate::configdb::ConfigDb::open() {
                let _ = app.config.write_system(&db);
            }
        }
        "opt.viewer" => {
            app.config.viewer.apply_form(texts, checks);
            if let Ok(db) = crate::configdb::ConfigDb::open() {
                let _ = app.config.write_viewer(&db);
            }
        }
        "opt.editor" => {
            app.config.editor.apply_form(texts, checks, combos);
            if let Ok(db) = crate::configdb::ConfigDb::open() {
                let _ = app.config.write_editor(&db);
            }
        }
        "opt.highlight.edit" => apply_highlight_edit(app, texts, checks, None),
        id if id == "assoc.add" || id.starts_with("assoc.edit.") => {
            let text = |i| texts.get(i).cloned().unwrap_or_default();
            let assoc = config::Association {
                mask: text(0), description: text(1), command: text(2), alternate_execute: text(3),
                view: text(4), alternate_view: text(5), edit: text(6), alternate_edit: text(7),
                disabled: std::array::from_fn(|i| checks.get(i) == Some(&false)), db_id: None,
            };
            let index = id.strip_prefix("assoc.edit.").and_then(|s| s.parse::<usize>().ok());
            update_association(app, index, Some(assoc));
        }
        "shortcut.set" => {
            if let Some(i) = texts.first().and_then(|s| s.trim().parse::<usize>().ok()) {
                if i < 10 {
                    let path = app.work_dir();
                    if app.config.shortcuts.len() < 10 {
                        app.config.shortcuts.resize(10, None);
                    }
                    app.config.shortcuts[i] = Some(path);
                }
            }
        }
        "goto" => {
            let value=texts.first().map_or("",String::as_str);
            if let Some(Screen::Viewer(v))=app.screens.last_mut() {
                v.goto_hex=checks.first().copied();
                if let Err(e)=v.goto_position(value) {warn(app,"Go to",&e);}
            } else if let (Ok(n),Some(v))=(value.trim().parse(),app.active_side_mut().auxiliary.viewer_mut()){
                v.goto_line(n);
            }
        }
        "help.search" => {
            if let Some(query)=texts.first() {
                if let Some(Modal::Help(h))=app.modal.last_mut(){h.search(query);}
                else if let Some(Screen::Help(h))=app.screens.last_mut(){h.search(query);}
            }
        }
        "search" => {
            let text = texts.first().cloned().unwrap_or_default();
            match app.screens.last_mut() {
                Some(Screen::Viewer(v)) => {
                    v.search=text;
                    v.search_case=checks.first()==Some(&true);
                    v.search_hex=checks.get(1)==Some(&true);
                    v.search_regex=checks.get(3)==Some(&true);
                    v.start_search(checks.get(2)==Some(&true));
                }
                Some(Screen::Editor(e)) => {
                    e.search = text;
                    e.search_options.case_sensitive = checks.first() == Some(&true);
                    e.search_options.whole_words = checks.get(1) == Some(&true);
                    e.search_options.regex = checks.get(3) == Some(&true);
                    let found = e.find_direction(checks.get(2) == Some(&true), false);
                    e.ensure_visible(usize::from(app.rows.saturating_sub(5)).max(1));
                    e.fit_horizontal(usize::from(app.cols.saturating_sub(8)));
                    if !found { let error = e.search_options.error.clone(); warn(app, "Search", error.as_deref().unwrap_or("Text not found")); }
                }
                Some(Screen::Help(h)) => {
                    let _ = h;
                }
                None => {
                    if let Some(viewer) = app.active_side_mut().auxiliary.viewer_mut() {
                        viewer.search = text;
                        viewer.search_next();
                    }
                }
                _ => {}
            }
        }
        "replace" => {
            let find = texts.first().cloned().unwrap_or_default();
            let repl = texts.get(1).cloned().unwrap_or_default();
            if let Some(Screen::Editor(e)) = app.screens.last_mut() {
                e.search = find;
                e.replace = repl;
                e.search_options.case_sensitive = checks.first() == Some(&true);
                e.search_options.whole_words = checks.get(1) == Some(&true);
                e.search_options.regex = checks.get(3) == Some(&true);
                e.search_options.preserve_style = checks.get(4) == Some(&true);
                let all=checks.get(2)==Some(&true);
                let found = if all {e.replace_all() != 0} else {e.prepare_replacement()};
                e.ensure_visible(usize::from(app.rows.saturating_sub(5)).max(1));
                e.fit_horizontal(usize::from(app.cols.saturating_sub(8)));
                if !found { let error = e.search_options.error.clone(); warn(app, "Replace", error.as_deref().unwrap_or("Text not found")); } else if !all {prompt_editor_replacement(app);}
            }
        }
        "saveas" => {
            let name = texts.first().cloned().unwrap_or_default();
            if name.is_empty() {
                return;
            }
            let path = platform::path::parse_user(&app.work_dir(), &name);
            if let Some(Screen::Editor(e)) = app.screens.last_mut() {
                if let Err(err) = e.save_as(path) {
                    warn(app, "Editor", &err);
                }
            }
        }
        _ => {}
    }
}

fn start_delete(app: &mut App, mode: DeleteMode) {
    let (targets, tree_target, mut job) = if let Some((targets, job)) = app.pending_delete.take() {
        (targets, app.pending_tree_target.take(), job)
    } else {
        let Some((targets, tree_target)) = confirmed_targets(app) else {
            return;
        };
        let job = jobs::plan_delete(
            &targets,
            mode == DeleteMode::Wipe,
            mode == DeleteMode::Configured && app.config.use_trash,
        );
        (targets, tree_target, job)
    };
    if app.config.interface.del_show_total {
        job.enable_total();
    }
    job.confirm_folders = app.config.confirmations.delete_folder;
    job.confirm_readonly = app.config.confirmations.ro;
    if job.wipe {
        job.wipe_symbol =
            crate::configdb::ConfigDb::open().map_or(0, |db| db.get_i64("System", "WipeSymbol", 0));
    }
    if tree_target.is_none() {
        app.active_side_mut().files.save_selection();
        job.track_descriptions(&app.active_side().files, &targets);
    }
    job.tree_target = tree_target;
    app.job = Some(Job::Delete(job));
}

fn remove_from_temp(app: &mut App, targets: Vec<Entry>) {
    let paths: std::collections::HashSet<_> =
        targets.into_iter().map(|entry| entry.info.path).collect();
    app.temp_items.retain(|path| !paths.contains(path));
    let items = app.temp_items.clone();
    let side = app.active_side_mut();
    let opt = side.files.opt.clone();
    let mode = side.files.mode;
    side.files = FileList::open(
        Place::Temp {
            title: "Temporary panel".into(),
            items,
        },
        opt,
        mode,
    );
}

pub fn extract_selected(app: &mut App) {
    if app.left.files.is_provider() || app.right.files.is_provider() {
        return;
    }
    let targets = app.active_side_mut().files.job_targets();
    if targets.is_empty() {
        return;
    }
    let dest_dir = app.other_dir();
    if targets.iter().any(|e| e.inner.is_some()) {
        match jobs::plan_transfer(
            &targets,
            &platform::path::display(&dest_dir),
            &app.work_dir(),
            false,
            true,
        ) {
            Ok(job) => app.job = Some(Job::Transfer(job)),
            Err(err) => warn(app, "Extract", &err),
        }
        return;
    }
    for ent in targets {
        if archive::kind_of(&ent.info.path).is_some() {
            let folder = dest_dir.join(ent.info.path.file_stem().unwrap_or_default());
            if let Err(err) = archive::extract_tree(&ent.info.path, "", &folder) {
                warn(app, "Extract", &err.to_string());
                return;
            }
        }
    }
    app.refresh_both();
}

fn test_archive(app: &mut App) {
    let Some(entry) = current_file(app) else {
        return;
    };
    let path = if entry.inner.is_some() {
        None
    } else {
        Some(entry.info.path.clone())
    };
    let Some(path) = path else {
        info(app, "Archive", "Already inside an archive.");
        return;
    };
    match archive::list_all(&path) {
        Ok(members) => info(
            app,
            "Archive",
            &format!("{} members in {}", members.len(), path.display()),
        ),
        Err(err) => warn(app, "Archive", &err.to_string()),
    }
}

pub fn compare(app: &mut App, contents: bool) {
    let left = snapshot(&app.left.files);
    let right = snapshot(&app.right.files);
    mark_diff(&mut app.left.files, &right, contents);
    mark_diff(&mut app.right.files, &left, contents);
}

fn snapshot(list: &FileList) -> Vec<(String, u64, u64, bool)> {
    list.view.iter()
        .map(|&i| &list.entries[i])
        .filter(|e| !e.is_up)
        .map(|e| {
            (
                e.info.name.to_ascii_lowercase(),
                e.info.size,
                platform::chrono::epoch_secs(e.info.written),
                e.info.is_dir,
            )
        })
        .collect()
}

fn mark_diff(list: &mut FileList, other: &[(String, u64, u64, bool)], contents: bool) {
    list.select_visible_by(|ent| {
        let name = ent.info.name.to_ascii_lowercase();
        !other.iter().any(|(n, size, time, dir)| {
            n == &name
                && *dir == ent.info.is_dir
                && (*dir
                    || (*size == ent.info.size
                        && *time == platform::chrono::epoch_secs(ent.info.written)
                        && !contents))
        })
    });
}

fn edit_user_menu(app: &mut App) {
    let path = platform::env::config_dir().join("usermenu.txt");
    if !fs::exists(&path) {
        let mut text = String::from("# label | command\n");
        for item in &app.config.user_menu {
            text.push_str(&crate::user_menu::serialize(item, "\n"));
        }
        let _ = fs::write_bytes(&path, text.as_bytes());
    }
    open_editor(app, &path);
    app.config.user_menu = crate::user_menu::read(&path);
}

pub fn expand_template(tmpl: &str, file: &Path) -> String {
    let names = crate::command_template::PanelNames {
        current: file,
        selected: &[],
        directory: file.parent().unwrap_or(Path::new("")),
    };
    crate::command_template::expand(tmpl, &names, &names, None)
        .expect("substitution without temporary files is infallible")
}

fn queue_file_commands<'a>(
    app: &mut App,
    commands: impl IntoIterator<Item = (&'a Path, Option<&'a Entry>, &'a str)>,
    selected: &[PathBuf],
    cwd: PathBuf,
    apply: bool,
) {
    use crate::command_template::{expand, PanelNames};
    let other_dir = app.other_dir();
    let passive_files = &mut app.passive_side_mut().files;
    let other_current = passive_files
        .current()
        .map(|e| e.info.path.clone())
        .unwrap_or_default();
    let other_selected: Vec<_> = passive_files
        .job_targets()
        .into_iter()
        .map(|e| e.info.path)
        .collect();
    let other = PanelNames {
        current: &other_current,
        directory: &other_dir,
        selected: &other_selected,
    };
    let mut command = ShellCmd::new(String::new(), cwd.clone());
    for (path, file, template) in commands {
        let active = PanelNames {
            current: path,
            directory: &cwd,
            selected,
        };
        let Some(template) = crate::command_template::guarded_template(template, &active, &other)
        else {
            continue;
        };
        let line = match expand(template, &active, &other, Some(&mut command)) {
            Ok(line) => line,
            Err(err) => {
                warn(app, "Command", &err.to_string());
                return;
            }
        };
        if !command.line.is_empty() {
            command.line.push('\n');
        }
        let start = command.line.len();
        command.line.push_str(&line);
        let mark = file
            .filter(|_| apply)
            .map(|entry| (app.active, entry.selection_item()));
        command.batch.push((start..command.line.len(), mark));
    }
    if !command.line.is_empty() {
        if apply {
            command.line.push('\n');
        }
        app.shell = Some(command);
    }
}

fn queue_current_command(app: &mut App, template: &str, file: Entry) {
    queue_document_command(app, template, &file.info.path, app.work_dir());
}

fn queue_document_command(app: &mut App, template: &str, path: &Path, cwd: PathBuf) {
    let selected: Vec<_> = app
        .active_side_mut()
        .files
        .job_targets()
        .into_iter()
        .map(|e| e.info.path)
        .collect();
    queue_file_commands(
        app,
        [(path, None, template)],
        &selected,
        cwd,
        false,
    );
}

pub fn run_current_or_insert(app: &mut App) {
    if let Some(entry) = current_file(app).filter(|e| !e.info.is_dir && matches!(app.active_side().files.place, Place::Dir(_))) {
        if open_associations(app, &entry, FileAction::Execute) { return; }
    }
    if let crate::state::Activate::RunFile(entry)=app.activate_current() {
        run_file_or_insert(app, &entry);
    }
}

pub(crate) fn alternate_open(app: &mut App) {
    if let Some(entry) = current_file(app).filter(|e| !e.info.is_dir && matches!(app.active_side().files.place, Place::Dir(_))) {
        if open_associations(app, &entry, FileAction::AlternateExecute) { return; }
    }
    app.activate_current();
}

pub(crate) fn run_file_or_insert(app:&mut App,entry:&Entry) {
    if !matches!(app.active_side().files.place, Place::Dir(_)) && open_associations(app, entry, FileAction::Execute) { return; }
    if fs::is_executable(&entry.info) && entry.inner.is_none() {
        app.shell=Some(ShellCmd::program(entry.info.path.clone(),app.work_dir()));
        return;
    }
    let name=if app.config.quote_names {
        platform::path::quote_if_needed(&entry.info.name)
    } else {entry.info.name.clone()};
    crate::input::insert_command_text(app,&name);
}

fn open_associations(app: &mut App, entry: &Entry, action: FileAction) -> bool {
    let mut matched = false;
    let mut choices = Vec::new();
    let cwd = app.work_dir();
    let other_dir = app.other_dir();
    let other_file = app
        .side(app.active.other())
        .files
        .current()
        .map(|e| e.info.path.as_path())
        .unwrap_or(Path::new(""));
    let active = crate::command_template::PanelNames {
        current: &entry.info.path,
        directory: &cwd,
        selected: &[],
    };
    let passive = crate::command_template::PanelNames {
        current: other_file,
        directory: &other_dir,
        selected: &[],
    };
    for (index, assoc) in app.config.associations.iter().enumerate() {
        let template = assoc.commands()[action as usize];
        if assoc.disabled[action as usize] || template.is_empty()
            || !crate::filemasks::Mask::with_groups(&assoc.mask, &app.config.mask_groups)
                .matches(&entry.info.name, entry.info.is_dir)
        {
            continue;
        }
        matched = true;
        if let Some(template) =
            crate::command_template::guarded_template(template, &active, &passive)
        {
            let label = crate::command_template::expand(template, &active, &passive, None)
                .expect("preview does not write lists");
            choices.push(VItem::item(
                &format!("{index}:{}", action as usize),
                &if assoc.description.is_empty() { label } else { assoc.description.clone() }.replace('&', "&&"),
                "",
            ));
        }
    }
    if choices.len() == 1 {
        on_pick(app, "association.run", &choices[0].id);
    } else if !choices.is_empty() {
        app.modal.push(Modal::List(VMenu::new(
            "association.run",
            "Select association",
            choices,
        )));
    }
    matched
}

pub fn execute_cmdline(app: &mut App) {
    let line = app.cmdline.text.trim().to_string();
    if line.is_empty() {
        run_current_or_insert(app);
        return;
    }
    let cwd = app.command_directory();
    if app.history_allowed(crate::state::HistoryKind::Command) {
        if let Err(error) = app.config.remember_command(&line, &cwd) {
            warn(app, "Command history", &error.to_string());
        }
    }
    app.cmdline.clear();
    let Some(line) = crate::command_template::guarded(&line, &cwd).map(str::to_owned) else { return };
    #[cfg(target_os = "linux")]
    if crate::cmdline::directory_command(app, &line, &cwd) { return; }
    #[cfg(target_os = "linux")]
    if crate::plugin_menu::command_line(app, &line) { return; }
    app.shell = Some(ShellCmd::new(line, cwd));
}

pub fn poll_job_prompt(app: &mut App) {
    if app.modal.is_empty() {
        if let Some(Job::Delete(d)) = &app.job {
            if let Some((title, lines, buttons)) = d.buttons() {
                ask(app, "delete.job", title, lines, buttons, true);
                return;
            }
        }
    }
    let need = matches!(&app.job, Some(Job::Transfer(t)) if t.paused.is_some());
    if need && app.modal.is_empty() {
        let Some(Job::Transfer(t)) = &app.job else {
            return;
        };
        let Some(conflict) = &t.paused else {
            return;
        };
        let label = |id| crate::interf::strip_hotkey(&crate::lang::msg(id));
        let lines = vec![
            format!("{}: {}", label("MCopySource"), t.display_source(&conflict.src)),
            format!("{}: {}", label("MCopyDest"), conflict.dst.display()),
            "Overwrite it?".into(),
        ];
        ask(
            app,
            "overwrite",
            "Overwrite",
            lines,
            &[
                "&Overwrite",
                "&All",
                "&Skip",
                "S&kip all",
                &crate::lang::msg("MCopyRename"),
                "A&ppend",
                "Append a&ll",
                "&Cancel",
            ],
            true,
        );
    }
}

fn flush_job_descriptions(
    app: &mut App,
    mut updates: crate::dizlist::jobs::DescriptionUpdates,
    confirmed: Option<&Path>,
) {
    match updates.flush(confirmed) {
        Ok(Some(path)) => {
            let prompt = format!("{} is read-only. Update descriptions?", path.display());
            app.pending_job_descriptions = Some((updates, path));
            ask(
                app,
                "job.diz.readonly",
                "Descriptions",
                vec![prompt],
                &["&Yes", "&No"],
                true,
            );
        }
        Ok(None) => {}
        Err(err) => warn(app, "Descriptions", &err.to_string()),
    }
}

pub fn finish_if_done(app: &mut App, done: bool) {
    if !done {
        return;
    }
    let Some(job) = app.job.take() else { return };
    match job {
        Job::Transfer(t) => {
            if let Some(err) = t.error { warn(app, t.label, &err); }
            if let Some(updates) = t.descriptions { flush_job_descriptions(app, updates, None); }
            app.refresh_both();
        }
        Job::Delete(d) => {
            if let Some(err) = d.error { warn(app, "Delete", &err); }
            if let Some(updates) = d.descriptions { flush_job_descriptions(app, updates, None); }
            app.refresh_both();
        }
        Job::Find(f) => {
            if let Some(Screen::Find(session)) = app
                .screens
                .iter_mut()
                .rev()
                .find(|s| matches!(s, Screen::Find(_)))
            {
                session.scanning = false;
                session.current.clear();
            }
            if let Some(err) = f.error {
                warn(app, "Find", &err);
            }
        }
        Job::Count(c) if !c.cancel => {
            let mut result = format!("{}\n{} directories\n{} files\n{} bytes\n{} bytes allocated\n{} bytes slack",
                c.title, c.dirs,c.files,crate::interf::thousands(c.bytes),crate::interf::thousands(c.allocated),crate::interf::thousands(c.slack));
            if let Some(error) = &c.error { result.push_str(&format!("\nIncomplete: {error}")); }
            info(app,"Folder",&result);
        }
        Job::Count(_) => {}
    }
}

pub(crate) fn help_search(app:&mut App, initial:&str) {
    app.modal.push(Modal::Dialog(text_dialog("help.search","Search help","Search for",initial,"&Find","&Cancel")));
}

pub fn search_dialog(app: &mut App) {
    if let Some(Screen::Viewer(v))=app.screens.last() {
        let mut d=crate::dialog::DialogBuilder::new("search","Search",56);
        d.edit("&Find",&v.search);
        d.checkbox("&Case sensitive",v.search_case);
        d.checkbox("&Hex bytes",v.search_hex);
        d.checkbox("&Reverse search",false);
        d.checkbox("Regular e&xpressions",v.search_regex);
        d.ok_cancel_with("&Search","&Cancel");
        app.modal.push(Modal::Dialog(d.build()));
        return;
    }
    if let Some(Screen::Editor(e)) = app.screens.last() {
        let mut d=crate::dialog::DialogBuilder::new("search","Search",56);
        d.edit("&Find", &e.search);
        d.checkbox("&Case sensitive",e.search_options.case_sensitive);
        d.checkbox("&Whole words",e.search_options.whole_words);
        d.checkbox("&Reverse search",false);
        d.checkbox("Regular e&xpressions",e.search_options.regex);
        d.ok_cancel_with("&Search","&Cancel");
        app.modal.push(Modal::Dialog(d.build()));
        return;
    }
    app.modal.push(Modal::Dialog(text_dialog(
        "search", "Search", "Find", "", "&Find", "&Cancel",
    )));
}

pub fn replace_dialog(app: &mut App) {
    let mut dialog = crate::dialog::DialogBuilder::new("replace", "Replace", 50);
    let Some(Screen::Editor(e)) = app.screens.last() else {return;};
    dialog.edit("&Find", &e.search);
    dialog.edit("Replace &with", &e.replace);
    dialog.checkbox("&Case sensitive", e.search_options.case_sensitive);
    dialog.checkbox("&Whole words", e.search_options.whole_words);
    dialog.checkbox("Replace &all", false);
    dialog.checkbox("Regular e&xpressions", e.search_options.regex);
    dialog.checkbox("&Preserve style", e.search_options.preserve_style);
    dialog.ok_cancel_with("&Replace", "&Cancel");
    app.modal.push(Modal::Dialog(dialog.build()));
}

pub fn goto_dialog(app: &mut App) {
    if let Some(Screen::Viewer(v))=app.screens.last() {
        let mut dialog=crate::dialog::DialogBuilder::new("goto","Go to",50);
        dialog.edit("Byte offset or percent","");
        dialog.checkbox("&Hexadecimal",v.goto_hex.unwrap_or(v.hex));
        dialog.ok_cancel_with("&Go","&Cancel");
        app.modal.push(Modal::Dialog(dialog.build()));
    } else {
        app.modal.push(Modal::Dialog(text_dialog("goto","Go to","Line","1","&Go","&Cancel")));
    }
}

pub fn save_as_dialog(app: &mut App) {
    crate::editor::file_dialogs::save_as(app);
}

pub fn kill_proc_ask(app: &mut App) {
    let Some(proc) = app.active_side().procs.current().cloned() else {
        return;
    };
    ask(
        app,
        "proc.kill",
        "Process",
        vec![format!("End {} (pid {})?", proc.name, proc.pid)],
        &["&End", "&Cancel"],
        true,
    );
}

fn current_file(app: &App) -> Option<Entry> {
    if app.active_side().view == PanelView::Tree { return None; }
    app.active_side()
        .files
        .current()
        .filter(|e| e.is_file_target())
        .cloned()
}

pub(crate) fn open_on_side(app: &mut App, side: SideId, path: PathBuf) {
    if !fs::is_dir(&path) {
        return;
    }
    let opt = app.side(side).files.opt.clone();
    let mode = app.side(side).files.mode;
    let panel = app.side_mut(side);
    panel.files = FileList::open(Place::Dir(path.clone()), opt, mode);
    panel.change_view(PanelView::Files);
    app.push_folder_history(path);
}

pub(crate) fn apply_panel_flags(app: &mut App) {
    app.config.select_folders = app.config.panel.select_folders;
    let hidden = app.config.panel.show_hidden;
    app.config.left_hidden = hidden;
    app.config.right_hidden = hidden;
    app.left.files.opt.show_hidden = hidden;
    app.right.files.opt.show_hidden = hidden;
    app.left.files.opt.treat_dot_files_as_hidden = app.config.panel.treat_dot_files_as_hidden;
    app.right.files.opt.treat_dot_files_as_hidden = app.config.panel.treat_dot_files_as_hidden;
    app.left.files.opt.show_dots_in_root = app.config.panel.show_dots_in_root;
    app.right.files.opt.show_dots_in_root = app.config.panel.show_dots_in_root;
    app.left.files.reload(None);
    app.right.files.reload(None);
}

pub fn viewer_menu(app:&mut App,codepages:bool) {
    let Some(Screen::Viewer(v))=app.screens.last() else {return;};
    let (id,title,choices,current)=if codepages {
        ("viewer.encoding","Code pages",crate::encoding::Encoding::choices(),v.encoding.id())
    } else {
        ("viewer.mode","View mode",vec![(0,"Text".into()),(1,"Hex".into()),(2,"Dump".into())],v.display_mode())
    };
    let items=choices.iter().map(|(i,name)|VItem::item(&i.to_string(),name,"").check(*i==current)).collect();
    let mut menu=VMenu::new(id,title,items);
    menu.cursor=choices.iter().position(|(i,_)|*i==current).unwrap_or(0);
    app.modal.push(Modal::List(menu));
}

fn code_page_menu(app: &mut App) {
    let current = app.config.selected_code_page();
    let items = config::CODE_PAGES
        .iter()
        .map(|(page, label)| {
            VItem::item(&page.to_string(), label, "").check(current == Some(*page))
        })
        .collect();
    let mut menu = VMenu::new(
        "opt.codepage",
        &crate::lang::msg("MGetCodePageTitle"),
        items,
    );
    if let Some(page) = current {
        if let Some(index) = config::CODE_PAGES.iter().position(|(id, _)| *id == page) {
            menu.cursor = index;
        }
    }
    app.modal.push(Modal::List(menu));
}

fn language_menu(app: &mut App) {
    let current = app.config.language.main.as_str();
    let items = config::LANGUAGES
        .iter()
        .map(|(name, description)| VItem::item(name, description, "").check(*name == current))
        .collect();
    let mut menu = VMenu::new("opt.language", &crate::lang::msg("MLangTitle"), items);
    if let Some(index) = config::LANGUAGES
        .iter()
        .position(|(name, _)| *name == current)
    {
        menu.cursor = index;
    }
    app.modal.push(Modal::List(menu));
}

fn interface_settings(app: &mut App) {
    let show_clock = app.config.show_clock;
    let use_mouse = app.config.use_mouse;
    let show_keybar = app.config.show_keybar;
    let ui = app.config.interface.clone();
    let mut dialog =
        crate::dialog::DialogBuilder::new("opt.interface", &crate::lang::msg("MConfigInterfaceTitle"), 56);
    dialog.checkbox(&crate::lang::msg("MConfigClock"), show_clock);
    dialog.checkbox(&crate::lang::msg("MConfigMouse"), use_mouse);
    dialog.checkbox(&crate::lang::msg("MConfigKeyBar"), show_keybar);
    dialog.checkbox(&crate::lang::msg("MConfigMenuBar"), ui.show_menu_bar);
    dialog.checkbox(&crate::lang::msg("MConfigSaver"), ui.screen_saver);
    dialog.edit("", &ui.screen_saver_time.to_string());
    dialog.label(&crate::lang::msg("MConfigSaverMinutes"));
    dialog.checkbox(&crate::lang::msg("MConfigCopyTotal"), ui.copy_show_total);
    dialog.checkbox(&crate::lang::msg("MConfigCopyTimeRule"), ui.copy_time_rule != 0);
    dialog.checkbox(&crate::lang::msg("MConfigDeleteTotal"), ui.del_show_total);
    dialog.checkbox(&crate::lang::msg("MConfigPgUpChangeDisk"), ui.ctrl_pg_up);
    dialog.checkbox(
        &crate::lang::msg("MConfigUseVirtualTerminalForRendering"),
        ui.virtual_terminal_rendering,
    );
    dialog.checkbox(
        &crate::lang::msg("MConfigFullWidthAwareRendering"),
        ui.full_width_aware_rendering,
    );
    dialog.checkbox(&crate::lang::msg("MConfigClearType"), ui.clear_type);
    dialog.columns(
        |dialog| { dialog.checkbox(&crate::lang::msg("MConfigSetConsoleIcon"), ui.set_icon); },
        |dialog| { dialog.edit("", &ui.icon_index.to_string()); },
    );
    dialog.checkbox(&crate::lang::msg("MConfigSetAdminConsoleIcon"), ui.set_admin_icon);
    dialog.label(&crate::lang::msg("MConfigTitleAddons"));
    dialog.edit("", &ui.title_addons);
    dialog.ok_cancel_with("&Ok", "&Cancel");
    app.modal.push(Modal::Dialog(dialog.build()));
}

fn tree_settings(app: &mut App) {
    let tree = &app.config.tree;
    let mut dialog = crate::dialog::DialogBuilder::new("opt.tree", &crate::lang::msg("MConfigTreeTitle"), 56);
    dialog.checkbox(
        &crate::lang::msg("MConfigTreeAutoChange"),
        tree.auto_change_folder,
    );
    dialog.label(&crate::lang::msg("MConfigTreeLabelMinFolder"));
    dialog.edit("", &tree.min_tree_count.to_string());
    dialog.ok_cancel_with("&Ok", "&Cancel");
    app.modal.push(Modal::Dialog(dialog.build()));
}

fn panel_settings(app: &mut App) {
    let panel = &app.config.panel;
    let mut dialog =
        crate::dialog::DialogBuilder::new("opt.panel", &crate::lang::msg("MConfigPanelTitle"), 56);
    dialog.checkbox(&crate::lang::msg("MConfigHidden"), panel.show_hidden);
    dialog.checkbox(&crate::lang::msg("MConfigHighlight"), panel.highlight);
    dialog.checkbox(&crate::lang::msg("MConfigSelectFolders"), panel.select_folders);
    dialog.checkbox(
        &crate::lang::msg("MConfigRightClickSelect"),
        panel.right_click_select,
    );
    dialog.checkbox(&crate::lang::msg("MConfigSortFolderExt"), panel.sort_folder_ext);
    dialog.checkbox(&crate::lang::msg("MConfigAllowReverseSort"), panel.reverse_sort);
    dialog.checkbox(
        &crate::lang::msg("MConfigAutoUpdateLimit"),
        panel.auto_update_limit != 0,
    );
    dialog.label(&crate::lang::msg("MConfigAutoUpdateLimit2"));
    dialog.edit("", &panel.auto_update_limit.to_string());
    dialog.checkbox(
        &crate::lang::msg("MConfigAutoUpdateRemoteDrive"),
        panel.auto_update_remote_drive,
    );
    dialog.checkbox(&crate::lang::msg("MConfigShowColumns"), panel.column_titles);
    dialog.checkbox(&crate::lang::msg("MConfigShowStatus"), panel.status_line);
    dialog.checkbox(
        &crate::lang::msg("MConfigDetailedJunction"),
        panel.detailed_junction,
    );
    dialog.checkbox(&crate::lang::msg("MConfigShowTotal"), panel.total_info);
    dialog.checkbox(&crate::lang::msg("MConfigShowFree"), panel.free_info);
    dialog.checkbox(&crate::lang::msg("MConfigShowScrollbar"), panel.scrollbar);
    dialog.checkbox(
        &crate::lang::msg("MConfigShowScreensNumber"),
        panel.screens_number,
    );
    dialog.checkbox(&crate::lang::msg("MConfigShowSortMode"), panel.sort_mode);
    dialog.checkbox(
        &crate::lang::msg("MConfigShowDotsInRoot"),
        panel.show_dots_in_root,
    );
    dialog.ok_cancel_with("&Ok", "&Cancel");
    app.modal.push(Modal::Dialog(dialog.build()));
}

fn system_settings(app: &mut App) {
    use crate::{dialog::DialogBuilder, lang::msg};
    let system = &app.config.system;
    let mut dialog = DialogBuilder::new("opt.system", &msg("MConfigSystemTitle"), 64);
    for (id, checked) in [
        ("MConfigRecycleBin", system.delete_to_recycle_bin),
        ("MConfigSystemCopy", system.use_system_copy),
        ("MConfigCopySharing", system.copy_opened),
        ("MConfigScanJunction", system.scan_junction),
        ("MConfigSaveHistory", system.save_history),
        ("MConfigSaveFoldersHistory", system.save_folders_history),
        ("MConfigSaveViewHistory", system.save_view_history),
        ("MConfigRegisteredTypes", system.use_registered_types),
        ("MConfigUpdateEnvironment", system.update_environment),
    ] {
        if id == "MConfigSaveHistory" {
            dialog.three_state_checkbox(&msg(id), (!system.isolate_command_history).then_some(checked));
        } else {
            dialog.checkbox(&msg(id), checked);
        }
    }
    dialog.label(&msg("MConfigElevation"));
    for (id, bit) in [
        ("MConfigElevationModify", config::ELEVATION_MODIFY),
        ("MConfigElevationRead", config::ELEVATION_READ),
        ("MConfigElevationUsePrivileges", config::ELEVATION_USE_PRIVILEGES),
    ] {
        let check = dialog.checkbox(&msg(id), config::elevation_on(system.elevation_mode, bit));
        dialog.indent(check, 4);
    }
    dialog.combo(&msg("MConfigSortingCollation"),
        ["MConfigSortingOrdinal", "MConfigSortingInvariant", "MConfigSortingLinguistic"].map(msg).into(),
        system.collation.clamp(0, 2) as usize,
    );
    for (label, value) in [
        ("MConfigSortingDigitsAsNumbers", system.digits_as_numbers),
        ("MConfigSortingCase", system.case_sensitive),
    ] {
        let check = dialog.checkbox(&msg(label), value);
        dialog.indent(check, 4);
    }
    dialog.checkbox(&msg("MConfigAutoSave"), system.auto_save_setup);
    dialog.ok_cancel();
    app.modal.push(Modal::Dialog(dialog.build()));
}

fn apply_system_settings(app: &mut App, result: crate::dialog::DialogResult) {
    let mut system = app.config.system.clone();
    let state = result.three_state_checks[0];
    let mut checks = result.checks;
    checks.insert(4, state != Some(false));
    system.apply_dialog(&checks, result.combos[0]);
    system.isolate_command_history = state.is_none();
    let switching = system.save_history != app.config.system.save_history;
    let profile = app.config.live_history_db.as_deref();
    let db = profile.map_or_else(crate::configdb::ConfigDb::open, crate::configdb::ConfigDb::open_at);
    let written = db.and_then(|db| db.atomic(|| {
        let history = if (switching || system.isolate_command_history != app.config.system.isolate_command_history) && system.save_history && profile.is_some() {
            Some(db.command_records(|time| app.config.visible_command_time(system.isolate_command_history, time))?
                .into_iter().map(|r| r.name).collect())
        } else { None };
        system.save_dialog(&db)?;
        Ok(history)
    }));
    match written {
        Err(err) => {
            warn(app, &crate::lang::msg("MConfigSystemTitle"), &err.to_string());
            return;
        }
        Ok(history) if switching => {
            app.config.switch_command_history(history);
            app.cmdline.reset_history_navigation();
        }
        Ok(Some(names)) => { app.config.history_cmd = names; app.cmdline.reset_history_navigation(); }
        Ok(None) => {}
    }
    let order = system.text_order();
    if order != app.config.system.text_order() {
        for id in [SideId::Left, SideId::Right] {
            let side = app.side_mut(id);
            side.files.opt.text_order = order;
            side.files.rebuild_view();
            if side.view == PanelView::Files {
                crate::input::ensure_file_visible(app, id);
            }
        }
    }
    app.config.use_trash = system.delete_to_recycle_bin;
    app.config.auto_save = system.auto_save_setup;
    app.config.system = system;
}

fn vmenu_settings(app: &mut App) {
    let vmenu = &app.config.vmenu;
    let mut dialog =
        crate::dialog::DialogBuilder::new("opt.vmenu", &crate::lang::msg("MConfigVMenuTitle"), 78);
    dialog.value_combo(
        &crate::lang::msg("MConfigVMenuLBtnClick"),
        vmenu_click_items(),
        vmenu.l_btn_click,
    );
    dialog.value_combo(
        &crate::lang::msg("MConfigVMenuRBtnClick"),
        vmenu_click_items(),
        vmenu.r_btn_click,
    );
    dialog.value_combo(
        &crate::lang::msg("MConfigVMenuMBtnClick"),
        vmenu_click_items(),
        vmenu.m_btn_click,
    );
    dialog.ok_cancel_with("&Ok", "&Cancel");
    app.modal.push(Modal::Dialog(dialog.build()));
}

fn info_panel_settings(app: &mut App) {
    let info = &app.config.info_panel;
    let mut dialog =
        crate::dialog::DialogBuilder::new("opt.info", &crate::lang::msg("MConfigInfoPanelTitle"), 78);
    dialog.checkbox(
        &crate::lang::msg("MConfigInfoPanelShowPowerStatus"),
        info.show_power_status,
    );
    dialog.checkbox(&crate::lang::msg("MConfigInfoPanelShowCDInfo"), info.show_cd_info);
    dialog.value_combo(
        &crate::lang::msg("MConfigInfoPanelCNTitle"),
        computer_name_items(),
        info.computer_name_format,
    );
    dialog.value_combo(
        &crate::lang::msg("MConfigInfoPanelUNTitle"),
        user_name_items(),
        info.user_name_format,
    );
    dialog.ok_cancel_with("&Ok", "&Cancel");
    app.modal.push(Modal::Dialog(dialog.build()));
}

const PANEL_MODE_MESSAGES: [(u8, &str); 10] = [
    (1, "MMenuBriefView"),
    (2, "MMenuMediumView"),
    (3, "MMenuFullView"),
    (4, "MMenuWideView"),
    (5, "MMenuDetailedView"),
    (6, "MMenuDizView"),
    (7, "MMenuLongDizView"),
    (8, "MMenuOwnersView"),
    (9, "MMenuLinksView"),
    (0, "MMenuAlternativeView"),
];

const PANEL_MODE_CHECKS: [&str; 6] = [
    "MEditPanelModeFullscreen",
    "MEditPanelModeAlignExtensions",
    "MEditPanelModeAlignFolderExtensions",
    "MEditPanelModeFoldersUpperCase",
    "MEditPanelModeFilesLowerCase",
    "MEditPanelModeUpperToLowerCase",
];

pub(crate) fn panel_modes_menu(db: Option<&crate::configdb::ConfigDb>) -> VMenu {
    VMenu::new(
        "opt.modes",
        &crate::lang::msg("MEditPanelModes"),
        panel_mode_items(db),
    )
}

pub(crate) fn panel_mode_form(mode: &config::PanelMode) -> crate::dialog::Dialog {
    let mut dialog =
        crate::dialog::DialogBuilder::new("opt.modes.edit", &crate::lang::msg("MEditPanelModes"), 76);
    dialog.label(&crate::lang::msg("MEditPanelModeName"));
    dialog.edit("", &mode.name);
    dialog.label(&crate::lang::msg("MEditPanelModeTypes"));
    dialog.edit("", &mode.column_titles);
    dialog.label(&crate::lang::msg("MEditPanelModeWidths"));
    dialog.edit("", &mode.column_widths);
    dialog.label(&crate::lang::msg("MEditPanelModeStatusTypes"));
    dialog.edit("", &mode.status_column_titles);
    dialog.label(&crate::lang::msg("MEditPanelModeStatusWidths"));
    dialog.edit("", &mode.status_column_widths);
    for (id, on) in PANEL_MODE_CHECKS.iter().copied().zip(mode.checks()) {
        dialog.checkbox(&crate::lang::msg(id), on);
    }
    dialog.ok_cancel();
    dialog.build()
}

fn open_panel_modes(app: &mut App) {
    let db = existing_config_db();
    let mut menu = panel_modes_menu(db.as_ref());
    let display = config::display_index(app.active_side().files.mode);
    if menu
        .items
        .get(display)
        .is_some_and(|item| !item.separator && !item.disabled)
    {
        menu.cursor = display;
    }
    app.modal.push(Modal::List(menu));
}

fn panel_mode_items(db: Option<&crate::configdb::ConfigDb>) -> Vec<VItem> {
    let mut items = Vec::new();
    for (id, msg_id) in PANEL_MODE_MESSAGES {
        let name = db
            .map(|db| config::load_panel_mode(db, config::PanelModeSlot::Predefined(id)).name)
            .unwrap_or_default();
        let label = if name.is_empty() {
            crate::lang::msg(msg_id)
        } else {
            name
        };
        items.push(VItem::item(&id.to_string(), &label, ""));
    }
    let custom = db
        .and_then(|db| config::custom_modes(db).ok())
        .unwrap_or_default();
    if !custom.is_empty() {
        items.push(VItem::sep());
        for (index, mode) in custom.iter().enumerate() {
            items.push(VItem::item(&format!("custom.{index}"), &mode.name, ""));
        }
    }
    items
}

fn panel_mode_command(app: &mut App, cmd: ModeCmd) {
    match cmd {
        ModeCmd::Insert => {
            if let Some(menu) = modes_menu_mut(app) {
                menu.modes_insert = true;
            }
            app.modal
                .push(Modal::Dialog(panel_mode_form(&config::PanelMode::default())));
        }
        ModeCmd::Edit => {
            if let Some(menu) = modes_menu_mut(app) {
                menu.modes_insert = false;
            }
            let Some(slot) = selected_mode_slot(app) else {
                return;
            };
            let mode = existing_config_db()
                .map(|db| config::load_panel_mode(&db, slot))
                .unwrap_or_default();
            app.modal.push(Modal::Dialog(panel_mode_form(&mode)));
        }
        ModeCmd::Delete => {
            let Some(config::PanelModeSlot::Custom(index)) = selected_mode_slot(app) else {
                return;
            };
            let cursor = modes_menu(app).map(|menu| menu.cursor).unwrap_or(0);
            let Ok(db) = crate::configdb::ConfigDb::open() else {
                return;
            };
            if config::delete_panel_mode(&db, config::PanelModeSlot::Custom(index)).is_err() {
                return;
            }
            let items = panel_mode_items(Some(&db));
            if let Some(menu) = modes_menu_mut(app) {
                menu.replace_items(items);
                let mut next = cursor.saturating_sub(1);
                if menu.items.get(next).is_some_and(|item| item.separator) && next > 0 {
                    next -= 1;
                }
                if next < menu.items.len() {
                    menu.cursor = next;
                }
            }
        }
    }
}

fn modes_menu(app: &App) -> Option<&VMenu> {
    app.modal.iter().find_map(|modal| match modal {
        Modal::List(menu) if menu.id == "opt.modes" => Some(menu),
        _ => None,
    })
}

fn modes_menu_mut(app: &mut App) -> Option<&mut VMenu> {
    app.modal.iter_mut().find_map(|modal| match modal {
        Modal::List(menu) if menu.id == "opt.modes" => Some(menu),
        _ => None,
    })
}

fn selected_mode_slot(app: &App) -> Option<config::PanelModeSlot> {
    let menu = modes_menu(app)?;
    let item = menu.items.get(menu.cursor)?;
    if item.separator || item.disabled || item.hidden || item.id.is_empty() {
        return None;
    }
    if let Some(rest) = item.id.strip_prefix("custom.") {
        let index = rest.parse().ok()?;
        return Some(config::PanelModeSlot::Custom(index));
    }
    let id = item.id.parse().ok()?;
    Some(config::PanelModeSlot::Predefined(id))
}

fn mask_groups_menu(app: &mut App) {
    let items = existing_config_db().and_then(|db| mask_group_items(&db).ok()).unwrap_or_default();
    app.modal.push(Modal::List(VMenu::new(
        "opt.masks",
        &crate::lang::msg("MMaskGroupTitle"),
        items,
    )));
}

fn mask_group_command(app: &mut App, cmd: crate::widgets::MaskCmd) {
    match cmd {
        crate::widgets::MaskCmd::Insert => {
            app.modal
                .push(Modal::Dialog(mask_group_form("opt.masks.insert", "", "")));
        }
        crate::widgets::MaskCmd::Edit => {
            let Some(name) = selected_mask_name(app) else {
                return;
            };
            let value = existing_config_db()
                .and_then(|db| db.get_string(config::MASKS_KEY, &name))
                .unwrap_or_default();
            app.modal.push(Modal::Dialog(mask_group_form(
                "opt.masks.edit",
                &name,
                &value,
            )));
        }
        crate::widgets::MaskCmd::Delete => {
            let Some(name) = selected_mask_name(app) else {
                return;
            };
            let title = crate::lang::msg("MMaskGroupTitle");
            let question = crate::lang::msg("MMaskGroupAskDelete");
            let delete = crate::lang::msg("MDelete");
            let cancel = crate::lang::msg("MCancel");
            ask(
                app,
                "opt.masks.delete",
                &title,
                vec![question, name],
                &[&delete, &cancel],
                false,
            );
        }
        crate::widgets::MaskCmd::Restore => {
            let title = crate::lang::msg("MMaskGroupTitle");
            let question = crate::lang::msg("MMaskGroupRestore");
            let yes = crate::lang::msg("MYes");
            let cancel = crate::lang::msg("MCancel");
            ask(
                app,
                "opt.masks.restore",
                &title,
                vec![question],
                &[&yes, &cancel],
                true,
            );
        }
        crate::widgets::MaskCmd::Find => {
            let title = crate::lang::msg("MFileFilterTitle");
            let label = crate::lang::msg("MMaskGroupFindMask");
            let ok = crate::lang::msg("MOk");
            let cancel = crate::lang::msg("MCancel");
            let mut dialog = crate::dialog::DialogBuilder::new("opt.masks.find", &title, 62);
            dialog.label(&label);
            dialog.edit("", "");
            dialog.ok_cancel_with(&ok, &cancel);
            app.modal.push(Modal::Dialog(dialog.build()));
        }
    }
}

fn mask_group_form(id: &str, name: &str, masks: &str) -> crate::dialog::Dialog {
    let mut dialog = crate::dialog::DialogBuilder::new(id, &crate::lang::msg("MMaskGroupTitle"), 72);
    dialog.label(&crate::lang::msg("MMaskGroupName"));
    dialog.edit("", &name);
    dialog.label(&crate::lang::msg("MMaskGroupMasks"));
    dialog.edit("", &masks);
    dialog.ok_cancel();
    dialog.build()
}

fn apply_mask_filter(app: &mut App, typed: &str) {
    let names: Vec<String> = mask_menu(app)
        .map(|menu| menu.items.iter().map(|item| item.id.clone()).collect())
        .unwrap_or_default();
    let mut hide = Vec::with_capacity(names.len());
    if let Some(db) = existing_config_db() {
        for name in &names {
            let stored = db.get_string(config::MASKS_KEY, name).unwrap_or_default();
            let mut masks = crate::filemasks::FileMasks::new();
            let show = masks.set_with_groups(&stored, &app.config.mask_groups) && masks.compare(typed);
            hide.push(!show);
        }
    } else {
        hide = vec![true; names.len()];
    }
    if let Some(menu) = mask_menu_mut(app) {
        menu.apply_filter(&hide);
    }
}

fn change_mask_groups(
    app: &mut App,
    write: impl FnOnce(&crate::configdb::ConfigDb) -> std::io::Result<()>,
) {
    let result = crate::configdb::ConfigDb::open().and_then(|db| {
        db.atomic(|| write(&db))?;
        refresh_mask_groups(app, &db)
    });
    if let Err(err) = result {
        warn(app, "File mask groups", &err.to_string());
    }
}

fn refresh_mask_groups(app: &mut App, db: &crate::configdb::ConfigDb) -> std::io::Result<()> {
    app.config.reload_mask_groups(db)?;
    for side in [&mut app.left, &mut app.right] {
        side.files.opt.mask_groups = app.config.mask_groups.clone();
        side.files.opt.filters = app.config.panel_filters.clone();
        side.files.opt.sort_group_rules.clone_from(&app.config.sort_group_rules);
        side.files.rebuild_view();
    }
    if let Some(menu) = mask_menu_mut(app) {
        menu.replace_items(mask_group_items(db)?);
    }
    Ok(())
}

fn mask_group_items(db: &crate::configdb::ConfigDb) -> std::io::Result<Vec<VItem>> {
    let rows = db.list_strings(config::MASKS_KEY)?;
    Ok(
        rows.into_iter()
            .map(|(name, value)| VItem::item(&name, &mask_group_label(&name, &value), ""))
            .collect(),
    )
}

fn mask_group_label(name: &str, value: &str) -> String {
    let mut display: String = name.chars().take(10).collect();
    while display.chars().count() < 10 {
        display.push(' ');
    }
    // The menu painter treats '&' as a hotkey. Far shows it (`VMENU_SHOWAMPERSAND`).
    format!(
        "{} \u{2502} {}",
        display.replace('&', "&&"),
        value.replace('&', "&&")
    )
}

/// Read `far.db` only when it already exists, so opening the menu does not create one.
fn existing_config_db() -> Option<crate::configdb::ConfigDb> {
    let path = platform::env::config_dir().join("far.db");
    if !fs::exists(&path) {
        return None;
    }
    crate::configdb::ConfigDb::open().ok()
}

fn mask_menu(app: &App) -> Option<&VMenu> {
    app.modal.iter().find_map(|modal| match modal {
        Modal::List(menu) if menu.id == "opt.masks" => Some(menu),
        _ => None,
    })
}

fn mask_menu_mut(app: &mut App) -> Option<&mut VMenu> {
    app.modal.iter_mut().find_map(|modal| match modal {
        Modal::List(menu) if menu.id == "opt.masks" => Some(menu),
        _ => None,
    })
}

fn selected_mask_name(app: &App) -> Option<String> {
    let menu = mask_menu(app)?;
    let item = menu.items.get(menu.cursor)?;
    if item.separator || item.disabled || item.hidden {
        None
    } else {
        Some(item.id.clone())
    }
}

fn computer_name_items() -> Vec<(i64, String)> {
    vec![
        (0, crate::lang::msg("MConfigInfoPanelCNNetBIOS")),
        (1, crate::lang::msg("MConfigInfoPanelCNDnsHostname")),
        (2, crate::lang::msg("MConfigInfoPanelCNDnsDomain")),
        (3, crate::lang::msg("MConfigInfoPanelCNDnsFullyQualified")),
        (4, crate::lang::msg("MConfigInfoPanelCNPhysicalNetBIOS")),
        (5, crate::lang::msg("MConfigInfoPanelCNPhysicalDnsHostname")),
        (6, crate::lang::msg("MConfigInfoPanelCNPhysicalDnsDomain")),
        (
            7,
            crate::lang::msg("MConfigInfoPanelCNPhysicalDnsFullyQualified"),
        ),
    ]
}

fn user_name_items() -> Vec<(i64, String)> {
    vec![
        (0, crate::lang::msg("MConfigInfoPanelUNLogon")),
        (1, crate::lang::msg("MConfigInfoPanelUNFullyQualifiedDN")),
        (2, crate::lang::msg("MConfigInfoPanelUNSamCompatible")),
        (3, crate::lang::msg("MConfigInfoPanelUNDisplay")),
        (6, crate::lang::msg("MConfigInfoPanelUNUniqueId")),
        (7, crate::lang::msg("MConfigInfoPanelUNCanonical")),
        (8, crate::lang::msg("MConfigInfoPanelUNUserPrincipal")),
        (10, crate::lang::msg("MConfigInfoPanelUNServicePrincipal")),
        (12, crate::lang::msg("MConfigInfoPanelUNDnsDomain")),
        (13, crate::lang::msg("MConfigInfoPanelUNGivenName")),
        (14, crate::lang::msg("MConfigInfoPanelUNSurname")),
    ]
}

fn vmenu_click_items() -> Vec<(i64, String)> {
    vec![
        (
            config::VMENU_CLICK_CANCEL,
            crate::lang::msg("MConfigVMenuClickCancel"),
        ),
        (
            config::VMENU_CLICK_APPLY,
            crate::lang::msg("MConfigVMenuClickApply"),
        ),
        (
            config::VMENU_CLICK_IGNORE,
            crate::lang::msg("MConfigVMenuClickIgnore"),
        ),
    ]
}

fn autocomplete_settings(app: &mut App) {
    let complete = &app.config.autocomplete;
    let mut dialog = crate::dialog::DialogBuilder::new(
        "opt.complete", &crate::lang::msg("MConfigAutoCompleteTitle"), 56,
    );
    let show = dialog.checkbox(&crate::lang::msg("MConfigAutoCompleteShowList"), complete.show_list);
    let modal = dialog.checkbox(&crate::lang::msg("MConfigAutoCompleteModalList"), complete.modal_list);
    dialog.indent(modal, 4);
    dialog.link_disable(show, modal);
    dialog.checkbox(&crate::lang::msg("MConfigAutoCompleteAutoAppend"), complete.append);
    dialog.ok_cancel();
    app.modal.push(Modal::Dialog(dialog.build()));
}

fn cmdline_settings(app: &mut App) {
    let cmdline = &app.config.cmdline;
    let mut dialog =
        crate::dialog::DialogBuilder::new("opt.cmdline", &crate::lang::msg("MConfigCmdlineTitle"), 56);
    dialog.checkbox(&crate::lang::msg("MConfigCmdlineEditBlock"), cmdline.edit_block);
    dialog.checkbox(
        &crate::lang::msg("MConfigCmdlineDelRemovesBlocks"),
        cmdline.del_removes_blocks,
    );
    dialog.checkbox(
        &crate::lang::msg("MConfigCmdlineAutoComplete"),
        cmdline.auto_complete,
    );
    dialog.checkbox(
        &crate::lang::msg("MConfigCmdlineUsePromptFormat"),
        cmdline.use_prompt_format,
    );
    dialog.edit("", &cmdline.prompt_format);
    dialog.checkbox(
        &crate::lang::msg("MConfigCmdlineUseHomeDir"),
        cmdline.use_home_dir,
    );
    dialog.edit("", &cmdline.home_dir);
    dialog.ok_cancel_with("&Ok", "&Cancel");
    app.modal.push(Modal::Dialog(dialog.build()));
}

fn dialog_settings(app: &mut App) {
    let settings = &app.config.dialog;
    let mut dialog = crate::dialog::DialogBuilder::new(
        "opt.dialog", &crate::lang::msg("MConfigDlgSetsTitle"), 56,
    );
    for (label, checked) in [
        ("MConfigDialogsEditHistory", settings.edit_history),
        ("MConfigDialogsEditBlock", settings.edit_block),
        ("MConfigDialogsDelRemovesBlocks", settings.del_removes_blocks),
        ("MConfigDialogsAutoComplete", settings.auto_complete),
        ("MConfigDialogsEULBsClear", settings.eulbs_clear),
        ("MConfigDialogsMouseButton", settings.mouse_button != 0),
    ] {
        dialog.checkbox(&crate::lang::msg(label), checked);
    }
    dialog.ok_cancel();
    app.modal.push(Modal::Dialog(dialog.build()));
}

fn plugins_manager_settings(app: &mut App) {
    let plug = &app.config.plugins_manager;
    let mut dialog = crate::dialog::DialogBuilder::new(
        "opt.plugman",
        &crate::lang::msg("MPluginsManagerSettingsTitle"),
        56,
    );
    dialog.checkbox(
        &crate::lang::msg("MPluginsManagerOEMPluginsSupport"),
        plug.oem_plugins_support,
    );
    dialog.checkbox(
        &crate::lang::msg("MPluginsManagerScanSymlinks"),
        plug.scan_symlinks,
    );
    dialog.label(&crate::lang::msg("MPluginConfirmationTitle"));
    dialog.checkbox(&crate::lang::msg("MPluginsManagerOFP"), plug.open_file_plugin);
    dialog.checkbox(
        &crate::lang::msg("MPluginsManagerStdAssoc"),
        plug.standard_association,
    );
    dialog.checkbox(
        &crate::lang::msg("MPluginsManagerEvenOne"),
        plug.even_if_only_one_plugin,
    );
    dialog.checkbox(&crate::lang::msg("MPluginsManagerSFL"), plug.set_find_list);
    dialog.checkbox(&crate::lang::msg("MPluginsManagerPF"), plug.prefix);
    dialog.ok_cancel_with("&Ok", "&Cancel");
    app.modal.push(Modal::Dialog(dialog.build()));
}

/// `wrap` stays `config.viewer_wrap`. Tab size and visible NUL come from `Viewer` rows.
pub(crate) fn configured_viewer(app: &App, path: &Path) -> Result<Viewer, String> {
    let mut viewer=make_viewer(app,path)?;
    crate::poscache::restore_viewer(app,&mut viewer);
    Ok(viewer)
}

pub(crate) fn make_viewer(app:&App,path:&Path)->Result<Viewer,String>{
    let mut viewer=Viewer::open(
        path,
        app.config.viewer_wrap,
        app.config.viewer.tab_size,
        app.config.viewer.visible_0x00,
    )?;
    let settings=&app.config.viewer;
    let fallback=crate::encoding::Encoding::from_id(settings.default_code_page).unwrap_or(crate::encoding::Encoding::Utf8);
    viewer.configure_encoding(settings.auto_detect_code_page,fallback)?;
    if settings.detect_dump_mode {viewer.detect_dump();}
    Ok(viewer)
}

fn viewer_settings(app: &mut App) {
    let viewer = &app.config.viewer;
    let mut dialog =
        crate::dialog::DialogBuilder::new("opt.viewer", &crate::lang::msg("MViewConfigTitle"), 72);
    dialog.checkbox(
        &crate::lang::msg("MViewConfigExternalF3"),
        viewer.use_external_viewer,
    );
    dialog.label(&crate::lang::msg("MViewConfigExternalCommand"));
    dialog.edit("", &viewer.external_viewer_name);
    dialog.separator_text(&crate::lang::msg("MViewConfigInternal"));
    dialog.columns(
        |dialog| {
            dialog.checkbox(
                &crate::lang::msg("MViewConfigPersistentSelection"),
                viewer.persistent_blocks,
            );
            dialog.edit("", &viewer.tab_size.to_string());
            dialog.label(&crate::lang::msg("MViewConfigTabSize"));
        },
        |dialog| {
            dialog.checkbox(&crate::lang::msg("MViewConfigArrows"), viewer.show_arrows);
            dialog.checkbox(&crate::lang::msg("MViewConfigVisible0x00"), viewer.visible_0x00);
            dialog.checkbox(&crate::lang::msg("MViewConfigScrollbar"), viewer.show_scrollbar);
        },
    );
    dialog.separator();
    dialog.columns(
        |dialog| {
            let position = dialog.checkbox(&crate::lang::msg("MViewConfigSavePos"), viewer.save_pos);
            let codepage = dialog.checkbox(&crate::lang::msg("MViewConfigSaveCodepage"), viewer.save_codepage);
            dialog.link_force_checked(position, codepage);
            dialog.checkbox(
                &crate::lang::msg("MViewConfigSaveShortPos"),
                viewer.save_short_pos,
            );
            dialog.edit("", &viewer.max_line_size.to_string());
            dialog.label(&crate::lang::msg("MViewConfigMaxLineSize"));
        },
        |dialog| {
            dialog.checkbox(
                &crate::lang::msg("MViewConfigSaveViewMode"),
                viewer.save_view_mode,
            );
            dialog.checkbox(
                &crate::lang::msg("MViewConfigSaveWrapMode"),
                viewer.save_wrap_mode,
            );
            dialog.checkbox(
                &crate::lang::msg("MViewConfigDetectDumpMode"),
                viewer.detect_dump_mode,
            );
            dialog.checkbox(
                &crate::lang::msg("MViewAutoDetectCodePage"),
                viewer.auto_detect_code_page,
            );
        },
    );
    dialog.label(&crate::lang::msg("MViewConfigDefaultCodePage"));
    dialog.edit("", &viewer.default_code_page.to_string());
    dialog.ok_cancel_with("&Ok", "&Cancel");
    app.modal.push(Modal::Dialog(dialog.build()));
}

fn folder_info_settings(app: &mut App) {
    let mut dialog =
        crate::dialog::DialogBuilder::new("opt.folderinfo", &crate::lang::msg("MSetFolderInfoTitle"), 76);
    dialog.label(&crate::lang::msg("MSetFolderInfoNames"));
    dialog.edit("", &app.config.system.folder_info_files);
    dialog.ok_cancel();
    app.modal.push(Modal::Dialog(dialog.build()));
}

fn diz_settings(app: &mut App) {
    use crate::lang::msg;
    let diz = &app.config.diz;
    let mut dialog = crate::dialog::DialogBuilder::new("opt.desc", &msg("MCfgDizTitle"), 78);
    dialog.label(&msg("MCfgDizListNames"));
    dialog.edit("", &diz.list_names);
    dialog.separator();
    dialog.checkbox(&msg("MCfgDizSetHidden"), diz.set_hidden);
    dialog.checkbox(&msg("MCfgDizROUpdate"), diz.ro_update);
    dialog.edit(&msg("MCfgDizStartPos"), &diz.start_pos.to_string());
    dialog.separator();
    let choices = ["MCfgDizNotUpdate", "MCfgDizUpdateIfDisplayed", "MCfgDizAlwaysUpdate"].map(msg);
    let selected = (config::DIZ_NOT_UPDATE..=config::DIZ_UPDATE_ALWAYS)
        .contains(&diz.update_mode)
        .then_some(diz.update_mode as usize);
    dialog.radio_group(&choices, selected);
    dialog.separator();
    dialog.checkbox(&msg("MCfgDizAnsiByDefault"), diz.ansi_by_default);
    dialog.checkbox(&msg("MCfgDizSaveInUTF"), diz.save_in_utf);
    dialog.ok_cancel();
    app.modal.push(Modal::Dialog(dialog.build()));
}

fn confirmations_settings(app: &mut App) {
    let confirm = &app.config.confirmations;
    let rows = [
        ("MSetConfirmCopy", confirm.copy),
        ("MSetConfirmMove", confirm.move_files),
        ("MSetConfirmRO", confirm.ro),
        ("MSetConfirmDrag", confirm.drag),
        ("MSetConfirmDelete", confirm.delete),
        ("MSetConfirmDeleteFolders", confirm.delete_folder),
        ("MSetConfirmEsc", confirm.esc),
        ("MSetConfirmRemoveConnection", confirm.remove_connection),
        ("MSetConfirmRemoveSUBST", confirm.remove_subst),
        ("MSetConfirmDetachVHD", confirm.detach_vhd),
        ("MSetConfirmRemoveHotPlug", confirm.remove_hot_plug),
        ("MSetConfirmAllowReedit", confirm.allow_reedit),
        ("MSetConfirmHistoryClear", confirm.history_clear),
        ("MSetConfirmExit", confirm.exit),
    ];
    let mut dialog =
        crate::dialog::DialogBuilder::new("opt.confirm", &crate::lang::msg("MSetConfirmTitle"), 56);
    for (id, value) in rows {
        dialog.checkbox(&crate::lang::msg(id), value);
    }
    dialog.ok_cancel_with("&Ok", "&Cancel");
    app.modal.push(Modal::Dialog(dialog.build()));
}

fn flags(app: &mut App, id: &str, title: &str, rows: Vec<(&str, bool)>) {
    let mut dialog = crate::dialog::DialogBuilder::new(id, title, 52);
    for (label, value) in rows {
        dialog.checkbox(label, value);
    }
    dialog.ok_cancel_with("&Ok", "&Cancel");
    app.modal.push(Modal::Dialog(dialog.build()));
}

fn text_dialog(id: &str, title: &str, label: &str, value: &str, ok: &str, cancel: &str) -> crate::dialog::Dialog {
    let mut dialog = crate::dialog::DialogBuilder::new(id, title, 62);
    dialog.label(&label.replace('&', "&&"));
    dialog.edit("", value);
    dialog.ok_cancel_with(ok, cancel);
    dialog.build()
}

pub(crate) fn ask(app: &mut App, id: &str, title: &str, lines: Vec<String>, buttons: &[&str], warn_box: bool) {
    app.modal.push(Modal::Ask(Message {
        id: id.into(),
        title: title.into(),
        lines,
        buttons: buttons.iter().map(|s| (*s).to_string()).collect(),
        button: 0,
        warn: warn_box,
    }));
}

fn info(app: &mut App, title: &str, text: &str) {
    let lines = text.lines().map(|s| s.to_string()).collect();
    ask(app, "info", title, lines, &["&Ok"], false);
}

pub(crate) fn warn(app: &mut App, title: &str, text: &str) {
    let lines = text.lines().map(|s| s.to_string()).collect();
    ask(app, "warn", title, lines, &["&Ok"], true);
}

pub fn user_menu(app: &mut App) {
    crate::user_menu::open(app);
}

pub(crate) fn run_user_command(app: &mut App, cmd: String) {
    if cmd.is_empty() {
        app.shell = Some(ShellCmd::new(
            platform::process::shell_program(),
            app.work_dir(),
        ));
    } else {
        let file = current_file(app);
        let selected: Vec<_> = app
            .active_side_mut()
            .files
            .job_targets()
            .into_iter()
            .map(|e| e.info.path)
            .collect();
        queue_file_commands(
            app,
            cmd.lines().map(|line| (file.as_ref().map_or(Path::new(""), |e| e.info.path.as_path()), None, line)),
            &selected,
            app.work_dir(),
            false,
        );
    }
}

pub fn adjacent_file(app: &mut App, next: bool) -> Option<PathBuf> {
    let Some(Screen::Viewer(v))=app.screens.last() else {return None;};
    let index=v.names.iter().position(|p|p==&v.path)?;
    let target=if next {index.checked_add(1)?} else {index.checked_sub(1)?};
    v.names.get(target).cloned()
}

#[cfg(test)]
mod description_tests {
    use super::*;

    #[test]
    fn describe_files_uses_marked_panel_order_and_cancel_preserves_remaining() {
        use crate::keys::{BaseKey, Input, Key};
        let scratch = fs::TestScratchDir::new();
        for name in ["alpha", "beta", "current"] {
            fs::write_bytes(&scratch.file(name), b"x").unwrap();
        }
        let diz = scratch.file("Descript.ion");
        fs::write_bytes(&diz, b"alpha first\nbeta second\ncurrent leave\n").unwrap();
        let mut app = App::fresh(scratch.0.clone(), scratch.0.clone());
        app.config.diz.ansi_by_default = true;
        app.config.read_descriptions = false;
        app.apply_shared_flags();
        app.left.files.select_mask("alpha,beta", true, false);
        app.left.files.position_on("current");
        let mut shortcut = Key::plain(BaseKey::Char('z'));
        shortcut.ctrl = true;
        crate::input::on_input(&mut app, Input::Key(shortcut));
        let Some(Modal::Dialog(form)) = app.modal.last() else {
            panic!("expected Describe");
        };
        assert!(form.items().any(|(_, item)| item.label.contains("alpha")));
        assert_eq!(form.first_edit_text(), Some("first"));
        app.modal.pop();
        on_form(&mut app, "describe", &["edited".into()], &[], &[]);
        assert_eq!(app.left.files.selected_snapshot(), ["beta"]);
        assert!(
            matches!(app.modal.last(), Some(Modal::Dialog(form)) if form.items().any(|(_, item)| item.label.contains("beta")))
        );
        crate::input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Esc)));
        let mut read = crate::dizlist::DizList::new();
        read.read(&scratch.0, None, &app.config.diz, true).unwrap();
        assert_eq!(read.get("alpha", "", 1), Some("edited"));
        assert_eq!(read.get("beta", "", 1), Some("second"));
        assert_eq!(read.get("current", "", 1), Some("leave"));
    }

    #[test]
    fn description_updates_only_completed_copy_delete_items_and_preserves_other_records() {
        let src = fs::TestScratchDir::new();
        let dst = fs::TestScratchDir::new();
        for name in ["alpha", "beta"] {
            fs::write_bytes(&src.file(name), b"x").unwrap();
        }
        fs::write_bytes(
            &src.file("Descript.ion"),
            b"alpha copied\n continued\nbeta skipped\nthird retained\n",
        )
        .unwrap();
        fs::write_bytes(&dst.file("Descript.ion"), b"other original\nbeta prior\n").unwrap();
        fs::create_dir(&dst.file("beta")).unwrap();
        let mut app = App::fresh(src.0.clone(), dst.0.clone());
        app.config.diz.ansi_by_default = true;
        app.config.diz.update_mode = 1;
        app.config.confirm_overwrite = false;
        app.config.use_trash = false;
        app.apply_shared_flags();
        app.left.files.set_view_mode(6);
        app.left.files.select_mask("alpha,beta", true, false);
        on_form(&mut app, "copy", &[dst.0.display().to_string()], &[], &[]);
        let finish = |app: &mut App| {
            for _ in 0..16 {
                let done = jobs::step(app);
                finish_if_done(app, done);
                if done {
                    return;
                }
            }
            panic!("job did not finish");
        };
        finish(&mut app);
        let mut read = crate::dizlist::DizList::new();
        read.read(&dst.0, None, &app.config.diz, true).unwrap();
        assert_eq!(read.lines("alpha", "").unwrap(), [" copied", " continued"]);
        assert_eq!(read.get("other", "", 1), Some("original"));
        assert_eq!(read.get("beta", "", 1), Some("prior"));
        assert_eq!(app.left.files.selected_snapshot(), ["beta"]);
        app.modal.clear();
        start_delete(&mut app, DeleteMode::Configured);
        finish(&mut app);
        read.read(&src.0, None, &app.config.diz, true).unwrap();
        assert!(read.get("beta", "", 1).is_none());
        assert_eq!(read.get("alpha", "", 1), Some("copied"));
        assert_eq!(read.get("third", "", 1), Some("retained"));
    }

    #[test]
    fn description_updates_respect_policy_and_readonly_confirmation_on_renamed_copy() {
        for (mode, view, update) in [(0, 7, false), (1, 3, false), (1, 7, true), (2, 3, true)] {
            let src = fs::TestScratchDir::new();
            let dst = fs::TestScratchDir::new();
            fs::write_bytes(&src.file("source"), b"x").unwrap();
            fs::write_bytes(&src.file("Descript.ion"), b"source original\n").unwrap();
            let ledger = dst.file("Descript.ion");
            let before = b"keep existing\n";
            fs::write_bytes(&ledger, before).unwrap();
            let mut attrs = fs::get_file_attributes(&ledger).unwrap();
            attrs.read_only = true;
            fs::set_file_attributes(&ledger, &attrs).unwrap();
            let mut app = App::fresh(src.0.clone(), dst.0.clone());
            app.config.diz.ansi_by_default = true;
            app.config.diz.update_mode = mode;
            app.apply_shared_flags();
            app.left.files.set_view_mode(view);
            app.left.files.position_on("source");
            on_form(
                &mut app,
                "copy",
                &[dst.file("renamed").display().to_string()],
                &[],
                &[],
            );
            while !jobs::step(&mut app) {}
            finish_if_done(&mut app, true);
            assert_eq!(fs::read_bytes(&dst.file("renamed")).unwrap(), b"x");
            assert_eq!(fs::read_bytes(&ledger).unwrap(), before);
            assert_eq!(app.pending_job_descriptions.is_some(), update);
            if update {
                let yes = mode == 2;
                app.modal.pop();
                on_ask(&mut app, "job.diz.readonly", if yes { 0 } else { 1 });
                let mut diz = crate::dizlist::DizList::new();
                diz.read(&dst.0, None, &app.config.diz, true).unwrap();
                assert_eq!(diz.get("renamed", "", 1), yes.then_some("original"));
                assert_eq!(diz.get("keep", "", 1), Some("existing"));
                assert!(fs::get_file_attributes(&ledger).unwrap().read_only);
            }
        }
    }

    #[test]
    fn same_directory_move_retains_description_if_new_name_was_its_short_alias() {
        let dir = fs::TestScratchDir::new();
        let name = "long name for a file.txt";
        fs::write_bytes(&dir.file(name), b"payload").unwrap();
        let short = fs::metadata(&dir.file(name)).unwrap().alt_name;
        fs::write_bytes(
            &dir.file("Descript.ion"),
            format!("{short} preserved\r\nother untouched\r\n").as_bytes(),
        )
        .unwrap();
        let mut app = App::fresh(dir.0.clone(), dir.0.clone());
        app.config.diz.ansi_by_default = true;
        app.config.diz.update_mode = 2;
        app.apply_shared_flags();
        app.left.files.position_on(name);
        on_form(
            &mut app,
            "move",
            &[dir.file(&short).display().to_string()],
            &[],
            &[],
        );
        while !jobs::step(&mut app) {}
        finish_if_done(&mut app, true);
        assert_eq!(fs::read_bytes(&dir.file(&short)).unwrap(), b"payload");
        let mut reopened = crate::dizlist::DizList::new();
        reopened.read(&dir.0, None, &app.config.diz, true).unwrap();
        assert_eq!(reopened.get(&short, "", 0), Some("preserved"));
        assert_eq!(reopened.get("other", "", 0), Some("untouched"));
    }

    #[test]
    fn readonly_prompt_keeps_original_target_and_no_leaves_file_untouched() {
        let scratch = fs::TestScratchDir::new();
        let item = scratch.file("note.txt");
        let diz = scratch.file("Descript.ion");
        fs::write_bytes(&item, b"item").unwrap();
        fs::write_bytes(&diz, b"note.txt old\r\n").unwrap();
        let mut attrs = fs::get_file_attributes(&diz).unwrap();
        attrs.read_only = true;
        fs::set_file_attributes(&diz, &attrs).unwrap();
        let before = fs::read_bytes(&diz).unwrap();
        let mut app = App::fresh(scratch.0.clone(), scratch.0.clone());
        app.config.diz.ansi_by_default = true;
        app.apply_shared_flags();
        app.left.files.cursor = app
            .left
            .files
            .view
            .iter()
            .position(|&i| app.left.files.entries[i].info.name == "note.txt")
            .unwrap();
        describe_dialog(&mut app);
        assert!(app.pending_description.is_some());
        app.active = SideId::Right;
        on_form(&mut app, "describe", &["updated".into()], &[], &[]);
        assert!(matches!(app.modal.last(), Some(Modal::Ask(ask)) if ask.id == "describe.readonly"));
        assert_eq!(fs::read_bytes(&diz).unwrap(), before);
        on_ask(&mut app, "describe.readonly", 1);
        assert!(app.pending_description.is_none());
        assert_eq!(fs::read_bytes(&diz).unwrap(), before);

        app.active = SideId::Left;
        describe_dialog(&mut app);
        on_form(&mut app, "describe", &["updated".into()], &[], &[]);
        crate::input::on_input(
            &mut app,
            crate::keys::Input::Key(crate::keys::Key::plain(crate::keys::BaseKey::Esc)),
        );
        assert!(app.pending_description.is_none());
        assert_eq!(fs::read_bytes(&diz).unwrap(), before);

        app.active = SideId::Left;
        describe_dialog(&mut app);
        on_form(&mut app, "describe", &["updated".into()], &[], &[]);
        on_ask(&mut app, "describe.readonly", 0);
        assert!(app.pending_description.is_none());
        assert!(fs::read_bytes(&diz).unwrap().ends_with(b"updated\r\n"));
        assert!(fs::get_file_attributes(&diz).unwrap().read_only);
    }
}

#[cfg(test)]
mod compare_selection_tests {
    use super::*;

    #[test]
    fn compare_updates_selected_first_order_and_preserves_cursor() {
        let left = fs::TestScratchDir::new();
        let right = fs::TestScratchDir::new();
        fs::create_dir(&left.file("same")).unwrap();
        fs::create_dir(&right.file("same")).unwrap();
        fs::create_dir(&left.file("unique")).unwrap();
        let mut app = App::fresh(left.0.clone(), right.0.clone());
        app.left.files.set_selected_first_mode(true);
        app.left.files.position_on("same");
        run_menu(&mut app, "compare");
        let files = &app.left.files;
        assert_eq!(files.entries[files.view[1]].info.name, "unique");
        assert_eq!(files.current().unwrap().info.name, "same");
    }
}
