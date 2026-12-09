use super::*;

fn with_panel(test: impl FnOnce(&mut App)) {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = crate::platform::env::temp_dir().join(format!("rc-d5-{stamp}"));
    crate::platform::fs::create_dir(&dir).unwrap();
    let mut app = App::fresh(dir.clone(), dir.clone());
    test(&mut app);
    crate::platform::fs::remove_tree(&dir).unwrap();
}

fn mouse(app: &mut App, x: u16, kind: MouseKind) {
    let mouse = Mouse {
        x,
        y: app.rows - 1,
        kind,
        ctrl: false,
        alt: false,
        shift: false,
    };
    on_input(app, Input::Mouse(mouse));
}

#[test]
fn keybar_press_waits_for_matching_release() {
    with_panel(|app| {
        mouse(app, 1, MouseKind::Down(MouseButton::Left));
        assert!(app.screens.is_empty());
        mouse(app, 8, MouseKind::Up(MouseButton::Left));
        assert!(app.screens.is_empty());
        mouse(app, 7, MouseKind::Down(MouseButton::Left));
        mouse(app, 0, MouseKind::Up(MouseButton::Left));
        assert!(matches!(app.screens.last(), Some(Screen::Help(_))));
    });
}

#[test]
fn right_keybar_click_sends_alt_on_release() {
    with_panel(|app| {
        mouse(app, 8, MouseKind::Down(MouseButton::Right));
        mouse(app, 15, MouseKind::Up(MouseButton::Right));
        assert!(matches!(app.modal.last(), Some(Modal::List(menu)) if menu.id == "drive.right"));
    });
}

#[test]
fn narrow_bar_paints_only_keys_that_fit() {
    with_panel(|app| {
        let rect = Rect::new(0, 0, 80, 25);
        let mut buf = ratatui::buffer::Buffer::empty(rect);
        draw::render(app, rect, &mut buf);
        let row: String = (0..80)
            .map(|x| buf.cell((x, 24)).unwrap().symbol())
            .collect();
        assert_eq!(row.chars().nth(8), Some('2'));
        assert!(row.contains("10"));
        assert!(!row.contains("11"));
    });
}

#[test]
fn file_tree_and_directory_info_refresh_active_labels() {
    with_panel(|app| {
        let bar = |app: &App| {
            let rect = Rect::new(0, 0, 120, 25);
            let mut buf = ratatui::buffer::Buffer::empty(rect);
            draw::render(app, rect, &mut buf);
            (0..120)
                .map(|x| buf.cell((x, 24)).unwrap().symbol())
                .collect::<String>()
        };
        app.right.view = PanelView::Tree;
        assert!(bar(app).contains("3View"));
        on_input(app, Input::Key(Key::plain(BaseKey::Tab)));
        assert!(bar(app).contains("4Attr"));
        app.right.view = PanelView::Info;
        assert!(bar(app).contains("2UserMn"));
        assert!(bar(app).contains("4EdtDiz"));
    });
}

#[test]
fn custom_labels_apply_only_to_the_matching_area_and_chord() {
    with_panel(|app| {
        let path = app.work_dir().join("far.db");
        let db = crate::configdb::ConfigDb::open_at(&path).unwrap();
        db.set_string("KeyBarLabels.English.Tree", "CtrlAltShiftF1", "All|Keys")
            .unwrap();
        db.set_string("KeyBarLabels.English.Shell", "CtrlAltShiftF1", "Other")
            .unwrap();
        app.config.read_language(&db);
        app.left.view = PanelView::Tree;
        app.group = KeyGroup::from_mods(true, true, true);
        let rect = Rect::new(0, 0, 120, 25);
        let mut buf = ratatui::buffer::Buffer::empty(rect);
        draw::render(app, rect, &mut buf);
        let row: String = (0..120)
            .map(|x| buf.cell((x, 24)).unwrap().symbol())
            .collect();
        assert!(row.starts_with("1AllKeys"), "{row}");
    });
}

