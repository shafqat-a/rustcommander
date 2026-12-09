//! Commands behind Far's keys and menus. Dialogs collect input; jobs do the work.

use std::path::{Path, PathBuf};

use crate::archive;
use crate::config::{self, Config, SortBy, UserItem};
use crate::dizlist::FlushOutcome;
use crate::editor::Editor;
use crate::filelist::{self, Entry, FileList, Place};
use crate::findfile::FindQuery;
use crate::helptext::{Help, Topic};
use crate::jobs::{self, Job, OverwriteChoice};
use crate::menus;
use crate::platform::{self, fs};
use crate::state::{App, PanelView, PendingDescription, Screen, ShellCmd, SideId};
use crate::tree::TreePanel;
use crate::viewer::Viewer;
use crate::widgets::{
    edit_field, Button, Done, Field, Form, HighlightCmd, HistoryPathAction, Message, Modal, ModeCmd, VItem, VMenu,
};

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
        "view" => view(app),
        "edit" => edit(app, false),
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
        "history" => app.modal.push(Modal::List(menus::history_menu(
            "history.cmd",
            "Command history",
            &app.config.history_cmd,
        ))),
        "video" => video_info(app),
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
        "opt.plugcfg" => flags(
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
            panel.view = PanelView::Files;
            crate::input::ensure_file_visible(app, side);
        }
        return;
    }
    match cmd {
        "info" => app.side_mut(side).view = PanelView::Info,
        "tree" => open_tree(app, side),
        "quick" => app.side_mut(side).view = PanelView::Quick,
        "sort" => open_sort_for(app, side),
        "longnames" => {
            let files = &mut app.side_mut(side).files;
            files.opt.short_names = !files.opt.short_names;
        }
        "toggle" => app.toggle_panel(side),
        "reread" => app.side_mut(side).files.reload(None),
        "drive" => app.modal.push(Modal::List(menus::drive_menu(side))),
        _ => {}
    }
}

