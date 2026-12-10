use rustcommander::{
    actions,
    editor::Editor,
    input,
    keys::{BaseKey, Input, Key},
    state::Screen,
    App,
};
use std::{fs, path::PathBuf};
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let p = std::env::temp_dir().join(format!(
            "rc-editor-io-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn nul_and_large_sources_open_save_losslessly() {
    let tmp = Temp::new();
    let path = tmp.0.join("large");
    let mut bytes = vec![b'x'; 16 * 1024 * 1024 + 1];
    bytes[4] = 0;
    fs::write(&path, &bytes).unwrap();
    let mut ed = Editor::open(&path, 4, false, false).unwrap();
    ed.insert_text("!");
    ed.save().unwrap();
    let saved = fs::read(path).unwrap();
    assert_eq!(&saved[1..], bytes);
    assert_eq!(saved[0], b'!');
}
#[test]
fn mixed_eols_and_signature_survive_text_edits_and_new_lines() {
    let tmp = Temp::new();
    let path = tmp.0.join("mixed");
    fs::write(&path, b"\xef\xbb\xbfA\r\nB\rC\nD").unwrap();
    let mut ed = Editor::open(&path, 4, false, false).unwrap();
    assert_eq!(ed.lines, ["A", "B", "C", "D"]);
    ed.row = 1;
    ed.col = 1;
    ed.insert_text("!");
    ed.save().unwrap();
    assert_eq!(fs::read(path).unwrap(), b"\xef\xbb\xbfA\r\nB!\rC\nD");
}
#[test]
fn editor_f4_detects_utf16_and_f2_preserves_byte_order() {
    let tmp = Temp::new();
    let path = tmp.0.join("unicode");
    fs::write(&path, [0xfe, 0xff, 0x96, 0xea, 0, 0x0a]).unwrap();
    let mut app = App::fresh(tmp.0.clone(), tmp.0.clone());
    app.left.files.position_on("unicode");
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::F(4))));
    let Some(Screen::Editor(e)) = app.screens.last() else {
        panic!("no editor")
    };
    assert_eq!(e.lines, ["雪", ""]);
    input::on_input(&mut app, Input::Paste("A".into()));
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::F(2))));
    assert_eq!(
        fs::read(path).unwrap(),
        [0xfe, 0xff, 0, 65, 0x96, 0xea, 0, 0x0a]
    );
}
fn press(app: &mut App, base: BaseKey, shift: bool) {
    input::on_input(
        app,
        Input::Key(Key {
            base,
            ctrl: false,
            shift,
            alt: false,
        }),
    );
}

#[test]
fn save_as_changes_code_page_signature_and_newlines_through_dialog() {
    let tmp = Temp::new();
    let original = tmp.0.join("draft");
    fs::write(&original, b"a\rb\nc").unwrap();
    let mut app = App::fresh(tmp.0.clone(), tmp.0.clone());
    actions::edit_path(&mut app, &original);
    press(&mut app, BaseKey::F(2), true);
    input::on_input(
        &mut app,
        Input::Key(Key {
            base: BaseKey::Char('a'),
            ctrl: true,
            shift: false,
            alt: false,
        }),
    );
    input::on_input(&mut app, Input::Paste("converted".into()));
    press(&mut app, BaseKey::Tab, false);
    press(&mut app, BaseKey::F(4), false);
    press(&mut app, BaseKey::Down, false);
    press(&mut app, BaseKey::Enter, false);
    press(&mut app, BaseKey::Tab, false);
    press(&mut app, BaseKey::Char(' '), false);
    press(&mut app, BaseKey::Tab, false);
    press(&mut app, BaseKey::Right, false);
    press(&mut app, BaseKey::Char(' '), false);
    press(&mut app, BaseKey::Enter, false);
    assert_eq!(
        fs::read(tmp.0.join("converted")).unwrap(),
        b"\xff\xfea\0\r\0\n\0b\0\r\0\n\0c\0"
    );
    assert_eq!(fs::read(original).unwrap(), b"a\rb\nc");
}

