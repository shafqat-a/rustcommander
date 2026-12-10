use rustcommander::{
    editor::Editor,
    input::on_input,
    keys::{BaseKey, Input, Key},
    state::Screen,
    App,
};
use std::path::Path;

fn editor(text: &str) -> App {
    let base = std::env::temp_dir();
    let mut app = App::fresh(base.clone(), base);
    let mut ed = Editor::open(
        Path::new("nonexistent-rustcommander-editing-test"),
        4,
        false,
        false,
    )
    .unwrap();
    ed.insert_text(text);
    ed.row = 0;
    ed.col = 0;
    app.screens.push(Screen::Editor(ed));
    app
}
fn ed(app: &App) -> &Editor {
    let Some(Screen::Editor(ed)) = app.screens.last() else {
        panic!("editor closed")
    };
    ed
}
fn key(app: &mut App, base: BaseKey, ctrl: bool, alt: bool, shift: bool) {
    on_input(
        app,
        Input::Key(Key {
            base,
            ctrl,
            alt,
            shift,
        }),
    );
}

#[test]
fn stream_replacement_paste_is_one_undo_and_redo() {
    use BaseKey::*;
    let mut app = editor("αβ\nγδ");
    key(&mut app, Right, false, false, false);
    key(&mut app, Down, false, false, true);
    on_input(&mut app, Input::Paste("中\nZ".into()));
    assert_eq!(ed(&app).lines, ["α中", "Zδ"]);
    key(&mut app, Char('z'), true, false, false);
    assert_eq!(ed(&app).lines, ["αβ", "γδ"]);
    key(&mut app, Char('z'), true, false, true);
    assert_eq!(ed(&app).lines, ["α中", "Zδ"]);
}

#[test]
fn vertical_delete_undo_and_select_all() {
    use BaseKey::*;
    let mut app = editor("abcd\n1234\nwxyz");
    key(&mut app, Right, false, false, false);
    key(&mut app, Right, false, true, true);
    key(&mut app, Down, false, true, true);
    key(&mut app, Down, false, true, true);
    key(&mut app, Delete, false, false, false);
    assert_eq!(ed(&app).lines, ["acd", "134", "wyz"]);
    key(&mut app, Backspace, false, true, false);
    assert_eq!(ed(&app).lines, ["abcd", "1234", "wxyz"]);
    key(&mut app, Char('a'), true, false, false);
    on_input(&mut app, Input::Paste("all".into()));
    assert_eq!(ed(&app).lines, ["all"]);
}

#[test]
fn search_dialog_finds_unicode_columns_and_wraps_in_both_directions() {
    use BaseKey::*;
    let mut app = editor("é世 stone stone");
    key(&mut app, F(7), false, false, false);
    on_input(&mut app, Input::Paste("stone".into()));
    key(&mut app, Enter, false, false, false);
    assert_eq!(ed(&app).col, 3);
    key(&mut app, F(7), false, false, true);
    assert_eq!(ed(&app).col, 9);
    key(&mut app, F(7), false, false, true);
    assert_eq!(ed(&app).col, 3);
    key(&mut app, F(7), false, true, false);
    assert_eq!(ed(&app).col, 9);
}

#[test]
fn mouse_drag_selects_rendered_text_for_replacement() {
    use rustcommander::keys::{Mouse, MouseButton, MouseKind};
    let mut app = editor("abcdef");
    for (x, kind) in [
        (8, MouseKind::Down(MouseButton::Left)),
        (11, MouseKind::Drag(MouseButton::Left)),
        (11, MouseKind::Up(MouseButton::Left)),
    ] {
        on_input(
            &mut app,
            Input::Mouse(Mouse {
                x,
                y: 1,
                kind,
                shift: false,
                ctrl: false,
                alt: false,
            }),
        );
    }
    let area = ratatui::layout::Rect::new(0, 0, 80, 25);
    let mut buf = ratatui::buffer::Buffer::empty(area);
    rustcommander::draw::render(&app, area, &mut buf);
    assert_ne!(buf[(9, 1)].style(), buf[(7, 1)].style());
    on_input(&mut app, Input::Paste("Q".into()));
    assert_eq!(ed(&app).lines, ["aQef"]);
}

