use super::tests::{dummy, Scratch};
use super::*;
use crate::{
    actions, input, jobs,
    keys::{BaseKey, Input, Key},
    App,
};

fn press(app: &mut App, base: BaseKey) {
    input::on_input(app, Input::Key(Key::plain(base)));
}

fn finish(app: &mut App) {
    assert!(app.job.is_some());
    for _ in 0..20 {
        let done = jobs::step(app);
        actions::finish_if_done(app, done);
        if done {
            return;
        }
    }
    panic!("job did not finish");
}

#[test]
fn get_sel_name_current_names_and_indexed_attributes_follow_view_order() {
    let mut list = FileList::open(
        Place::Temp {
            title: "names".into(),
            items: vec![],
        },
        ListOpt::default(),
        3,
    );
    list.entries.clear();
    list.view.clear();
    assert!(list.current_names().is_none() && list.current_base_names().is_none());
    list.entries = vec![dummy("z", false, 0), dummy("long folder", true, 0)];
    list.entries[1].info.alt_name = "LONGFO~1".into();
    list.rebuild_view();
    list.position_on("long folder");
    assert_eq!(list.current_names(), Some(("long folder", "LONGFO~1")));
    assert!(list.file_info_at(0).unwrap().attributes.directory);
    assert_eq!(list.file_info_at(1).unwrap().name, "z");
    assert!(list.file_info_at(2).is_none());
    list.position_on("z");
    list.current_mut().unwrap().info.alt_name.clear();
    assert_eq!(list.current_names(), Some(("z", "z")));
    list.place = Place::Dir(PathBuf::from("/fixture"));
    assert_eq!(list.current_base_names(), list.current_names());
    list.place = Place::Archive {
        path: "/fixture/host.zip".into(),
        prefix: "inside".into(),
    };
    assert_eq!(list.current_base_names(), Some(("host.zip", "host.zip")));
}

#[test]
fn get_sel_name_reset_current_parent_and_last_identity_after_sort() {
    let scratch = Scratch::new("enumerate");
    for name in ["b", "a", "c"] {
        fs::write_bytes(&scratch.0.join(name), b"x").unwrap();
    }
    let mut list = FileList::open(Place::Dir(scratch.0.clone()), ListOpt::default(), 3);
    list.position_on("..");
    list.reset_selection(false);
    assert!(list.next_selected().unwrap().is_up);
    assert!(list.next_selected().is_none());
    list.select_mask("a,b", true, false);
    for _ in 0..2 {
        list.reset_selection(false);
        assert!(list.last_selected_item().is_none());
        assert_eq!(list.next_selected().unwrap().info.name, "a");
        assert_eq!(list.next_selected().unwrap().info.name, "b");
        assert!(list.next_selected().is_none());
    }
    list.reset_selection(false);
    assert_eq!(list.next_selected().unwrap().info.name, "a");
    list.change_sort_order(true);
    list.clear_last_get_selection();
    assert_eq!(list.last_selected_item().unwrap().info.name, "a");
    assert_eq!(list.next_selected().unwrap().info.name, "b");
    list.select_mask("c", true, false);
    assert_eq!(list.next_selected().unwrap().info.name, "c");
    assert!(list.next_selected().is_none());
    list.reset_selection(true);
    assert!(list.next_selected().unwrap().is_up);
    assert!(list.next_selected().is_none());
    assert_eq!(list.real_selected_count(), 2);
}

#[test]
fn get_sel_name_copy_delete_clear_only_completed_items_in_panel_order() {
    let src = Scratch::new("c5-src");
    let dst = Scratch::new("c5-dst");
    for name in ["a", "b", "c"] {
        fs::write_bytes(&src.0.join(name), name.as_bytes()).unwrap();
    }
    let mut app = App::fresh(src.0.clone(), dst.0.clone());
    app.config.use_trash = false;
    app.config.confirm_delete = true;
    app.left.files.position_on("..");
    for key in [5, 8] {
        press(&mut app, BaseKey::F(key));
        assert!(app.modal.is_empty() && app.job.is_none());
    }
    app.left.files.select_all(false);
    app.left.files.change_sort_order(true);
    // The middle destination is a directory; c succeeds, b fails and a is pending.
    fs::create_dir(&dst.0.join("b")).unwrap();
    app.config.confirm_overwrite = false;
    press(&mut app, BaseKey::F(5));
    press(&mut app, BaseKey::Enter);
    assert!(app.job.is_some());
    finish(&mut app);
    assert!(fs::exists(&dst.0.join("c")));
    assert!(!fs::exists(&dst.0.join("a")));
    assert_eq!(app.left.files.real_selected_count(), 2);
    assert!(!app.left.files.is_selected_name("c"));
    assert!(!app.modal.is_empty());
    press(&mut app, BaseKey::Enter);
    press(&mut app, BaseKey::F(8));
    press(&mut app, BaseKey::Enter);
    assert!(app.job.is_some());
    finish(&mut app);
    assert!(!fs::exists(&src.0.join("a")) && !fs::exists(&src.0.join("b")));
    assert!(fs::exists(&src.0.join("c")));
    app.left.files.position_on("c");
    press(&mut app, BaseKey::F(8));
    press(&mut app, BaseKey::Enter);
    finish(&mut app);
    assert!(!fs::exists(&src.0.join("c")));
}

