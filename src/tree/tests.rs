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
    app.tree_cache_dir = Some(left.0.join("private-cache"));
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
    let Some(Modal::Dialog(form)) = app.modal.last() else {
        panic!("missing copy dialog")
    };
    assert_eq!(
        Path::new(form.first_edit_text().unwrap()),
        right.0.join("alpha")
    );
    f10(&mut app, false, true);
    key(&mut app, BaseKey::Down);
    key(&mut app, BaseKey::Enter);
    let Some(Modal::Dialog(form)) = app.modal.last() else {
        panic!("missing copy dialog")
    };
    assert_eq!(
        Path::new(form.first_edit_text().unwrap()),
        right.0.join("alpha/nested")
    );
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
            ctrl: false,
            alt: false,
            shift: false,
        }),
    );
    let Some(Modal::Folder(picker)) = app.modal.last() else {
        panic!("no picker")
    };
    assert_eq!(picker.tree.current().unwrap().name, "one");
    fs::create_dir(&left.0.join("zero")).unwrap();
    key(&mut app, BaseKey::F(2));
    wait(&mut app);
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
            ctrl: false,
            alt: false,
            shift: false,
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
    let Some(Modal::Dialog(form)) = app.modal.last_mut() else {
        panic!("missing transfer form")
    };
    form.replace_first_edit("missing-directory");
    f10(&mut app, false, true);
    let Some(Modal::Dialog(form)) = app.modal.last() else {
        panic!("form replaced")
    };
    assert_eq!(form.first_edit_text().unwrap(), "missing-directory");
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

#[test]
fn ctrl_r_completes_a_volume_index_and_writes_far_tree_file() {
    let (_left, right, mut app) = scratch();
    actions::run_menu(&mut app, "left.tree");
    input::on_input(
        &mut app,
        Input::Key(Key {
            base: BaseKey::Char('r'),
            ctrl: true,
            alt: false,
            shift: false,
        }),
    );
    wait(&mut app);
    let cache = right.0.join("tree3.far");
    let bytes = fs::read_bytes(&cache).expect("completed index should be saved");
    let units: Vec<_> = bytes
        .chunks_exact(2)
        .map(|p| u16::from_le_bytes([p[0], p[1]]))
        .collect();
    assert_eq!(
        String::from_utf16(&units).unwrap(),
        "/\n/alpha\n/alpha/nested\n/beta\n"
    );
}

#[test]
fn cancel_scan_keeps_existing_cache_and_picker_location() {
    let (left, _right, mut app) = scratch();
    fs::create_dir(&left.0.join("kept")).unwrap();
    let cache = left.0.join("tree3.far");
    let saved: Vec<u8> = "/\n/kept\n"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    fs::write_bytes(&cache, &saved).unwrap();
    f10(&mut app, true, false);
    key(&mut app, BaseKey::Down);
    key(&mut app, BaseKey::F(2));
    key(&mut app, BaseKey::Esc);
    let Some(Modal::Folder(picker)) = app.modal.last() else {
        panic!("cancelled scan closed the picker")
    };
    assert_eq!(picker.tree.current().unwrap().name, "kept");
    assert_eq!(fs::read_bytes(&cache).unwrap(), saved);
}

