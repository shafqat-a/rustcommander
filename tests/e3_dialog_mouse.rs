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

#[test]
fn dialog_list_box_pages_inside_its_viewport_and_accepts_the_clicked_row() {
    use rustcommander::dialog::DialogBuilder;
    use rustcommander::keys::{BaseKey, Key};
    use rustcommander::widgets::{Done, WidgetOut};
    let f = Fixture::new();
    let mut app = f.app();
    let mut b = DialogBuilder::new("choices", "Select a name", 40);
    b.label("Names");
    let names = ["alpha", "beta", "gamma", "delta", "epsilon", "zeta"].map(String::from);
    b.list_box(names.to_vec(), 0, 3, false);
    b.ok_cancel();
    app.modal.push(Modal::Dialog(b.build()));
    hit(&app, "beta");
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::PageDown)));
    hit(&app, "delta");
    let row = hit(&app, "gamma");
    event(&mut app, MouseKind::Down(Button::Left), row);
    event(&mut app, MouseKind::Up(Button::Left), row);
    let outcome = app
        .modal
        .last_mut()
        .unwrap()
        .on_key(Key::plain(BaseKey::Enter));
    let WidgetOut::Done(Done::Dialog(result)) = outcome else {
        panic!("the list must accept the selected row");
    };
    assert_eq!(result.list_selections, [Some(2)]);
}

#[test]
fn clipped_list_pages_by_visible_rows_and_keeps_input_inside_the_dialog() {
    use rustcommander::dialog::DialogBuilder;
    use rustcommander::keys::{BaseKey, Key};
    use rustcommander::widgets::{Done, WidgetOut};
    let f = Fixture::new();
    let mut app = f.app();
    app.rows = 6;
    let mut b = DialogBuilder::new("pick", "Pick", 30);
    b.list_box(
        (0..15).map(|i| format!("entry-{i:02}")).collect(),
        0,
        9,
        true,
    );
    b.list_box(Vec::new(), 0, 2, true);
    b.ok_cancel();
    app.modal.push(Modal::Dialog(b.build()));
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::PageDown)));
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Enter)));
    let row = hit(&app, "entry-03");
    event(&mut app, MouseKind::ScrollDown, row);
    hit(&app, "entry-04");
    for key in [BaseKey::Tab, BaseKey::Down, BaseKey::Enter, BaseKey::Tab] {
        input::on_input(&mut app, Input::Key(Key::plain(key)));
    }
    let out = app
        .modal
        .last_mut()
        .unwrap()
        .on_key(Key::plain(BaseKey::Enter));
    assert!(
        matches!(out, WidgetOut::Done(Done::Dialog(r)) if r.list_selections == [Some(4), None])
    );
}

#[test]
fn list_skips_hidden_disabled_and_separator_rows_but_returns_original_indices() {
    use rustcommander::dialog::DialogBuilder;
    use rustcommander::keys::{BaseKey, Key};
    use rustcommander::widgets::{Done, VItem, WidgetOut};
    let f = Fixture::new();
    let mut app = f.app();
    let mut hidden = VItem::item("b", "hidden", "");
    hidden.hidden = true;
    let entries = vec![
        VItem::item("a", "First", ""),
        hidden,
        VItem::item("c", "Unavailable", "").disable(true),
        VItem::sep(),
        VItem::item("e", "Last", ""),
    ];
    let mut b = DialogBuilder::new("list", "Choices", 32);
    b.list_box_items(entries, 1, 4, false);
    b.ok_cancel();
    app.modal.push(Modal::Dialog(b.build()));
    let pos = hit(&app, "Last");
    let disabled = hit(&app, "Unavailable");
    event(&mut app, MouseKind::Down(Button::Left), disabled);
    event(&mut app, MouseKind::Up(Button::Left), disabled);
    event(&mut app, MouseKind::Down(Button::Left), (pos.0, pos.1 - 1));
    event(&mut app, MouseKind::Up(Button::Left), (pos.0, pos.1 - 1));
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Down)));
    let out = app
        .modal
        .last_mut()
        .unwrap()
        .on_key(Key::plain(BaseKey::Enter));
    assert!(matches!(out, WidgetOut::Done(Done::Dialog(r)) if r.list_selections == [Some(0)]));
}

