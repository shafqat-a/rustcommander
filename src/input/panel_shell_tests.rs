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
    use crate::filefilterparams::{FilterArea, FFF_INCLUDE};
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
        assert!(app
            .config
            .panel_filters
            .is_enabled_on_panel(FilterArea::PanelRight));
        assert!(!app
            .config
            .panel_filters
            .is_enabled_on_panel(FilterArea::PanelLeft));
        assert!(app
            .right
            .files
            .view
            .iter()
            .all(|&i| app.right.files.entries[i].info.name != "omit.txt"));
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

#[test]
fn shell_middle_press_over_keybar_dispatches_modified_enter_before_keybar_buttons() {
    with_panels(|app| {
        let dir = app.work_dir();
        crate::platform::fs::write_bytes(&dir.join("picked"), b"x").unwrap();
        app.refresh_both();
        app.left.files.position_on("picked");
        let mouse = Mouse {
            x: 2,
            y: app.rows - 1,
            kind: MouseKind::Down(MouseButton::Middle),
            ctrl: true,
            shift: false,
            alt: false,
        };
        on_input(app, Input::Mouse(mouse));
        assert_eq!(app.cmdline.text, "picked ");
        assert!(app.modal.is_empty() && app.screens.is_empty());
        on_input(
            app,
            Input::Mouse(Mouse {
                kind: MouseKind::Up(MouseButton::Middle),
                ..mouse
            }),
        );
        assert_eq!(app.cmdline.text, "picked ");
    });
}

#[test]
fn focused_split_panel_stays_above_passive_fullscreen_panel_after_resize() {
    use ratatui::buffer::Buffer;
    with_panels(|app| {
        let root = app.work_dir();
        let other = root.join("opposite");
        crate::platform::fs::create_dir(&other).unwrap();
        crate::platform::fs::write_bytes(&root.join("left-file"), b"x").unwrap();
        crate::platform::fs::write_bytes(&other.join("right-file"), b"x").unwrap();
        crate::actions::open_on_side(app, SideId::Right, other);
        app.left.files.reload(None);
        for active in [SideId::Left, SideId::Right] {
            app.active = active;
            app.side_mut(active).files.set_view_mode(3);
            app.side_mut(active.other()).files.set_view_mode(5);
            app.config.interface.show_menu_bar = true;
            app.config.height_decrements = if active == SideId::Left {
                [2, 0]
            } else {
                [0, 2]
            };
            on_input(app, Input::Resize(81, 19));
            let area = Rect::new(0, 0, 81, 19);
            let regions = draw::layout(app, area);
            let (front, back) = if active == SideId::Left {
                (regions.left, regions.right)
            } else {
                (regions.right, regions.left)
            };
            let front = front.expect("focused split panel remains visible");
            assert_eq!(
                front,
                Rect::new(
                    if active == SideId::Left { 0 } else { 41 },
                    1,
                    if active == SideId::Left { 41 } else { 40 },
                    14
                )
            );
            assert_eq!(back.unwrap(), Rect::new(0, 1, 81, 16));
            let mut buf = Buffer::empty(area);
            draw::render(app, area, &mut buf);
            assert_eq!(buf[(front.x, front.y)].symbol(), "╔");
            let inside = Mouse {
                x: front.x + 3,
                y: front.y + 2,
                kind: MouseKind::Down(MouseButton::Left),
                ctrl: false,
                alt: false,
                shift: false,
            };
            on_input(app, Input::Mouse(inside));
            assert_eq!(app.active, active);
            on_input(
                app,
                Input::Mouse(Mouse {
                    y: front.bottom(),
                    ..inside
                }),
            );
            assert_eq!(app.active, active.other());
            let regions = draw::layout(app, area);
            assert!(if active == SideId::Left {
                regions.left
            } else {
                regions.right
            }
            .is_none());
        }
    });
}

#[test]
fn d1_shell_tab_focus_and_explicit_completion_preserve_the_draft() {
    with_panels(|app| {
        crate::platform::fs::write_bytes(&app.work_dir().join("unique-entry"), b"x").unwrap();
        app.refresh_both();
        app.cmdline.insert("unique-");
        press(app, BaseKey::Tab, false, false);
        assert_eq!(app.active, SideId::Right);
        assert_eq!(app.cmdline.text, "unique-");
        press(app, BaseKey::Char(' '), true, false);
        assert_eq!(app.cmdline.text, "unique-entry");
    });
}

#[test]
fn d1_filter_dispatches_only_to_file_panels() {
    with_panels(|app| {
        app.config.tree.turn_off_completely = false;
        for cmd in ["left.info", "left.quick", "left.tree"] {
            actions::run_menu(app, cmd);
            press(app, BaseKey::Char('i'), true, false);
            assert!(app.modal.is_empty(), "{cmd} opened a file filter");
        }
        press(app, BaseKey::Char('3'), true, false);
        press(app, BaseKey::Char('i'), true, false);
        assert!(matches!(app.modal.last(), Some(Modal::List(_))));
    });
}

