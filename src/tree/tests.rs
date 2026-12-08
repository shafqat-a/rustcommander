use super::*;
use crate::{
    actions,
    config::TreeSettings,
    configdb::ConfigDb,
    input,
    keys::{BaseKey, Input, Key},
    state::{fs_dir, App, PanelView},
    widgets::Modal,
};

fn scratch() -> (fs::TestScratchDir, fs::TestScratchDir, App) {
    let left = fs::TestScratchDir::new();
    let right = fs::TestScratchDir::new();
    for sub in ["alpha", "alpha/nested", "beta"] {
        fs::create_dir(&right.0.join(sub)).unwrap();
    }
    let mut app = App::fresh(left.0.clone(), right.0.clone());
    app.tree_mount_roots = Some(vec![left.0.clone(), right.0.clone()]);
    let db = ConfigDb::open_at(&left.0.join("opt.db")).unwrap();
    db.set_bool("Panel.Tree", "TurnOffCompletely", false)
        .unwrap();
    app.config.tree = TreeSettings::load(&db);
    (left, right, app)
}
fn key(app: &mut App, base: BaseKey) {
    input::on_input(app, Input::Key(Key::plain(base)));
}
fn f10(app: &mut App, alt: bool, shift: bool) {
    input::on_input(
        app,
        Input::Key(Key {
            base: BaseKey::F(10),
            ctrl: false,
            alt,
            shift,
        }),
    );
}
#[test]
fn normal_tree_navigation_updates_opposite_only_and_removes_stale_rows() {
    let (_left, right, mut app) = scratch();
    actions::run_menu(&mut app, "left.tree");
    assert_eq!(app.left.tree.current().unwrap().path, right.0);
    key(&mut app, BaseKey::Down);
    assert_eq!(app.left.tree.current().unwrap().name, "alpha");
    key(&mut app, BaseKey::Enter);
    assert_eq!(app.left.view, PanelView::Tree);
    assert_eq!(fs_dir(&app.right.files), Some(right.0.join("alpha")));
    key(&mut app, BaseKey::Char('+'));
    assert_eq!(app.left.tree.current().unwrap().name, "beta");
    assert_eq!(fs_dir(&app.right.files), Some(right.0.join("alpha")));
    app.config.tree.auto_change_folder = true;
    key(&mut app, BaseKey::Char('-'));
    key(&mut app, BaseKey::Down);
    assert_eq!(fs_dir(&app.right.files), Some(right.0.join("alpha/nested")));
    fs::remove_directory(&right.0.join("alpha/nested")).unwrap();
    key(&mut app, BaseKey::Enter);
    assert!(app.left.tree.rows.iter().all(|r| r.name != "nested"));
}
#[test]
fn private_disable_flag_blocks_tree_and_picker_by_default() {
    let (_left, _right, mut app) = scratch();
    app.config.tree = TreeSettings::default();
    actions::run_menu(&mut app, "left.tree");
    f10(&mut app, true, false);
    assert!(app.modal.is_empty());
    assert_eq!(app.left.view, PanelView::Files);
}
#[test]
fn folder_picker_changes_only_on_accept_and_writes_copy_destination() {
    let (left, right, mut app) = scratch();
    fs::create_dir(&left.0.join("src")).unwrap();
    app.refresh_both();
    f10(&mut app, true, false);
    assert_eq!(app.modal.len(), 1);
    key(&mut app, BaseKey::Down);
    key(&mut app, BaseKey::Esc);
    assert_eq!(fs_dir(&app.left.files), Some(left.0.clone()));
    app.left.files.position_on("src");
    key(&mut app, BaseKey::F(5));
    f10(&mut app, true, false);
    assert_eq!(app.modal.len(), 2);
    key(&mut app, BaseKey::Down);
    key(&mut app, BaseKey::Enter);
    let Some(Modal::Form(form)) = app.modal.last() else {
        panic!("missing copy dialog")
    };
    assert_eq!(Path::new(&form.edits()[0]), right.0.join("alpha"));
    f10(&mut app, false, true);
    key(&mut app, BaseKey::Down);
    key(&mut app, BaseKey::Enter);
    let Some(Modal::Form(form)) = app.modal.last() else {
        panic!("missing copy dialog")
    };
    assert_eq!(Path::new(&form.edits()[0]), right.0.join("alpha/nested"));
    key(&mut app, BaseKey::Esc);
    f10(&mut app, true, false);
    key(&mut app, BaseKey::Down);
    key(&mut app, BaseKey::Enter);
    assert_eq!(fs_dir(&app.left.files), Some(left.0.join("src")));
}