#[test]
fn list_scrollbar_arrows_stop_at_ends_and_drag_uses_visible_row_positions() {
    use rustcommander::dialog::DialogBuilder;
    use rustcommander::keys::{BaseKey, Key};
    use rustcommander::widgets::{Done, WidgetOut};
    let f = Fixture::new();
    let mut app = f.app();
    let mut b = DialogBuilder::new("list", "Choose", 32);
    b.list_box(
        (0..19).map(|i| format!("entry-{i:02}")).collect(),
        0,
        6,
        false,
    );
    b.ok_cancel();
    app.modal.push(Modal::Dialog(b.build()));
    let top = hit(&app, "▲");
    let bottom = hit(&app, "▼");
    let selection = |app: &mut App| {
        let out = app
            .modal
            .last_mut()
            .unwrap()
            .on_key(Key::plain(BaseKey::Enter));
        let WidgetOut::Done(Done::Dialog(r)) = out else {
            panic!("expected selected row");
        };
        r.list_selections[0]
    };
    event(&mut app, MouseKind::Down(Button::Left), top);
    event(&mut app, MouseKind::Up(Button::Left), top);
    assert_eq!(selection(&mut app), Some(0));
    event(&mut app, MouseKind::Down(Button::Left), bottom);
    event(&mut app, MouseKind::Up(Button::Left), bottom);
    assert_eq!(selection(&mut app), Some(1));
    event(&mut app, MouseKind::Down(Button::Left), (top.0, top.1 + 1));
    event(
        &mut app,
        MouseKind::Drag(Button::Left),
        (top.0 + 2, bottom.1 + 2),
    );
    event(
        &mut app,
        MouseKind::Up(Button::Left),
        (top.0 + 2, bottom.1 + 2),
    );
    assert_eq!(selection(&mut app), Some(18));
    event(&mut app, MouseKind::Down(Button::Left), bottom);
    event(&mut app, MouseKind::Up(Button::Left), bottom);
    assert_eq!(selection(&mut app), Some(18));
}

#[test]
fn list_scrollbar_hold_repeats_after_the_delay_and_release_outside_stops_it() {
    use rustcommander::dialog::{Control, DialogBuilder};
    use std::time::{Duration, Instant};

    let f = Fixture::new();
    let mut app = f.app();
    let area = Rect::new(0, 0, app.cols, app.rows);
    let mut b = DialogBuilder::new("list", "Choose", 32);
    b.list_box((0..10).map(|i| i.to_string()).collect(), 0, 4, true);
    app.modal.push(Modal::Dialog(b.build()));
    let bottom = hit(&app, "▼");
    let before_press = Instant::now();
    event(&mut app, MouseKind::Down(Button::Left), bottom);
    let after_repeat = Instant::now() + Duration::from_secs(1);
    let Some(Modal::Dialog(d)) = app.modal.last_mut() else {
        panic!("missing dialog");
    };
    let selection = |d: &rustcommander::dialog::Dialog| {
        d.items().find_map(|(_, item)| match &item.control {
            Control::ListBox(list) => list.selection(),
            _ => None,
        })
    };
    assert!(d.poll_list_scrollbar(area, before_press));
    assert_eq!(selection(d), Some(1));
    assert!(d.poll_list_scrollbar(area, after_repeat));
    assert_eq!(selection(d), Some(2));
    event(&mut app, MouseKind::Up(Button::Left), (0, 0));
    let Some(Modal::Dialog(d)) = app.modal.last_mut() else {
        panic!("missing dialog");
    };
    assert!(!d.poll_list_scrollbar(area, after_repeat + Duration::from_secs(1)));
    assert_eq!(selection(d), Some(2));
}