#[test]
fn switching_single_byte_encoding_reinterprets_unsaved_text_in_memory() {
    use rustcommander::encoding::Encoding;
    let tmp = Temp::new();
    let path = tmp.0.join("draft");
    fs::write(&path, [0xc0]).unwrap();
    let mut app = App::fresh(tmp.0.clone(), tmp.0.clone());
    app.config.editor.default_code_page = 1251;
    app.config.editor.auto_detect_code_page = false;
    actions::edit_path(&mut app, &path);
    input::on_input(&mut app, Input::Paste("x".into()));
    press(&mut app, BaseKey::F(8), true);
    press(&mut app, BaseKey::Down, false);
    press(&mut app, BaseKey::Enter, false);
    assert!(app.modal.is_empty());
    let Some(Screen::Editor(ed)) = app.screens.last() else {
        panic!()
    };
    assert_eq!(ed.encoding, Encoding::Windows1252);
    assert_eq!(ed.lines, ["xÀ"]);
    assert!(ed.dirty);
    press(&mut app, BaseKey::F(2), false);
    assert_eq!(fs::read(path).unwrap(), [b'x', 0xc0]);
}

#[test]
fn incompatible_save_does_not_modify_destination_or_backup() {
    let tmp = Temp::new();
    let src = tmp.0.join("src");
    let dst = tmp.0.join("dst");
    fs::write(&src, "雪").unwrap();
    fs::write(&dst, b"old").unwrap();
    let mut ed = Editor::open(&src, 4, true, false).unwrap();
    ed.insert_text("!");
    assert!(ed
        .save_formatted(
            dst.clone(),
            rustcommander::encoding::Encoding::Oem437,
            false,
            None
        )
        .is_err());
    assert_eq!(ed.path, src);
    assert!(ed.dirty);
    assert_eq!(fs::read(dst).unwrap(), b"old");
    assert!(!tmp.0.join("dst.bak").exists());
}

#[test]
fn every_supported_code_page_round_trips_defined_bytes() {
    use rustcommander::encoding::Encoding;
    for page in Encoding::ALL {
        assert_eq!(Encoding::from_id(page.id()), Some(page));
        if page.signature().is_empty() {
            for byte in 0u8..=255 {
                let Ok(text) = page.decode(&[byte]) else {
                    assert!(matches!(
                        (page, byte),
                        (Encoding::Windows1251, 0x98)
                            | (Encoding::Windows1250, 0x81 | 0x83 | 0x88 | 0x90 | 0x98)
                            | (Encoding::Windows1252, 0x81 | 0x8d | 0x8f | 0x90 | 0x9d)
                    ));
                    continue;
                };
                assert_eq!(page.encode(&text).unwrap(), [byte], "{page:?} {byte}");
            }
        } else {
            let text = "A雪𐐷";
            let mut bytes = page.signature().to_vec();
            bytes.extend(page.encode(text).unwrap());
            let (detected, skip) = Encoding::detect(&bytes, Encoding::Latin1);
            assert_eq!(detected, page);
            assert_eq!(page.decode(&bytes[skip..]).unwrap(), text);
        }
    }
}

#[test]
fn f2_prompts_before_overwriting_an_external_change() {
    let tmp = Temp::new();
    let path = tmp.0.join("draft");
    fs::write(&path, "original").unwrap();
    let mut app = App::fresh(tmp.0.clone(), tmp.0.clone());
    actions::edit_path(&mut app, &path);
    input::on_input(&mut app, Input::Paste("edit ".into()));
    fs::write(&path, "external data").unwrap();
    press(&mut app, BaseKey::F(2), false);
    assert!(matches!(
        app.modal.last(),
        Some(rustcommander::widgets::Modal::Ask(_))
    ));
    press(&mut app, BaseKey::Esc, false);
    assert_eq!(fs::read(&path).unwrap(), b"external data");
    press(&mut app, BaseKey::F(2), false);
    press(&mut app, BaseKey::Enter, false);
    assert_eq!(fs::read(path).unwrap(), b"edit original");
}

#[cfg(unix)]
#[test]
fn saving_a_symlink_to_a_multiply_linked_target_preserves_both_links() {
    use std::os::unix::fs::{symlink, MetadataExt};
    let tmp = Temp::new();
    let real = tmp.0.join("real");
    let hard = tmp.0.join("hard");
    let link = tmp.0.join("link");
    fs::write(&real, b"a").unwrap();
    fs::hard_link(&real, &hard).unwrap();
    symlink(&real, &link).unwrap();
    let inode = fs::metadata(&real).unwrap().ino();
    let mut ed = Editor::open(&link, 4, true, false).unwrap();
    ed.insert_text("!");
    ed.save().unwrap();
    assert_eq!(fs::metadata(&hard).unwrap().ino(), inode);
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read(hard).unwrap(), b"!a");
    assert_eq!(fs::read(tmp.0.join("link.bak")).unwrap(), b"a");
}

