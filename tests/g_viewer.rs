use ratatui::{buffer::Buffer, layout::Rect};
use rustcommander::{
    draw, input,
    keys::{BaseKey, Input, Key},
    state::Screen,
    App,
};
use std::{fs, path::PathBuf};
struct Files(PathBuf);
impl Files {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "rc-view-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn app(&self, name: &str) -> App {
        let mut app = App::fresh(self.0.clone(), self.0.clone());
        app.left.files.position_on(name);
        press(&mut app, BaseKey::F(3));
        app
    }
}
impl Drop for Files {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn press(app: &mut App, base: BaseKey) {
    input::on_input(app, Input::Key(Key::plain(base)));
}
fn screen(app: &App) -> String {
    let area = Rect::new(0, 0, 48, 16);
    let mut buf = Buffer::empty(area);
    draw::render(app, area, &mut buf);
    (0..16)
        .map(|y| (0..48).map(|x| buf[(x, y)].symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}
#[test]
fn viewer_wrap_dump_and_failed_file_switch() {
    let files = Files::new();
    fs::write(files.0.join("a"), format!("{}VISIBLE TAIL", "x".repeat(46))).unwrap();
    fs::write(files.0.join("b"), "two").unwrap();
    let mut app = files.app("a");
    press(&mut app, BaseKey::F(2));
    assert!(screen(&app).contains("VISIBLE TAIL"));
    press(&mut app, BaseKey::F(4));
    assert!(screen(&app).contains("00000000"));
    press(&mut app, BaseKey::F(2));
    assert!(screen(&app).contains("Dump  "));
    fs::remove_file(files.0.join("b")).unwrap();
    press(&mut app, BaseKey::Char('+'));
    assert!(matches!(app.screens.last(),Some(Screen::Viewer(v)) if v.title()=="a"));
}

fn modified(app: &mut App, base: BaseKey, alt: bool, shift: bool) {
    input::on_input(
        app,
        Input::Key(Key {
            base,
            alt,
            shift,
            ctrl: false,
        }),
    );
}
fn type_text(app: &mut App, value: &str) {
    input::on_input(app, Input::Paste(value.into()));
}
#[test]
fn scroll_wrapped_rows_and_switch_in_snapshot_order() {
    use BaseKey::*;
    let files = Files::new();
    fs::write(
        files.0.join("a"),
        format!("{}{}{}", "a".repeat(46), "b".repeat(46), "c".repeat(46)),
    )
    .unwrap();
    fs::write(files.0.join("b"), "second file").unwrap();
    let mut app = files.app("a");
    input::on_input(&mut app, Input::Resize(48, 16));
    press(&mut app, F(2));
    press(&mut app, Down);
    assert!(screen(&app).lines().nth(1).unwrap().contains("bbbbbb"));
    press(&mut app, Up);
    assert!(screen(&app).lines().nth(1).unwrap().contains("aaaaaa"));
    press(&mut app, Char('+'));
    assert!(screen(&app).contains("second file"));
    press(&mut app, Char('-'));
    assert!(matches!(app.screens.last(),Some(Screen::Viewer(v)) if v.title()=="a"));
}
#[test]
fn large_file_search_goto_and_repeat_in_both_directions() {
    use BaseKey::*;
    let files = Files::new();
    let mut content = b"one match\n".to_vec();
    content.extend(b"ordinary line\n".repeat(400_000));
    content.extend_from_slice(b"final match\n");
    fs::write(files.0.join("large"), &content).unwrap();
    let mut app = files.app("large");
    assert!(matches!(app.screens.last(),Some(Screen::Viewer(v)) if v.lines.len()<200_000));
    press(&mut app, F(7));
    type_text(&mut app, "match");
    press(&mut app, Enter);
    assert!(screen(&app).contains("one match"));
    modified(&mut app, F(7), false, true);
    assert!(screen(&app).contains("final match"));
    modified(&mut app, F(7), true, false);
    assert!(screen(&app).contains("one match"));
    press(&mut app, F(4));
    modified(&mut app, F(8), true, false);
    type_text(&mut app, "50%");
    press(&mut app, Enter);
    assert!(
        matches!(app.screens.last(),Some(Screen::Viewer(v)) if v.hex_offset==content.len() as u64/2)
    );
}
#[test]
fn detected_binary_dump_and_utf16_text_have_distinct_modes() {
    let files = Files::new();
    fs::write(files.0.join("bin"), [0, 0, 255, 127]).unwrap();
    let mut app = files.app("bin");
    assert!(screen(&app).contains("Dump  "));
    fs::write(files.0.join("text"), [0xff, 0xfe, 65, 0, 10, 0, 66, 0]).unwrap();
    app = files.app("text");
    assert!(
        matches!(app.screens.last(),Some(Screen::Viewer(v)) if v.display_mode()==0 && v.lines==["A","B"])
    );
    modified(&mut app, BaseKey::F(4), false, true);
    press(&mut app, BaseKey::Down);
    press(&mut app, BaseKey::Enter);
    assert!(screen(&app).contains("FF FE 41"));
}

#[test]
fn sparse_file_seeks_past_four_gib_and_reads_the_last_bytes() {
    use std::io::{Seek, SeekFrom, Write};
    let files = Files::new();
    let mut sparse = std::fs::File::create(files.0.join("sparse")).unwrap();
    let offset = (1u64 << 32) + 32;
    sparse.seek(SeekFrom::Start(offset)).unwrap();
    sparse.write_all(b"SEEKABLE").unwrap();
    drop(sparse);
    let mut app = files.app("sparse");
    press(&mut app, BaseKey::F(4));
    modified(&mut app, BaseKey::F(8), true, false);
    type_text(&mut app, "100000020h");
    press(&mut app, BaseKey::Enter);
    assert!(screen(&app).contains("100000020  53 45 45 4B"));
    modified(&mut app, BaseKey::F(8), true, false);
    type_text(&mut app, "+2m");
    press(&mut app, BaseKey::Enter);
    assert!(screen(&app).contains("100000022  45 4B"));
}

#[test]
fn shifts_select_word_wrap_and_code_page_from_viewer() {
    let files = Files::new();
    let mut words = "x".repeat(41).into_bytes();
    words.extend_from_slice(b" word wrap \x80");
    fs::write(files.0.join("words"), words).unwrap();
    let mut app = files.app("words");
    input::on_input(&mut app, Input::Resize(48, 16));
    modified(&mut app, BaseKey::F(2), false, true);
    assert!(screen(&app).lines().nth(2).unwrap().contains("word wrap"));
    modified(&mut app, BaseKey::F(8), false, true);
    for _ in 0..8 {
        press(&mut app, BaseKey::Down);
    }
    press(&mut app, BaseKey::Enter);
    assert!(screen(&app).contains("word wrap €"));
}
#[test]
fn case_insensitive_search_finds_unicode_across_a_read_boundary() {
    let files = Files::new();
    let mut data = b"\n".repeat(65535);
    data.extend_from_slice("ÉCLAIR, éclair".as_bytes());
    fs::write(files.0.join("unicode"), data).unwrap();
    let mut app = files.app("unicode");
    press(&mut app, BaseKey::F(7));
    type_text(&mut app, "éclair");
    press(&mut app, BaseKey::Enter);
    assert!(screen(&app).contains("Match at 65535"));
    modified(&mut app, BaseKey::F(7), false, true);
    assert!(screen(&app).contains("Match at 65544"));
}

#[cfg(unix)]
#[test]
fn external_viewer_and_editor_use_panel_templates_and_alt_inverts_the_preference() {
    let files = Files::new();
    let name = "one '$x.txt";
    fs::write(files.0.join(name), "contents").unwrap();
    let mut app = App::fresh(files.0.clone(), files.0.clone());
    app.left.files.position_on(name);
    app.config.viewer.external_viewer_name = "show !.!".into();
    app.config.editor.external_editor_name = "edit \"!.!\"".into();
    for (number, command) in [(3, "show 'one '\\''$x.txt'"), (4, "edit \"one '\\$x.txt\"")] {
        for external in [false, true] {
            app.config.viewer.use_external_viewer = external;
            app.config.editor.use_external_editor = external;
            modified(&mut app, BaseKey::F(number), !external, false);
            let queued = app.shell.take().expect("external command");
            assert_eq!(queued.line, command);
            assert_eq!(queued.cwd, files.0);
            assert!(app.screens.is_empty());
            modified(&mut app, BaseKey::F(number), external, false);
            assert!(matches!(
                (number, app.screens.last()),
                (3, Some(Screen::Viewer(_))) | (4, Some(Screen::Editor(_)))
            ));
            press(&mut app, BaseKey::F(10));
        }
        input::on_input(
            &mut app,
            Input::Key(Key {
                base: BaseKey::F(number),
                ctrl: true,
                shift: true,
                alt: false,
            }),
        );
        assert!(matches!(
            (number, app.screens.last()),
            (3, Some(Screen::Viewer(_))) | (4, Some(Screen::Editor(_)))
        ));
        assert!(app.shell.is_none());
        press(&mut app, BaseKey::F(10));
    }
    app.config.viewer.external_viewer_name.clear();
    press(&mut app, BaseKey::F(3));
    assert!(matches!(app.screens.last(), Some(Screen::Viewer(_))));
}

#[test]
fn regex_dialog_repeats_at_encoded_byte_positions() {
    use BaseKey::*;
    let files = Files::new();
    fs::write(files.0.join("rows"), "世 xx1\r\nxy222").unwrap();
    let mut app = files.app("rows");
    press(&mut app, F(7));
    type_text(&mut app, r"x[xy]\d+");
    modified(&mut app, Char('x'), true, false);
    press(&mut app, Enter);
    for (key, expected) in [(None, 4), (Some(false), 9), (Some(true), 4)] {
        if let Some(back) = key { modified(&mut app, F(7), back, !back); }
        assert!(matches!(app.screens.last(), Some(Screen::Viewer(v)) if v.status == format!("Match at {expected}")));
    }
}

#[test]
fn regex_utf16_line_crosses_read_boundary_and_skips_bom() {
    use BaseKey::*;
    let files = Files::new();
    let text = "z".repeat(65533) + "🌿12\r\nK3";
    let mut bytes = vec![0xff, 0xfe];
    bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    fs::write(files.0.join("rows"), bytes).unwrap();
    let mut app = files.app("rows");
    press(&mut app, F(7));
    type_text(&mut app, r"[🌿K]\d+");
    modified(&mut app, Char('x'), true, false);
    press(&mut app, Enter);
    for (repeat, expected) in [(false, 131068), (true, 131080)] {
        if repeat { modified(&mut app, F(7), false, true); }
        assert!(matches!(app.screens.last(), Some(Screen::Viewer(v)) if v.status == format!("Match at {expected}")));
    }
}

#[test]
fn panel_file_associations_use_each_action_and_force_internal_bypasses_them() {
    let files = Files::new();
    fs::write(files.0.join("draft.txt"), "text").unwrap();
    let mut app = App::fresh(files.0.clone(), files.0.clone());
    app.left.files.position_on("draft.txt");
    app.config.associations = serde_json::from_str(r#"[{"mask":"*.txt","command":"run !.!","alternate_execute":"open !.!","view":"reader !.!","alternate_view":"altreader !.!","edit":"writer !.!","alternate_edit":"altwriter !.!"}]"#).unwrap();
    for (base, ctrl, alt, tool) in [
        (BaseKey::Enter, false, false, "run"), (BaseKey::PageDown, true, false, "open"),
        (BaseKey::F(3), false, false, "reader"), (BaseKey::F(3), false, true, "altreader"),
        (BaseKey::F(4), false, false, "writer"), (BaseKey::F(4), false, true, "altwriter")
    ] {
        input::on_input(&mut app, Input::Key(Key {base, ctrl, alt, shift:false}));
        assert_eq!(app.shell.take().expect(tool).line, format!("{tool} draft.txt"));
    }
    input::on_input(&mut app, Input::Key(Key {base:BaseKey::F(4), ctrl:true, alt:false, shift:true}));
    assert!(matches!(app.screens.last(),Some(Screen::Editor(_))));
}

#[test]
fn windows_central_european_and_oem_code_pages_round_trip() {
    use rustcommander::viewer::Encoding;
    for (id, bytes) in [(1250, [0xa3, 0xf3, 0x64, 0x9f]), (852, [0x9d, 0xa2, 0x64, 0xab])] {
        let page = Encoding::from_id(id).unwrap();
        assert_eq!(page.decode(&bytes).unwrap(), "Łódź");
        assert_eq!(page.encode("Łódź").unwrap(), bytes);
        assert!(Encoding::choices().iter().any(|(choice,_)| *choice == id));
    }
}
