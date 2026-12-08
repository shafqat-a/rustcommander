use super::*;

fn with_panels(test: impl FnOnce(&mut App)) {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let fixture = crate::platform::env::temp_dir().join(format!("rc-d1-{unique}"));
    crate::platform::fs::create_dir(&fixture).unwrap();
    let mut app = App::fresh(fixture.clone(), fixture.clone());
    app.tree_mount_roots = Some(vec![fixture.clone()]);
    test(&mut app);
    crate::platform::fs::remove_tree(&fixture).unwrap();
}

fn press(app: &mut App, base: BaseKey, ctrl: bool, shift: bool) {
    on_input(
        app,
        Input::Key(Key {
            base,
            ctrl,
            alt: false,
            shift,
        }),
    );
}

#[test]
fn visibility_focus_and_swap_follow_panel_contents() {
    with_panels(|app| {
        app.left.files.set_view_mode(5);
        press(app, BaseKey::F(1), true, false);
        assert_eq!(app.active, SideId::Right);
        press(app, BaseKey::Tab, false, false);
        assert_eq!(app.active, SideId::Right);
        press(app, BaseKey::Char('o'), true, false);
        press(app, BaseKey::Char('p'), true, false);
        press(app, BaseKey::Char('u'), true, false);
        assert!(!app.left.visible && !app.right.visible);
        press(app, BaseKey::Char('o'), true, false);
        assert!(!app.left.visible && app.right.visible);
        press(app, BaseKey::Char('u'), true, false);
        assert_eq!(app.active, SideId::Left);
        assert!(app.left.visible && !app.right.visible);
        assert_eq!(app.right.files.mode, 5);
    });
}

#[test]
fn auxiliary_keys_reveal_passive_view_and_close_matching_active_view() {
    with_panels(|app| {
        app.config.tree.turn_off_completely = false;
        for (key, view) in [
            ('q', PanelView::Quick),
            ('t', PanelView::Tree),
            ('l', PanelView::Info),
        ] {
            app.right.visible = false;
            press(app, BaseKey::Char(key), true, false);
            assert_eq!((app.left.view, app.right.view), (PanelView::Files, view));
            assert!(app.right.visible);
            press(app, BaseKey::Tab, false, false);
            press(app, BaseKey::Char(key), true, false);
            assert_eq!(app.right.view, PanelView::Files);
            press(app, BaseKey::Tab, false, false);
        }
    });
}

#[test]
fn resizing_moves_one_cell_and_respects_active_height_and_keybar() {
    with_panels(|app| {
        on_input(app, Input::Resize(101, 25));
        let rects = |app: &App| {
            let r = draw::layout(app, Rect::new(0, 0, 101, 25));
            (r.left.unwrap(), r.right.unwrap())
        };
        assert_eq!(rects(app).0.width, 51);
        press(app, BaseKey::Left, true, false);
        assert_eq!(rects(app).0.width, 50);
        press(app, BaseKey::Up, true, true);
        assert_eq!((rects(app).0.height, rects(app).1.height), (22, 23));
        press(app, BaseKey::Up, true, false);
        assert_eq!((rects(app).0.height, rects(app).1.height), (21, 22));
        press(app, BaseKey::Char('b'), true, false);
        assert!(!app.config.show_keybar && !app.config.interface.key_bar);
        assert_eq!((rects(app).0.height, rects(app).1.height), (22, 23));
    });
}

#[test]
fn hidden_panel_leaves_its_space_available_to_console() {
    with_panels(|app| {
        press(app, BaseKey::F(1), true, false);
        let regions = draw::layout(app, Rect::new(0, 0, 81, 25));
        assert!(regions.left.is_none());
        assert_eq!(regions.right.unwrap(), Rect::new(41, 0, 40, 23));
    });
}

#[test]
fn divider_clamps_on_resize_and_keypad_resets_each_axis() {
    with_panels(|app| {
        let bounds = |app: &App| draw::layout(app, Rect::new(0, 0, app.cols, app.rows));
        for _ in 0..100 {
            press(app, BaseKey::Left, true, false);
            press(app, BaseKey::Up, true, true);
        }
        assert_eq!(bounds(app).left.unwrap(), Rect::new(0, 0, 11, 6));
        on_input(app, Input::Resize(40, 15));
        assert_eq!(bounds(app).left.unwrap(), Rect::new(0, 0, 11, 6));
        press(app, BaseKey::KeypadBegin, true, false);
        assert_eq!(bounds(app).left.unwrap(), Rect::new(0, 0, 20, 6));
        on_input(
            app,
            Input::Key(Key {
                base: BaseKey::KeypadBegin,
                ctrl: true,
                alt: true,
                shift: false,
            }),
        );
        assert_eq!(bounds(app).left.unwrap(), Rect::new(0, 0, 20, 13));
        app.cmdline.insert("draft");
        press(app, BaseKey::Left, true, false);
        assert_eq!(bounds(app).left.unwrap().width, 20);
        app.cmdline.clear();
        press(app, BaseKey::Char('o'), true, false);
        press(app, BaseKey::Right, true, false);
        press(app, BaseKey::Char('o'), true, false);
        assert_eq!(bounds(app).left.unwrap().width, 20);
    });
}

#[test]
fn swap_keeps_directory_marks_cursor_and_filter_attached() {
    use crate::filefilterparams::{FFF_INCLUDE, FilterArea};
    use crate::platform::fs;
    with_panels(|app| {
        let root = app.work_dir();
        let other = root.join("distinct");
        fs::create_dir(&other).unwrap();
        fs::write_bytes(&other.join("keep.log"), b"fixture").unwrap();
        fs::write_bytes(&other.join("omit.txt"), b"fixture").unwrap();
        *app = App::fresh(other.clone(), root.clone());
        let mut rule = crate::filefilter::extension_rule("*.log");
        rule.set_flags(FilterArea::PanelLeft, FFF_INCLUDE);
        std::sync::Arc::make_mut(&mut app.config.panel_filters)
            .extensions
            .push(rule);
        app.left.files.position_on("keep.log");
        app.left.files.toggle_select(false);
        press(app, BaseKey::Char('u'), true, false);
        assert_eq!(app.active, SideId::Right);
        assert_eq!(app.work_dir(), other);
        assert_eq!(app.other_dir(), root);
        assert_eq!(app.right.files.current().unwrap().info.name, "keep.log");
        assert!(app.right.files.is_selected_name("keep.log"));
        assert!(
            app.config
                .panel_filters
                .is_enabled_on_panel(FilterArea::PanelRight)
        );
        assert!(
            !app.config
                .panel_filters
                .is_enabled_on_panel(FilterArea::PanelLeft)
        );
        assert!(
            app.right
                .files
                .view
                .iter()
                .all(|&i| app.right.files.entries[i].info.name != "omit.txt")
        );
    });
}

#[test]
fn shrinking_active_height_keeps_its_current_item_in_view() {
    with_panels(|app| {
        let dir = app.work_dir();
        for i in 0..40 {
            crate::platform::fs::write_bytes(&dir.join(format!("row{i:02}")), b"x").unwrap();
        }
        app.left.files.reload(None);
        press(app, BaseKey::End, false, false);
        let current = app.left.files.cursor;
        for _ in 0..8 {
            press(app, BaseKey::Up, true, true);
        }
        let rect = draw::layout(app, Rect::new(0, 0, app.cols, app.rows))
            .left
            .unwrap();
        assert!(current < app.left.files.scroll + draw::file_rows(rect, &app.config.panel));
    });
}
