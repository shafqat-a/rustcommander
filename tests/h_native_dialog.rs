#![cfg(target_os = "linux")]
use rustcommander::platform::native_plugin::NativePlugin;
use std::{fs, process::Command};

#[test]
fn native_dialog_procedure_can_edit_fields_and_veto_close() {
    let dir = std::env::temp_dir().join(format!("rc-far-dialog-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let so = dir.join("dialog.so");
    assert!(Command::new("cc")
        .args(["-shared", "-fPIC", "tests/fixtures/native_dialog.c", "-o"])
        .arg(&so)
        .status()
        .unwrap()
        .success());
    let module = NativePlugin::load(&so).unwrap();
    assert_eq!(
        module.open(1, &module.guid, 0).map(|p| p.as_ptr() as usize),
        Some(37)
    );
    fs::remove_dir_all(dir).unwrap();
}
