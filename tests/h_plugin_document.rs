#![cfg(target_os = "linux")]
use rustcommander::{
    input,
    keys::{BaseKey, Input, Key},
    platform::native_plugin::NativePlugin,
    state::Screen,
    App,
};
use std::{fs, process::Command, rc::Rc};

fn key(app: &mut App, k: BaseKey) {
    input::on_input(app, Input::Key(Key::plain(k)));
}

#[test]
fn edits_return_to_the_originating_module_and_f6_retains_the_temp_file() {
    let dir = std::env::temp_dir().join(format!("rc-doc-plugin-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let module = dir.join("doc.so");
    assert!(Command::new("cc")
        .args(["-shared", "-fPIC"])
        .arg(format!("-DLOG_PATH=\"{}\"", dir.join("log").display()))
        .arg("tests/fixtures/plugin_document.c")
        .arg("-o")
        .arg(&module)
        .status()
        .unwrap()
        .success());
    let plugin = Rc::new(NativePlugin::load(&module).unwrap());
    let mut app = App::fresh(dir.clone(), dir.clone());
    let h = plugin.open(1, &[1; 16], 0).unwrap();
    unsafe { app.left.files.open_native_panel(plugin, h) }.unwrap();
    key(&mut app, BaseKey::F(3));
    let temp = match app.screens.last() {
        Some(Screen::Viewer(v)) => {
            assert_eq!(v.lines[0], "sample");
            v.path.clone()
        }
        _ => panic!("native F3 did not materialize the selected item"),
    };
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        fs::metadata(temp.parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    key(&mut app, BaseKey::F(6));
    input::on_input(&mut app, Input::Paste("new ".into()));
    key(&mut app, BaseKey::F(2));
    assert!(matches!(app.screens.last(),Some(Screen::Editor(e)) if e.dirty));
    assert!(!app.modal.is_empty(), "upload error shown");
    key(&mut app, BaseKey::Esc);
    key(&mut app, BaseKey::F(2));
    assert!(matches!(app.screens.last(),Some(Screen::Editor(e)) if !e.dirty));
    key(&mut app, BaseKey::F(6));
    assert!(
        matches!(app.screens.last(),Some(Screen::Viewer(v)) if v.path==temp && v.lines[0]=="new sample")
    );
    key(&mut app, BaseKey::F(10));
    assert!(
        !temp.parent().unwrap().exists(),
        "temporary folder removed after both screens close"
    );
    key(&mut app, BaseKey::F(4));
    assert!(matches!(app.screens.last(),Some(Screen::Editor(e)) if e.lines[0]=="new sample"));
    fs::write(dir.join("log.changed"), b"1").unwrap();
    input::on_input(&mut app, Input::Paste("different ".into()));
    key(&mut app, BaseKey::F(2));
    assert!(
        matches!(app.screens.last(),Some(Screen::Editor(e)) if e.dirty),
        "writeback must stay in its original plugin directory"
    );
    key(&mut app, BaseKey::Esc);
    let recovery = dir.join("saved-local");
    let Some(Screen::Editor(ed)) = app.screens.last_mut() else {
        panic!("missing editor")
    };
    ed.save_as(recovery.clone()).unwrap();
    key(&mut app, BaseKey::F(10));
    assert_eq!(fs::read(recovery).unwrap(), b"different new sample");
    fs::write(dir.join("log.sidecar"), b"1").unwrap();
    key(&mut app, BaseKey::F(3));
    assert!(
        app.screens.is_empty(),
        "ambiguous extraction must not open an arbitrary document"
    );
    let log = fs::read_to_string(dir.join("log")).unwrap();
    for event in ['V', 'N', 'P', 'E'] {
        assert!(log.contains(event), "{log}");
    }
    fs::remove_dir_all(dir).unwrap();
}
