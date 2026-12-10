#![cfg(target_os = "linux")]
use rustcommander::{
    input,
    keys::{BaseKey, Input, Key},
    App,
};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

fn press(a: &mut App, base: BaseKey, ctrl: bool, alt: bool, shift: bool) {
    input::on_input(
        a,
        Input::Key(Key {
            base,
            ctrl,
            alt,
            shift,
        }),
    );
}
#[test]
fn fast_find_paste_repeat_and_folder_slot_use_the_active_panel() {
    let dir = std::env::temp_dir().join(format!("rc-fastfind-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for file in ["Æble", "Æbler", "beta"] {
        fs::write(dir.join(file), "").unwrap();
    }
    let mut a = App::fresh(dir.clone(), dir.clone());
    press(&mut a, BaseKey::Char('æ'), false, true, false);
    input::on_input(&mut a, Input::Paste("bl".into()));
    assert_eq!(a.fast, "æbl");
    assert_eq!(a.cmdline.text, "");
    let first = a.left.files.current().unwrap().info.name.clone();
    press(&mut a, BaseKey::Enter, true, false, false);
    assert_ne!(a.left.files.current().unwrap().info.name, first);
    press(&mut a, BaseKey::Enter, true, false, true);
    assert_eq!(a.left.files.current().unwrap().info.name, first);
    press(&mut a, BaseKey::Char('z'), false, false, false);
    assert_eq!(a.fast, "æbl");
    press(&mut a, BaseKey::Esc, false, false, false);
    press(&mut a, BaseKey::Char('3'), true, false, true);
    assert_eq!(
        a.config.shortcuts.get(3).and_then(Option::as_deref),
        Some(dir.as_path())
    );
    a.enter_dir(std::env::temp_dir());
    input::on_input(&mut a, Input::RightCtrlDigit(3));
    assert_eq!(a.work_dir(), dir);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn grabber_copies_visible_screen_through_the_clipboard_provider() {
    if let Some(path) = std::env::var_os("RC_GRAB_RESULT") {
        let root = Path::new(&path).parent().unwrap();
        fs::write(root.join("visible-example"), "").unwrap();
        let mut a = App::fresh(root.into(), root.into());
        press(&mut a, BaseKey::Insert, false, true, false);
        input::on_input(&mut a, Input::Resize(95, 24));
        input::on_input(&mut a, Input::Paste("resize ended capture".into()));
        assert_eq!(a.cmdline.text, "resize ended capture");
        press(&mut a, BaseKey::Insert, false, true, false);
        press(&mut a, BaseKey::Char('a'), true, false, false);
        press(&mut a, BaseKey::Enter, false, false, false);
        assert!(fs::read_to_string(path)
            .expect("grabber wrote to clipboard")
            .contains("visible-example"));
        return;
    }
    let dir = std::env::temp_dir().join(format!("rc-grab-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("wl-copy");
    fs::write(&file, "#!/bin/sh\n/bin/cat > \"$RC_GRAB_RESULT\"\n").unwrap();
    fs::set_permissions(file, fs::Permissions::from_mode(0o700)).unwrap();
    let out = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "grabber_copies_visible_screen_through_the_clipboard_provider",
            "--nocapture",
        ])
        .env("PATH", &dir)
        .env("RC_GRAB_RESULT", dir.join("out"))
        .output()
        .unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn hotplug_delete_requires_the_selected_device_confirmation() {
    use rustcommander::widgets::{Modal, VItem, VMenu};
    let dir = std::env::temp_dir();
    let mut app = App::fresh(dir.clone(), dir);
    app.modal.push(Modal::List(VMenu::new(
        "hotplug",
        "Hotplug",
        vec![VItem::item("test-device", "Test drive", "")],
    )));
    press(&mut app, BaseKey::Delete, false, false, false);
    assert!(
        matches!(app.modal.last(),Some(Modal::Ask(m)) if m.title.contains("Remove") && m.lines.join("").contains("Test drive"))
    );
    press(&mut app, BaseKey::Esc, false, false, false);
    assert!(matches!(app.modal.last(),Some(Modal::List(m)) if m.id=="hotplug"));
}
