#![cfg(target_os = "linux")]
use rustcommander::{
    actions, input,
    keys::{BaseKey, Input, Key},
    widgets::Modal,
    App,
};
use std::{fs, path::PathBuf, process::Command};

fn choose(app: &mut App, label: &str) {
    let Some(Modal::List(menu)) = app.modal.last_mut() else {
        panic!("missing menu")
    };
    menu.cursor = menu
        .items
        .iter()
        .position(|i| i.label == label)
        .unwrap_or_else(|| panic!("missing {label}"));
    press(app, BaseKey::Enter);
}
fn press(app: &mut App, key: BaseKey) {
    input::on_input(app, Input::Key(Key::plain(key)))
}

#[test]
fn boot_discovers_menu_guids_and_routes_f11_by_screen() {
    if std::env::var_os("RC_MENU_LOG").is_none() {
        let root = std::env::temp_dir().join(format!("rc-native-menu-{}", std::process::id()));
        let plugins = root.join("data/rustcommander/plugins/nested");
        fs::create_dir_all(&plugins).unwrap();
        assert!(Command::new("cc")
            .args(["-shared", "-fPIC", "tests/fixtures/plugin_menu.c", "-o"])
            .arg(plugins.join("example.so"))
            .status()
            .unwrap()
            .success());
        let system = root.join("system/rustcommander/plugins");
        fs::create_dir_all(&system).unwrap();
        fs::copy(plugins.join("example.so"), system.join("duplicate.so")).unwrap();
        std::os::unix::fs::symlink(&plugins, plugins.join("cycle")).unwrap();
        assert!(Command::new("cc")
            .args([
                "-DSECOND_PLUGIN",
                "-shared",
                "-fPIC",
                "tests/fixtures/plugin_menu.c",
                "-o"
            ])
            .arg(system.join("second.so"))
            .status()
            .unwrap()
            .success());
        fs::write(root.join("plain"), "Hello").unwrap();
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "boot_discovers_menu_guids_and_routes_f11_by_screen",
                "--nocapture",
            ])
            .current_dir(&root)
            .env("HOME", &root)
            .env("XDG_CONFIG_HOME", root.join("cfg"))
            .env("XDG_DATA_HOME", root.join("data"))
            .env("XDG_DATA_DIRS", root.join("system"))
            .env("RC_MENU_LOG", root.join("events"))
            .output()
            .unwrap();
        fs::remove_dir_all(root).unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let mut app = App::boot();
    press(&mut app, BaseKey::F(11));
    choose(&mut app, "Native command");
    press(&mut app, BaseKey::F(11));
    let Some(Modal::List(menu)) = app.modal.last() else {
        panic!("missing plugin menu")
    };
    assert!(!menu.items.iter().any(|i| i.id == "hello"));
    assert_eq!(
        menu.items
            .iter()
            .filter(|i| i.label == "Native command")
            .count(),
        1
    );
    press(&mut app, BaseKey::Esc);
    actions::run_menu(&mut app, "opt.plugcfg");
    choose(&mut app, "Example options");
    while !app.modal.is_empty() {
        press(&mut app, BaseKey::Esc);
    }
    for f in [1, 2] {
        input::on_input(
            &mut app,
            Input::Key(Key {
                base: BaseKey::F(f),
                alt: true,
                ctrl: false,
                shift: false,
            }),
        );
        choose(&mut app, "Example disk");
    }
    app.config.plugins_manager.prefix = false;
    app.cmdline.insert("ALIAS: file name");
    press(&mut app, BaseKey::Enter);
    assert!(
        app.shell.is_none(),
        "plugin prefix should be handled within the app"
    );
    app.config.plugins_manager.prefix = true;
    app.cmdline.insert("ALIAS: file name");
    press(&mut app, BaseKey::Enter);
    choose(&mut app, "Second");
    app.cmdline.insert("ALIAS: cancelled");
    press(&mut app, BaseKey::Enter);
    press(&mut app, BaseKey::Esc);
    assert!(app.shell.is_none());
    app.left.files.position_on("plain");
    press(&mut app, BaseKey::F(4));
    press(&mut app, BaseKey::F(11));
    choose(&mut app, "Native command");
    press(&mut app, BaseKey::F(6));
    press(&mut app, BaseKey::F(11));
    let Some(Modal::List(menu)) = app.modal.last() else {
        panic!("missing viewer plugin menu")
    };
    assert!(!menu.items.iter().any(|i| i.label == "Native command"));
    let log = PathBuf::from(std::env::var_os("RC_MENU_LOG").unwrap());
    assert_eq!(
        fs::read_to_string(log).unwrap(),
        "1 42\n10 91\n0 72\n10 72\n4 0\n4 1\n5 42\n"
    );
}