#[test]
fn get_sel_name_delete_failure_leaves_failed_and_pending_rows_marked() {
    let src = Scratch::new("delete-partial");
    let dst = Scratch::new("delete-hold");
    for name in ["a", "b", "c"] {
        fs::write_bytes(&src.0.join(name), b"x").unwrap();
    }
    let mut app = App::fresh(src.0.clone(), dst.0.clone());
    app.config.use_trash = false;
    app.config.confirm_delete = true;
    app.left.files.select_all(false);
    app.left.files.change_sort_order(true);
    press(&mut app, BaseKey::F(8));
    press(&mut app, BaseKey::Enter);
    fs::rename(&src.0.join("b"), &dst.0.join("b")).unwrap();
    assert!(!jobs::step(&mut app));
    assert!(!fs::exists(&src.0.join("c")));
    assert_eq!(app.left.files.real_selected_count(), 2);
    assert!(!jobs::step(&mut app));
    actions::poll_job_prompt(&mut app);
    assert!(!app.modal.is_empty());
    press(&mut app, BaseKey::Esc);
    fs::rename(&dst.0.join("b"), &src.0.join("b")).unwrap();
    assert!(jobs::step(&mut app));
    actions::finish_if_done(&mut app, true);
    assert_eq!(app.left.files.real_selected_count(), 2);
    assert!(app.left.files.is_selected_name("b") && app.left.files.is_selected_name("a"));
}

#[test]
fn get_sel_name_skipped_child_keeps_directory_marked_across_panel_swap() {
    let src = Scratch::new("skip-src");
    let dst = Scratch::new("skip-dst");
    for root in [&src.0, &dst.0] {
        fs::create_dir(&root.join("folder")).unwrap();
    }
    fs::write_bytes(&src.0.join("folder/file"), b"new").unwrap();
    fs::write_bytes(&dst.0.join("folder/file"), b"keep").unwrap();
    fs::write_bytes(&src.0.join("later"), b"later").unwrap();
    let mut app = App::fresh(src.0.clone(), dst.0.clone());
    app.config.confirm_overwrite = true;
    app.left.files.select_all(true);
    press(&mut app, BaseKey::F(5));
    press(&mut app, BaseKey::Enter);
    assert!(!jobs::step(&mut app));
    assert!(!jobs::step(&mut app));
    actions::poll_job_prompt(&mut app);
    assert!(!app.modal.is_empty());
    press(&mut app, BaseKey::Char('s'));
    std::mem::swap(&mut app.left, &mut app.right);
    app.right.files.reload(None);
    finish(&mut app);
    assert_eq!(fs::read_bytes(&dst.0.join("folder/file")).unwrap(), b"keep");
    assert_eq!(fs::read_bytes(&dst.0.join("later")).unwrap(), b"later");
    assert_eq!(app.right.files.selected_snapshot(), ["folder"]);
}

#[test]
fn get_sel_name_reads_current_at_next_and_skips_filtered_marks() {
    let src = Scratch::new("filtered");
    for name in ["show", "hide"] {
        fs::write_bytes(&src.0.join(name), b"x").unwrap();
    }
    let mut list = FileList::open(Place::Dir(src.0.clone()), ListOpt::default(), 3);
    list.reset_selection(true);
    list.position_on("show");
    assert_eq!(list.next_selected().unwrap().info.name, "show");
    list.select_mask("hide", true, false);
    let mut rule = crate::filefilterparams::FileFilterParams::default();
    rule.set_mask(true, "show");
    rule.set_flags(list.opt.filter_area, crate::filefilterparams::FFF_INCLUDE);
    std::sync::Arc::make_mut(&mut list.opt.filters).rules.push(rule);
    list.rebuild_view();
    assert!(list.job_targets().is_empty());
}