#[test]
fn utf16_reload_cancels_without_losing_changes_and_accepts_disk_data() {
    use rustcommander::encoding::Encoding;
    let tmp = Temp::new();
    let path = tmp.0.join("raw");
    fs::write(&path, [b'A', 0]).unwrap();
    let mut app = App::fresh(tmp.0.clone(), tmp.0.clone());
    actions::edit_path(&mut app, &path);
    input::on_input(&mut app, Input::Paste("draft".into()));
    for answer in [BaseKey::Esc, BaseKey::Enter] {
        press(&mut app, BaseKey::F(8), true);
        press(&mut app, BaseKey::Down, false);
        press(&mut app, BaseKey::Enter, false);
        assert!(matches!(
            app.modal.last(),
            Some(rustcommander::widgets::Modal::Ask(_))
        ));
        press(&mut app, answer, false);
        let Some(Screen::Editor(ed)) = app.screens.last() else {
            panic!()
        };
        if answer == BaseKey::Esc {
            assert!(ed.dirty);
            assert_eq!(ed.lines, ["draftA\0"]);
        } else {
            assert!(!ed.dirty);
            assert_eq!(ed.lines, ["A"]);
            assert_eq!(ed.encoding, Encoding::Utf16Le);
        }
    }
}

#[test]
fn new_named_file_uses_external_editor_in_its_target_directory() {
    let tmp = Temp::new();
    fs::create_dir(tmp.0.join("nested")).unwrap();
    let mut app = App::fresh(tmp.0.clone(), tmp.0.clone());
    app.config.editor.use_external_editor = true;
    app.config.editor.external_editor_name = "edit !.!".into();
    press(&mut app, BaseKey::F(4), true);
    input::on_input(&mut app, Input::Paste("\"nested/new $name\"".into()));
    press(&mut app, BaseKey::Enter, false);
    let cmd = app.shell.take().expect("external editor");
    assert_eq!(cmd.cwd, tmp.0.join("nested"));
    assert_eq!(cmd.line, "edit 'new $name'");
    assert!(!tmp.0.join("nested/new $name").exists());
}

#[test]
fn unnamed_editor_uses_save_as_and_closes_after_success() {
    let tmp = Temp::new();
    let mut app = App::fresh(tmp.0.clone(), tmp.0.clone());
    app.config.editor.use_external_editor = true;
    app.config.editor.external_editor_name = "edit !.!".into();
    press(&mut app, BaseKey::F(4), true);
    press(&mut app, BaseKey::Enter, false);
    assert!(matches!(app.screens.last(), Some(Screen::Editor(_))));
    input::on_input(&mut app, Input::Paste("new contents".into()));
    press(&mut app, BaseKey::F(10), false);
    press(&mut app, BaseKey::Enter, false);
    input::on_input(&mut app, Input::Paste("draft".into()));
    press(&mut app, BaseKey::Enter, false);
    assert_eq!(fs::read(tmp.0.join("draft")).unwrap(), b"new contents");
    assert!(app.screens.is_empty());
}

#[test]
fn new_file_missing_parent_waits_for_confirmation() {
    let tmp = Temp::new();
    let mut app = App::fresh(tmp.0.clone(), tmp.0.clone());
    app.config.editor.use_external_editor = true;
    app.config.editor.external_editor_name = "edit !.!".into();
    for accept in [false,true] {
        press(&mut app, BaseKey::F(4), true);
        input::on_input(&mut app, Input::Paste("missing/draft".into()));
        press(&mut app, BaseKey::Enter, false);
        assert!(app.shell.is_none());
        assert!(!tmp.0.join("missing").exists());
        press(&mut app, if accept { BaseKey::Enter } else { BaseKey::Esc }, false);
    }
    assert_eq!(app.shell.take().unwrap().cwd, tmp.0.join("missing"));
    assert!(!tmp.0.join("missing/draft").exists());
}