#[test]
fn entirely_unselectable_list_has_no_selection_and_enters_through_the_default_button() {
    use rustcommander::dialog::DialogBuilder;
    use rustcommander::keys::{BaseKey, Key};
    use rustcommander::widgets::{Done, VItem, WidgetOut};
    let mut b = DialogBuilder::new("list", "Choose", 32);
    let mut hidden = VItem::item("", "Invisible", "");
    hidden.hidden = true;
    b.list_box_items(
        vec![
            hidden,
            VItem::sep(),
            VItem::item("", "Unavailable", "").disable(true),
        ],
        0,
        3,
        false,
    );
    b.ok_cancel();
    let mut dialog = b.build();
    for key in [BaseKey::Up, BaseKey::End, BaseKey::Home, BaseKey::Enter] {
        assert!(matches!(dialog.on_key(Key::plain(key)), WidgetOut::Stay));
    }
    dialog.on_key(Key::plain(BaseKey::Tab));
    let out = dialog.on_key(Key::plain(BaseKey::Enter));
    assert!(matches!(out, WidgetOut::Done(Done::Dialog(r)) if r.list_selections == [None]));
}

#[test]
fn association_invalid_mask_vetoes_keyboard_and_mouse_accept_then_allows_correction() {
    use rustcommander::keys::{BaseKey, Key};
    use rustcommander::widgets::Done;
    let f = Fixture::new();
    let mut app = f.app();
    let before = app.config.associations.len();
    actions::on_done(
        &mut app,
        Done::Pick {
            menu: "assoc".into(),
            item: "add".into(),
        },
    );
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Backspace)));
    for mouse in [false, true] {
        if mouse {
            let add = hit(&app, "Add");
            event(&mut app, MouseKind::Down(Button::Left), add);
            event(&mut app, MouseKind::Up(Button::Left), add);
        } else {
            input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Enter)));
        }
        assert!(
            matches!(app.modal.last(), Some(Modal::Ask(_))),
            "invalid mask must keep the draft and explain the error"
        );
        input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Enter)));
        assert_eq!(app.config.associations.len(), before);
    }
    let field = hit(&app, "Mask");
    event(&mut app, MouseKind::Down(Button::Left), field);
    input::on_input(&mut app, Input::Paste("*.rs".into()));
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Enter)));
    assert!(app.modal.is_empty());
    assert_eq!(app.config.associations.len(), before + 1);
    let new = app.config.associations.last().unwrap();
    assert_eq!(
        (&new.mask, &new.command),
        (&"*.rs".to_string(), &"echo !.!".to_string())
    );
}

#[test]
fn columns_align_controls_and_place_named_separator_after_taller_side() {
    use rustcommander::dialog::DialogBuilder;
    let f = Fixture::new();
    let mut app = f.app();
    let mut b = DialogBuilder::new("columns", "Layout", 50);
    b.columns(
        |left| {
            left.checkbox("First left", false);
            left.label("Second left");
        },
        |right| {
            right.checkbox("First right", false);
        },
    );
    b.separator_text("Settings");
    b.ok_cancel();
    app.modal.push(Modal::Dialog(b.build()));
    let left = hit(&app, "First left");
    let right = hit(&app, "First right");
    assert_eq!(left.1, right.1);
    assert!(right.0 > left.0 + 10);
    assert_eq!(hit(&app, "─ Settings ─").1, left.1 + 2);
    event(&mut app, MouseKind::Down(Button::Left), right);
    hit(&app, "[x] First right");
    hit(&app, "[ ] First left");
}

#[test]
fn viewer_and_editor_options_put_native_control_pairs_on_the_same_row() {
    let f = Fixture::new();
    for (command, left, right) in [
        (
            "opt.viewer",
            "MViewConfigPersistentSelection",
            "MViewConfigArrows",
        ),
        (
            "opt.editor",
            "MEditConfigPersistentBlocks",
            "MEditCursorBeyondEnd",
        ),
    ] {
        let mut app = f.app();
        actions::run_menu(&mut app, command);
        let label = |key| rustcommander::interf::strip_hotkey(&rustcommander::lang::msg(key));
        let a = hit(&app, &label(left));
        let b = hit(&app, &label(right));
        assert_eq!(a.1, b.1, "{command}");
        assert!(a.0 < b.0);
    }
}