#[test]
fn get_sel_name_cancel_after_directory_copy_preserves_remaining_marks() {
    let src = Scratch::new("cancel-src");
    let dst = Scratch::new("cancel-dst");
    fs::create_dir(&src.0.join("folder")).unwrap();
    fs::write_bytes(&src.0.join("folder/child"), b"child").unwrap();
    fs::write_bytes(&src.0.join("pending"), b"pending").unwrap();
    let mut app = App::fresh(src.0.clone(), dst.0.clone());
    app.left.files.select_all(true);
    press(&mut app, BaseKey::F(5));
    press(&mut app, BaseKey::Enter);
    assert!(!jobs::step(&mut app));
    assert_eq!(app.left.files.real_selected_count(), 2);
    assert!(!jobs::step(&mut app));
    assert_eq!(app.left.files.selected_snapshot(), ["pending"]);
    press(&mut app, BaseKey::Esc);
    finish(&mut app);
    assert_eq!(app.left.files.selected_snapshot(), ["pending"]);
    assert_eq!(
        fs::read_bytes(&dst.0.join("folder/child")).unwrap(),
        b"child"
    );
    assert!(!fs::exists(&dst.0.join("pending")));
}

#[test]
fn get_sel_name_temp_panel_delete_uses_yielded_path_for_duplicate_names() {
    let left = Scratch::new("temp-left");
    let right = Scratch::new("temp-right");
    let kept = left.0.join("same");
    let removed = right.0.join("same");
    for path in [&kept, &removed] {
        fs::write_bytes(path, b"keep on disk").unwrap();
    }
    let mut app = App::fresh(left.0.clone(), right.0.clone());
    app.temp_items = vec![kept.clone(), removed.clone()];
    app.left.files = FileList::open(
        Place::Temp {
            title: "Temporary panel".into(),
            items: app.temp_items.clone(),
        },
        ListOpt::default(),
        3,
    );
    app.left.files.cursor = app
        .left
        .files
        .view
        .iter()
        .position(|&i| app.left.files.entries[i].info.path == removed)
        .unwrap();
    press(&mut app, BaseKey::F(8));
    assert_eq!(app.temp_items, [kept.clone()]);
    assert!(fs::exists(&kept) && fs::exists(&removed));
}

#[test]
fn edit_filter_bulk_selection_preserves_marks_outside_visible_rows() {
    let src = Scratch::new("c8-marks");
    for name in ["keep","unmarked","visible.log"] { fs::write_bytes(&src.0.join(name), b"x").unwrap(); }
    let mut list = FileList::open(Place::Dir(src.0.clone()), ListOpt::default(), 3);
    list.select_mask("keep", true, false);
    let mut rule = crate::filefilterparams::FileFilterParams::default();
    rule.set_flags(list.opt.filter_area, crate::filefilterparams::FFF_INCLUDE);
    rule.set_mask(true, "*.log");
    std::sync::Arc::make_mut(&mut list.opt.filters).rules.push(rule);
    list.rebuild_view();
    assert_eq!(list.selected_snapshot(), ["keep"]);
    list.select_all(false);
    assert_eq!(list.real_selected_count(), 2);
    list.invert_selection(false);
    assert_eq!(list.selected_snapshot(), ["keep"]);
    list.select_mask("*", false, false);
    assert_eq!(list.selected_snapshot(), ["keep"]);
}

#[test]
fn file_in_filter_at_rechecks_panel_time_and_bounds() {
    use crate::filefilterparams::{DateType, FileFilterParams, FilterDates, FFF_INCLUDE};
    let scratch = Scratch::new("filter-clock");
    fs::write_bytes(&scratch.0.join("age.log"), b"time").unwrap();
    let mut list = FileList::open(Place::Dir(scratch.0.clone()), ListOpt::default(), 3);
    let index = list.entries.iter().position(|e| e.info.name == "age.log").unwrap();
    let start = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(500);
    list.entries[index].info.written = Some(start);
    let later = start + std::time::Duration::from_secs(5);
    assert!(list.file_in_filter_at(index, later));
    assert!(!list.file_in_filter_at(usize::MAX, later));
    let mut rule = FileFilterParams::default();
    rule.set_date(true, DateType::Modified, FilterDates::Relative {
        after: Some(std::time::Duration::from_secs(4)), before: None,
    });
    rule.set_flags(list.opt.filter_area, FFF_INCLUDE);
    std::sync::Arc::make_mut(&mut list.opt.filters).rules.push(rule);
    list.rebuild_view_at(start);
    assert!(list.file_in_filter_at(index, start) && list.view.contains(&index));
    list.rebuild_view_at(later);
    assert!(!list.file_in_filter_at(index, later) && !list.view.contains(&index));
    assert!(list.filtered_extensions.contains(".log"));
}