#[test]
fn replace_all_from_dialog_is_unicode_aware_and_one_undo() {
    use BaseKey::*;
    let mut app = editor("É é\nété é");
    key(&mut app, F(7), true, false, false);
    on_input(&mut app, Input::Paste("é".into()));
    key(&mut app, Tab, false, false, false);
    on_input(&mut app, Input::Paste("word".into()));
    key(&mut app, Tab, false, false, false);
    key(&mut app, Tab, false, false, false);
    key(&mut app, Char(' '), false, false, false);
    key(&mut app, Tab, false, false, false);
    key(&mut app, Char(' '), false, false, false);
    key(&mut app, Enter, false, false, false);
    assert_eq!(ed(&app).lines, ["word word", "été word"]);
    key(&mut app, Char('z'), true, false, false);
    assert_eq!(ed(&app).lines, ["É é", "été é"]);
}

#[test]
fn saving_marks_undo_revision_and_branching_discards_redo() {
    use BaseKey::*;
    let path = std::env::temp_dir().join(format!("rc-edit-revision-{}", std::process::id()));
    let mut ed = Editor::open(&path, 4, false, false).unwrap();
    ed.insert_text("a");
    ed.save().unwrap();
    ed.insert_text("b");
    ed.on_key(
        Key {
            base: Char('z'),
            ctrl: true,
            alt: false,
            shift: false,
        },
        10,
    );
    assert!(!ed.dirty);
    assert_eq!(ed.lines, ["a"]);
    ed.insert_text("c");
    ed.on_key(
        Key {
            base: Char('z'),
            ctrl: true,
            alt: false,
            shift: true,
        },
        10,
    );
    assert_eq!(ed.lines, ["ac"]);
    assert!(ed.dirty);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn clipboard_pastes_column_shape_and_pads_short_source_rows() {
    // Exercise the terminal-only fallback without accessing a desktop clipboard.
    if std::env::var_os("RC_EDITOR_TEST_CLIPBOARD").is_none() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "clipboard_pastes_column_shape_and_pads_short_source_rows",
            ])
            .env("RC_EDITOR_TEST_CLIPBOARD", "1")
            .env("PATH", "")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    use BaseKey::*;
    let mut app = editor("abc\na\nabcdef");
    key(&mut app, Right, false, false, false);
    key(&mut app, Right, false, true, true);
    key(&mut app, Right, false, true, true);
    key(&mut app, Down, false, true, true);
    key(&mut app, Char('c'), true, false, false);
    key(&mut app, Down, false, false, false);
    key(&mut app, Home, false, false, false);
    key(&mut app, Char('v'), true, false, false);
    assert_eq!(ed(&app).lines, ["abc", "a", "bcabcdef", "  "]);
    key(&mut app, Char('z'), true, false, false);
    assert_eq!(ed(&app).lines, ["abc", "a", "abcdef"]);
}

#[test]
fn consecutive_typing_groups_until_cursor_navigation() {
    use BaseKey::*;
    let mut app = editor("");
    for c in "abc".chars() {
        key(&mut app, Char(c), false, false, false);
    }
    key(&mut app, Left, false, false, false);
    key(&mut app, Char('X'), false, false, false);
    key(&mut app, Char('z'), true, false, false);
    assert_eq!(ed(&app).lines, ["abc"]);
    key(&mut app, Char('z'), true, false, false);
    assert_eq!(ed(&app).lines, [""]);
}

#[test]
fn interactive_replace_skips_first_and_replaces_remaining_without_matching_inserted_text() {
    use BaseKey::*;
    let mut app = editor("cat cat cat");
    key(&mut app, F(7), true, false, false);
    on_input(&mut app, Input::Paste("cat".into()));
    key(&mut app, Tab, false, false, false);
    on_input(&mut app, Input::Paste("catfish".into()));
    key(&mut app, Enter, false, false, false);
    assert_eq!(ed(&app).lines, ["cat cat cat"]);
    key(&mut app, Char('s'), false, false, false);
    key(&mut app, Char('a'), false, false, false);
    assert_eq!(ed(&app).lines, ["cat catfish catfish"]);
    assert!(app.modal.is_empty());
    key(&mut app, Char('z'), true, false, false);
    assert_eq!(ed(&app).lines, ["cat cat cat"]);
}