#[test]
fn highlight_preview_edits_selected_file_color_and_cancel_preserves_rule() {
    use rustcommander::keys::{BaseKey, Key};
    use rustcommander::widgets::{Done, HighlightCmd};
    let f = Fixture::new();
    let mut app = f.app();
    actions::run_menu(&mut app, "opt.highlight");
    actions::on_done(
        &mut app,
        Done::Highlight {
            cmd: HighlightCmd::Insert,
        },
    );
    let sample = hit(&app, "filename.ext");
    let selected = (sample.0 + 5, sample.1 + 1);
    for accept in [false, true] {
        event(&mut app, MouseKind::Down(Button::Left), selected);
        hit(&app, "Selected file");
        input::on_input(&mut app, Input::Paste("#123456".into()));
        let key = if accept { BaseKey::Enter } else { BaseKey::Esc };
        input::on_input(&mut app, Input::Key(Key::plain(key)));
        let rect = Rect::new(0, 0, app.cols, app.rows);
        let mut buf = Buffer::empty(rect);
        draw::render(&app, rect, &mut buf);
        assert_eq!(
            buf[selected].fg == ratatui::style::Color::Rgb(0x12, 0x34, 0x56),
            accept
        );
    }
    let before = app.config.highlights.len();
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Esc)));
    assert_eq!(app.config.highlights.len(), before);
}

#[test]
fn confirmation_uses_rendered_button_bounds_and_requires_a_matching_release() {
    let f = Fixture::new();
    let mut app = f.app();
    app.config.confirm_quit = true;
    actions::quit_ask(&mut app);
    let yes = hit(&app, "[ Yes ]");
    let no = hit(&app, "[ No ]");
    event(&mut app, MouseKind::Down(Button::Left), yes);
    event(&mut app, MouseKind::Up(Button::Left), no);
    assert!(matches!(app.modal.last(), Some(Modal::Ask(_))));
    event(&mut app, MouseKind::Down(Button::Left), no);
    event(&mut app, MouseKind::Up(Button::Left), no);
    assert!(app.modal.is_empty());
    assert!(!app.quit);
}

#[cfg(target_os = "linux")]
#[test]
fn highlight_preview_saves_selected_mark_in_an_isolated_profile() {
    use rustcommander::keys::{BaseKey, Key};
    use rustcommander::widgets::{Done, HighlightCmd};
    let f = Fixture::new();
    if std::env::var_os("RC_HIGHLIGHT_PREVIEW_TEST").is_none() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "highlight_preview_saves_selected_mark_in_an_isolated_profile",
            ])
            .env("RC_HIGHLIGHT_PREVIEW_TEST", "1")
            .env("XDG_CONFIG_HOME", &f.0)
            .env("XDG_DATA_HOME", &f.0)
            .env("XDG_CACHE_HOME", &f.0)
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let mut app = f.app();
    actions::run_menu(&mut app, "opt.highlight");
    actions::on_done(
        &mut app,
        Done::Highlight {
            cmd: HighlightCmd::Insert,
        },
    );
    let key = |app: &mut App, base| input::on_input(app, Input::Key(Key::plain(base)));
    key(&mut app, BaseKey::Tab);
    input::on_input(&mut app, Input::Paste("!".into()));
    let marker = hit(&app, "!filename.ext");
    event(
        &mut app,
        MouseKind::Down(Button::Left),
        (marker.0, marker.1 + 1),
    );
    hit(&app, "Selected mark");
    input::on_input(&mut app, Input::Paste("14".into()));
    key(&mut app, BaseKey::Enter);
    key(&mut app, BaseKey::Enter);
    assert!(matches!(app.modal.last(), Some(Modal::List(_))));
    let db = rustcommander::configdb::ConfigDb::open().unwrap();
    let root = db.child_key(0, "Highlight", false).unwrap().unwrap();
    let group = db.child_key(root, "Group0", false).unwrap().unwrap();
    let blob = db.get_blob(group, "MarkCharSelectedColor").unwrap();
    assert_eq!(
        u32::from_le_bytes(blob[8..12].try_into().unwrap()),
        0xff00000e
    );
    assert_eq!(app.config.highlights[0].mark, "!");
}