#[test]
fn marked_file_commands_use_only_visible_rows_in_panel_order() {
    use crate::widgets::Done;

    let src = Scratch::new("command-rows");
    let dst = Scratch::new("command-dest");
    for name in ["aa", ".private", "zz"] {
        fs::write_bytes(&src.0.join(name), b"file").unwrap();
    }

    let mut app = App::fresh(src.0.clone(), dst.0.clone());
    let list = &mut app.left.files;
    list.opt.treat_dot_files_as_hidden = true;
    list.opt.show_hidden = true;
    list.rebuild_view();
    list.select_all(false);
    list.opt.show_hidden = false;
    list.change_sort_order(true);
    assert_eq!(list.real_selected_count(), 3);

    actions::on_done(
        &mut app,
        Done::Pick {
            menu: "plugins".into(),
            item: "tmp.add".into(),
        },
    );
    assert_eq!(app.temp_items, [src.0.join("zz"), src.0.join("aa")]);
    let form = |id: &str, value: String| Done::Form {
        id: id.into(),
        texts: vec![value],
        checks: vec![],
        combos: vec![],
        button: 0,
    };
    actions::on_done(&mut app, form("apply", "!.!".into()));
    assert_eq!(app.shell.take().unwrap().line, "zz\naa\n");
    let zip = dst.0.join("files.zip");
    actions::on_done(&mut app, form("zipadd", zip.to_str().unwrap().into()));
    finish(&mut app);
    let names: Vec<_> = crate::archive::list_all(&zip)
        .unwrap()
        .into_iter()
        .map(|m| m.name)
        .collect();
    assert_eq!(names, ["zz", "aa"]);
}

#[test]
fn copy_file_preserves_marks_and_source_on_f5_alias_failure() {
    let src = Scratch::new("alias-src");
    let dst = Scratch::new("alias-dst");
    for name in ["a", "b", "c"] {
        fs::write_bytes(&src.0.join(name), name.as_bytes()).unwrap();
    }
    fs::hard_link(&src.0.join("b"), &dst.0.join("b")).unwrap();
    let mut app = App::fresh(src.0.clone(), dst.0.clone());
    app.config.confirm_overwrite = false;
    app.left.files.select_all(false);
    press(&mut app, BaseKey::F(5));
    press(&mut app, BaseKey::Enter);
    finish(&mut app);
    assert_eq!(fs::read_bytes(&src.0.join("b")).unwrap(), b"b");
    assert_eq!(fs::read_bytes(&dst.0.join("a")).unwrap(), b"a");
    assert!(!dst.0.join("c").exists());
    assert_eq!(app.left.files.real_selected_count(), 2);
    assert!(app.left.files.is_selected_name("b") && app.left.files.is_selected_name("c"));
    assert!(!app.modal.is_empty());
}

#[cfg(unix)]
#[test]
fn f5_copies_selected_links_as_links_including_dangling_and_directory_links() {
    let src = Scratch::new("f5-link-src");
    let dst = Scratch::new("f5-link-dst");
    fs::write_bytes(&src.0.join("data"), b"source bytes").unwrap();
    fs::create_dir(&src.0.join("folder")).unwrap();
    for (name, target, dir) in [
        ("a-link", "data", false),
        ("b-link", "absent", false),
        ("c-link", "folder", true),
    ] {
        fs::symlink(Path::new(target), &src.0.join(name), dir).unwrap();
    }
    let mut app = App::fresh(src.0.clone(), dst.0.clone());
    app.left.files.select_mask("*-link", true, true);
    assert_eq!(app.left.files.real_selected_count(), 3);
    press(&mut app, BaseKey::F(5));
    press(&mut app, BaseKey::Enter);
    finish(&mut app);
    for name in ["a-link", "b-link", "c-link"] {
        assert_eq!(std::fs::read_link(dst.0.join(name)).unwrap(), std::fs::read_link(src.0.join(name)).unwrap());
    }
    assert_eq!(app.left.files.real_selected_count(), 0);
    assert_eq!(fs::read_bytes(&src.0.join("data")).unwrap(), b"source bytes");
}