pub fn toggle_auxiliary(app: &mut App, view: PanelView) {
    if !app.active_side().visible || (view == PanelView::Tree && app.config.tree.turn_off_completely) {
        return;
    }
    let id = if app.active_side().view == view { app.active } else { app.active.other() };
    if app.side(id).view == view {
        app.side_mut(id).view = PanelView::Files;
    } else if view == PanelView::Tree {
        open_tree(app, id);
        if app.side(id).view != PanelView::Tree { return; }
    } else {
        app.side_mut(id).view = view;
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
    panel.procs = list;
    panel.view = PanelView::Procs;
}

pub fn view(app: &mut App) {
    if app.active_side().view == PanelView::Tree { return; }
    let Some(entry) = app.active_side().files.current().cloned() else {
        return;
    };
    if !entry.is_file_target() {
        return;
    }
    if entry.info.is_dir && entry.inner.is_none() {
        app.job = Some(Job::Count(jobs::plan_count(entry.info.path.clone())));
        return;
    }
    if entry.inner.is_some() {
        if let Some(path) = materialize(&entry) {
            match configured_viewer(app, &path) {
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
    if app.active_side().view == PanelView::Tree || app.active_side().files.is_provider() {
        return;
    }
    if create {
        app.modal.push(Modal::Form(text_form(
            "newfile",
            "New file",
            "File name:",
            "",
            "&Edit",
            "&Cancel",
        )));
        return;
    }
    let Some(entry) = app.active_side().files.current().cloned() else {
        return;
    };
    if entry.is_up || entry.info.is_dir {
        return;
    }
    if entry.inner.is_some() {
        if let Some(path) = materialize(&entry) {
            match configured_editor(app, &path) {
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

pub fn edit_path(app: &mut App, path: &Path) {
    open_editor(app, path);
}

fn open_editor(app: &mut App, path: &Path) {
    match configured_editor(app, path) {
        Ok(ed) => app.screens.push(Screen::Editor(ed)),
        Err(err) => warn(app, "Editor", &err),
    }
}

fn configured_editor(app: &App, path: &Path) -> Result<Editor, String> {
    Editor::open(
        path,
        editor_tab_width(app.config.editor.tab_size),
        app.config.editor_backup,
        app.config.editor.auto_indent,
    )
}

pub(crate) fn switch_to_editor(app: &mut App) {
    let Some(Screen::Viewer(viewer)) = app.screens.last() else { return };
    if !fs::is_file(&viewer.path) {
        warn(app, "Editor", "The file is missing or is not a regular file.");
        return;
    }
    let temporary_source = viewer.temporary_source;
    let result = configured_editor(app, &viewer.path);
    match result {
        Ok(mut editor) => {
            editor.temporary_source = temporary_source;
            *app.screens.last_mut().unwrap() = Screen::Editor(editor);
        }
        Err(error) => warn(app, "Editor", &error),
    }
}

pub(crate) fn request_editor_view(app: &mut App) {
    let Some(Screen::Editor(editor)) = app.screens.last() else { return };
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
    let path = editor.path.clone();
    let temporary_source = editor.temporary_source;
    match configured_viewer(app, &path) {
        Ok(mut viewer) => {
            viewer.temporary_source = temporary_source;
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

pub fn transfer_dialog(app: &mut App, moving: bool) {
    if (app.active_side().view != PanelView::Tree && app.active_side().files.is_provider()) || app.side(app.active.other()).files.is_provider() {
        return;
    }
    app.current_transfer = None;
    let targets = operation_targets(app, moving);
    if targets.is_empty() {
        return;
    }
    let dest = platform::path::display(&app.other_dir());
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
    dialog.edit("", dest);
    dialog.checkbox("Follow &symbolic links", false);
    crate::tree::destination_buttons(
        &mut dialog,
        !app.config.tree.turn_off_completely,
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
    let wipe = mode == DeleteMode::Wipe;
    let targets = operation_targets(app, true);
    if targets.is_empty() {
        return;
    }
    if app.active_side().view != PanelView::Tree && app.active_side().files.place.is_temp() {
        remove_from_temp(app, targets);
        return;
    }
    let names: Vec<String> = targets
        .iter()
        .take(8)
        .map(|e| {
            if app.active_side().view == PanelView::Tree {
                platform::path::display(&e.info.path)
            } else {
                e.info.name.clone()
            }
        })
        .collect();
    let mut lines = vec![format!("Delete {} item(s)?", targets.len())];
    lines.extend(names);
    if wipe {
        lines.push("Wipe overwrites file data before removal.".into());
    } else if mode == DeleteMode::Configured && app.config.use_trash {
        lines.push("Items go to the trash folder.".into());
    }
    if app.config.confirm_delete {
        ask(
            app,
            match mode {
                DeleteMode::Wipe => "wipe",
                DeleteMode::Configured => "delete",
                DeleteMode::Permanent => "tree.delete.permanent",
            },
            if wipe { "Wipe" } else { "Delete" },
            lines,
            &["&Delete", "&Cancel"],
            true,
        );
    } else {
        start_delete(app, mode);
    }
}

fn select_dialog(app: &mut App, select: bool) {
    app.modal.push(Modal::Form(text_form(
        if select { "select" } else { "unselect" },
        if select { "Select" } else { "Unselect" },
        "File mask",
        "*.*",
        if select { "&Select" } else { "&Unselect" },
        "&Cancel",
    )));
}

fn find_dialog(app: &mut App) {
    if app.active_side().files.is_provider() {
        return;
    }
    let dir = platform::path::display(&app.work_dir());
    app.modal.push(Modal::Form(Form {
        id: "find".into(),
        title: "Find file".into(),
        warn: false,
        width: 64,
        fields: vec![
            Field::Label("A file mask:".into()),
            edit_field("*.*"),
            Field::Label("Containing text:".into()),
            edit_field(""),
            Field::Label("Search in:".into()),
            edit_field(dir),
            Field::Check {
                label: "&Case sensitive".into(),
                value: false,
                disabled: false,
            },
        ],
        buttons: vec![
            Button {
                label: "&Search".into(),
            },
            Button {
                label: "&Cancel".into(),
            },
        ],
        focus: 0,
        button: 0,
    }));
}

fn apply_dialog(app: &mut App) {
    if app.active_side().files.is_provider() {
        return;
    }
    app.modal.push(Modal::Form(text_form(
        "apply",
        "Apply command",
        "Command  (!.! full  !@ name  !^ stem  ! ext)",
        "echo !.!",
        "&Apply",
        "&Cancel",
    )));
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
    app.modal.push(Modal::Form(text_form(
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
    app.modal.push(Modal::Form(text_form(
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
    let check = |id: &str, value: bool| Field::Check {
        label: crate::lang::msg(id),
        value,
        disabled: false,
    };
    app.modal.push(Modal::Form(Form {
        id: "opt.editor".into(),
        title: crate::lang::msg("MEditConfigTitle"),
        warn: false,
        width: 76,
        fields: vec![
            check("MEditConfigEditorF4", editor.use_external_editor),
            Field::Label(crate::lang::msg("MEditConfigEditorCommand")),
            edit_field(&editor.external_editor_name),
            Field::Label(crate::lang::msg("MEditConfigInternal")),
            Field::Label(crate::lang::msg("MEditConfigExpandTabsTitle")),
            Field::Combo {
                label: String::new(),
                value: editor.expand_tabs,
                items: config::expand_tabs_items(),
            },
            check("MEditConfigPersistentBlocks", editor.persistent_blocks),
            check("MEditConfigDelRemovesBlocks", editor.del_removes_blocks),
            check("MEditConfigAutoIndent", editor.auto_indent),
            edit_field(editor.tab_size.to_string()),
            Field::Label(crate::lang::msg("MEditConfigTabSize")),
            check("MEditShowWhiteSpace", editor.show_white_space),
            check("MEditCursorBeyondEnd", editor.cursor_beyond_eol),
            check("MEditConfigSelFound", editor.search_sel_found),
            check("MEditConfigCursorAtEnd", editor.search_cursor_at_end),
            check("MEditConfigScrollbar", editor.show_scroll_bar),
            check("MEditConfigLineNumbers", editor.show_line_numbers),
            check("MEditConfigSavePos", editor.save_pos),
            check("MEditConfigSaveShortPos", editor.save_short_pos),
            check("MEditShareWrite", editor.edit_opened_for_write),
            check(
                "MEditLockROFileModification",
                config::read_only_on(editor.read_only_lock, config::READ_ONLY_LOCK_MODIFY),
            ),
            check(
                "MEditWarningBeforeOpenROFile",
                config::read_only_on(editor.read_only_lock, config::READ_ONLY_LOCK_WARN),
            ),
            check("MEditAutoDetectCodePage", editor.auto_detect_code_page),
            Field::Label(crate::lang::msg("MEditConfigDefaultCodePage")),
            edit_field(editor.default_code_page.to_string()),
        ],
        buttons: vec![
            Button {
                label: "&Ok".into(),
            },
            Button {
                label: "&Cancel".into(),
            },
        ],
        focus: 0,
        button: 0,
    }));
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

fn color_edit_form(app: &App, name: &str) -> Form {
    let stored = crate::configdb::ConfigDb::open()
        .ok()
        .and_then(|db| db.get_color(name));
    let (fg, bg) =
        crate::colors::shown_indexes(stored.as_deref(), &app.config.color_scheme, name);
    let title = crate::colors::leaf_msg(name)
        .map(crate::lang::msg)
        .unwrap_or_else(|| crate::lang::msg("MSetColorTitle"));
    Form {
        id: format!("colors.edit:{name}"),
        title,
        warn: false,
        width: 40,
        fields: vec![
            Field::Label(crate::lang::msg("MSetColorForeground")),
            edit_field(fg.to_string()),
            Field::Label(crate::lang::msg("MSetColorBackground")),
            edit_field(bg.to_string()),
        ],
        buttons: vec![
            Button {
                label: "&Ok".into(),
            },
            Button {
                label: "&Cancel".into(),
            },
        ],
        focus: 0,
        button: 0,
    }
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
        app.modal.push(Modal::Form(color_edit_form(app, name)));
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

pub(crate) fn highlight_form(rule: &config::HighlightRule) -> Form {
    Form {
        id: "opt.highlight.edit".into(),
        title: crate::lang::msg("MFileHilightTitle"),
        warn: false,
        width: 76,
        fields: vec![
            Field::Label(crate::lang::msg("MFileFilterMatchMask")),
            edit_field(&rule.mask),
            Field::Label(crate::lang::msg("MHighlightMark")),
            edit_field(&rule.mark),
            Field::Label(crate::lang::msg("MSetColorForeground")),
            edit_field(rule.fg.to_string()),
            Field::Check {
                label: crate::lang::msg("MHighlightContinueProcessing"),
                value: rule.continue_processing,
                disabled: false,
            },
        ],
        buttons: vec![
            Button {
                label: crate::lang::msg("MOk"),
            },
            Button {
                label: crate::lang::msg("MCancel"),
            },
        ],
        focus: 0,
        button: 0,
    }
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
                .push(Modal::Form(highlight_form(&config::HighlightRule::default())));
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
            app.modal.push(Modal::Form(highlight_form(&rule)));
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

fn apply_highlight_edit(app: &mut App, texts: &[String], checks: &[bool]) {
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

fn assoc_menu(app: &mut App) {
    let mut items: Vec<VItem> = app
        .config
        .associations
        .iter()
        .enumerate()
        .map(|(i, a)| VItem::item(&format!("{i}"), &format!("{}  {}", a.mask, a.command), ""))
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
    let vols = fs::volumes();
    let mut items = Vec::new();
    for vol in vols {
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

fn video_info(app: &mut App) {
    info(
        app,
        "Video mode",
        &format!(
            "Terminal size  {} x {}\nThe host terminal owns the real video mode.\nCtrl+Up/Down changes the panel height. Ctrl+Left/Right changes the split.",
            app.cols, app.rows
        ),
    );
}

pub fn help(app: &mut App, topic: Topic) {
    app.screens.push(Screen::Help(Help::open(topic)));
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
    app.quit = true;
}

pub fn on_done(app: &mut App, done: Done) {
    match done {
        Done::Dialog(result) if matches!(result.id.as_str(), "copy" | "move") => {
            on_form(app, &result.id, &result.texts, &result.checks, &[])
        }
        Done::Dialog(result) if result.id == "transfer.rename" => {
            if let Some(Job::Transfer(t)) = app.job.as_mut() {
                match jobs::rename_conflict(t, &result.texts[0], result.checks[0]) {
                    Err(err) => warn(app, "Rename", &err),
                    Ok(()) if app.config.dialog.edit_history => {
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
        Done::Dialog(result) if result.id == "link" => crate::links::submit(app, result),
        Done::Dialog(result) if result.id == "opt.system" => apply_system_settings(app, result),
        Done::Dialog(result) if result.id == "mkdir" => crate::mkdir::submit(app, result),
        Done::Dialog(result) => on_form(app, &result.id, &[], &result.checks, &[]),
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
        "drive.left" => open_on_side(app, SideId::Left, PathBuf::from(item)),
        "drive.right" => open_on_side(app, SideId::Right, PathBuf::from(item)),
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
        "plugins" => plugin_pick(app, item),
        "usermenu" => {
            if let Ok(i) = item.parse::<usize>() {
                if let Some(cmd) = app.config.user_menu.get(i).map(|u| u.command.clone()) {
                    if cmd.is_empty() {
                        app.shell = Some(ShellCmd {
                            line: platform::process::shell_program(),
                            cwd: app.work_dir(),
                        });
                    } else if let Some(entry) = current_file(app) {
                        let line = expand_template(&cmd, &entry.info.path);
                        app.shell = Some(ShellCmd {
                            line,
                            cwd: app.work_dir(),
                        });
                    } else {
                        app.shell = Some(ShellCmd {
                            line: cmd,
                            cwd: app.work_dir(),
                        });
                    }
                }
            }
        }
        "modes" => {
            if let Some(d) = item.strip_prefix("mode.") {
                if let Ok(n) = d.parse::<u8>() {
                    app.active_side_mut().files.set_view_mode(filelist::mode_from_digit(n));
                    app.active_side_mut().view = PanelView::Files;
                    crate::input::ensure_active_file_visible(app);
                }
            }
        }
        "colors" => color_pick(app, item),
        "colors.group" => color_group_pick(app, item),
        "opt.language" => {
            if app.config.language.choose(item) {
                if let Ok(db) = crate::configdb::ConfigDb::open() {
                    let _ = app.config.write_language(&db);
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
            "add" => app.modal.push(Modal::Form(Form {
                id: "assoc.add".into(),
                title: "Association".into(),
                warn: false,
                width: 64,
                fields: vec![
                    Field::Label("Mask".into()),
                    edit_field("*.*"),
                    Field::Label("Command".into()),
                    edit_field("echo !.!"),
                ],
                buttons: vec![
                    Button {
                        label: "&Add".into(),
                    },
                    Button {
                        label: "&Cancel".into(),
                    },
                ],
                focus: 0,
                button: 0,
            })),
            "clear" => app.config.associations.clear(),
            _ => {}
        },
        "shortcuts" => {
            if let Some(n) = item.strip_prefix("go.") {
                if let Ok(i) = n.parse::<usize>() {
                    if let Some(Some(path)) = app.config.shortcuts.get(i).cloned() {
                        app.enter_dir(path);
                    }
                }
            } else if item == "set" {
                app.modal.push(Modal::Form(text_form(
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
            side.view = PanelView::Files;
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

fn on_ask(app: &mut App, id: &str, button: usize) {
    match id {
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
        "quit" if button == 0 => finish_quit(app),
        "delete" if button == 0 => start_delete(app, DeleteMode::Configured),
        "wipe" if button == 0 => start_delete(app, DeleteMode::Wipe),
        "tree.delete.permanent" if button == 0 => start_delete(app, DeleteMode::Permanent),
        "delete" | "wipe" | "tree.delete.permanent" => app.pending_tree_target = None,
        "editor.view" if button <= 1 => switch_to_viewer(app, button == 0),
        "editor.view.recreate" if button == 0 => switch_to_viewer(app, true),
        "editor.save" | "quit.editor" => {
            if button > 1 { return; }
            if button == 0 {
                let saved = match app.screens.last_mut() {
                    Some(Screen::Editor(ed)) => ed.save(),
                    _ => Ok(()),
                };
                if let Err(err) = saved {
                    warn(app, "Editor", &err);
                    return;
                }
                app.screens.pop();
                app.refresh_both();
            } else if button == 1 {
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
                        d.edit(&msg("MCopyRenameText"), &platform::path::display(&name));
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
            let dest = if current_only {
                dest.strip_prefix('"').and_then(|value| value.strip_suffix('"')).unwrap_or(dest)
            } else { dest };
            if current_only && (dest.is_empty() || dest == targets[0].info.name) {
                warn(app, "File operation", "Source and destination are the same.");
                return;
            }
            match jobs::plan_transfer(&targets, dest, &base, moving, follow) {
                Ok(mut job) => {
                    job.current_only = current_only;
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
            let mask = texts.first().cloned().unwrap_or_else(|| "*.*".into());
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
                archives: false,
            };
            let session = crate::findfile::FindSession::start(&query);
            app.screens.push(Screen::Find(session));
            app.job = Some(Job::Find(jobs::plan_find_with_groups(query, &app.config.mask_groups)));
        }
        "panel.filter.new" | "panel.filter.edit" => crate::filtermenu::submit(app, id, texts, checks, combos),
        "apply" => {
            let tmpl = texts.first().cloned().unwrap_or_default();
            let targets = app.active_side_mut().files.job_targets();
            let cwd = app.work_dir();
            let mut script = String::new();
            for ent in &targets {
                script.push_str(&expand_template(&tmpl, &ent.info.path));
                script.push('\n');
            }
            if !script.is_empty() {
                app.shell = Some(ShellCmd { line: script, cwd });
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
            let name = texts.first().cloned().unwrap_or_default();
            if name.is_empty() {
                return;
            }
            let path = platform::path::parse_user(&app.work_dir(), &name);
            open_editor(app, &path);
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
        "opt.highlight.edit" => apply_highlight_edit(app, texts, checks),
        "assoc.add" => {
            let mask = texts.first().cloned().unwrap_or_default();
            let command = texts.get(1).cloned().unwrap_or_default();
            if !mask.is_empty() && !command.is_empty() {
                app.config
                    .associations
                    .push(crate::config::Association { mask, command });
            }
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
            if let Some(n) = texts.first().and_then(|s| s.trim().parse::<usize>().ok()) {
                if let Some(Screen::Viewer(v)) = app.screens.last_mut() {
                    v.goto_line(n);
                } else if let Some(viewer) = app.active_side_mut().auxiliary.viewer_mut() {
                    viewer.goto_line(n);
                }
            }
        }
        "search" => {
            let text = texts.first().cloned().unwrap_or_default();
            match app.screens.last_mut() {
                Some(Screen::Viewer(v)) => {
                    v.search = text;
                    if !v.search_next() {
                        // leave a note in status via search string
                    }
                }
                Some(Screen::Editor(e)) => {
                    e.search = text;
                    e.search_next();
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
                e.replace_one();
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
    let Some((targets, tree_target)) = confirmed_targets(app) else {
        return;
    };
    let mut job = jobs::plan_delete(
        &targets,
        mode == DeleteMode::Wipe,
        mode == DeleteMode::Configured && app.config.use_trash,
    );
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
            text.push_str(&item.label);
            text.push('|');
            text.push_str(&item.command);
            text.push('\n');
        }
        let _ = fs::write_bytes(&path, text.as_bytes());
    }
    open_editor(app, &path);
    app.config.user_menu = read_user_menu(&path);
}

fn read_user_menu(path: &Path) -> Vec<UserItem> {
    let Ok(bytes) = fs::read_bytes(path) else {
        return Config::default().user_menu;
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut items = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((label, command)) = line.split_once('|') {
            items.push(UserItem {
                label: label.trim().to_string(),
                command: command.trim().to_string(),
            });
        }
    }
    if items.is_empty() {
        Config::default().user_menu
    } else {
        items
    }
}

pub fn expand_template(tmpl: &str, file: &Path) -> String {
    let name = file
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let stem = file
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let ext = file
        .extension()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let full = file.to_string_lossy().to_string();
    let mut out = tmpl.replace("!!", "\u{1}");
    out = out.replace("!.!", &full);
    out = out.replace("!@", &name);
    out = out.replace("!^", &stem);
    out = out.replace('!', &ext);
    out.replace('\u{1}', "!")
}

pub fn run_current_or_insert(app: &mut App) {
    match app.activate_current() {
        crate::state::Activate::RunFile(entry) => {
            if let Some(cmd) = association_for(app, &entry) {
                let line = expand_template(&cmd, &entry.info.path);
                app.shell = Some(ShellCmd {
                    line,
                    cwd: app.work_dir(),
                });
                return;
            }
            if fs::is_executable(&entry.info) && entry.inner.is_none() {
                app.shell = Some(ShellCmd {
                    line: platform::path::quote_if_needed(&entry.info.path.to_string_lossy()),
                    cwd: app.work_dir(),
                });
                return;
            }
            let name = if app.config.quote_names {
                platform::path::quote_if_needed(&entry.info.name)
            } else {
                entry.info.name.clone()
            };
            app.cmdline.insert(&name);
        }
        _ => {}
    }
}

fn association_for(app: &App, entry: &Entry) -> Option<String> {
    let mask_name = &entry.info.name;
    for assoc in &app.config.associations {
        if crate::filemasks::Mask::with_groups(&assoc.mask, &app.config.mask_groups).matches(mask_name, entry.info.is_dir) {
            return Some(assoc.command.clone());
        }
    }
    None
}

pub fn execute_cmdline(app: &mut App) {
    let line = app.cmdline.text.trim().to_string();
    if line.is_empty() {
        run_current_or_insert(app);
        return;
    }
    let cwd = app.work_dir();
    if let Err(error) = app.config.remember_command(&line, &cwd) {
        warn(app, "Command history", &error.to_string());
    }
    app.shell = Some(ShellCmd { line, cwd });
    app.cmdline.clear();
}

pub fn poll_job_prompt(app: &mut App) {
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
            format!("{}: {}", label("MCopySource"), conflict.src.display()),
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
        Job::Count(c) => {
            info(
                app,
                "Folder",
                &format!(
                    "{}\n{} directories\n{} files\n{} bytes",
                    c.title,
                    c.dirs,
                    c.files,
                    crate::interf::thousands(c.bytes)
                ),
            );
        }
    }
}

pub fn search_dialog(app: &mut App) {
    app.modal.push(Modal::Form(text_form(
        "search", "Search", "Find", "", "&Find", "&Cancel",
    )));
}

pub fn replace_dialog(app: &mut App) {
    app.modal.push(Modal::Form(Form {
        id: "replace".into(),
        title: "Replace".into(),
        warn: false,
        width: 50,
        fields: vec![
            Field::Label("Find".into()),
            edit_field(""),
            Field::Label("Replace with".into()),
            edit_field(""),
        ],
        buttons: vec![
            Button {
                label: "&Replace".into(),
            },
            Button {
                label: "&Cancel".into(),
            },
        ],
        focus: 0,
        button: 0,
    }));
}

pub fn goto_dialog(app: &mut App) {
    app.modal.push(Modal::Form(text_form(
        "goto", "Go to", "Line", "1", "&Go", "&Cancel",
    )));
}

pub fn save_as_dialog(app: &mut App) {
    let name = app
        .screens
        .last()
        .and_then(|s| match s {
            Screen::Editor(e) => Some(
                e.path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
            ),
            _ => None,
        })
        .unwrap_or_default();
    app.modal.push(Modal::Form(text_form(
        "saveas",
        "Save as",
        "File name",
        &name,
        "&Save",
        "&Cancel",
    )));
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
    panel.view = PanelView::Files;
    panel.tree = TreePanel::default();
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
    let check = |id: &str, value: bool| Field::Check {
        label: crate::lang::msg(id),
        value,
        disabled: false,
    };
    app.modal.push(Modal::Form(Form {
        id: "opt.interface".into(),
        title: crate::lang::msg("MConfigInterfaceTitle"),
        warn: false,
        width: 56,
        fields: vec![
            check("MConfigClock", show_clock),
            check("MConfigMouse", use_mouse),
            check("MConfigKeyBar", show_keybar),
            check("MConfigMenuBar", ui.show_menu_bar),
            check("MConfigSaver", ui.screen_saver),
            edit_field(ui.screen_saver_time.to_string()),
            Field::Label(crate::lang::msg("MConfigSaverMinutes")),
            check("MConfigCopyTotal", ui.copy_show_total),
            check("MConfigCopyTimeRule", ui.copy_time_rule != 0),
            check("MConfigDeleteTotal", ui.del_show_total),
            check("MConfigPgUpChangeDisk", ui.ctrl_pg_up),
            check(
                "MConfigUseVirtualTerminalForRendering",
                ui.virtual_terminal_rendering,
            ),
            check(
                "MConfigFullWidthAwareRendering",
                ui.full_width_aware_rendering,
            ),
            check("MConfigClearType", ui.clear_type),
            check("MConfigSetConsoleIcon", ui.set_icon),
            edit_field(ui.icon_index.to_string()),
            check("MConfigSetAdminConsoleIcon", ui.set_admin_icon),
            Field::Label(crate::lang::msg("MConfigTitleAddons")),
            edit_field(ui.title_addons),
        ],
        buttons: vec![
            Button {
                label: "&Ok".into(),
            },
            Button {
                label: "&Cancel".into(),
            },
        ],
        focus: 0,
        button: 0,
    }));
}

fn tree_settings(app: &mut App) {
    let tree = &app.config.tree;
    app.modal.push(Modal::Form(Form {
        id: "opt.tree".into(),
        title: crate::lang::msg("MConfigTreeTitle"),
        warn: false,
        width: 56,
        fields: vec![
            Field::Check {
                label: crate::lang::msg("MConfigTreeAutoChange"),
                value: tree.auto_change_folder,
                disabled: false,
            },
            Field::Label(crate::lang::msg("MConfigTreeLabelMinFolder")),
            edit_field(tree.min_tree_count.to_string()),
        ],
        buttons: vec![
            Button {
                label: "&Ok".into(),
            },
            Button {
                label: "&Cancel".into(),
            },
        ],
        focus: 0,
        button: 0,
    }));
}

fn panel_settings(app: &mut App) {
    let panel = &app.config.panel;
    let check = |id: &str, value: bool| Field::Check {
        label: crate::lang::msg(id),
        value,
        disabled: false,
    };
    app.modal.push(Modal::Form(Form {
        id: "opt.panel".into(),
        title: crate::lang::msg("MConfigPanelTitle"),
        warn: false,
        width: 56,
        fields: vec![
            check("MConfigHidden", panel.show_hidden),
            check("MConfigHighlight", panel.highlight),
            check("MConfigSelectFolders", panel.select_folders),
            check("MConfigRightClickSelect", panel.right_click_select),
            check("MConfigSortFolderExt", panel.sort_folder_ext),
            check("MConfigAllowReverseSort", panel.reverse_sort),
            check("MConfigAutoUpdateLimit", panel.auto_update_limit != 0),
            Field::Label(crate::lang::msg("MConfigAutoUpdateLimit2")),
            edit_field(panel.auto_update_limit.to_string()),
            check(
                "MConfigAutoUpdateRemoteDrive",
                panel.auto_update_remote_drive,
            ),
            check("MConfigShowColumns", panel.column_titles),
            check("MConfigShowStatus", panel.status_line),
            check("MConfigDetailedJunction", panel.detailed_junction),
            check("MConfigShowTotal", panel.total_info),
            check("MConfigShowFree", panel.free_info),
            check("MConfigShowScrollbar", panel.scrollbar),
            check("MConfigShowScreensNumber", panel.screens_number),
            check("MConfigShowSortMode", panel.sort_mode),
            check("MConfigShowDotsInRoot", panel.show_dots_in_root),
        ],
        buttons: vec![
            Button {
                label: "&Ok".into(),
            },
            Button {
                label: "&Cancel".into(),
            },
        ],
        focus: 0,
        button: 0,
    }));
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
        dialog.checkbox(&msg(id), checked);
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
    system.apply_dialog(&result.checks, result.combos[0]);
    let switching = system.save_history != app.config.system.save_history;
    let profile = app.config.live_history_db.as_deref();
    let db = profile.map_or_else(crate::configdb::ConfigDb::open, crate::configdb::ConfigDb::open_at);
    let written = db.and_then(|db| db.atomic(|| {
        let history = if switching && system.save_history && profile.is_some() {
            Some(db.command_history()?)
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
        Ok(_) => {}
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
    let items = vmenu_click_items();
    let combo = |label: &str, value: i64| Field::Combo {
        label: crate::lang::msg(label),
        value,
        items: items.clone(),
    };
    app.modal.push(Modal::Form(Form {
        id: "opt.vmenu".into(),
        title: crate::lang::msg("MConfigVMenuTitle"),
        warn: false,
        width: 78,
        fields: vec![
            combo("MConfigVMenuLBtnClick", vmenu.l_btn_click),
            combo("MConfigVMenuRBtnClick", vmenu.r_btn_click),
            combo("MConfigVMenuMBtnClick", vmenu.m_btn_click),
        ],
        buttons: vec![
            Button {
                label: "&Ok".into(),
            },
            Button {
                label: "&Cancel".into(),
            },
        ],
        focus: 0,
        button: 0,
    }));
}

fn info_panel_settings(app: &mut App) {
    let info = &app.config.info_panel;
    let check = |id: &str, value: bool| Field::Check {
        label: crate::lang::msg(id),
        value,
        disabled: false,
    };
    let combo = |label: &str, value: i64, items: Vec<(i64, String)>| Field::Combo {
        label: crate::lang::msg(label),
        value,
        items,
    };
    app.modal.push(Modal::Form(Form {
        id: "opt.info".into(),
        title: crate::lang::msg("MConfigInfoPanelTitle"),
        warn: false,
        width: 78,
        fields: vec![
            check("MConfigInfoPanelShowPowerStatus", info.show_power_status),
            check("MConfigInfoPanelShowCDInfo", info.show_cd_info),
            combo(
                "MConfigInfoPanelCNTitle",
                info.computer_name_format,
                computer_name_items(),
            ),
            combo(
                "MConfigInfoPanelUNTitle",
                info.user_name_format,
                user_name_items(),
            ),
        ],
        buttons: vec![
            Button {
                label: "&Ok".into(),
            },
            Button {
                label: "&Cancel".into(),
            },
        ],
        focus: 0,
        button: 0,
    }));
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

pub(crate) fn panel_mode_form(mode: &config::PanelMode) -> Form {
    let mut fields = vec![
        Field::Label(crate::lang::msg("MEditPanelModeName")),
        edit_field(&mode.name),
        Field::Label(crate::lang::msg("MEditPanelModeTypes")),
        edit_field(&mode.column_titles),
        Field::Label(crate::lang::msg("MEditPanelModeWidths")),
        edit_field(&mode.column_widths),
        Field::Label(crate::lang::msg("MEditPanelModeStatusTypes")),
        edit_field(&mode.status_column_titles),
        Field::Label(crate::lang::msg("MEditPanelModeStatusWidths")),
        edit_field(&mode.status_column_widths),
    ];
    for (id, on) in PANEL_MODE_CHECKS.iter().copied().zip(mode.checks()) {
        fields.push(Field::Check {
            label: crate::lang::msg(id),
            value: on,
            disabled: false,
        });
    }
    Form {
        id: "opt.modes.edit".into(),
        title: crate::lang::msg("MEditPanelModes"),
        warn: false,
        width: 76,
        fields,
        buttons: vec![
            Button {
                label: crate::lang::msg("MOk"),
            },
            Button {
                label: crate::lang::msg("MCancel"),
            },
        ],
        focus: 0,
        button: 0,
    }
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
                .push(Modal::Form(panel_mode_form(&config::PanelMode::default())));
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
            app.modal.push(Modal::Form(panel_mode_form(&mode)));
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
                .push(Modal::Form(mask_group_form("opt.masks.insert", "", "")));
        }
        crate::widgets::MaskCmd::Edit => {
            let Some(name) = selected_mask_name(app) else {
                return;
            };
            let value = existing_config_db()
                .and_then(|db| db.get_string(config::MASKS_KEY, &name))
                .unwrap_or_default();
            app.modal.push(Modal::Form(mask_group_form(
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
            app.modal.push(Modal::Form(text_form(
                "opt.masks.find",
                &title,
                &label,
                "",
                &ok,
                &cancel,
            )));
        }
    }
}

fn mask_group_form(id: &str, name: &str, masks: &str) -> Form {
    Form {
        id: id.into(),
        title: crate::lang::msg("MMaskGroupTitle"),
        warn: false,
        width: 72,
        fields: vec![
            Field::Label(crate::lang::msg("MMaskGroupName")),
            edit_field(name),
            Field::Label(crate::lang::msg("MMaskGroupMasks")),
            edit_field(masks),
        ],
        buttons: vec![
            Button {
                label: crate::lang::msg("MOk"),
            },
            Button {
                label: crate::lang::msg("MCancel"),
            },
        ],
        focus: 0,
        button: 0,
    }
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
    let check = |id: &str, value: bool| Field::Check {
        label: crate::lang::msg(id),
        value,
        disabled: false,
    };
    app.modal.push(Modal::Form(Form {
        id: "opt.cmdline".into(),
        title: crate::lang::msg("MConfigCmdlineTitle"),
        warn: false,
        width: 56,
        fields: vec![
            check("MConfigCmdlineEditBlock", cmdline.edit_block),
            check("MConfigCmdlineDelRemovesBlocks", cmdline.del_removes_blocks),
            check("MConfigCmdlineAutoComplete", cmdline.auto_complete),
            check("MConfigCmdlineUsePromptFormat", cmdline.use_prompt_format),
            edit_field(cmdline.prompt_format.clone()),
            check("MConfigCmdlineUseHomeDir", cmdline.use_home_dir),
            edit_field(cmdline.home_dir.clone()),
        ],
        buttons: vec![
            Button {
                label: "&Ok".into(),
            },
            Button {
                label: "&Cancel".into(),
            },
        ],
        focus: 0,
        button: 0,
    }));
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
    let check = |id: &str, value: bool| Field::Check {
        label: crate::lang::msg(id),
        value,
        disabled: false,
    };
    app.modal.push(Modal::Form(Form {
        id: "opt.plugman".into(),
        title: crate::lang::msg("MPluginsManagerSettingsTitle"),
        warn: false,
        width: 56,
        fields: vec![
            check("MPluginsManagerOEMPluginsSupport", plug.oem_plugins_support),
            check("MPluginsManagerScanSymlinks", plug.scan_symlinks),
            Field::Label(crate::lang::msg("MPluginConfirmationTitle")),
            check("MPluginsManagerOFP", plug.open_file_plugin),
            check("MPluginsManagerStdAssoc", plug.standard_association),
            check("MPluginsManagerEvenOne", plug.even_if_only_one_plugin),
            check("MPluginsManagerSFL", plug.set_find_list),
            check("MPluginsManagerPF", plug.prefix),
        ],
        buttons: vec![
            Button {
                label: "&Ok".into(),
            },
            Button {
                label: "&Cancel".into(),
            },
        ],
        focus: 0,
        button: 0,
    }));
}

/// `wrap` stays `config.viewer_wrap`. Tab size and visible NUL come from `Viewer` rows.
pub(crate) fn configured_viewer(app: &App, path: &Path) -> Result<Viewer, String> {
    Viewer::open(
        path,
        app.config.viewer_wrap,
        app.config.viewer.tab_size,
        app.config.viewer.visible_0x00,
    )
}

fn viewer_settings(app: &mut App) {
    let viewer = &app.config.viewer;
    let check = |id: &str, value: bool, disabled: bool| Field::Check {
        label: crate::lang::msg(id),
        value,
        disabled,
    };
    let save_codepage = if viewer.save_pos {
        true
    } else {
        viewer.save_codepage
    };
    app.modal.push(Modal::Form(Form {
        id: "opt.viewer".into(),
        title: crate::lang::msg("MViewConfigTitle"),
        warn: false,
        width: 72,
        fields: vec![
            check("MViewConfigExternalF3", viewer.use_external_viewer, false),
            Field::Label(crate::lang::msg("MViewConfigExternalCommand")),
            edit_field(&viewer.external_viewer_name),
            Field::Label(crate::lang::msg("MViewConfigInternal")),
            check(
                "MViewConfigPersistentSelection",
                viewer.persistent_blocks,
                false,
            ),
            edit_field(viewer.tab_size.to_string()),
            Field::Label(crate::lang::msg("MViewConfigTabSize")),
            check("MViewConfigArrows", viewer.show_arrows, false),
            check("MViewConfigVisible0x00", viewer.visible_0x00, false),
            check("MViewConfigScrollbar", viewer.show_scrollbar, false),
            check("MViewConfigSavePos", viewer.save_pos, false),
            check("MViewConfigSaveCodepage", save_codepage, viewer.save_pos),
            check("MViewConfigSaveShortPos", viewer.save_short_pos, false),
            edit_field(viewer.max_line_size.to_string()),
            Field::Label(crate::lang::msg("MViewConfigMaxLineSize")),
            check("MViewConfigSaveViewMode", viewer.save_view_mode, false),
            check("MViewConfigSaveWrapMode", viewer.save_wrap_mode, false),
            check("MViewConfigDetectDumpMode", viewer.detect_dump_mode, false),
            check(
                "MViewAutoDetectCodePage",
                viewer.auto_detect_code_page,
                false,
            ),
            Field::Label(crate::lang::msg("MViewConfigDefaultCodePage")),
            edit_field(viewer.default_code_page.to_string()),
        ],
        buttons: vec![
            Button {
                label: "&Ok".into(),
            },
            Button {
                label: "&Cancel".into(),
            },
        ],
        focus: 0,
        button: 0,
    }));
}

fn folder_info_settings(app: &mut App) {
    app.modal.push(Modal::Form(Form {
        id: "opt.folderinfo".into(),
        title: crate::lang::msg("MSetFolderInfoTitle"),
        warn: false,
        width: 76,
        fields: vec![
            Field::Label(crate::lang::msg("MSetFolderInfoNames")),
            edit_field(&app.config.system.folder_info_files),
        ],
        buttons: vec![
            Button {
                label: crate::lang::msg("MOk"),
            },
            Button {
                label: crate::lang::msg("MCancel"),
            },
        ],
        focus: 0,
        button: 0,
    }));
}

fn diz_update_items() -> Vec<(i64, String)> {
    vec![
        (config::DIZ_NOT_UPDATE, crate::lang::msg("MCfgDizNotUpdate")),
        (
            config::DIZ_UPDATE_IF_DISPLAYED,
            crate::lang::msg("MCfgDizUpdateIfDisplayed"),
        ),
        (
            config::DIZ_UPDATE_ALWAYS,
            crate::lang::msg("MCfgDizAlwaysUpdate"),
        ),
    ]
}

fn diz_settings(app: &mut App) {
    let diz = &app.config.diz;
    let check = |id: &str, value: bool| Field::Check {
        label: crate::lang::msg(id),
        value,
        disabled: false,
    };
    app.modal.push(Modal::Form(Form {
        id: "opt.desc".into(),
        title: crate::lang::msg("MCfgDizTitle"),
        warn: false,
        width: 78,
        fields: vec![
            Field::Label(crate::lang::msg("MCfgDizListNames")),
            edit_field(&diz.list_names),
            check("MCfgDizSetHidden", diz.set_hidden),
            check("MCfgDizROUpdate", diz.ro_update),
            edit_field(diz.start_pos.to_string()),
            Field::Label(crate::lang::msg("MCfgDizStartPos")),
            Field::Combo {
                label: String::new(),
                value: diz.update_mode,
                items: diz_update_items(),
            },
            check("MCfgDizAnsiByDefault", diz.ansi_by_default),
            check("MCfgDizSaveInUTF", diz.save_in_utf),
        ],
        buttons: vec![
            Button {
                label: "&Ok".into(),
            },
            Button {
                label: "&Cancel".into(),
            },
        ],
        focus: 0,
        button: 0,
    }));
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
    let fields = rows
        .into_iter()
        .map(|(id, value)| Field::Check {
            label: crate::lang::msg(id),
            value,
            disabled: false,
        })
        .collect();
    app.modal.push(Modal::Form(Form {
        id: "opt.confirm".into(),
        title: crate::lang::msg("MSetConfirmTitle"),
        warn: false,
        width: 56,
        fields,
        buttons: vec![
            Button {
                label: "&Ok".into(),
            },
            Button {
                label: "&Cancel".into(),
            },
        ],
        focus: 0,
        button: 0,
    }));
}

fn flags(app: &mut App, id: &str, title: &str, rows: Vec<(&str, bool)>) {
    let fields = rows
        .into_iter()
        .map(|(label, value)| Field::Check {
            label: label.into(),
            value,
            disabled: false,
        })
        .collect();
    app.modal.push(Modal::Form(Form {
        id: id.into(),
        title: title.into(),
        warn: false,
        width: 52,
        fields,
        buttons: vec![
            Button {
                label: "&Ok".into(),
            },
            Button {
                label: "&Cancel".into(),
            },
        ],
        focus: 0,
        button: 0,
    }));
}

fn text_form(id: &str, title: &str, label: &str, value: &str, ok: &str, cancel: &str) -> Form {
    Form {
        id: id.into(),
        title: title.into(),
        warn: false,
        width: 62,
        fields: vec![Field::Label(label.into()), edit_field(value)],
        buttons: vec![
            Button { label: ok.into() },
            Button {
                label: cancel.into(),
            },
        ],
        focus: 0,
        button: 0,
    }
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
    // Reload in case the user just edited the file.
    let path = platform::env::config_dir().join("usermenu.txt");
    if fs::exists(&path) {
        app.config.user_menu = read_user_menu(&path);
    }
    app.modal.push(Modal::List(menus::user_menu(app)));
}

pub fn adjacent_file(app: &mut App, next: bool) -> Option<PathBuf> {
    let files = &app.active_side().files;
    let cur = files.cursor as isize + if next { 1 } else { -1 };
    if cur < 0 || cur >= files.len_view() as isize {
        return None;
    }
    let idx = files.view[cur as usize];
    let ent = &files.entries[idx];
    if !ent.is_file_target() || ent.info.is_dir {
        return None;
    }
    Some(ent.info.path.clone())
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
        let Some(Modal::Form(form)) = app.modal.last() else {
            panic!("expected Describe");
        };
        assert!(matches!(&form.fields[0], Field::Label(s) if s.contains("alpha")));
        assert!(matches!(&form.fields[1], Field::Edit { value, .. } if value == "first"));
        app.modal.pop();
        on_form(&mut app, "describe", &["edited".into()], &[], &[]);
        assert_eq!(app.left.files.selected_snapshot(), ["beta"]);
        assert!(
            matches!(app.modal.last(), Some(Modal::Form(form)) if matches!(&form.fields[0], Field::Label(s) if s.contains("beta")))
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