#[test]
fn regex_dialog_replaces_variable_width_captures_in_one_undo() {
    use BaseKey::*;
    let mut app = editor("街 x1 x234");
    key(&mut app, F(7), true, false, false);
    on_input(&mut app, Input::Paste(r"x(\d+)".into()));
    key(&mut app, Tab, false, false, false);
    on_input(&mut app, Input::Paste("<$1>".into()));
    for letter in ['a', 'x'] {
        key(&mut app, Char(letter), false, true, false);
    }
    key(&mut app, Enter, false, false, false);
    assert_eq!(ed(&app).lines, ["街 <1> <234>"]);
    key(&mut app, Char('z'), true, false, false);
    assert_eq!(ed(&app).lines, ["街 x1 x234"]);
}

#[test]
fn preserve_style_dialog_matches_identifier_variants() {
    use BaseKey::*;
    let mut app = editor("AbcDefGhi ABC_DEF_GHI abc.def.ghi abcDefGhi ABC_DEF.GHI");
    key(&mut app, F(7), true, false, false);
    on_input(&mut app, Input::Paste("abc-def-ghi".into()));
    key(&mut app, Tab, false, false, false);
    on_input(&mut app, Input::Paste("pq.RST.Xyz".into()));
    for letter in ['a', 'p'] {
        key(&mut app, Char(letter), false, true, false);
    }
    key(&mut app, Enter, false, false, false);
    assert_eq!(ed(&app).lines, ["PqRstXyz PQ_RST_XYZ pq.rst.xyz pqRstXyz ABC_DEF.GHI"]);
}

#[test]
fn far_named_captures_and_literal_dollars_in_replacement_dialog() {
    use BaseKey::*;
    let mut app = editor("MiXeD 42");
    key(&mut app, F(7), true, false, false);
    on_input(&mut app, Input::Paste(r"/(?{word}\w+) (\d+)/i".into()));
    key(&mut app, Tab, false, false, false);
    on_input(&mut app, Input::Paste("$2px $+{word} $$ $usd".into()));
    for letter in ['a', 'x'] { key(&mut app, Char(letter), false, true, false); }
    key(&mut app, Enter, false, false, false);
    assert_eq!(ed(&app).lines, ["42px MiXeD $ $usd"]);
}

#[test]
fn preserve_style_uses_neighboring_tokens_when_replacing_one_with_many() {
    use BaseKey::*;
    let mut app = editor("ijk.Zzz AAA-ijk aaa-ijk_ZZZ");
    key(&mut app, F(7), true, false, false);
    on_input(&mut app, Input::Paste("ijk".into()));
    key(&mut app, Tab, false, false, false);
    on_input(&mut app, Input::Paste("MnoPqrStu".into()));
    for letter in ['a', 'p'] { key(&mut app, Char(letter), false, true, false); }
    key(&mut app, Enter, false, false, false);
    assert_eq!(ed(&app).lines, ["mno.Pqr.Stu.Zzz AAA-mno-pqr-stu aaa-mno_PQR_STU_ZZZ"]);
}

#[test]
fn editor_regex_search_repeats_zero_width_matches_in_both_directions() {
    use BaseKey::*;
    let mut app = editor("街a aa");
    key(&mut app, F(7), false, false, false);
    on_input(&mut app, Input::Paste("(?=a)".into()));
    key(&mut app, Char('x'), false, true, false);
    key(&mut app, Enter, false, false, false);
    assert_eq!(ed(&app).col, 1);
    key(&mut app, F(7), false, false, true);
    assert_eq!(ed(&app).col, 3);
    key(&mut app, F(7), false, true, false);
    assert_eq!(ed(&app).col, 1);
}

#[test]
fn editor_invalid_replacement_reference_preserves_document() {
    use BaseKey::*;
    let mut app = editor("ab");
    key(&mut app, F(7), true, false, false);
    on_input(&mut app, Input::Paste("(a)b".into()));
    key(&mut app, Tab, false, false, false);
    on_input(&mut app, Input::Paste("$2".into()));
    for letter in ['a', 'x'] { key(&mut app, Char(letter), false, true, false); }
    key(&mut app, Enter, false, false, false);
    assert_eq!(ed(&app).lines, ["ab"]);
    assert!(format!("{:?}", app.modal.last()).contains("Invalid group number"));
}