#[cfg(unix)]
#[test]
fn f5_follow_links_copies_file_contents() {
    let src = Scratch::new("f5-follow-src");
    let dst = Scratch::new("f5-follow-dst");
    fs::write_bytes(&src.0.join("data"), b"data").unwrap();
    fs::symlink(Path::new("data"), &src.0.join("link"), false).unwrap();
    let mut app = App::fresh(src.0.clone(), dst.0.clone());
    app.left.files.position_on("link");
    press(&mut app, BaseKey::F(5));
    press(&mut app, BaseKey::Tab);
    press(&mut app, BaseKey::Char(' '));
    press(&mut app, BaseKey::BackTab);
    press(&mut app, BaseKey::Enter);
    finish(&mut app);
    assert!(!fs::metadata(&dst.0.join("link")).unwrap().is_symlink);
    assert_eq!(fs::read_bytes(&dst.0.join("link")).unwrap(), b"data");
}

#[cfg(unix)]
#[test]
fn f5_preserves_link_referent_when_it_is_the_copy_destination() {
    let src = Scratch::new("f5-referent-src");
    let dst = Scratch::new("f5-referent-dst");
    let referent = dst.0.join("alias");
    fs::write_bytes(&referent, b"keep content").unwrap();
    fs::symlink(&referent, &src.0.join("alias"), false).unwrap();
    let mut app = App::fresh(src.0.clone(), dst.0.clone());
    app.config.confirm_overwrite = false;
    app.left.files.select_mask("alias", true, false);
    press(&mut app, BaseKey::F(5));
    press(&mut app, BaseKey::Enter);
    finish(&mut app);
    assert_eq!(fs::read_bytes(&referent).unwrap(), b"keep content");
    assert!(app.left.files.is_selected_name("alias"));
    assert!(!app.modal.is_empty());
}

#[test]
fn shifted_transfer_uses_cursor_in_source_directory_and_keeps_marks() {
    let src = Scratch::new("shift-transfer-src");
    let dst = Scratch::new("shift-transfer-dst");
    for name in ["a", "b", "c"] { fs::write_bytes(&src.0.join(name), name.as_bytes()).unwrap(); }
    let mut app = App::fresh(src.0.clone(), dst.0.clone());
    let shifted = |app: &mut App, n| input::on_input(app, Input::Key(Key {
        base: BaseKey::F(n), ctrl: false, alt: false, shift: true
    }));
    app.left.files.select_mask("a,b", true, false);
    app.left.files.position_on("..");
    shifted(&mut app, 6);
    assert!(app.modal.is_empty());
    for (function, name, destination) in [(5, "b", "duplicate"), (6, "c", "renamed")] {
        app.left.files.position_on(name);
        shifted(&mut app, function);
        let Some(crate::widgets::Modal::Dialog(dialog)) = app.modal.last() else { panic!("expected current-file transfer") };
        let field = dialog.items().find_map(|(_, item)| match &item.control {
            crate::dialog::Control::Edit(edit) => Some(&edit.text),
            _ => None,
        }).unwrap();
        assert_eq!(field, name);
        // The confirmation must refer to the originally displayed source.
        app.left.files.position_on("a");
        input::on_input(&mut app, Input::Key(Key { base: BaseKey::Char('a'), ctrl: true, alt: false, shift: false }));
        input::on_input(&mut app, Input::Paste(destination.into()));
        press(&mut app, BaseKey::Enter);
        finish(&mut app);
        assert_eq!(fs::read_bytes(&src.0.join(destination)).unwrap(), name.as_bytes());
        assert_eq!(fs::exists(&src.0.join(name)), function == 5);
        assert!(!dst.0.join(destination).exists());
        assert_eq!(app.left.files.real_selected_count(), 2);
        assert!(app.left.files.is_selected_name("a") && app.left.files.is_selected_name("b"));
    }
}

