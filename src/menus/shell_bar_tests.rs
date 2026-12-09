use crate::{
    draw,
    input::on_input,
    keys::{BaseKey, Input, Key, Mouse, MouseButton, MouseKind},
    state::App,
    widgets::Modal,
};
use ratatui::{buffer::Buffer, layout::Rect};

fn fixture(test: impl FnOnce(&mut App)) {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = crate::platform::env::temp_dir().join(format!("rc-d5-menu-{n}"));
    crate::platform::fs::create_dir(&dir).unwrap();
    test(&mut App::fresh(dir.clone(), dir.clone()));
    crate::platform::fs::remove_tree(&dir).unwrap();
}
fn key(app: &mut App, base: BaseKey) {
    on_input(app, Input::Key(Key::plain(base)));
}
fn render(app: &App) -> String {
    let area = Rect::new(0, 0, app.cols, app.rows);
    let mut b = Buffer::empty(area);
    draw::render(app, area, &mut b);
    (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| b.cell((x, y)).unwrap().symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}
fn click(app: &mut App, x: u16, y: u16, kind: MouseKind) {
    on_input(
        app,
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

#[test]
fn menubar_option_reserves_one_row_and_header_opens_on_demand() {
    fixture(|app| {
        app.config.interface.show_menu_bar = true;
        let top = render(app);
        assert!(
            top.lines()
                .next()
                .unwrap()
                .starts_with("    Left    Files    Commands    Options    Right")
        );
        assert_eq!(
            draw::layout(app, Rect::new(0, 0, 80, 25)).left.unwrap().y,
            1
        );
        key(app, BaseKey::F(9));
        assert!(!render(app).contains("Brief"));
        key(app, BaseKey::Down);
        assert!(render(app).contains("Brief"));
        key(app, BaseKey::Esc);
        assert!(matches!(app.modal.last(), Some(Modal::Menu(_))));
        assert!(!render(app).contains("Brief"));
        key(app, BaseKey::Esc);
        assert!(app.modal.is_empty());
    });
}

#[test]
fn last_menu_reopens_the_committed_row_without_running_it() {
    fixture(|app| {
        key(app, BaseKey::F(9));
        key(app, BaseKey::Down);
        key(app, BaseKey::Char('b'));
        assert_eq!(app.left.files.mode, 1);
        app.left.files.set_view_mode(3);
        crate::actions::run_menu(app, "right.toggle");
        on_input(
            app,
            Input::Key(Key {
                base: BaseKey::F(10),
                ctrl: false,
                alt: false,
                shift: true,
            }),
        );
        assert_eq!(app.left.files.mode, 3);
        assert!(!app.right.visible);
        assert!(matches!(app.modal.last(), Some(Modal::Menu(_))));
        assert!(render(app).contains("Brief"));
        key(app, BaseKey::Enter);
        assert_eq!(app.left.files.mode, 1);
    });
}

#[test]
fn top_row_opens_clicked_menu_and_submenu_release_requires_same_item() {
    fixture(|app| {
        click(app, 0, 0, MouseKind::Down(MouseButton::Left));
        assert!(!app.left.visible && !app.right.visible);
        click(app, 0, 0, MouseKind::Down(MouseButton::Left));
        click(app, 5, 0, MouseKind::Down(MouseButton::Left));
        assert!(render(app).contains("Brief"));
        click(app, 7, 2, MouseKind::Down(MouseButton::Left));
        assert_eq!(app.left.files.mode, 3);
        click(app, 7, 3, MouseKind::Up(MouseButton::Left));
        assert_eq!(app.left.files.mode, 3);
        click(app, 7, 2, MouseKind::Down(MouseButton::Left));
        click(app, 7, 2, MouseKind::Up(MouseButton::Left));
        assert_eq!(app.left.files.mode, 1);
        assert!(app.modal.is_empty());
    });
}

#[test]
fn panel_corner_wins_over_main_menu_and_targets_the_clicked_panel() {
    fixture(|app| {
        app.config.panel.column_titles = false;
        let right = draw::layout(app, Rect::new(0, 0, 80, 25)).right.unwrap();
        click(app, right.x + 1, 0, MouseKind::Down(MouseButton::Left));
        assert!(matches!(app.modal.last(),Some(Modal::List(m)) if m.id=="drive.right"));
        key(app, BaseKey::Esc);
        click(app, right.x + 1, 0, MouseKind::Down(MouseButton::Right));
        assert!(matches!(app.modal.last(),Some(Modal::List(m)) if m.title=="Sort by"));
        key(app, BaseKey::Char('x'));
        assert_eq!(app.right.files.opt.sort, crate::config::SortBy::Ext);
        assert_eq!(app.active, crate::state::SideId::Left);
    });
}

#[test]
fn releasing_inside_a_scrolled_menu_keeps_the_pressed_item() {
    fixture(|app| {
        app.rows = 12;
        key(app, BaseKey::F(9));
        key(app, BaseKey::Char('o'));
        key(app, BaseKey::End);
        let before = render(app);
        assert!(before.contains("Save setup"));
        click(app, 39, 4, MouseKind::Down(MouseButton::Left));
        click(app, 39, 4, MouseKind::Up(MouseButton::Left));
        assert!(
            !matches!(app.modal.last(), Some(Modal::Menu(_))),
            "{}",
            render(app)
        );
    });
}

#[test]
fn dragging_across_menu_titles_opens_the_new_submenu() {
    fixture(|app| {
        click(app, 5, 0, MouseKind::Down(MouseButton::Left));
        assert!(render(app).contains("Brief"));
        click(app, 14, 0, MouseKind::Drag(MouseButton::Left));
        assert!(render(app).contains("Rename or move"));
        assert!(!render(app).contains("Brief"));
    });
}

#[test]
fn ctrl_page_keys_jump_to_the_ends_of_the_focused_menu() {
    use BaseKey::*;
    fn selected(app: &App) -> (bool, &str) {
        let Some(Modal::Menu(menu)) = app.modal.last() else {
            panic!("expected the main menu");
        };
        let tab = &menu.tabs[menu.current];
        (menu.submenu_open, &tab.items[tab.cursor].id)
    }
    let ctrl = |app: &mut App, base| {
        on_input(
            app,
            Input::Key(Key {
                ctrl: true,
                ..Key::plain(base)
            }),
        );
    };
    fixture(|app| {
        app.rows = 12;
        key(app, F(9));
        key(app, Right);
        ctrl(app, PageDown);
        assert_eq!(selected(app), (false, "right.mode.1"));
        ctrl(app, PageUp);
        assert_eq!(selected(app), (false, "left.mode.1"));

        key(app, Down);
        ctrl(app, PageDown);
        assert_eq!(selected(app), (true, "left.drive"));
        assert!(render(app).contains("Change drive"));
        ctrl(app, PageUp);
        assert_eq!(selected(app), (true, "left.mode.1"));
        assert!(render(app).contains("Brief"));
    });
}

#[test]
fn submenu_pages_count_visible_rows_skip_separators_and_follow_resizes() {
    use BaseKey::*;
    fn selected(app: &App) -> &str {
        let Some(Modal::Menu(menu)) = app.modal.last() else {
            panic!("expected the main menu");
        };
        let tab = &menu.tabs[menu.current];
        &tab.items[tab.cursor].id
    }
    fixture(|app| {
        app.rows = 11; // Header and two box borders leave eight commands.
        key(app, F(9));
        key(app, Char('f'));
        key(app, PageDown);
        assert_eq!(selected(app), "wipe"); // Page lands on the first separator.
        key(app, PageDown);
        assert_eq!(selected(app), "describe");
        assert!(render(app).contains("Describe"));
        key(app, PageDown);
        key(app, PageDown);
        assert_eq!(selected(app), "restore");

        on_input(app, Input::Resize(80, 7)); // Four commands per page.
        key(app, PageUp);
        assert_eq!(selected(app), "select"); // Row 16 is a separator.
        key(app, PageUp);
        assert_eq!(selected(app), "attr");
        assert!(render(app).contains("File attributes"));
        for _ in 0..5 {
            key(app, PageUp);
        }
        assert_eq!(selected(app), "view");
    });
}

#[test]
fn ordinary_menu_pages_use_visible_rows_and_activate_the_selected_sort_mode() {
    use BaseKey::*;
    fixture(|app| {
        app.rows = 9; // Five rows after margins and frame.
        let mut menu = crate::menus::sort_menu(app);
        menu.items[1].hidden = true;
        menu.items[6].disabled = true;
        app.modal.push(Modal::List(menu));
        key(app, PageDown);
        let Some(Modal::List(menu)) = app.modal.last() else {
            panic!("sort menu");
        };
        assert_eq!(menu.items[menu.cursor].id, "unsorted");
        key(app, PageDown);
        assert!(render(app).contains("Owner"));
        key(app, PageDown); // Row 15 is a visible separator.
        let Some(Modal::List(menu)) = app.modal.last() else {
            panic!("sort menu");
        };
        assert_eq!(menu.items[menu.cursor].id, "streamssize");
        key(app, PageUp);
        assert!(render(app).contains("Description"));
        key(app, Enter);
        assert_eq!(app.left.files.opt.sort, crate::config::SortBy::Description);
    });
}

#[test]
fn ordinary_menu_endpoints_stay_visible_after_resize_and_return_the_history_selection() {
    use BaseKey::*;
    fixture(|app| {
        app.rows = 12;
        let history: Vec<_> = (0..20).map(|n| format!("history-{n:02}")).collect();
        let mut menu = crate::menus::history_menu("history.cmd", "Command history", &history);
        menu.items[0].hidden = true;
        menu.items[1].disabled = true;
        menu.items[18].disabled = true;
        menu.items[19].hidden = true;
        app.modal.push(Modal::List(menu));
        let ctrl = |app: &mut App, base| {
            on_input(
                app,
                Input::Key(Key {
                    ctrl: true,
                    ..Key::plain(base)
                }),
            )
        };
        ctrl(app, PageDown);
        assert!(render(app).contains("history-17"));
        on_input(app, Input::Resize(80, 7));
        assert!(render(app).contains("history-17"));
        key(app, PageUp);
        assert!(render(app).contains("history-14"));
        ctrl(app, PageUp);
        assert!(render(app).contains("history-02"));
        ctrl(app, Enter);
        assert_eq!(app.cmdline.text, "history-02");
    });
}

#[test]
fn ordinary_menu_visible_count_and_hit_rows_follow_mask_filtering() {
    use crate::widgets::{Done, VItem, VMenu, WidgetOut};
    let mut menu = VMenu::new(
        "opt.masks",
        "Masks",
        vec![
            VItem::item("first", "First", ""),
            VItem::sep(),
            VItem::item("hidden", "Hidden", ""),
            VItem::item("disabled", "Disabled", "").disable(true),
            VItem::item("last", "Last", ""),
        ],
    );
    assert_eq!(menu.visible_count(), 5);
    menu.apply_filter(&[false, false, true, false, false]);
    assert_eq!(menu.visible_count(), 4);
    menu.on_key_with_rows(Key::plain(BaseKey::End), 3);
    assert!(matches!(menu.click(0), WidgetOut::Stay)); // Separator.
    assert!(matches!(menu.click(1), WidgetOut::Stay)); // Disabled command.
    assert!(matches!(menu.click(2), WidgetOut::Done(Done::Pick { item, .. }) if item == "last"));
    menu.apply_filter(&[true; 5]);
    assert_eq!(menu.visible_count(), 0);
    assert!(matches!(menu.click(0), WidgetOut::Stay));
}

fn menu_label_cell(app: &App, label: &str) -> (u16, u16) {
    render(app)
        .lines()
        .enumerate()
        .find_map(|(y, line)| {
            let byte = line.find(label)?;
            Some((line[..byte].chars().count() as u16, y as u16))
        })
        .unwrap_or_else(|| panic!("missing menu label {label}"))
}

#[test]
fn list_mouse_tracks_visible_sort_commands_and_applies_the_dragged_row_on_release() {
    use MouseButton::*;
    use MouseKind::*;
    fixture(|app| {
        app.rows = 10;
        let mut menu = crate::menus::sort_menu(app);
        menu.items[1].hidden = true;
        menu.items[3].disabled = true;
        app.modal.push(Modal::List(menu));
        let (x, y) = menu_label_cell(app, "Write time");
        click(app, x, y, Down(Left));
        click(app, x, y, Up(Left));
        assert!(matches!(app.modal.last(), Some(Modal::List(m)) if m.cursor == 0));
        let (x, y) = menu_label_cell(app, "Extension");
        click(app, x, y, Up(Right));
        assert!(matches!(app.modal.last(), Some(Modal::List(_))));
        click(app, x, y, Moved);
        assert!(matches!(app.modal.last(), Some(Modal::List(m)) if m.items[m.cursor].id == "ext"));
        key(app, BaseKey::PageDown);
        let (x, y) = menu_label_cell(app, "Access time");
        click(app, x, y, Down(Right));
        assert!(
            matches!(app.modal.last(), Some(Modal::List(m)) if m.items[m.cursor].id == "access")
        );
        let (x, y) = menu_label_cell(app, "Change time");
        click(app, x, y, Drag(Right));
        click(app, x, y, Up(Right));
        assert!(app.modal.is_empty());
        assert_eq!(app.left.files.opt.sort, crate::config::SortBy::Change);

        let menu = crate::menus::sort_menu(app);
        app.modal.push(Modal::List(menu));
        let (x, y) = menu_label_cell(app, "Extension");
        click(app, x, y, Down(Left));
        click(app, x, y, Up(Left));
        assert!(app.modal.is_empty());
        assert_eq!(app.left.files.opt.sort, crate::config::SortBy::Ext);
    });
}

#[test]
fn list_outside_clicks_obey_settings_and_apply_the_selected_folder_history_entry() {
    use MouseButton::*;
    use MouseKind::*;
    fixture(|app| {
        let root = crate::state::fs_dir(&app.left.files).unwrap();
        let next = root.join("selected-history-folder");
        crate::platform::fs::create_dir(&next).unwrap();
        app.config.history_folder = vec![root, next.clone()];
        app.config.vmenu.l_btn_click = crate::config::VMENU_CLICK_IGNORE;
        crate::actions::run_menu(app, "foldhs");
        click(app, 0, 0, Down(Left));
        assert!(matches!(app.modal.last(), Some(Modal::List(_))));
        app.config.vmenu.l_btn_click = 99;
        click(app, 0, 0, Down(Left));
        assert!(matches!(app.modal.last(), Some(Modal::List(_))));
        click(app, 0, 0, Down(Right));
        assert!(app.modal.is_empty());

        crate::actions::run_menu(app, "foldhs");
        key(app, BaseKey::End);
        click(app, 0, 0, Down(Middle));
        assert!(app.modal.is_empty());
        assert_eq!(crate::state::fs_dir(&app.left.files), Some(next));
    });
}

#[test]
fn header_navigation_ignores_modified_arrows_and_tabs_and_wraps_plain_keys() {
    fixture(|app| {
        key(app, BaseKey::F(9));
        let current = |app: &App| match app.modal.last() {
            Some(Modal::Menu(menu)) => menu.current,
            _ => panic!("shell menu"),
        };
        for (base, ctrl, alt, shift) in [
            (BaseKey::Right, true, false, false),
            (BaseKey::Left, false, false, true),
            (BaseKey::Tab, false, true, false),
            (BaseKey::End, true, false, true),
        ] {
            on_input(app, Input::Key(Key {base, ctrl, alt, shift}));
            assert_eq!(current(app), 0);
        }
        key(app, BaseKey::Left);
        assert_eq!(current(app), 4);
        key(app, BaseKey::Right);
        assert_eq!(current(app), 0);
        key(app, BaseKey::Right);
        key(app, BaseKey::Tab);
        assert_eq!(current(app), 4);
        key(app, BaseKey::Esc);
        key(app, BaseKey::Tab);
        key(app, BaseKey::F(9));
        key(app, BaseKey::Left);
        key(app, BaseKey::Tab);
        assert_eq!(current(app), 0);
    });
}

#[test]
fn shell_menu_help_and_video_mode_return_to_the_same_menu_and_command() {
    fixture(|app| {
        key(app, BaseKey::F(9));
        key(app, BaseKey::F(1));
        assert!(
            matches!(app.modal.last(), Some(Modal::Help(help)) if help.current().title() == "Menus")
        );
        key(app, BaseKey::Esc);
        for (index, topic) in [
            "Left and right menus",
            "Files menu",
            "Commands menu",
            "Options menu",
            "Left and right menus",
        ]
        .into_iter()
        .enumerate()
        {
            key(app, BaseKey::Down);
            key(app, BaseKey::F(1));
            assert!(
                matches!(app.modal.last(), Some(Modal::Help(help)) if help.current().title() == topic)
            );
            key(app, BaseKey::Esc);
            on_input(
                app,
                Input::Key(Key {
                    base: BaseKey::F(9),
                    alt: true,
                    ctrl: false,
                    shift: false,
                }),
            );
            assert!(render(app).contains("Video mode"));
            assert!(matches!(app.modal.last(), Some(Modal::Ask(_))));
            key(app, BaseKey::Esc);
            assert!(
                matches!(app.modal.last(), Some(Modal::Menu(menu)) if menu.current == index && menu.submenu_open)
            );
            key(app, BaseKey::Esc);
            key(app, BaseKey::Right);
        }
    });
}