#[test]
fn picker_search_mouse_and_refresh_stay_modal() {
    use crate::keys::{Mouse, MouseButton, MouseKind};
    let (left, _right, mut app) = scratch();
    for name in ["one", "two"] {
        fs::create_dir(&left.0.join(name)).unwrap();
    }
    fs::symlink(&left.0, &left.0.join("cycle"), true).unwrap();
    app.config.use_mouse = true;
    f10(&mut app, true, false);
    key(&mut app, BaseKey::Char('t'));
    let Some(Modal::Folder(picker)) = app.modal.last() else {
        panic!("no picker")
    };
    assert_eq!(picker.tree.current().unwrap().name, "two");
    assert!(picker.tree.rows.iter().all(|r| r.name != "cycle"));
    let rect = picker.rect(ratatui::layout::Rect::new(0, 0, app.cols, app.rows));
    input::on_input(
        &mut app,
        Input::Mouse(Mouse {
            x: rect.x + 2,
            y: rect.y + 2,
            kind: MouseKind::Down(MouseButton::Left),
            ctrl: false, alt: false, shift: false,
        }),
    );
    let Some(Modal::Folder(picker)) = app.modal.last() else {
        panic!("no picker")
    };
    assert_eq!(picker.tree.current().unwrap().name, "one");
    fs::create_dir(&left.0.join("zero")).unwrap();
    key(&mut app, BaseKey::F(2));
    key(&mut app, BaseKey::End);
    key(&mut app, BaseKey::Enter);
    assert_eq!(fs_dir(&app.left.files), Some(left.0.join("zero")));
}

#[test]
fn tree_mouse_hit_autochanges_and_provider_roots_never_read_host_paths() {
    use crate::filelist::provider::{MemoryPanel, PanelListing};
    use crate::keys::{Mouse, MouseButton, MouseKind};
    use std::sync::Arc;
    let (_left, right, mut app) = scratch();
    actions::run_menu(&mut app, "left.tree");
    app.config.tree.auto_change_folder = true;
    app.config.use_mouse = true;
    let rect = crate::draw::layout(&app, ratatui::layout::Rect::new(0, 0, app.cols, app.rows))
        .left
        .unwrap();
    input::on_input(
        &mut app,
        Input::Mouse(Mouse {
            x: rect.x + 2,
            y: rect.y + 2,
            kind: MouseKind::Down(MouseButton::Left),
            ctrl: false, alt: false, shift: false,
        }),
    );
    assert_eq!(fs_dir(&app.right.files), Some(right.0.join("alpha")));
    app.set_panel_provider(
        SideId::Right,
        Arc::new(MemoryPanel::new(
            "feed",
            PanelListing {
                add_parent: false,
                items: vec![],
            },
        )),
    );
    key(&mut app, BaseKey::Enter);
    assert!(app.right.files.is_provider());
    app.left.view = PanelView::Files;
    actions::run_menu(&mut app, "left.tree");
    assert_eq!(app.left.view, PanelView::Files);
    app.active = SideId::Right;
    f10(&mut app, true, false);
    assert!(app.modal.is_empty());
}

#[test]
fn tree_tracks_other_panel_directory_after_keyboard_navigation() {
    let (_left, right, mut app) = scratch();
    actions::run_menu(&mut app, "left.tree");
    key(&mut app, BaseKey::Tab);
    f10(&mut app, true, false);
    key(&mut app, BaseKey::Down);
    key(&mut app, BaseKey::Enter);
    assert_eq!(fs_dir(&app.right.files), Some(right.0.join("alpha")));
    assert_eq!(app.left.tree.current().unwrap().path, right.0.join("alpha"));
}