#[test]
fn shifted_transfer_cancel_and_changed_source_leave_regular_selection_intact() {
    let src = Scratch::new("shift-cancel-src");
    let dst = Scratch::new("shift-cancel-dst");
    let current = src.0.join("cursor;name");
    fs::write_bytes(&current, b"old").unwrap();
    fs::write_bytes(&src.0.join("marked"), b"mark").unwrap();
    let mut app = App::fresh(src.0.clone(), dst.0.clone());
    app.left.files.select_mask("marked", true, false);
    app.left.files.position_on("cursor;name");
    let shift_copy = |app: &mut App| input::on_input(app, Input::Key(Key {
        base: BaseKey::F(5), ctrl: false, alt: false, shift: true,
    }));
    shift_copy(&mut app);
    let Some(crate::widgets::Modal::Dialog(dialog)) = app.modal.last() else { panic!() };
    assert!(dialog.items().any(|(_, item)| matches!(&item.control,
        crate::dialog::Control::Edit(edit) if edit.text == "\"cursor;name\"")));
    press(&mut app, BaseKey::Esc);
    assert!(app.current_transfer.is_none());
    shift_copy(&mut app);
    std::fs::rename(&current, src.0.join("old-file")).unwrap();
    fs::write_bytes(&current, b"replacement").unwrap();
    input::on_input(&mut app, Input::Paste("another".into()));
    press(&mut app, BaseKey::Enter);
    assert!(app.current_transfer.is_none() && app.job.is_none());
    assert!(!src.0.join("another").exists());
    assert_eq!(fs::read_bytes(&current).unwrap(), b"replacement");
    press(&mut app, BaseKey::Enter);
    press(&mut app, BaseKey::F(5));
    press(&mut app, BaseKey::Enter);
    finish(&mut app);
    assert_eq!(fs::read_bytes(&dst.0.join("marked")).unwrap(), b"mark");
    assert_eq!(app.left.files.real_selected_count(), 0);
}

#[cfg(target_os = "linux")]
#[test]
fn file_lookup_prefers_exact_spelling_then_first_case_match_in_visible_order() {
    let dir = Scratch::new("lookup-order");
    for name in ["Étage", "éTAGE", "straße", "other"] {
        fs::write_bytes(&dir.0.join(name), b"x").unwrap();
    }
    let mut list = FileList::open(Place::Dir(dir.0.clone()), ListOpt::default(), 3);
    list.position_on("other");
    list.position_on("STRASSE");
    assert_eq!(list.current().unwrap().info.name, "other");
    list.position_on("étage");
    assert_eq!(list.current().unwrap().info.name, "Étage");
    list.change_sort_order(true);
    list.position_on("étage");
    assert_eq!(list.current().unwrap().info.name, "éTAGE");
    list.position_on("Étage");
    assert_eq!(list.current().unwrap().info.name, "Étage");
    list.toggle_select(false);
    assert!(!list.is_selected_name("étage"));
    assert!(list.is_selected_name("Étage"));

    let mut rule = crate::filefilterparams::FileFilterParams::default();
    rule.set_mask(true, "other");
    rule.set_flags(list.opt.filter_area, crate::filefilterparams::FFF_INCLUDE);
    std::sync::Arc::make_mut(&mut list.opt.filters)
        .rules
        .push(rule);
    list.rebuild_view();
    list.position_on("other");
    list.position_on("Étage");
    assert_eq!(list.current().unwrap().info.name, "other");
    assert!(!list.is_selected_name("Étage"));
}

#[test]
fn duplicate_names_use_the_first_visible_row_for_selection_queries() {
    let dir = Scratch::new("selected-name");
    let mut list = FileList::open(Place::Dir(dir.0.clone()), ListOpt::default(), 3);
    list.entries = vec![dummy("same", false, 1), dummy("same", false, 2)];
    list.entries[1].selected = true;
    list.view = vec![0, 1];
    assert!(!list.is_selected_name("same"));
    list.view.reverse();
    assert!(list.is_selected_name("same"));
}

