#![cfg(target_os = "linux")]
use rustcommander::{
    input,
    keys::{BaseKey, Input, Key},
    platform::native_plugin::NativePlugin,
    App,
};
use std::{fs, path::PathBuf, process::Command, rc::Rc};
fn fixture(mode: &str) -> (PathBuf, Rc<NativePlugin>) {
    let dir = std::env::temp_dir().join(format!(
        "rustcommander-native-panel-{}-{}",
        std::process::id(),
        mode
    ));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("panel.so");
    assert!(Command::new("cc")
        .args(["-shared", "-fPIC"])
        .arg(format!("-D{mode}"))
        .arg(format!("-DLOG_PATH=\"{}\"", dir.join("calls").display()))
        .args(["tests/fixtures/native_panel.c", "-o"])
        .arg(&path)
        .status()
        .unwrap()
        .success());
    (dir, Rc::new(NativePlugin::load(&path).unwrap()))
}
#[test]
fn panel_copies_native_items_intercepts_keys_and_releases_one_handle() {
    let (dir, module) = fixture("REGULAR");
    let handle = module.open(1, &[1; 16], 0).unwrap();
    let mut app = App::fresh(dir.clone(), dir.clone());
    unsafe { app.left.files.open_native_panel(module.clone(), handle) }.unwrap();
    let entry = app.left.files.current().expect("a native item");
    assert_eq!(
        (&*entry.info.name, entry.info.size, &*entry.description),
        ("α.beta", 123, "owned")
    );
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::F(4))));
    assert!(app.screens.is_empty());
    assert!(
        app.left.files.current().unwrap().selected,
        "plugin marks the active item through PanelControl"
    );
    app.go_parent();
    assert!(!app.left.files.is_provider());
    let log = dir.join("calls");
    assert_eq!(fs::read_to_string(log).unwrap(), "FIFKKC");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn directory_navigation_preserves_item_data_and_allows_close_veto() {
    let (dir, module) = fixture("DIRECTORY");
    let mut app = App::fresh(dir.clone(), dir.clone());
    let h = module.open(1, &[1; 16], 0).unwrap();
    unsafe { app.left.files.open_native_panel(module, h) }.unwrap();
    assert_eq!(app.left.files.place.title(), "Fixture title");
    app.left.files.position_on("folder");
    app.activate_current();
    assert!(app
        .left
        .files
        .entries
        .iter()
        .any(|e| e.info.name == "in folder"));
    app.go_parent();
    assert!(app
        .left
        .files
        .entries
        .iter()
        .any(|e| e.info.name == "folder"));
    app.go_parent();
    assert!(app.left.files.is_provider(), "first FE_CLOSE vetoes exit");
    app.go_parent();
    assert!(!app.left.files.is_provider());
    assert_eq!(
        fs::read_to_string(dir.join("calls")).unwrap(),
        "FDFKUFKVVKC"
    );
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn failed_enumeration_closes_the_new_handle_and_preserves_disk_panel() {
    let (dir, module) = fixture("FAIL_LISTING");
    let mut app = App::fresh(dir.clone(), dir.clone());
    let h = module.open(1, &[1; 16], 0).unwrap();
    assert!(unsafe { app.left.files.open_native_panel(module, h) }.is_err());
    assert!(!app.left.files.is_provider());
    assert_eq!(fs::read_to_string(dir.join("calls")).unwrap(), "C");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn native_panel_can_veto_switching_to_quick_view() {
    let (dir, module) = fixture("DIRECTORY_VETO");
    let mut app = App::fresh(dir.clone(), dir.clone());
    let h = module.open(1, &[3; 16], 0).unwrap();
    unsafe { app.left.files.open_native_panel(module, h) }.unwrap();
    rustcommander::actions::run_menu(&mut app, "left.quick");
    assert_eq!(app.left.view, rustcommander::state::PanelView::Files);
    rustcommander::actions::run_menu(&mut app, "left.quick");
    assert_eq!(app.left.view, rustcommander::state::PanelView::Quick);
    drop(app);
    assert!(fs::read_to_string(dir.join("calls"))
        .unwrap()
        .contains("VV"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn native_mkdir_receives_an_empty_name_and_distinguishes_cancel_from_failure() {
    let (dir, module) = fixture("MAKE_DIRECTORY");
    let mut app = App::fresh(dir.clone(), dir.clone());
    let handle = module.open(1, &[1; 16], 0).unwrap();
    unsafe { app.left.files.open_native_panel(module, handle) }.unwrap();
    for expected in [1, 2, 3] {
        input::on_input(&mut app, Input::Key(Key::plain(BaseKey::F(7))));
        assert_eq!(
            fs::read_to_string(dir.join("calls"))
                .unwrap()
                .matches('M')
                .count(),
            expected
        );
        assert_eq!(app.modal.is_empty(), expected < 3);
    }
    assert!(!dir.join("α.beta").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn plugin_reads_active_and_passive_metadata_with_sized_buffers() {
    let (dir, module) = fixture("QUERY_METADATA");
    let passive = dir.join("passive");
    fs::create_dir_all(&passive).unwrap();
    fs::write(passive.join("entry"), "content").unwrap();
    let mut app = App::fresh(dir.clone(), passive);
    let handle = module.open(1, &[1; 16], 0).unwrap();
    unsafe { app.left.files.open_native_panel(module, handle) }.unwrap();
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::F(4))));
    assert!(fs::read_to_string(dir.join("calls")).unwrap().contains('Q'));
    fs::remove_dir_all(dir).unwrap();
}