#[test]
fn tree_file_jobs_never_target_backing_file_selection() {
    let (left, _right, mut app) = scratch();
    fs::write_bytes(&left.0.join("backing-file"), b"stay").unwrap();
    app.refresh_both();
    app.left.files.position_on("backing-file");
    actions::run_menu(&mut app, "left.tree");
    key(&mut app, BaseKey::F(8));
    assert!(app.modal.is_empty());
    assert!(app.job.is_none());
    assert_eq!(
        fs::read_bytes(&left.0.join("backing-file")).unwrap(),
        b"stay"
    );
}

#[test]
fn tree_command_uses_displayed_directory() {
    let (_left, right, mut app) = scratch();
    actions::run_menu(&mut app, "left.tree");
    key(&mut app, BaseKey::Down);
    input::on_input(&mut app, Input::Paste("pwd".into()));
    key(&mut app, BaseKey::Enter);
    let shell = app.shell.as_ref().unwrap();
    assert_eq!(shell.line, "pwd");
    assert_eq!(shell.cwd, right.0.join("alpha"));
    assert_eq!(fs_dir(&app.right.files), Some(right.0.clone()));
}

#[test]
fn tree_shortcut_and_command_insert_use_selected_folder() {
    let (_left, right, mut app) = scratch();
    let selected = right.0.join("alpha");
    actions::run_menu(&mut app, "left.tree");
    key(&mut app, BaseKey::Down);
    let ctrl = |app: &mut App, base, shift| {
        input::on_input(
            app,
            Input::Key(Key {
                base,
                ctrl: true,
                alt: false,
                shift,
            }),
        )
    };
    ctrl(&mut app, BaseKey::Char('4'), true);
    assert_eq!(app.config.shortcuts[4].as_ref(), Some(&selected));
    ctrl(&mut app, BaseKey::Enter, false);
    assert_eq!(app.cmdline.text, format!("{} ", selected.display()));
    key(&mut app, BaseKey::Esc);
    ctrl(&mut app, BaseKey::Char('\\'), false);
    assert_eq!(app.left.tree.current().unwrap().path, right.0);
    assert_eq!(fs_dir(&app.right.files), Some(right.0.clone()));
}

#[test]
fn depth_navigation_across_branches_stops_at_each_end() {
    let (_left, right, mut app) = scratch();
    fs::create_dir(&right.0.join("beta/nested2")).unwrap();
    actions::run_menu(&mut app, "left.tree");
    key(&mut app, BaseKey::Char('-'));
    assert_eq!(app.left.tree.cursor, 0);
    key(&mut app, BaseKey::Char('+'));
    assert_eq!(app.left.tree.cursor, 0);
    key(&mut app, BaseKey::Down);
    key(&mut app, BaseKey::Down);
    for (key_char, name) in [
        ('-', "nested"),
        ('+', "nested2"),
        ('+', "nested2"),
        ('-', "nested"),
        ('-', "nested"),
    ] {
        key(&mut app, BaseKey::Char(key_char));
        assert_eq!(app.left.tree.current().unwrap().name, name);
    }
}

#[test]
fn disabled_ctrl_t_keeps_passive_panel_hidden() {
    let (_left, right, mut app) = scratch();
    let db = ConfigDb::open_at(&right.0.join("disable.db")).unwrap();
    db.set_bool("Panel.Tree", "TurnOffCompletely", true)
        .unwrap();
    app.config.tree = TreeSettings::load(&db);
    app.right.visible = false;
    input::on_input(
        &mut app,
        Input::Key(Key {
            base: BaseKey::Char('t'),
            ctrl: true,
            alt: false,
            shift: false,
        }),
    );
    assert_eq!(app.right.view, PanelView::Files);
    assert!(!app.right.visible);
}