#[test]
fn selection_count_tracks_the_current_only_mode_and_visible_enumerated_rows() {
    let dir = Scratch::new("selection-count");
    for name in ["a", "b", "c"] {
        fs::write_bytes(&dir.0.join(name), b"x").unwrap();
    }
    let mut list = FileList::open(Place::Dir(dir.0.clone()), ListOpt::default(), 3);
    list.select_mask("a,b", true, false);
    list.position_on("c");
    list.reset_selection(true);
    assert_eq!(list.selected_count(), 1);
    assert_eq!(list.next_selected().unwrap().info.name, "c");
    assert_eq!(list.selected_count(), 1);
    list.position_on("..");
    assert_eq!(list.selected_count(), 0);

    list.reset_selection(false);
    assert_eq!(list.selected_count(), 2);
    let mut rule = crate::filefilterparams::FileFilterParams::default();
    rule.set_mask(true, "b");
    rule.set_flags(list.opt.filter_area, crate::filefilterparams::FFF_INCLUDE);
    std::sync::Arc::make_mut(&mut list.opt.filters)
        .rules
        .push(rule);
    list.rebuild_view();
    assert_eq!(list.selected_count(), 1);
    assert_eq!(list.job_targets()[0].info.name, "b");
    list.select_mask("b", false, false);
    list.position_on("b");
    assert_eq!(list.selected_count(), 0);
    assert!(list.job_targets().is_empty());
}

#[test]
fn file_scrollbar_renders_and_dragging_to_the_end_selects_the_last_file() {
    use crate::keys::{Mouse, MouseButton, MouseKind};
    use ratatui::{layout::Rect, buffer::Buffer};
    let dir = Scratch::new("border-scrollbar");
    for i in 0..80 { fs::write_bytes(&dir.0.join(format!("item-{i:02}")), b"x").unwrap(); }
    let mut app = App::fresh(dir.0.clone(), dir.0.clone());
    app.config.panel.scrollbar = true;
    app.config.use_mouse = true;
    input::on_input(&mut app, Input::Resize(100, 20));
    let area = Rect::new(0,0,100,20);
    let left = crate::draw::layout(&app, area).left.unwrap();
    let top = crate::draw::file_first_row(left, &app.config.panel);
    let height = crate::draw::file_rows(left, &app.config.panel) as u16;
    let mut buf = Buffer::empty(area);
    crate::draw::render(&app, area, &mut buf);
    let x = left.right()-1;
    assert_eq!(buf[(x,top)].symbol(), "▲");
    assert_eq!(buf[(x,top+height-1)].symbol(), "▼");
    let mouse = |app: &mut App, kind, x, y| input::on_input(app, Input::Mouse(Mouse {
        x, y, kind, alt:false, ctrl:false, shift:false,
    }));
    mouse(&mut app, MouseKind::Down(MouseButton::Left), x, top+height-1);
    assert_eq!(app.left.files.cursor,1);
    mouse(&mut app, MouseKind::Up(MouseButton::Left), x, top+height-1);
    mouse(&mut app, MouseKind::Down(MouseButton::Left), x, top+1);
    mouse(&mut app, MouseKind::Drag(MouseButton::Left), x+2, top+height);
    assert_eq!(app.left.files.cursor, app.left.files.len_view()-1);
}

#[test]
fn apply_command_expands_far_tokens_once_and_keeps_selected_list_until_shell_returns() {
    use crate::widgets::Done;
    let src = Scratch::new("apply-src");
    let dst = Scratch::new("apply-dst");
    let name = "a! b.txt";
    std::fs::write(src.0.join(name), b"").unwrap();
    let mut app = App::fresh(src.0.clone(), dst.0.clone());
    app.left.files.position_on(name);
    actions::on_done(
        &mut app,
        Done::Form {
            id: "apply".into(),
            texts: vec!["!!. !^!.! | ! | !` | !@FQU!".into()],
            checks: vec![],
            combos: vec![],
            button: 0,
        },
    );
    let command = app.shell.take().unwrap();
    let (prefix, list) = command.line.trim_end().rsplit_once(" | ").unwrap();
    assert_eq!(prefix, "!. 'a! b.txt' | 'a! b' | txt");
    let path = std::path::PathBuf::from(list);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        format!("\"{}\"\n", src.0.join(name).display())
    );
    drop(command);
    assert!(!path.exists());
}

