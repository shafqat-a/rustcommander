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