#[test]
fn nonempty_command_home_edits_line_and_tree_enter_keeps_opposite_auxiliary_view() {
    let (_left, _right, mut app) = scratch();
    actions::run_menu(&mut app, "left.tree");
    key(&mut app, BaseKey::Down);
    input::on_input(&mut app, Input::Paste("pwd".into()));
    key(&mut app, BaseKey::Home);
    assert_eq!(app.cmdline.cursor, 0);
    assert_eq!(app.left.tree.current().unwrap().name, "alpha");
    key(&mut app, BaseKey::Esc);
    app.right.view = PanelView::Quick;
    key(&mut app, BaseKey::Enter);
    assert_eq!(app.right.view, PanelView::Quick);
}

#[test]
fn resizing_keeps_selected_tree_row_on_screen() {
    let (_left, right, mut app) = scratch();
    for i in 0..12 {
        fs::create_dir(&right.0.join(format!("d{i:02}"))).unwrap();
    }
    actions::run_menu(&mut app, "left.tree");
    key(&mut app, BaseKey::End);
    input::on_input(&mut app, Input::Resize(70, 9));
    let area = ratatui::layout::Rect::new(0, 0, 70, 9);
    let rect = crate::draw::layout(&app, area).left.unwrap();
    let height = rect.height.saturating_sub(3) as usize;
    assert!(app.left.tree.cursor < app.left.tree.scroll + height);
    let mut buffer = ratatui::buffer::Buffer::empty(area);
    crate::draw::render(&app, area, &mut buffer);
    let output: String = buffer.content.iter().map(|cell| cell.symbol()).collect();
    assert!(output.contains("d11"));
}

#[test]
fn missing_free_root_keeps_transfer_form_and_its_destination() {
    let (left, _right, mut app) = scratch();
    fs::write_bytes(&left.0.join("item"), b"keep").unwrap();
    app.refresh_both();
    app.left.files.position_on("item");
    key(&mut app, BaseKey::F(5));
    let Some(Modal::Form(form)) = app.modal.last_mut() else {
        panic!("missing transfer form")
    };
    let field = form
        .fields
        .iter_mut()
        .find(|f| matches!(f, Field::Edit { .. }))
        .unwrap();
    *field = crate::widgets::edit_field("missing-directory");
    f10(&mut app, false, true);
    let Some(Modal::Form(form)) = app.modal.last() else {
        panic!("form replaced")
    };
    assert_eq!(form.edits()[0], "missing-directory");
    assert!(app.job.is_none());
}

#[test]
fn entering_tree_selects_current_directory_under_its_volume_root() {
    let (_left, right, mut app) = scratch();
    crate::actions::open_on_side(&mut app, SideId::Right, right.0.join("alpha"));
    actions::run_menu(&mut app, "left.tree");
    assert_eq!(app.left.tree.current().unwrap().path, right.0.join("alpha"));
    key(&mut app, BaseKey::Home);
    assert_eq!(app.left.tree.current().unwrap().path, right.0);
    key(&mut app, BaseKey::Down);
    assert_eq!(app.left.tree.current().unwrap().name, "alpha");
}

#[test]
fn longest_volume_boundary_excludes_nested_mount_contents_and_keeps_other_branches_lazy() {
    let (_left, right, mut app) = scratch();
    for path in ["0-earlier", "0-earlier/unread", "mount", "mount/deep"] {
        fs::create_dir(&right.0.join(path)).unwrap();
    }
    let child_mount = right.0.join("mount");
    app.tree_mount_roots
        .as_mut()
        .unwrap()
        .push(child_mount.clone());
    crate::actions::open_on_side(&mut app, SideId::Right, right.0.join("beta"));
    actions::run_menu(&mut app, "left.tree");
    assert_eq!(app.left.tree.root, right.0);
    assert!(!app
        .left
        .tree
        .rows
        .iter()
        .any(|r| r.name == "unread" || r.name == "deep"));
    crate::actions::open_on_side(&mut app, SideId::Right, child_mount.clone());
    input::on_input(&mut app, Input::Resize(80, 25));
    assert_eq!(app.left.tree.root, child_mount);
    key(&mut app, BaseKey::Home);
    assert_eq!(app.left.tree.current().unwrap().path, child_mount);
    key(&mut app, BaseKey::Down);
    assert_eq!(app.left.tree.current().unwrap().name, "deep");
}