#[test]
fn d1_replacing_a_tree_restores_and_updates_the_cached_files() {
    with_panels(|app| {
        let root = app.work_dir();
        crate::platform::fs::write_bytes(&root.join("marked"), b"x").unwrap();
        app.refresh_both();
        app.left.files.position_on("marked");
        app.left.files.toggle_select(false);
        app.config.tree.turn_off_completely = false;
        actions::run_menu(app, "left.tree");
        assert!(!app.left.tree.rows.is_empty());
        crate::platform::fs::write_bytes(&root.join("new-file"), b"y").unwrap();
        press(app, BaseKey::Char('3'), true, false);
        assert_eq!(app.left.view, PanelView::Files);
        assert!(app.left.tree.rows.is_empty());
        assert_eq!(app.left.files.current().unwrap().info.name, "marked");
        assert!(app.left.files.is_selected_name("marked"));
        assert!(app.left.files.entries.iter().any(|row| row.info.name == "new-file"));
    });
}

#[test]
fn d1_hiding_and_showing_quick_view_preserves_reading_position() {
    with_panels(|app| {
        let root = app.work_dir();
        crate::platform::fs::write_bytes(&root.join("many-lines"), "line\n".repeat(100).as_bytes()).unwrap();
        app.refresh_both();
        app.left.files.position_on("many-lines");
        press(app, BaseKey::Char('q'), true, false);
        press(app, BaseKey::Tab, false, false);
        press(app, BaseKey::PageDown, false, false);
        let position = app.right.auxiliary.viewer().unwrap().top;
        assert!(position > 0);
        press(app, BaseKey::Char('o'), true, false);
        press(app, BaseKey::Char('o'), true, false);
        assert_eq!(app.right.auxiliary.viewer().unwrap().top, position);
    });
}

#[test]
fn d1_shell_dispatches_help_drive_find_and_plugin_keys_to_their_owners() {
    with_panels(|app| {
        press(app, BaseKey::F(1), false, false);
        assert!(matches!(app.screens.last(), Some(Screen::Help(_))));
        press(app, BaseKey::Esc, false, false);
        for (function, expected) in [(1, "drive.left"), (2, "drive.right")] {
            on_input(app, Input::Key(Key { base: BaseKey::F(function), ctrl: false, alt: true, shift: false }));
            assert!(matches!(app.modal.last(), Some(Modal::List(menu)) if menu.id == expected));
            press(app, BaseKey::Esc, false, false);
        }
        on_input(app, Input::Key(Key { base: BaseKey::F(7), ctrl: false, alt: true, shift: false }));
        assert!(matches!(app.modal.last(), Some(Modal::Dialog(dialog)) if dialog.id == "find"));
        press(app, BaseKey::Esc, false, false);
        press(app, BaseKey::F(11), false, false);
        assert!(matches!(app.modal.last(), Some(Modal::List(menu)) if menu.id == "plugins"));
    });
}

#[test]
fn d1_right_press_and_drag_mark_the_hit_file_panel_before_release() {
    with_panels(|app| {
        let root = app.work_dir();
        for name in ["alpha", "beta"] {
            crate::platform::fs::write_bytes(&root.join(name), b"x").unwrap();
        }
        app.refresh_both();
        app.config.use_mouse = true;
        let rect = draw::layout(app, Rect::new(0, 0, app.cols, app.rows)).right.unwrap();
        let first = draw::file_first_row(rect, &app.config.panel);
        let alpha = app.right.files.view.iter().position(|i| app.right.files.entries[*i].info.name == "alpha").unwrap() as u16;
        let point = |app: &mut App, row, kind| on_input(app, Input::Mouse(Mouse {
            x: rect.x + 2, y: first + row, kind, ctrl: false, alt: false, shift: false,
        }));
        point(app, alpha, MouseKind::Down(MouseButton::Right));
        assert_eq!(app.active, SideId::Right);
        assert_eq!(app.right.files.real_selected_count(), 1);
        assert!(app.right.files.is_selected_name("alpha"));
        point(app, alpha + 1, MouseKind::Drag(MouseButton::Right));
        point(app, alpha + 1, MouseKind::Drag(MouseButton::Right));
        assert_eq!(app.right.files.real_selected_count(), 2);
        assert!(app.right.files.is_selected_name("beta"));
        point(app, alpha + 1, MouseKind::Up(MouseButton::Right));
        point(app, alpha, MouseKind::Down(MouseButton::Right));
        point(app, alpha + 1, MouseKind::Drag(MouseButton::Right));
        assert_eq!(app.right.files.real_selected_count(), 0);
    });
}

#[test]
fn d1_without_column_titles_a_top_row_press_reaches_the_tree_before_the_menu() {
    with_panels(|app| {
        app.config.tree.turn_off_completely = false;
        app.config.panel.column_titles = false;
        app.config.use_mouse = true;
        actions::run_menu(app, "right.tree");
        let rect = draw::layout(app, Rect::new(0, 0, app.cols, app.rows)).right.unwrap();
        on_input(app, Input::Mouse(Mouse { x: rect.x + 4, y: rect.y,
            kind: MouseKind::Down(MouseButton::Left), ctrl: false, shift: false, alt: false }));
        assert_eq!(app.active, SideId::Right);
        assert!(app.modal.is_empty());
    });
}

#[test]
fn d1_hidden_titles_offer_middle_press_to_file_sort_mark_before_enter() {
    with_panels(|app| {
        app.config.use_mouse = true;
        app.config.panel.column_titles = false;
        app.config.panel.sort_mode = true;
        on_input(app, Input::Mouse(Mouse {
            x: 1, y: 0, kind: MouseKind::Down(MouseButton::Middle),
            ctrl: false, alt: false, shift: false,
        }));
        assert!(matches!(app.modal.last(), Some(Modal::List(menu)) if menu.id.starts_with("sort")));
    });
}
