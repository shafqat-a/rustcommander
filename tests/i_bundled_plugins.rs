//! Exercise the installed native modules from the actual F11 and panel input paths.
#![cfg(target_os = "linux")]
use rustcommander::{
    input,
    keys::{BaseKey, Input, Key},
    widgets::Modal,
    App,
};
use std::{fs, process::Command};

fn key(app: &mut App, base: BaseKey) {
    input::on_input(app, Input::Key(Key::plain(base)));
}
fn open(app: &mut App, title: &str) {
    key(app, BaseKey::F(11));
    let Some(Modal::List(m)) = app.modal.last_mut() else {
        panic!("missing F11")
    };
    m.cursor = m
        .items
        .iter()
        .position(|i| i.label == title && i.id.starts_with("native."))
        .expect("bundled native menu");
    key(app, BaseKey::Enter);
}
#[test]
fn native_temp_panel_references_survive_reopening_and_removal_preserves_the_file() {
    if std::env::var_os("RC_BUNDLE_TEST").is_none() {
        let dir = std::env::temp_dir().join(format!("rc-bundled-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let plugins = dir.join("data/rustcommander/plugins");
        let status = Command::new("python3")
            .arg("tools/build_linux_plugins.py")
            .arg("--output")
            .arg(&plugins)
            .args([
                "--plugin",
                "helloworld",
                "--plugin",
                "tmppanel",
                "--plugin",
                "proclist",
            ])
            .status()
            .unwrap();
        assert!(status.success());
        let result = Command::new("python3")
            .arg(
                std::env::current_dir()
                    .unwrap()
                    .join("tests/fixtures/plugin_confirmation.py"),
            )
            .arg(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "native_temp_panel_references_survive_reopening_and_removal_preserves_the_file",
                "--nocapture",
            ])
            .current_dir(&dir)
            .env("HOME", &dir)
            .env("XDG_CONFIG_HOME", dir.join("cfg"))
            .env("XDG_DATA_HOME", dir.join("data"))
            .env("XDG_CACHE_HOME", dir.join("cache"))
            .env("XDG_DATA_DIRS", dir.join("system"))
            .env("RC_BUNDLE_TEST", "1")
            .output()
            .unwrap();
        fs::remove_dir_all(dir).unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        return;
    }
    fs::write("hello file", "untouched").unwrap();
    let mut app = App::boot();
    key(&mut app, BaseKey::Tab);
    open(&mut app, "Temporary panel");
    key(&mut app, BaseKey::Tab);
    app.left.files.position_on("hello file");
    key(&mut app, BaseKey::F(5));
    key(&mut app, BaseKey::Enter);
    key(&mut app, BaseKey::Tab);
    let filename = std::env::current_dir()
        .unwrap()
        .join("hello file")
        .display()
        .to_string();
    assert!(
        app.right
            .files
            .entries
            .iter()
            .any(|i| i.info.name == filename),
        "F5 puts a file on the passive plugin panel"
    );
    // A second instance reopens the same common panel list.
    open(&mut app, "Temporary panel");
    assert!(app
        .right
        .files
        .entries
        .iter()
        .any(|e| e.info.name == filename));
    app.right.files.position_on(&filename);
    key(&mut app, BaseKey::F(4));
    input::on_input(&mut app, Input::Paste("edited ".into()));
    key(&mut app, BaseKey::F(2));
    assert_eq!(
        fs::read("hello file").unwrap(),
        b"edited untouched",
        "F4 edits the referenced file"
    );
    key(&mut app, BaseKey::F(10));
    key(&mut app, BaseKey::F(7));
    assert!(!app
        .right
        .files
        .entries
        .iter()
        .any(|i| i.info.name == filename));
    assert_eq!(fs::read("hello file").unwrap(), b"edited untouched");
    key(&mut app, BaseKey::Tab);
    key(&mut app, BaseKey::F(5));
    key(&mut app, BaseKey::Enter);
    key(&mut app, BaseKey::Tab);
    app.right.files.position_on(&filename);
    key(&mut app, BaseKey::F(8));
    assert!(!app
        .right
        .files
        .entries
        .iter()
        .any(|e| e.info.name == filename));
    assert_eq!(fs::read("hello file").unwrap(), b"edited untouched");
    key(&mut app, BaseKey::Tab);
    struct ChildGuard(std::process::Child);
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut child = ChildGuard(Command::new("sleep").arg("30").spawn().unwrap());
    let process = format!("sleep [{}]", child.0.id());
    open(&mut app, "Process list");
    crossterm::terminal::enable_raw_mode().unwrap();
    for confirm in [false, true] {
        app.left.files.position_on(&process);
        assert_eq!(app.left.files.current().unwrap().info.name, process);
        key(&mut app, BaseKey::F(8));
        if !confirm {
            assert!(child.0.try_wait().unwrap().is_none());
        }
    }
    crossterm::terminal::disable_raw_mode().unwrap();
    use std::os::unix::process::ExitStatusExt;
    for _ in 0..100 {
        if let Some(status) = child.0.try_wait().unwrap() {
            assert_eq!(status.signal(), Some(libc::SIGTERM));
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the confirmed process still runs");
}