#[test]
fn wheel_moves_the_open_combo_preview_then_enter_applies_it() {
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
    let popup = hit(&app, "directory junction");
    event(&mut app, MouseKind::ScrollDown, popup);
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Enter)));
    let Some(Modal::Dialog(d)) = app.modal.last() else {
        panic!("dialog closed")
    };
    assert!(d
        .items()
        .any(|(_, item)| matches!(&item.control, Control::Combo(c) if c.selected==1)));
}

#[test]
fn keyboard_colors_menu_reaches_selected_cursor_mark_and_invalid_color_keeps_draft() {
    use rustcommander::{
        keys::{BaseKey, Key},
        widgets::{Done, HighlightCmd},
    };
    let f = Fixture::new();
    let mut app = f.app();
    actions::run_menu(&mut app, "opt.highlight");
    actions::on_done(
        &mut app,
        Done::Highlight {
            cmd: HighlightCmd::Insert,
        },
    );
    let key = |app: &mut App, base| input::on_input(app, Input::Key(Key::plain(base)));
    key(&mut app, BaseKey::BackTab);
    key(&mut app, BaseKey::Enter);
    key(&mut app, BaseKey::End);
    key(&mut app, BaseKey::Enter);
    hit(&app, "Selected cursor mark");
    input::on_input(&mut app, Input::Paste("999".into()));
    key(&mut app, BaseKey::Enter);
    assert!(matches!(app.modal.last(), Some(Modal::Ask(_))));
    key(&mut app, BaseKey::Enter);
    hit(&app, "999");
    key(&mut app, BaseKey::Esc);
    hit(&app, "filename.ext");
}

fn movement_key(app: &mut App, base: rustcommander::keys::BaseKey, ctrl: bool) {
    input::on_input(
        app,
        Input::Key(rustcommander::keys::Key {
            base,
            ctrl,
            alt: false,
            shift: false,
        }),
    );
}

#[test]
fn typed_dialog_keyboard_move_keeps_draft_and_accepts_or_restores_position() {
    use rustcommander::keys::BaseKey::*;
    let f = Fixture::new();
    let mut app = f.app();
    actions::run_menu(&mut app, "opt.dialog");
    let label = "History in dialog edit controls";
    let origin = hit(&app, label);
    movement_key(&mut app, F(5), true);
    movement_key(&mut app, Right, true);
    movement_key(&mut app, Down, true);
    movement_key(&mut app, Char(' '), false);
    assert_eq!(hit(&app, label), (origin.0 + 10, origin.1 + 5));
    assert!(checks(&app)[0]);
    movement_key(&mut app, Esc, false);
    assert_eq!(hit(&app, label), origin);
    movement_key(&mut app, F(5), true);
    movement_key(&mut app, Left, false);
    movement_key(&mut app, Up, false);
    movement_key(&mut app, Enter, false);
    let moved = (origin.0 - 1, origin.1 - 1);
    assert_eq!(hit(&app, label), moved);
    event(&mut app, MouseKind::Down(Button::Left), moved);
    assert!(!checks(&app)[0]);
}

