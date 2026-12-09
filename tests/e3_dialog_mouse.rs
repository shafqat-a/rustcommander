use ratatui::{buffer::Buffer, layout::Rect};
use rustcommander::{
    actions, draw, input,
    keys::{Input, Mouse, MouseButton as Button, MouseKind},
    platform::{env, fs},
    widgets::Modal,
    App,
};
use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let p = env::temp_dir().join(format!(
            "rc-e3-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn app(&self) -> App {
        let mut app = App::fresh(self.0.clone(), self.0.clone());
        app.cols = 100;
        app.rows = 28;
        app.config.use_mouse = true;
        app
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_tree(&self.0).unwrap();
    }
}
fn hit(app: &App, s: &str) -> (u16, u16) {
    let rect = Rect::new(0, 0, app.cols, app.rows);
    let mut buf = Buffer::empty(rect);
    draw::render(app, rect, &mut buf);
    for y in 0..app.rows {
        let line = (0..app.cols)
            .map(|x| buf[(x, y)].symbol())
            .collect::<String>();
        if let Some(byte) = line.find(s) {
            return (line[..byte].chars().count() as u16, y);
        }
    }
    panic!("missing {s}");
}
fn event(app: &mut App, kind: MouseKind, at: (u16, u16)) {
    input::on_input(
        app,
        Input::Mouse(Mouse {
            x: at.0,
            y: at.1,
            kind,
            ctrl: false,
            alt: false,
            shift: false,
        }),
    );
}
fn checks(app: &App) -> Vec<bool> {
    let Some(Modal::Dialog(d)) = app.modal.last() else {
        panic!("expected built dialog")
    };
    d.checks()
}
#[test]
fn click_checkbox_label_toggles_once_and_disabled_label_is_ignored() {
    let f = Fixture::new();
    let mut app = f.app();
    actions::run_menu(&mut app, "opt.complete");
    let show = hit(&app, "Show a list");
    event(&mut app, MouseKind::Down(Button::Left), show);
    assert!(!checks(&app)[0]);
    event(&mut app, MouseKind::Up(Button::Left), show);
    assert!(!checks(&app)[0]);
    let modal = hit(&app, "Modal mode");
    event(&mut app, MouseKind::Down(Button::Left), modal);
    assert!(!checks(&app)[1]);
    let append = hit(&app, "Append the first matched item");
    event(
        &mut app,
        MouseKind::Down(Button::Left),
        (append.0 + 30, append.1),
    );
    assert!(!checks(&app)[2]);
    event(&mut app, MouseKind::Down(Button::Left), append);
    assert!(checks(&app)[2]);
}
#[test]
fn button_needs_matching_press_and_release_and_cancel_keeps_settings() {
    let f = Fixture::new();
    let mut app = f.app();
    actions::run_menu(&mut app, "opt.dialog");
    let check = hit(&app, "History in dialog edit controls");
    event(&mut app, MouseKind::Down(Button::Left), check);
    assert!(!checks(&app)[0]);
    let cancel = hit(&app, "Cancel");
    let ok = hit(&app, "OK");
    event(&mut app, MouseKind::Down(Button::Left), cancel);
    assert!(app.modal.last().is_some());
    event(&mut app, MouseKind::Up(Button::Left), ok);
    assert!(app.modal.last().is_some());
    event(&mut app, MouseKind::Down(Button::Left), cancel);
    event(&mut app, MouseKind::Up(Button::Left), cancel);
    assert!(app.modal.is_empty());
    assert!(app.config.dialog.edit_history);
}

#[test]
fn outside_buttons_follow_the_active_mask_without_reaching_the_panel() {
    use rustcommander::dialog::{ButtonRole, DialogBuilder};
    use Button::*;
    let f = Fixture::new();
    let mut app = f.app();
    let original = app.active;
    for (mask, button, closed) in [
        (0, Left, false),
        (0, Right, false),
        (1, Left, true),
        (1, Right, false),
        (2, Left, false),
        (2, Right, true),
        (0xffff, Middle, false),
    ] {
        let mut b = DialogBuilder::new("test", "Click options", 38);
        b.checkbox("One", false);
        let ok = b.button("Apply", ButtonRole::Accept);
        b.set_default(ok);
        app.modal.push(Modal::Dialog(b.build()));
        app.config.dialog.mouse_button = mask;
        event(&mut app, MouseKind::Down(button), (90, 0));
        assert_eq!(
            app.modal.is_empty(),
            closed,
            "mask {mask} button {button:?}"
        );
        assert_eq!(app.active, original);
        app.modal.clear();
    }
}

#[test]
fn last_cell_of_wide_label_activates_only_the_rendered_control() {
    use rustcommander::dialog::DialogBuilder;
    let f = Fixture::new();
    let mut app = f.app();
    app.cols = 42;
    let mut b = DialogBuilder::new("wide", "Wide cells", 24);
    b.checkbox("&界界", false);
    b.ok_cancel();
    app.modal.push(Modal::Dialog(b.build()));
    let first = hit(&app, "[ ] ");
    let last = (first.0 + 7, first.1);
    event(&mut app, MouseKind::Down(Button::Left), last);
    assert!(checks(&app)[0]);
    event(
        &mut app,
        MouseKind::Down(Button::Left),
        (last.0 + 1, last.1),
    );
    assert!(checks(&app)[0]);
}