#[test]
fn twelve_wide_buttons_cover_the_painted_surface_and_modals_capture_mouse() {
    with_panel(|app| {
        on_input(app, Input::Resize(132, 25));
        let cells = crate::keys::keybar::cells(app.cols);
        assert_eq!(cells.len(), 12);
        assert_eq!(cells.last().unwrap().end, app.cols);
        for pair in cells.windows(2) {
            assert_eq!(pair[0].end, pair[1].start);
        }
        // The default outside click dismisses the list. Its release must not trigger F1.
        app.modal.push(Modal::List(crate::menus::sort_menu(app)));
        mouse(app, 0, MouseKind::Down(MouseButton::Left));
        mouse(app, 0, MouseKind::Up(MouseButton::Left));
        assert!(app.modal.is_empty());
        assert!(app.screens.is_empty());

        app.config.vmenu.l_btn_click = crate::config::VMENU_CLICK_IGNORE;
        app.modal.push(Modal::List(crate::menus::sort_menu(app)));
        mouse(app, 0, MouseKind::Down(MouseButton::Left));
        mouse(app, 0, MouseKind::Up(MouseButton::Left));
        assert!(matches!(app.modal.last(), Some(Modal::List(_))));
        assert!(app.screens.is_empty());
    });
}

#[test]
fn folder_picker_owns_its_visible_keybar_and_hides_it_when_zoomed() {
    with_panel(|app| {
        app.config.tree.turn_off_completely = false;
        app.config.show_keybar = false;
        on_input(app, Input::Resize(120, 30));
        on_input(app, Input::Key(Key { base: BaseKey::F(10), ctrl: false, alt: true, shift: false }));
        assert!(matches!(app.modal.last(), Some(Modal::Folder(_))));
        on_input(app, Input::Key(Key::plain(BaseKey::ModifierReleasedAlt)));
        let area = Rect::new(0, 0, 120, 30);
        let mut buffer = ratatui::buffer::Buffer::empty(area);
        draw::render(app, area, &mut buffer);
        let row: String = (0..120).map(|x| buffer[(x, 29)].symbol()).collect();
        assert!(row.contains("2Rescan"), "{row}");
        let zoom = crate::keys::keybar::cells(120)[4].start;
        mouse(app, zoom, MouseKind::Down(MouseButton::Left));
        mouse(app, zoom, MouseKind::Up(MouseButton::Left));
        assert!(matches!(app.modal.last(), Some(Modal::Folder(picker)) if picker.fullscreen));
        let quit = crate::keys::keybar::cells(120)[9].start;
        mouse(app, quit, MouseKind::Down(MouseButton::Left));
        mouse(app, quit, MouseKind::Up(MouseButton::Left));
        assert!(matches!(app.modal.last(), Some(Modal::Folder(picker)) if picker.fullscreen));
    });
}

#[test]
fn changing_language_reloads_custom_keybar_titles_before_next_draw() {
    with_panel(|app| {
        if std::env::var_os("RC_KEYBAR_LANGUAGE_TEST").is_none() {
            let profile = app.work_dir();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "input::keybar_tests::changing_language_reloads_custom_keybar_titles_before_next_draw"])
                .env("RC_KEYBAR_LANGUAGE_TEST", "1")
                .env("XDG_CONFIG_HOME", &profile)
                .env("XDG_DATA_HOME", &profile)
                .env("XDG_CACHE_HOME", &profile)
                .status().unwrap();
            assert!(status.success());
            return;
        }
        let db = crate::configdb::ConfigDb::open().unwrap();
        db.set_string("KeyBarLabels.English.Shell", "F1", "Old")
            .unwrap();
        db.set_string("KeyBarLabels.German.Shell", "F1", "New")
            .unwrap();
        app.config.read_language(&db);
        crate::actions::run_menu(app, "opt.language");
        let Some(Modal::List(menu)) = app.modal.last_mut() else {
            panic!("language menu");
        };
        menu.cursor = menu
            .items
            .iter()
            .position(|item| item.id == "German")
            .unwrap();
        on_input(app, Input::Key(Key::plain(BaseKey::Enter)));
        assert_eq!(app.config.language.main, "German");
        let area = Rect::new(0, 0, app.cols, app.rows);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        draw::render(app, area, &mut buf);
        let row: String = (0..app.cols)
            .map(|x| buf[(x, app.rows - 1)].symbol())
            .collect();
        assert!(row.starts_with("1New"), "{row}");
    });
}
