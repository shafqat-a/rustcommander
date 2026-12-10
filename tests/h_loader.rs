#![cfg(target_os = "linux")]
use rustcommander::platform::native_plugin::NativePlugin;
use std::{fs, process::Command};

#[test]
fn startup_precedes_menu_discovery_and_selected_guid_reaches_module() {
    let dir = std::env::temp_dir().join(format!("rc-native-loader-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for (filename, options) in [("module.so", vec![]), ("future.so", vec!["-DTOO_NEW"])] {
        let path = dir.join(filename);
        assert!(Command::new("cc")
            .args(["-shared", "-fPIC"])
            .args(options)
            .arg(format!(
                "-DEXIT_MARKER=\"{}\"",
                dir.join("exit.log").display()
            ))
            .arg("tests/fixtures/plugin_loader.c")
            .arg("-o")
            .arg(&path)
            .status()
            .unwrap()
            .success());
        let plugin = NativePlugin::load(&path);
        if filename == "future.so" {
            assert!(plugin.is_err());
            continue;
        }
        let plugin = plugin.unwrap();
        assert_eq!(plugin.title, "Δ load");
        assert_eq!(plugin.menu[0].label, "π command");
        assert!(plugin.configure(&plugin.config[0].guid));
        assert_eq!(
            plugin.open(1, &plugin.menu[0].guid, 7).unwrap().as_ptr() as usize,
            23
        );
    }
    assert_eq!(fs::read_to_string(dir.join("exit.log")).unwrap(), "exit\n");
    fs::remove_dir_all(dir).unwrap();
}