#[test]
fn mkdir_mouse_positions_edit_and_selects_a_link_type() {
    use rustcommander::keys::{BaseKey, Key};
    let f = Fixture::new();
    let mut app = f.app();
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::F(7))));
    input::on_input(&mut app, Input::Paste("ac".into()));
    let name = hit(&app, "Create the folder:");
    let at = (name.0 + 1, name.1 + 1);
    event(&mut app, MouseKind::Down(Button::Left), at);
    event(&mut app, MouseKind::Up(Button::Left), at);
    input::on_input(&mut app, Input::Paste("b".into()));
    hit(&app, "abc");
    let choice = hit(&app, "none");
    event(&mut app, MouseKind::Down(Button::Left), choice);
    event(&mut app, MouseKind::Up(Button::Left), choice);
    let link = hit(&app, "symbolic link");
    event(&mut app, MouseKind::Down(Button::Left), link);
    event(&mut app, MouseKind::Up(Button::Left), link);
    let target = hit(&app, "Target:");
    let at = (target.0 + 12, target.1);
    event(&mut app, MouseKind::Down(Button::Left), at);
    event(&mut app, MouseKind::Up(Button::Left), at);
    input::on_input(&mut app, Input::Paste("target".into()));
    let ok = hit(&app, "{ OK }");
    event(&mut app, MouseKind::Down(Button::Left), ok);
    event(&mut app, MouseKind::Up(Button::Left), ok);
    assert_eq!(
        std::fs::read_link(f.0.join("abc")).unwrap(),
        PathBuf::from("target")
    );
}

#[test]
fn scrolled_wide_edit_drag_replaces_displayed_cells() {
    use rustcommander::{
        dialog::{Control, DialogBuilder},
        keys::{BaseKey, Key},
    };
    let f = Fixture::new();
    let mut app = f.app();
    let mut b = DialogBuilder::new("edit", "Editing", 18);
    b.edit("Field", "0123456789界bcd");
    b.ok_cancel();
    app.modal.push(Modal::Dialog(b.build()));
    let field = hit(&app, "Field");
    let left = field.0 + 6;
    // Width 8 reserves a caret cell at the end, leaving '89界bcd' visible.
    let from = (left + 3, field.1);
    let to = (left + 5, field.1);
    event(&mut app, MouseKind::Down(Button::Left), from);
    event(&mut app, MouseKind::Drag(Button::Left), to);
    event(&mut app, MouseKind::Up(Button::Left), to);
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Char('X'))));
    let Some(Modal::Dialog(d)) = app.modal.last() else {
        panic!()
    };
    let Control::Edit(edit) = &d.items().next().unwrap().1.control else {
        panic!()
    };
    assert_eq!(edit.text, "0123456789Xcd");
}

#[test]
fn popup_rejects_mismatched_release_and_outside_click_leaves_draft_open() {
    use rustcommander::{
        dialog::Control,
        keys::{BaseKey, Key},
    };
    let f = Fixture::new();
    let mut app = f.app();
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::F(7))));
    let none = hit(&app, "none");
    event(&mut app, MouseKind::Down(Button::Left), none);
    event(&mut app, MouseKind::Up(Button::Left), none);
    let junction = hit(&app, "directory junction");
    let symlink = hit(&app, "symbolic link");
    event(&mut app, MouseKind::Down(Button::Left), junction);
    event(&mut app, MouseKind::Up(Button::Left), symlink);
    event(&mut app, MouseKind::Down(Button::Left), (0, 0));
    event(&mut app, MouseKind::Up(Button::Left), (0, 0));
    let target = hit(&app, "Target:");
    event(&mut app, MouseKind::Down(Button::Left), target);
    let Some(Modal::Dialog(d)) = app.modal.last() else {
        panic!()
    };
    let (choice, _) = d
        .items()
        .find(|(_, item)| matches!(&item.control,Control::Combo(c) if c.selected==0))
        .unwrap();
    assert_eq!(d.focus(), Some(choice));
}

#[test]
#[cfg(target_os = "linux")]
fn mixed_read_only_checkbox_draws_and_cycles_all_states_by_mouse() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    for (name, mode) in [("a", 0o640), ("b", 0o440)] {
        let p = f.0.join(name);
        std::fs::write(&p, b"").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
    }
    let mut app = f.app();
    app.left.files.select_mask("a,b", true, false);
    actions::run_menu(&mut app, "attr");
    for label in ["[?] Read only", "[ ] Read only", "[x] Read only"] {
        let pos = hit(&app, label);
        event(&mut app, MouseKind::Down(Button::Left), pos);
        event(&mut app, MouseKind::Up(Button::Left), pos);
    }
    hit(&app, "[?] Read only");
}

#[test]
fn file_descriptions_radio_buttons_select_one_mode_and_cancel_its_draft() {
    use rustcommander::keys::{BaseKey, Key};
    let f = Fixture::new();
    let mut app = f.app();
    actions::run_menu(&mut app, "opt.desc");
    hit(&app, "(•) Update if displayed");
    let always = hit(&app, "( ) Always update");
    event(&mut app, MouseKind::Down(Button::Left), always);
    event(&mut app, MouseKind::Up(Button::Left), always);
    hit(&app, "( ) Update if displayed");
    hit(&app, "(•) Always update");
    for key in [BaseKey::Up, BaseKey::Char(' '), BaseKey::Tab] {
        input::on_input(&mut app, Input::Key(Key::plain(key)));
    }
    hit(&app, "(•) Update if displayed");
    input::on_input(&mut app, Input::Key(Key::char('a')));
    hit(&app, "(•) Always update");
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Esc)));
    assert!(app.modal.is_empty());
    assert_eq!(app.config.diz.update_mode, 1);
}