fn wait(app: &mut App) {
    let timeout = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while crate::tree::poll(app) {
        assert!(std::time::Instant::now() < timeout);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn rescan(app: &mut App) {
    input::on_input(
        app,
        Input::Key(Key {
            base: BaseKey::Char('r'),
            ctrl: true,
            alt: false,
            shift: false,
        }),
    );
}
fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

#[test]
fn cached_tree_round_trips_unicode_skips_nested_mounts_and_symlink_loops() {
    let (_left, right, mut app) = scratch();
    let special = right.0.join("Ångström 資料");
    fs::create_dir(&special).unwrap();
    fs::symlink(&right.0, &special.join("cycle"), true).unwrap();
    fs::create_dir(&right.0.join("child-mount/other-volume")).unwrap();
    app.tree_mount_roots
        .as_mut()
        .unwrap()
        .push(right.0.join("child-mount"));
    actions::run_menu(&mut app, "left.tree");
    rescan(&mut app);
    wait(&mut app);
    let saved = fs::read_bytes(&right.0.join("tree3.far")).unwrap();
    let units: Vec<_> = saved
        .chunks_exact(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .collect();
    let text = String::from_utf16(&units).unwrap();
    assert!(text.contains("/Ångström 資料\n"));
    assert!(text.contains("/child-mount\n"));
    assert!(
        !text.contains("cycle")
            && !text.contains("other-volume")
            && !text.contains(&right.0.display().to_string())
    );
    fs::remove_tree(&special).unwrap();
    actions::run_menu(&mut app, "left.tree");
    wait(&mut app);
    assert!(
        app.left.tree.rows.iter().any(|r| r.path == special),
        "read the saved Unicode entry"
    );
    app.left.tree.cursor = app
        .left
        .tree
        .rows
        .iter()
        .position(|r| r.path == special)
        .unwrap();
    key(&mut app, BaseKey::Enter);
    assert!(app.left.tree.rows.iter().all(|r| r.path != special));
    assert_eq!(fs_dir(&app.right.files), Some(right.0.clone()));
}

#[test]
fn malformed_volume_cache_is_preserved_and_valid_profile_cache_is_reused() {
    let (left, right, mut app) = scratch();
    let cache = right.0.join("tree3.far");
    let old = utf16("/\n/../../outside\n");
    fs::write_bytes(&cache, &old).unwrap();
    actions::run_menu(&mut app, "left.tree");
    wait(&mut app);
    rescan(&mut app);
    wait(&mut app);
    assert_eq!(fs::read_bytes(&cache).unwrap(), old);
    let profile = left.0.join("private-cache/tree3.cache");
    assert_eq!(fs::read_directory(&profile).unwrap().len(), 1);
    fs::remove_directory(&right.0.join("beta")).unwrap();
    actions::run_menu(&mut app, "left.tree");
    wait(&mut app);
    assert!(app.left.tree.rows.iter().any(|r| r.name == "beta"));
}

#[test]
fn foreign_records_after_valid_root_survive_cache_replacement() {
    let (left, right, mut app) = scratch();
    let cache = right.0.join("tree3.far");
    let old = utf16("/\nuser record\n");
    fs::write_bytes(&cache, &old).unwrap();
    actions::run_menu(&mut app, "left.tree");
    wait(&mut app);
    rescan(&mut app);
    wait(&mut app);
    assert_eq!(fs::read_bytes(&cache).unwrap(), old);
    assert_eq!(
        fs::read_directory(&left.0.join("private-cache/tree3.cache"))
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn normal_scan_escape_keeps_previous_disk_cache_and_tree_usable() {
    let (_left, right, mut app) = scratch();
    let old = utf16("\\\r\n\\alpha\r\n");
    fs::write_bytes(&right.0.join("tree3.far"), &old).unwrap();
    actions::run_menu(&mut app, "left.tree");
    wait(&mut app);
    assert_eq!(
        app.left.tree.rows.len(),
        2,
        "pinned Windows separators and CRLF"
    );
    rescan(&mut app);
    key(&mut app, BaseKey::Esc);
    wait(&mut app);
    assert!(app.left.tree.current().is_some());
    assert_eq!(app.left.view, PanelView::Tree);
    assert_eq!(fs::read_bytes(&right.0.join("tree3.far")).unwrap(), old);
}

#[test]
fn cache_that_points_through_symlink_cannot_open_another_directory() {
    let (left, right, mut app) = scratch();
    fs::create_dir(&left.0.join("outside")).unwrap();
    fs::symlink(&left.0, &right.0.join("alias"), true).unwrap();
    fs::write_bytes(
        &right.0.join("tree3.far"),
        &utf16("/\n/alias\n/alias/outside\n"),
    )
    .unwrap();
    actions::run_menu(&mut app, "left.tree");
    wait(&mut app);
    key(&mut app, BaseKey::End);
    key(&mut app, BaseKey::Enter);
    assert_eq!(fs_dir(&app.right.files), Some(right.0.clone()));
    assert!(app.left.tree.rows.iter().all(|r| r.name != "alias"));
}

#[cfg(unix)]
#[test]
fn unreadable_volume_file_uses_profile_and_retains_permissions_and_bytes() {
    use std::os::unix::fs::PermissionsExt;
    let (left, right, mut app) = scratch();
    let cache = right.0.join("tree3.far");
    fs::write_bytes(&cache, b"unrelated content").unwrap();
    std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(0o000)).unwrap();
    actions::run_menu(&mut app, "left.tree");
    rescan(&mut app);
    wait(&mut app);
    assert_eq!(
        std::fs::metadata(&cache).unwrap().permissions().mode() & 0o777,
        0
    );
    std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(fs::read_bytes(&cache).unwrap(), b"unrelated content");
    assert_eq!(
        fs::read_directory(&left.0.join("private-cache/tree3.cache"))
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn below_minimum_and_search_only_scans_do_not_store_an_index() {
    let (left, right, mut app) = scratch();
    app.config.tree.min_tree_count = 100;
    actions::run_menu(&mut app, "left.tree");
    rescan(&mut app);
    wait(&mut app);
    assert!(!right.0.join("tree3.far").exists());
    assert!(!left.0.join("private-cache").exists());
    for i in 0..36 {
        fs::create_dir(&left.0.join(format!("dir{i:02}"))).unwrap();
    }
    fs::create_dir(&left.0.join("dir35/unique")).unwrap();
    app.config.tree.min_tree_count = 1;
    actions::run_menu(&mut app, "left.mode.0");
    f10(&mut app, true, false);
    key(&mut app, BaseKey::Char('u'));
    wait(&mut app);
    let Some(Modal::Folder(p)) = app.modal.last() else {
        panic!("missing picker")
    };
    assert_eq!(p.tree.current().unwrap().name, "unique");
    assert!(!left.0.join("tree3.far").exists());
}

#[test]
fn last_accepted_save_wins_when_two_panels_index_the_same_volume() {
    let root = fs::TestScratchDir::new();
    let profile = fs::TestScratchDir::new();
    let cache = cache::Cache::new(&root.0, Some(profile.0.clone()));
    let base = TreePanel::from_root(&root.0).rows[0].clone();
    let mut large = vec![base.clone()];
    for i in 0..4000 {
        large.push(Row::child(root.0.join(format!("old-{i:04}")), 1));
    }
    let latest = vec![base, Row::child(root.0.join("latest"), 1)];
    let first = scan::Task::save(cache.clone(), vec![root.0.clone()], Arc::new(large));
    let second = scan::Task::save(cache, vec![root.0.clone()], Arc::new(latest));
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    for task in [first, second] {
        loop {
            if let Some(outcome) = task.poll() {
                assert!(matches!(outcome, scan::Result::Saved));
                break;
            }
            assert!(std::time::Instant::now() < until);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
    let data = fs::read_bytes(&root.0.join("tree3.far")).unwrap();
    assert_eq!(data.len(), utf16("/\n/latest\n").len());
    assert_eq!(data, utf16("/\n/latest\n"));
}

#[cfg(unix)]
#[test]
fn newer_profile_snapshot_survives_readable_volume_cache_that_cannot_be_replaced() {
    let (_left, right, mut app) = scratch();
    let primary = right.0.join("tree3.far");
    let old = utf16("/\n/alpha\n");
    fs::write_bytes(&primary, &old).unwrap();
    std::fs::hard_link(&primary, right.0.join("original-alias")).unwrap();
    actions::run_menu(&mut app, "left.tree");
    wait(&mut app);
    assert_eq!(app.left.tree.rows.len(), 2);
    rescan(&mut app);
    wait(&mut app);
    assert_eq!(fs::read_bytes(&primary).unwrap(), old);
    fs::remove_directory(&right.0.join("beta")).unwrap();
    actions::run_menu(&mut app, "left.tree");
    wait(&mut app);
    assert!(
        app.left.tree.rows.iter().any(|r| r.name == "beta"),
        "newer fallback snapshot must be reachable"
    );
}

#[test]
fn passive_picker_uses_active_volume_when_other_side_is_hidden() {
    let (left, right, mut app) = scratch();
    fs::create_dir(&left.0.join("active-marker")).unwrap();
    app.refresh_both();
    app.left.files.position_on("active-marker");
    app.right.visible = false;
    key(&mut app, BaseKey::F(5));
    f10(&mut app, true, false);
    let Some(Modal::Folder(picker)) = app.modal.last() else {
        panic!("no destination picker")
    };
    assert_eq!(picker.tree.root, left.0);
    assert_ne!(picker.tree.root, right.0);
}

#[test]
fn file_panel_mutations_update_open_tree_and_its_saved_cache() {
    let (left, _right, mut app) = scratch();
    let cache = left.0.join("tree3.far");
    fs::create_dir(&left.0.join("keeper")).unwrap();
    fs::write_bytes(&cache, &utf16("/\n/keeper\n")).unwrap();
    actions::run_menu(&mut app, "right.tree");
    wait(&mut app);
    key(&mut app, BaseKey::F(7));
    for ch in "new/child".chars() {
        key(&mut app, BaseKey::Char(ch));
    }
    key(&mut app, BaseKey::Enter);
    wait(&mut app);
    assert!(fs::is_dir(&left.0.join("new/child")));
    assert!(app
        .right
        .tree
        .rows
        .iter()
        .any(|r| r.path == left.0.join("new/child")));
    assert_eq!(
        fs::read_bytes(&cache).unwrap(),
        utf16("/\n/keeper\n/new\n/new/child\n")
    );

    app.left.files.position_on("new");
    key(&mut app, BaseKey::F(6));
    let Some(Modal::Dialog(dialog)) = app.modal.last_mut() else {
        panic!("missing F6 dialog")
    };
    dialog.replace_first_edit(left.0.join("renamed").to_str().unwrap());
    key(&mut app, BaseKey::Enter);
    while app.job.is_some() {
        let done = crate::jobs::step(&mut app);
        actions::finish_if_done(&mut app, done);
    }
    wait(&mut app);
    assert_eq!(
        fs::read_bytes(&cache).unwrap(),
        utf16("/\n/keeper\n/renamed\n/renamed/child\n")
    );
    assert!(app
        .right
        .tree
        .rows
        .iter()
        .any(|r| r.path == left.0.join("renamed/child")));

    app.left.files.position_on("renamed");
    app.config.confirmations.delete_folder = false;
    app.config.use_trash = false;
    key(&mut app, BaseKey::F(8));
    key(&mut app, BaseKey::Enter);
    while app.job.is_some() {
        let done = crate::jobs::step(&mut app);
        actions::finish_if_done(&mut app, done);
    }
    wait(&mut app);
    assert!(!fs::exists(&left.0.join("renamed")));
    assert_eq!(fs::read_bytes(&cache).unwrap(), utf16("/\n/keeper\n"));
    assert!(!app
        .right
        .tree
        .rows
        .iter()
        .any(|r| r.path.starts_with(left.0.join("renamed"))));
}

#[test]
fn partial_delete_updates_closed_volume_cache_and_preserves_prefix_neighbors() {
    let (left, right, mut app) = scratch();
    let cache = left.0.join("tree3.far");
    for dir in ["deletable/child", "deletable-other", "absent"] {
        fs::create_dir(&left.0.join(dir)).unwrap();
    }
    fs::write_bytes(
        &cache,
        &utf16("/\n/absent\n/deletable\n/deletable/child\n/deletable-other\n"),
    )
    .unwrap();
    app.left.files.reload(None);
    let names = ["deletable", "absent"];
    let entries: Vec<_> = names
        .into_iter()
        .map(|name| {
            app.left
                .files
                .entries
                .iter()
                .find(|e| e.info.name == name)
                .unwrap()
                .clone()
        })
        .collect();
    fs::remove_directory(&left.0.join("absent")).unwrap();
    app.job = Some(crate::jobs::Job::Delete(crate::jobs::plan_delete(
        &entries, false, false,
    )));
    while app.job.is_some() {
        let done = crate::jobs::step(&mut app);
        actions::finish_if_done(&mut app, done);
        actions::poll_job_prompt(&mut app);
        if matches!(app.modal.last(), Some(Modal::Ask(m)) if m.id=="delete.job") { key(&mut app,BaseKey::Esc); }
    }
    wait(&mut app);
    assert_eq!(
        fs::read_bytes(&cache).unwrap(),
        utf16("/\n/absent\n/deletable-other\n")
    );
    assert!(!fs::exists(&right.0.join("tree3.far")));
}

fn transfer_to(app: &mut App, destination: &str) {
    key(app, BaseKey::End);
    for _ in 0..app.other_dir().as_os_str().len() + 1 {
        key(app, BaseKey::Backspace);
    }
    for c in destination.chars() {
        key(app, BaseKey::Char(c));
    }
    key(app, BaseKey::Enter);
}

fn drain_jobs(app: &mut App) {
    for _ in 0..256 {
        if app.job.is_none() {
            return;
        }
        let done = crate::jobs::step(app);
        actions::finish_if_done(app, done);
    }
    panic!("job did not finish");
}

#[test]
fn tree_copy_move_use_confirmed_cursor_and_keep_backing_panel_marks() {
    let (left, right, mut app) = scratch();
    fs::write_bytes(&left.0.join("marked"), b"untouched").unwrap();
    fs::write_bytes(&right.0.join("alpha/nested/content"), b"from tree").unwrap();
    app.refresh_both();
    app.left.files.select_mask("marked", true, false);
    actions::run_menu(&mut app, "left.tree");
    wait(&mut app);
    key(&mut app, BaseKey::Down);
    assert_eq!(app.work_dir(), right.0.join("alpha"));
    key(&mut app, BaseKey::F(5));
    assert!(
        !app.modal.is_empty(),
        "F5 on a Tree directory opens the copy form"
    );
    key(&mut app, BaseKey::Esc);
    assert!(app.job.is_none());
    key(&mut app, BaseKey::F(5));
    app.left.tree.move_by(1);
    transfer_to(&mut app, left.0.to_str().unwrap());
    drain_jobs(&mut app);
    assert_eq!(
        fs::read_bytes(&left.0.join("alpha/nested/content")).unwrap(),
        b"from tree"
    );
    assert_eq!(app.left.files.selected_snapshot(), ["marked"]);
    app.left.tree.move_by(-1);
    key(&mut app, BaseKey::F(6));
    transfer_to(&mut app, "../renamed");
    drain_jobs(&mut app);
    wait(&mut app);
    assert!(!fs::exists(&right.0.join("alpha")));
    assert_eq!(
        fs::read_bytes(&right.0.join("renamed/nested/content")).unwrap(),
        b"from tree"
    );
    assert_eq!(app.left.files.selected_snapshot(), ["marked"]);
}

#[test]
fn tree_move_refuses_a_replaced_confirmation_source() {
    let (left, right, mut app) = scratch();
    actions::run_menu(&mut app, "left.tree");
    wait(&mut app);
    key(&mut app, BaseKey::Down);
    key(&mut app, BaseKey::F(6));
    assert!(!app.modal.is_empty());
    fs::rename(&right.0.join("alpha"), &right.0.join("original")).unwrap();
    fs::create_dir(&right.0.join("alpha/replacement")).unwrap();
    transfer_to(&mut app, left.0.to_str().unwrap());
    drain_jobs(&mut app);
    assert!(fs::exists(&right.0.join("alpha/replacement")));
    assert!(!fs::exists(&left.0.join("alpha")));
    assert!(!app.modal.is_empty(), "report source change");
}

#[test]
fn tree_copy_refuses_a_nested_mount_without_touching_the_destination() {
    let (left, right, mut app) = scratch();
    let mount = right.0.join("alpha/nested");
    app.tree_mount_roots.as_mut().unwrap().push(mount.clone());
    fs::write_bytes(&mount.join("protected"), b"mounted").unwrap();
    actions::run_menu(&mut app, "left.tree");
    wait(&mut app);
    key(&mut app, BaseKey::Down);
    key(&mut app, BaseKey::F(5));
    transfer_to(&mut app, left.0.to_str().unwrap());
    drain_jobs(&mut app);
    assert!(!fs::exists(&left.0.join("alpha")));
    assert_eq!(
        fs::read_bytes(&mount.join("protected")).unwrap(),
        b"mounted"
    );
    assert!(!app.modal.is_empty());
}

#[test]
fn nested_picker_retains_tree_source_until_outer_keyboard_or_mouse_cancel() {
    use crate::keys::{Mouse, MouseButton, MouseKind};
    use ratatui::{buffer::Buffer, layout::Rect};
    let (_left, right, mut app) = scratch();
    app.config.use_mouse = true;
    actions::run_menu(&mut app, "left.tree");
    wait(&mut app);
    key(&mut app, BaseKey::Down);
    for method in ["escape", "button", "mouse"] {
        key(&mut app, BaseKey::F(5));
        assert!(matches!(app.modal.last(), Some(Modal::Dialog(_))));
        key(&mut app, BaseKey::F(10));
        assert!(
            matches!(app.modal.last(),Some(Modal::Folder(p)) if p.tree.current().unwrap().path==right.0.join("alpha"))
        );
        key(&mut app, BaseKey::Esc);
        assert_eq!(
            app.pending_tree_target.as_ref().unwrap().entry.info.path,
            right.0.join("alpha")
        );
        match method {
            "escape" => key(&mut app, BaseKey::Esc),
            "button" => {
                key(&mut app, BaseKey::BackTab);
                key(&mut app, BaseKey::Enter);
            }
            _ => {
                let area = Rect::new(0, 0, app.cols, app.rows);
                let mut buf = Buffer::empty(area);
                crate::draw::render(&app, area, &mut buf);
                let (x, y) = (0..app.rows)
                    .find_map(|y| {
                        let line = (0..app.cols)
                            .map(|x| buf[(x, y)].symbol())
                            .collect::<String>();
                        let col = line.find("Cancel")?;
                        Some((line[..col].chars().count() as u16, y))
                    })
                    .unwrap();
                for kind in [
                    MouseKind::Down(MouseButton::Left),
                    MouseKind::Up(MouseButton::Left),
                ] {
                    input::on_input(
                        &mut app,
                        Input::Mouse(Mouse {
                            x,
                            y,
                            kind,
                            ctrl: false,
                            alt: false,
                            shift: false,
                        }),
                    );
                }
            }
        }
        assert!(app.modal.is_empty(), "{method}");
        assert!(
            app.pending_tree_target.is_none(),
            "{method} left a stale transfer target"
        );
        assert!(app.job.is_none());
        key(&mut app, BaseKey::Char('+'));
        f10(&mut app, true, false);
        assert!(
            matches!(app.modal.last(),Some(Modal::Folder(p)) if p.tree.current().unwrap().path==right.0.join("beta"))
        );
        key(&mut app, BaseKey::Esc);
        key(&mut app, BaseKey::Char('-'));
    }
}

#[test]
fn tree_delete_keeps_backing_marks_and_moves_autochange_to_surviving_directory() {
    let (left, right, mut app) = scratch();
    fs::write_bytes(&left.0.join("marked"), b"keep").unwrap();
    app.refresh_both();
    app.left.files.select_mask("marked", true, false);
    app.config.confirmations.delete_folder = false;
    app.config.use_trash = false;
    app.config.tree.auto_change_folder = true;
    actions::run_menu(&mut app, "left.tree");
    wait(&mut app);
    key(&mut app, BaseKey::Down);
    assert_eq!(fs_dir(&app.right.files), Some(right.0.join("alpha")));
    key(&mut app, BaseKey::F(8));
    assert!(matches!(app.modal.last(),Some(Modal::Ask(ask)) if ask.id=="delete"));
    key(&mut app, BaseKey::Esc);
    assert!(fs::exists(&right.0.join("alpha/nested")));
    key(&mut app, BaseKey::F(8));
    key(&mut app, BaseKey::Enter);
    drain_jobs(&mut app);
    wait(&mut app);
    assert!(!fs::exists(&right.0.join("alpha")));
    assert_eq!(app.left.files.selected_snapshot(), ["marked"]);
    assert_eq!(fs::read_bytes(&left.0.join("marked")).unwrap(), b"keep");
    assert_eq!(fs_dir(&app.right.files), Some(right.0.clone()));
}

#[test]
fn tree_delete_refuses_nested_mount_and_source_replacement() {
    let (_left, right, mut app) = scratch();
    let src = right.0.join("alpha");
    let mount = src.join("nested");
    app.tree_mount_roots.as_mut().unwrap().push(mount.clone());
    app.config.use_trash = false;
    actions::run_menu(&mut app, "left.tree");
    wait(&mut app);
    key(&mut app, BaseKey::Down);
    key(&mut app, BaseKey::F(8));
    key(&mut app, BaseKey::Enter);
    drain_jobs(&mut app);
    assert!(fs::exists(&mount));
    assert!(!app.modal.is_empty());
    key(&mut app, BaseKey::Esc);
    app.tree_mount_roots
        .as_mut()
        .unwrap()
        .retain(|v| v != &mount);
    key(&mut app, BaseKey::F(8));
    key(&mut app, BaseKey::Enter);
    fs::rename(&src, &right.0.join("original")).unwrap();
    fs::create_dir(&src.join("replacement")).unwrap();
    drain_jobs(&mut app);
    assert!(fs::exists(&src.join("replacement")));
    assert!(!app.modal.is_empty());
}

#[test]
fn tree_delete_mode_keys_preserve_config_and_use_native_jobs() {
    for (base, shift, alt, wipe, trash) in [
        (BaseKey::F(8), false, false, false, true),
        (BaseKey::F(8), true, false, false, true),
        (BaseKey::Delete, true, false, false, false),
        (BaseKey::Delete, false, true, true, false),
    ] {
        let (_left, right, mut app) = scratch();
        app.config.confirmations.delete_folder = false;
        app.config.use_trash = true;
        actions::run_menu(&mut app, "left.tree");
        wait(&mut app);
        key(&mut app, BaseKey::Down);
        input::on_input(
            &mut app,
            Input::Key(Key {
                base,
                ctrl: false,
                alt,
                shift,
            }),
        );
        key(&mut app, BaseKey::Enter);
        let Some(crate::jobs::Job::Delete(d)) = &app.job else {
            panic!("missing native deletion job")
        };
        assert_eq!((d.wipe, d.trash), (wipe, trash));
        assert!(app.config.use_trash);
        if trash {
            key(&mut app, BaseKey::Esc);
            drain_jobs(&mut app);
            assert!(fs::exists(&right.0.join("alpha")));
        } else {
            drain_jobs(&mut app);
            assert!(!fs::exists(&right.0.join("alpha")));
        }
    }
}

fn pointer(app: &mut App, x: u16, y: u16, kind: crate::keys::MouseKind) {
    input::on_input(
        app,
        Input::Mouse(crate::keys::Mouse {
            x,
            y,
            kind,
            ctrl: false,
            alt: false,
            shift: false,
        }),
    );
}

#[test]
fn tree_right_and_double_left_activate_the_pointer_row() {
    use crate::keys::{MouseButton::*, MouseKind::*};
    for button in [Right, Left] {
        let (_left, right, mut app) = scratch();
        app.config.use_mouse = true;
        actions::run_menu(&mut app, "left.tree");
        wait(&mut app);
        app.active = SideId::Right;
        let r = crate::draw::layout(&app, ratatui::layout::Rect::new(0, 0, app.cols, app.rows))
            .left
            .unwrap();
        let (x, y) = (r.x + 4, r.y + 2);
        pointer(&mut app, x, y, Down(button));
        if button == Left {
            assert_eq!(fs_dir(&app.right.files), Some(right.0.clone()));
            pointer(&mut app, x, y, Up(Left));
            pointer(&mut app, x, y, Down(Left));
        }
        assert_eq!(app.active, SideId::Left);
        assert_eq!(fs_dir(&app.right.files), Some(right.0.join("alpha")));
        assert_eq!(app.left.view, PanelView::Tree);
    }
}

#[test]
fn folder_picker_mouse_accept_cancel_and_outside_mask_use_confirmed_row() {
    use crate::keys::{MouseButton::*, MouseKind::*};
    let (left, _right, mut app) = scratch();
    fs::create_dir(&left.0.join("picked")).unwrap();
    app.config.use_mouse = true;
    for (mode, accept) in [
        ("escape", false),
        ("outside", true),
        ("disabled", false),
        ("double", true),
    ] {
        actions::open_on_side(&mut app, SideId::Left, left.0.clone());
        f10(&mut app, true, false);
        wait(&mut app);
        let Some(Modal::Folder(p)) = app.modal.last() else {
            unreachable!()
        };
        let r = p.rect(ratatui::layout::Rect::new(0, 0, app.cols, app.rows));
        let (x, y) = (r.x + 4, r.y + 2);
        pointer(&mut app, x, y, Down(Left));
        pointer(&mut app, x, y, Up(Left));
        match mode {
            "double" => pointer(&mut app, x, y, Down(Left)),
            "outside" => pointer(&mut app, 0, r.y, Down(Right)),
            "escape" => pointer(&mut app, 0, r.y, Down(Left)),
            _ => {
                app.config.dialog.mouse_button = 0;
                pointer(&mut app, 0, r.y, Down(Right));
                assert!(matches!(app.modal.last(), Some(Modal::Folder(_))));
                key(&mut app, BaseKey::Esc);
                app.config.dialog.mouse_button = 3;
            }
        }
        assert!(app.modal.is_empty(), "{mode}");
        assert_eq!(
            fs_dir(&app.left.files),
            Some(if accept {
                left.0.join("picked")
            } else {
                left.0.clone()
            }),
            "{mode}"
        );
    }
}

#[test]
fn tree_wheel_tracks_viewport_and_alt_steps_without_changing_peer() {
    use crate::keys::{Mouse, MouseKind};
    let (_left, right, mut app) = scratch();
    for i in 0..48 {
        fs::create_dir(&right.0.join(format!("wheel-{i:02}"))).unwrap();
    }
    app.config.use_mouse = true;
    app.config.tree.auto_change_folder = true;
    actions::run_menu(&mut app, "left.tree");
    wait(&mut app);
    let r = crate::draw::layout(&app, ratatui::layout::Rect::new(0, 0, app.cols, app.rows))
        .left
        .unwrap();
    for (alt, expected) in [(false, 3), (true, 4)] {
        input::on_input(
            &mut app,
            Input::Mouse(Mouse {
                kind: MouseKind::ScrollDown,
                x: r.x + 3,
                y: r.y + 2,
                ctrl: false,
                alt,
                shift: false,
            }),
        );
        assert_eq!(
            (app.left.tree.cursor, app.left.tree.scroll),
            (expected, expected)
        );
        assert_eq!(fs_dir(&app.right.files), Some(right.0.clone()));
    }
}

#[test]
fn tree_scrollbar_mouse_and_picker_arrows_follow_visible_geometry() {
    use crate::keys::{MouseButton, MouseKind};
    let (left, right, mut app) = scratch();
    for dir in [&left.0, &right.0] {
        for i in 0..48 {
            fs::create_dir(&dir.join(format!("scroll-{i:02}"))).unwrap();
        }
    }
    app.config.use_mouse = true;
    app.config.panel.scrollbar = true;
    actions::run_menu(&mut app, "left.tree");
    wait(&mut app);
    let area = ratatui::layout::Rect::new(0, 0, app.cols, app.rows);
    let rect = crate::draw::layout(&app, area).left.unwrap();
    let x = rect.right() - 1;
    pointer(
        &mut app,
        x,
        rect.bottom() - 3,
        MouseKind::Down(MouseButton::Left),
    );
    assert_eq!(app.left.tree.cursor, 1);
    pointer(
        &mut app,
        x,
        rect.bottom() - 3,
        MouseKind::Up(MouseButton::Left),
    );
    pointer(&mut app, x, rect.y + 1, MouseKind::Down(MouseButton::Left));
    assert_eq!(app.left.tree.cursor, 0);
    pointer(&mut app, x, rect.y + 1, MouseKind::Up(MouseButton::Left));
    pointer(
        &mut app,
        x,
        rect.bottom() - 4,
        MouseKind::Down(MouseButton::Left),
    );
    assert_eq!(app.left.tree.cursor, app.left.tree.rows.len() - 1);
    pointer(
        &mut app,
        x,
        rect.bottom() - 4,
        MouseKind::Up(MouseButton::Left),
    );
    app.active = SideId::Right;
    f10(&mut app, true, false);
    let Some(Modal::Folder(p)) = app.modal.last() else {
        panic!("picker")
    };
    let rect = p.rect(area);
    pointer(
        &mut app,
        rect.right() - 1,
        rect.bottom() - 3,
        MouseKind::Down(MouseButton::Left),
    );
    assert!(matches!(app.modal.last(),Some(Modal::Folder(p)) if p.tree.cursor==1));
}

#[test]
fn held_tree_arrow_repeats_and_releasing_over_keybar_stops_it() {
    use crate::keys::{MouseButton::Left, MouseKind::*};
    let (_left, _right, mut app) = scratch();
    app.config.use_mouse = true;
    app.config.panel.scrollbar = true;
    actions::run_menu(&mut app, "left.tree");
    wait(&mut app);
    let layout = crate::draw::layout(&app, ratatui::layout::Rect::new(0, 0, app.cols, app.rows));
    let r = layout.left.unwrap();
    pointer(&mut app, r.right() - 1, r.bottom() - 3, Down(Left));
    assert_eq!(app.left.tree.cursor, 1);
    app.left.tree.held_arrow.as_mut().unwrap().1 = std::time::Instant::now();
    crate::tree::poll(&mut app);
    assert_eq!(app.left.tree.cursor, 2);
    pointer(&mut app, 4, layout.keybar.unwrap().y, Up(Left));
    assert!(app.left.tree.held_arrow.is_none());
}

fn rendered_tree_ui(app: &App) -> String {
    let area = ratatui::layout::Rect::new(0, 0, app.cols, app.rows);
    let mut buf = ratatui::buffer::Buffer::empty(area);
    crate::draw::render(app, area, &mut buf);
    buf.content()
        .chunks(area.width as usize)
        .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn tree_f1_opens_tree_help_and_returns_to_the_same_directory() {
    let (_left, right, mut app) = scratch();
    actions::run_menu(&mut app, "left.tree");
    key(&mut app, BaseKey::Down);
    key(&mut app, BaseKey::F(1));
    assert!(rendered_tree_ui(&app).contains("Panels: tree panel"));
    key(&mut app, BaseKey::Esc);
    assert!(app.screens.is_empty());
    assert_eq!(app.left.tree.current().unwrap().path, right.0.join("alpha"));
}

#[test]
fn picker_f1_displays_help_above_a_destination_dialog_and_preserves_the_search() {
    let (left, right, mut app) = scratch();
    fs::create_dir(&left.0.join("src")).unwrap();
    app.refresh_both();
    app.left.files.position_on("src");
    key(&mut app, BaseKey::F(5));
    f10(&mut app, true, false);
    key(&mut app, BaseKey::Char('b'));
    key(&mut app, BaseKey::F(1));
    assert!(rendered_tree_ui(&app).contains("Find folder"));
    key(&mut app, BaseKey::End);
    assert!(rendered_tree_ui(&app).contains("Ctrl+Shift+Enter"));
    key(&mut app, BaseKey::Up);
    key(&mut app, BaseKey::F(10));
    let Some(Modal::Folder(picker)) = app.modal.last() else {
        panic!("closing help must restore the picker")
    };
    assert_eq!(picker.search, "b");
    assert_eq!(picker.tree.current().unwrap().path, right.0.join("beta"));
    key(&mut app, BaseKey::Enter);
    let Some(Modal::Dialog(dialog)) = app.modal.last() else {
        panic!("missing destination dialog")
    };
    assert_eq!(
        Path::new(dialog.first_edit_text().unwrap()),
        right.0.join("beta")
    );
}

#[test]
fn tree_navigation_pages_keep_the_cursor_row_and_clamp_at_both_ends() {
    use BaseKey::*;
    for picker in [false, true] {
        let (_left, right, mut app) = scratch();
        for i in 0..16 {
            fs::create_dir(&right.0.join(format!("row-{i:02}"))).unwrap();
        }
        app.config.show_keybar = true;
        app.config.interface.show_menu_bar = false;
        // Both the normal panel and the smaller picker display seven tree rows.
        input::on_input(&mut app, Input::Resize(80, if picker { 14 } else { 12 }));
        if picker {
            app.active = SideId::Right;
            f10(&mut app, true, false);
        } else {
            actions::run_menu(&mut app, "left.tree");
        }
        for (keycode, cursor, top) in [
            (Home, 0, 0),
            (Up, 0, 0),
            (Down, 1, 0),
            (Down, 2, 0),
            (PageDown, 9, 7),
            (PageUp, 2, 0),
            (End, 19, 13),
            (Down, 19, 13),
            (PageDown, 19, 13),
            (PageUp, 12, 6),
            (Up, 11, 6),
            (Home, 0, 0),
            (PageUp, 0, 0),
        ] {
            key(&mut app, keycode);
            let tree = match app.modal.last() {
                Some(Modal::Folder(p)) => &p.tree,
                _ => &app.left.tree,
            };
            assert_eq!(
                (tree.cursor, tree.scroll),
                (cursor, top),
                "{keycode:?}, picker={picker}"
            );
        }
    }
}

#[test]
fn tree_navigation_resize_backfills_the_last_page() {
    let (_left, right, mut app) = scratch();
    for i in 0..16 {
        fs::create_dir(&right.0.join(format!("row-{i:02}"))).unwrap();
    }
    app.config.interface.show_menu_bar = false;
    app.config.show_keybar = true;
    input::on_input(&mut app, Input::Resize(80, 12));
    actions::run_menu(&mut app, "left.tree");
    key(&mut app, BaseKey::End);
    input::on_input(&mut app, Input::Resize(80, 18));
    assert_eq!(app.left.tree.current().unwrap().name, "row-15");
    assert_eq!(app.left.tree.scroll, 7);
    input::on_input(&mut app, Input::Resize(80, 30));
    assert_eq!(app.left.tree.scroll, 0);
}

#[test]
fn tree_navigation_opens_and_syncs_within_the_shorter_panels_height() {
    let (_left, right, mut app) = scratch();
    for i in 0..24 {
        fs::create_dir(&right.0.join(format!("row-{i:02}"))).unwrap();
    }
    app.config.height_decrements = [7, 0];
    app.config.interface.show_menu_bar = true;
    app.config.show_keybar = true;
    input::on_input(&mut app, Input::Resize(80, 20));
    crate::actions::open_on_side(&mut app, SideId::Right, right.0.join("row-23"));
    actions::run_menu(&mut app, "left.tree");
    let tree = &app.left.tree;
    assert_eq!(tree.current().unwrap().name, "row-23");
    // Seven directory rows fit below the menu in the shortened left panel.
    assert_eq!(tree.cursor - tree.scroll, 6);
    crate::actions::open_on_side(&mut app, SideId::Right, right.0.join("row-00"));
    key(&mut app, BaseKey::ModifierCtrl);
    assert_eq!(app.left.tree.current().unwrap().name, "row-00");
    crate::actions::open_on_side(&mut app, SideId::Right, right.0.join("row-23"));
    key(&mut app, BaseKey::ModifierCtrl);
    let tree = &app.left.tree;
    assert_eq!(tree.current().unwrap().name, "row-23");
    assert_eq!(tree.cursor - tree.scroll, 6);
}

#[test]
fn tree_position_clamps_stale_indices_when_the_listing_shrinks_or_empties() {
    let (_left, right, _app) = scratch();
    let mut tree = TreePanel::from_root(&right.0);
    tree.ensure(7);
    tree.cursor = 25;
    tree.scroll = 23;
    tree.ensure(2);
    assert_eq!(tree.current().unwrap().name, "beta");
    assert_eq!((tree.cursor, tree.scroll), (3, 2));
    Arc::make_mut(&mut tree.rows).clear();
    tree.ensure(2);
    assert_eq!((tree.cursor, tree.scroll), (0, 0));
}

#[test]
fn tree_sync_centers_a_matching_directory_in_panel_and_picker() {
    let (_left, right, mut app) = scratch();
    for i in 0..30 {
        fs::create_dir(&right.0.join(format!("row-{i:02}"))).unwrap();
    }
    app.config.interface.show_menu_bar = false;
    app.config.show_keybar = true;
    input::on_input(&mut app, Input::Resize(80, 12));
    crate::actions::open_on_side(&mut app, SideId::Right, right.0.join("row-10"));
    actions::run_menu(&mut app, "left.tree");
    assert_eq!(app.left.tree.current().unwrap().name, "row-10");
    assert_eq!(app.left.tree.cursor - app.left.tree.scroll, 4);
    crate::actions::open_on_side(&mut app, SideId::Right, right.0.join("row-12"));
    key(&mut app, BaseKey::ModifierCtrl);
    assert_eq!(app.left.tree.current().unwrap().name, "row-12");
    assert_eq!(app.left.tree.cursor - app.left.tree.scroll, 4);

    app.active = SideId::Right;
    input::on_input(&mut app, Input::Resize(80, 14));
    f10(&mut app, true, false);
    let Some(Modal::Folder(picker)) = app.modal.last() else {
        panic!("picker")
    };
    assert_eq!(picker.tree.current().unwrap().name, "row-12");
    assert_eq!(picker.tree.cursor - picker.tree.scroll, 4);
}

#[test]
fn tree_sync_discovers_new_directory_and_preserves_cursor_for_unlisted_link() {
    let (_left, right, mut app) = scratch();
    actions::run_menu(&mut app, "left.tree");
    // The existing listing predates creation by another process.
    let new = right.0.join("external/child");
    std::fs::create_dir_all(&new).unwrap();
    crate::actions::open_on_side(&mut app, SideId::Right, new.clone());
    key(&mut app, BaseKey::ModifierCtrl);
    assert_eq!(app.left.tree.current().unwrap().path, new);
    let link = right.0.join("alpha/link");
    fs::symlink(&new, &link, true).unwrap();
    crate::actions::open_on_side(&mut app, SideId::Right, link);
    key(&mut app, BaseKey::ModifierCtrl);
    assert_eq!(app.left.tree.current().unwrap().path, new);
}

#[test]
fn tree_sync_marks_the_working_directory_while_the_cursor_browses_elsewhere() {
    let (_left, right, mut app) = scratch();
    crate::actions::open_on_side(&mut app, SideId::Right, right.0.join("alpha"));
    actions::run_menu(&mut app, "left.tree");
    let area = ratatui::layout::Rect::new(0, 0, app.cols, app.rows);
    let mut buffer = ratatui::buffer::Buffer::empty(area);
    let rect = crate::draw::layout(&app, area).left.unwrap();
    let pal = app.config.palette();
    let selected = app.left.tree.cursor;
    let y = rect.y + 1 + (selected - app.left.tree.scroll) as u16;
    crate::draw::render(&app, area, &mut buffer);
    assert_eq!(buffer[(rect.x + 4, y)].style().fg, pal.panel_cursor_sel.fg);
    key(&mut app, BaseKey::Down);
    crate::draw::render(&app, area, &mut buffer);
    assert_eq!(buffer[(rect.x + 4, y)].style().fg, pal.panel_sel.fg);
    assert_eq!(buffer[(rect.x + 4, y)].style().bg, pal.panel_sel.bg);
}

#[test]
fn tree_sync_keeps_the_selected_directory_centered_when_cached_rows_arrive() {
    let (_left, right, mut app) = scratch();
    for i in 0..22 {
        fs::create_dir(&right.0.join(format!("row-{i:02}"))).unwrap();
    }
    for i in 0..12 {
        fs::create_dir(&right.0.join(format!("alpha/child-{i:02}"))).unwrap();
    }
    app.config.interface.show_menu_bar = false;
    app.config.show_keybar = true;
    input::on_input(&mut app, Input::Resize(80, 12));
    actions::run_menu(&mut app, "left.tree");
    rescan(&mut app);
    wait(&mut app);
    crate::actions::open_on_side(&mut app, SideId::Right, right.0.join("row-10"));
    actions::run_menu(&mut app, "left.tree");
    wait(&mut app);
    assert_eq!(app.left.tree.current().unwrap().name, "row-10");
    assert_eq!(app.left.tree.cursor - app.left.tree.scroll, 4);
}

#[test]
fn standalone_picker_uses_the_tree_directory_and_returns_to_the_tree_on_accept() {
    let (_left, right, mut app) = scratch();
    actions::run_menu(&mut app, "left.tree");
    key(&mut app, BaseKey::Down);
    f10(&mut app, true, false);
    let Some(Modal::Folder(picker)) = app.modal.last() else {
        panic!("picker")
    };
    assert_eq!(picker.tree.current().unwrap().path, right.0.join("alpha"));
    key(&mut app, BaseKey::Down);
    key(&mut app, BaseKey::Enter);
    assert_eq!(app.left.view, PanelView::Tree);
    assert_eq!(app.work_dir(), right.0.join("alpha/nested"));
    assert_eq!(fs_dir(&app.right.files), Some(right.0.join("alpha/nested")));
}

#[test]
fn empty_free_root_picker_accepts_its_root_but_an_empty_active_picker_waits() {
    let (left, right, mut app) = scratch();
    fs::create_dir(&left.0.join("src")).unwrap();
    app.refresh_both();
    app.left.files.position_on("src");
    key(&mut app, BaseKey::F(5));
    key(&mut app, BaseKey::F(10));
    let Some(Modal::Folder(picker)) = app.modal.last_mut() else {
        panic!("picker")
    };
    Arc::make_mut(&mut picker.tree.rows).clear();
    key(&mut app, BaseKey::Enter);
    assert!(matches!(app.modal.last(), Some(Modal::Folder(_))));
    key(&mut app, BaseKey::Esc);
    f10(&mut app, false, true);
    let Some(Modal::Folder(picker)) = app.modal.last_mut() else {
        panic!("free-root picker")
    };
    Arc::make_mut(&mut picker.tree.rows).clear();
    key(&mut app, BaseKey::Enter);
    let Some(Modal::Dialog(dialog)) = app.modal.last() else {
        panic!("copy destination")
    };
    assert_eq!(Path::new(dialog.first_edit_text().unwrap()), right.0);
}

#[test]
fn tree_picker_can_select_a_new_directory_without_submitting_a_command_draft() {
    let (_left, right, mut app) = scratch();
    actions::run_menu(&mut app, "left.tree");
    let path = right.0.join("created-externally");
    fs::create_dir(&path).unwrap();
    input::on_input(&mut app, Input::Paste("unfinished".into()));
    f10(&mut app, true, false);
    key(&mut app, BaseKey::Char('c'));
    key(&mut app, BaseKey::Enter);
    assert_eq!(app.left.view, PanelView::Tree);
    assert_eq!(app.work_dir(), path);
    assert_eq!(app.cmdline.text, "unfinished");
    assert_eq!(fs_dir(&app.right.files), Some(right.0.clone()));
}

#[test]
fn passive_tree_supplies_its_selected_directory_to_the_file_copy_picker() {
    let (left, _right, mut app) = scratch();
    fs::create_dir(&left.0.join("selected")).unwrap();
    fs::write_bytes(&left.0.join("source"), b"copy").unwrap();
    app.refresh_both();
    actions::run_menu(&mut app, "right.tree");
    key(&mut app, BaseKey::Tab);
    key(&mut app, BaseKey::Down);
    key(&mut app, BaseKey::Tab);
    app.left.files.position_on("source");
    key(&mut app, BaseKey::F(5));
    f10(&mut app, true, false);
    let Some(Modal::Folder(picker)) = app.modal.last() else {
        panic!("picker")
    };
    assert_eq!(picker.tree.current().unwrap().path, left.0.join("selected"));
}

#[test]
fn sync_missing_file_panel_directory_rescans_its_subtree_and_reloads_volume_cache() {
    let (_left, right, mut app) = scratch();
    actions::run_menu(&mut app, "left.tree");
    rescan(&mut app);
    wait(&mut app);
    let discovered = right.0.join("external");
    std::fs::create_dir_all(discovered.join("a/b/c")).unwrap();
    fs::symlink(&right.0, &discovered.join("outside-link"), true).unwrap();
    crate::actions::open_on_side(&mut app, SideId::Right, discovered.clone());
    key(&mut app, BaseKey::ModifierCtrl);
    wait(&mut app);
    assert_eq!(app.left.tree.current().unwrap().path, discovered);
    assert!(app
        .left
        .tree
        .rows
        .iter()
        .any(|r| r.path == discovered.join("a/b/c")));
    assert!(!app.left.tree.rows.iter().any(|r| r.name == "outside-link"));
    let file = fs::read_bytes(&right.0.join("tree3.far")).unwrap();
    let units = file
        .chunks_exact(2)
        .map(|u| u16::from_le_bytes([u[0], u[1]]))
        .collect::<Vec<_>>();
    assert!(String::from_utf16(&units)
        .unwrap()
        .contains("/external/a/b/c\n"));
}

#[test]
fn sync_non_file_peer_uses_its_displayed_directory_without_scanning_on_a_miss() {
    let (_left, right, mut app) = scratch();
    actions::run_menu(&mut app, "left.tree");
    key(&mut app, BaseKey::Down);
    actions::run_menu(&mut app, "right.tree");
    assert_eq!(
        app.right.tree.current().unwrap().path,
        right.0.join("alpha")
    );
    key(&mut app, BaseKey::Down);
    assert_eq!(
        app.right.tree.current().unwrap().path,
        right.0.join("alpha/nested")
    );
    wait(&mut app);
    let unseen = right.0.join("external");
    fs::create_dir(&unseen).unwrap();
    crate::actions::open_on_side(&mut app, SideId::Right, unseen);
    app.right.view = PanelView::Info;
    key(&mut app, BaseKey::ModifierCtrl);
    assert_eq!(
        app.left.tree.current().unwrap().path,
        right.0.join("alpha/nested")
    );
    assert!(!app.left.tree.rows.iter().any(|r| r.name == "external"));
}

#[test]
fn programmatic_tree_directory_change_rebuilds_empty_list_and_retains_requested_command_directory_on_failure(
) {
    let (_left, right, mut app) = scratch();
    actions::run_menu(&mut app, "left.tree");
    Arc::make_mut(&mut app.left.tree.rows).clear();
    app.enter_dir(right.0.join("alpha"));
    assert_eq!(app.left.view, PanelView::Tree);
    assert_eq!(app.left.tree.current().unwrap().name, "alpha");
    let missing = right.0.join("absent");
    app.enter_dir(missing.clone());
    assert_eq!(app.left.view, PanelView::Tree);
    input::on_input(&mut app, Input::Paste("echo check".into()));
    key(&mut app, BaseKey::Enter);
    assert_eq!(app.shell.take().unwrap().cwd, missing);
    assert!(app.left.tree.current().is_some());
    app.enter_dir(right.0.join("beta"));
    assert_eq!(app.work_dir(), right.0.join("beta"));
}

#[test]
fn set_tree_directory_retries_the_reloaded_cache_without_overriding_later_navigation() {
    let (_left, right, mut app) = scratch();
    actions::run_menu(&mut app, "left.tree");
    wait(&mut app);
    // A second client published a cache that differs from the currently open Tree.
    fs::write_bytes(
        &right.0.join("tree3.far"),
        &utf16("/\n/alpha\n/beta\n/cached-entry\n"),
    )
    .unwrap();
    let cached = right.0.join("cached-entry");
    app.enter_dir(cached.clone());
    wait(&mut app);
    assert_eq!(app.left.tree.current().unwrap().path, cached);

    fs::write_bytes(
        &right.0.join("tree3.far"),
        &utf16("/\n/alpha\n/beta\n/another-cached-entry\n"),
    )
    .unwrap();
    app.enter_dir(right.0.join("another-cached-entry"));
    key(&mut app, BaseKey::Down);
    wait(&mut app);
    assert_eq!(app.left.tree.current().unwrap().path, right.0.join("alpha"));
}

#[test]
fn sync_after_a_virtual_peer_uses_the_restored_disk_volume() {
    use crate::filelist::provider::{MemoryPanel, PanelListing};
    let (_left, right, mut app) = scratch();
    actions::run_menu(&mut app, "left.tree");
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
    key(&mut app, BaseKey::ModifierCtrl);
    assert!(app.left.tree.current().is_none());
    crate::actions::open_on_side(&mut app, SideId::Right, right.0.join("alpha"));
    key(&mut app, BaseKey::ModifierCtrl);
    assert_eq!(app.left.tree.root, right.0);
    assert_eq!(app.left.tree.current().unwrap().name, "alpha");
}

#[test]
fn passive_tree_history_selection_keeps_focus_and_command_directory_in_the_file_panel() {
    use crate::widgets::{Done, HistoryPathAction};
    let (left, _right, mut app) = scratch();
    let target = left.0.join("history-folder");
    fs::create_dir(&target).unwrap();
    actions::run_menu(&mut app, "right.tree");
    app.config.history_folder = vec![target.clone()];
    actions::on_done(&mut app, Done::HistoryPath(HistoryPathAction::PassiveFolder, 0));
    assert_eq!(app.right.view, PanelView::Tree);
    assert_eq!(app.right.tree.current_dir(), Some(target.as_path()));
    assert_eq!(app.active, SideId::Left);
    assert_eq!(app.command_directory(), left.0);
}

#[test]
fn d1_resize_updates_picker_under_help_before_it_regains_focus() {
    let (left, _right, mut app) = scratch();
    for n in 0..40 {
        fs::create_dir(&left.0.join(format!("folder-{n:02}"))).unwrap();
    }
    input::on_input(&mut app, Input::Resize(100, 34));
    f10(&mut app, true, false);
    key(&mut app, BaseKey::End);
    key(&mut app, BaseKey::F(1));
    input::on_input(&mut app, Input::Resize(45, 12));
    let Some(Modal::Folder(picker)) = app.modal.first() else { panic!("underlying picker"); };
    assert!(picker.tree.cursor > 5);
    assert!(picker.tree.cursor < picker.tree.scroll + picker.height(app.rows));
    key(&mut app, BaseKey::Esc);
    let Some(Modal::Folder(picker)) = app.modal.last() else { panic!("folder picker"); };
    assert!(picker.tree.cursor < picker.tree.scroll + picker.height(app.rows));
}