#[test]
fn process_local_filetypes_offers_only_associations_whose_conditions_match() {
    use crate::config::Association;
    use crate::widgets::{Done, Modal};
    let src = Scratch::new("associate");
    std::fs::write(src.0.join("file name.txt"), b"").unwrap();
    let mut app = App::fresh(src.0.clone(), src.0.clone());
    app.left.files.position_on("file name.txt");
    app.config.associations = [
        "if exist missing echo hidden",
        "if exist \"!.!\" if not defined RC_MISSING_ASSOC_TEST echo first",
        "echo second",
    ]
    .map(|command| Association {
        mask: "*.txt".into(),
        command: command.into(),
        ..Default::default()
    })
    .into();
    actions::run_current_or_insert(&mut app);
    let Some(Modal::List(menu)) = app.modal.pop() else {
        panic!("missing association choice")
    };
    assert_eq!(
        menu.items
            .iter()
            .map(|i| i.label.as_str())
            .collect::<Vec<_>>(),
        ["echo first", "echo second"]
    );
    actions::on_done(
        &mut app,
        Done::Pick {
            menu: menu.id,
            item: menu.items[0].id.clone(),
        },
    );
    assert_eq!(app.shell.unwrap().line, "echo first");
}

#[test]
#[cfg(unix)]
fn apply_command_passes_filename_as_one_shell_argument_with_or_without_template_quotes() {
    use crate::widgets::Done;
    let src = Scratch::new("quoted-apply");
    let name = "Far's \"budget $5\".txt";
    std::fs::write(src.0.join(name), b"").unwrap();
    let mut app = App::fresh(src.0.clone(), src.0.clone());
    app.left.files.position_on(name);
    actions::on_done(
        &mut app,
        Done::Form {
            id: "apply".into(),
            texts: vec![r#"printf '%s\n' !.! "!.!" '!.!' > output"#.into()],
            checks: vec![],
            combos: vec![],
            button: 0,
        },
    );
    let command = app.shell.take().unwrap();
    let status = std::process::Command::new("sh")
        .args(["-c", &command.line])
        .current_dir(&command.cwd)
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(
        std::fs::read_to_string(src.0.join("output")).unwrap(),
        format!("{name}\n").repeat(3)
    );
}

#[test]
fn apply_command_reopens_with_last_accepted_template_and_exposes_edit_history() {
    use crate::dialog::Control;
    use crate::widgets::{Done, Modal};
    let src = Scratch::new("apply-history");
    std::fs::write(src.0.join("a"), b"").unwrap();
    let mut app = App::fresh(src.0.clone(), src.0.clone());
    app.left.files.position_on("a");
    app.config.dialog.edit_history = true;
    actions::on_done(
        &mut app,
        Done::Form {
            id: "apply".into(),
            texts: vec!["echo !".into()],
            checks: vec![],
            combos: vec![],
            button: 0,
        },
    );
    actions::run_menu(&mut app, "apply");
    let Some(Modal::Dialog(d)) = app.modal.last() else {
        panic!("missing Apply command dialog");
    };
    assert!(d
        .items()
        .any(|(_, item)| matches!(&item.control, Control::Edit(e) if e.text == "echo !")));
    let mut key = Key::plain(BaseKey::Down);
    key.ctrl = true;
    input::on_input(&mut app, Input::Key(key));
    assert!(matches!(app.modal.last(), Some(Modal::List(m)) if m.items[0].label == "echo !"));
}

#[test]
fn process_user_menu_checks_guards_and_runs_each_command_independently() {
    let src = Scratch::new("usermenu-conditions");
    std::fs::write(src.0.join("a.txt"), b"").unwrap();
    let mut app = App::fresh(src.0.clone(), src.0.clone());
    app.left.files.position_on("a.txt");
    actions::run_user_command(
        &mut app,
        "if exist missing echo skip\nexit 0\nprintf '%s' !.! > output".into(),
    );
    let shell = app
        .shell
        .take()
        .expect("user menu queued the remaining lines");
    assert_eq!(shell.execute(&mut app).unwrap(), 0);
    assert_eq!(
        std::fs::read_to_string(src.0.join("output")).unwrap(),
        "a.txt"
    );
}

#[test]
#[cfg(unix)]
fn execute_directly_launches_selected_executable_with_literal_linux_filename() {
    use std::os::unix::fs::PermissionsExt;
    let src = Scratch::new("execute-file");
    let file = src.0.join("cost $5");
    std::fs::write(&file, b"#!/bin/sh\nprintf done > launched\n").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut app = App::fresh(src.0.clone(), src.0.clone());
    app.config.associations.clear();
    app.left.files.position_on("cost $5");
    actions::run_current_or_insert(&mut app);
    assert_eq!(app.shell.take().unwrap().execute(&mut app).unwrap(), 0);
    assert_eq!(std::fs::read(src.0.join("launched")).unwrap(), b"done");
}