#[test]
fn typed_dialog_drag_moves_hit_targets_and_right_button_aborts_next_drag() {
    let f = Fixture::new();
    let mut app = f.app();
    actions::run_menu(&mut app, "opt.dialog");
    let label = "History in dialog edit controls";
    let origin = hit(&app, label);
    let grip = hit(&app, "┌");
    let moved = (grip.0 + 6, grip.1 + 3);
    event(&mut app, MouseKind::Down(Button::Left), grip);
    event(&mut app, MouseKind::Drag(Button::Left), moved);
    event(&mut app, MouseKind::Up(Button::Left), moved);
    assert_eq!(hit(&app, label), (origin.0 + 6, origin.1 + 3));
    event(&mut app, MouseKind::Down(Button::Left), moved);
    event(&mut app, MouseKind::Drag(Button::Left), grip);
    event(&mut app, MouseKind::Down(Button::Right), grip);
    assert_eq!(hit(&app, label), (origin.0 + 6, origin.1 + 3));
    let target = hit(&app, "Cancel");
    event(&mut app, MouseKind::Down(Button::Left), target);
    event(&mut app, MouseKind::Up(Button::Left), target);
    assert!(app.modal.is_empty());
}

#[test]
fn typed_dialog_partial_offscreen_position_stays_recoverable_after_resize() {
    use rustcommander::keys::BaseKey::*;
    let f = Fixture::new();
    let mut app = f.app();
    actions::run_menu(&mut app, "opt.dialog");
    movement_key(&mut app, F(5), true);
    for _ in 0..14 {
        movement_key(&mut app, Right, true);
    }
    assert_eq!(hit(&app, "\\").0, 99);
    input::on_input(&mut app, Input::Resize(60, 20));
    assert_eq!(hit(&app, "\\").0, 59);
    movement_key(&mut app, Home, false);
    movement_key(&mut app, PageUp, false);
    assert_eq!(hit(&app, "\\"), (0, 0));
    movement_key(&mut app, F(5), true);
    assert_eq!(hit(&app, "┌"), (0, 0));
    let target = hit(&app, "History in dialog edit controls");
    event(&mut app, MouseKind::Down(Button::Left), target);
    assert!(!checks(&app)[0]);
}

#[test]
fn typed_dialog_can_move_past_left_and_top_edges_then_restore_its_saved_frame() {
    use rustcommander::keys::BaseKey::*;
    let f = Fixture::new();
    let mut app = f.app();
    actions::run_menu(&mut app, "opt.dialog");
    let origin = hit(&app, "┌");
    movement_key(&mut app, F(5), true);
    for _ in 0..20 {
        movement_key(&mut app, Left, true);
        movement_key(&mut app, Up, true);
    }
    assert_eq!(hit(&app, "\\"), (0, 0));
    movement_key(&mut app, End, false);
    movement_key(&mut app, PageDown, false);
    let area = Rect::new(0, 0, app.cols, app.rows);
    let mut buffer = Buffer::empty(area);
    draw::render(&app, area, &mut buffer);
    assert_eq!(buffer[(app.cols - 1, app.rows - 1)].symbol(), "\\");
    movement_key(&mut app, Esc, false);
    assert_eq!(hit(&app, "┌"), origin);
}

#[test]
fn typing_and_pasting_in_move_mode_leave_the_focused_dialog_edit_untouched() {
    use rustcommander::keys::BaseKey::*;
    let f = Fixture::new();
    let mut app = f.app();
    actions::run_menu(&mut app, "mkdir");
    input::on_input(&mut app, Input::Paste("draft".into()));
    movement_key(&mut app, F(5), true);
    movement_key(&mut app, Char('x'), false);
    input::on_input(&mut app, Input::Paste("ignored".into()));
    movement_key(&mut app, Enter, false);
    let Some(Modal::Dialog(dialog)) = app.modal.last() else {
        panic!("mkdir dialog");
    };
    let Some((_, item)) = dialog
        .items()
        .find(|(_, item)| matches!(item.control, rustcommander::dialog::Control::Edit(_)))
    else {
        panic!("mkdir name");
    };
    let rustcommander::dialog::Control::Edit(edit) = &item.control else {
        unreachable!();
    };
    assert_eq!(edit.text, "draft");
}
