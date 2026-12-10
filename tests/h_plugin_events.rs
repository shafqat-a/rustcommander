//! Drive the public input path with a native module in a disposable profile.
#![cfg(target_os = "linux")]
use rustcommander::{
    input,
    keys::{BaseKey, Input, Key},
    App,
};
use std::{fs, path::PathBuf, process::Command};

#[test]
fn native_events_follow_f6_and_a_dialog_can_veto_close() {
    if std::env::var_os("RC_EVENT_LOG").is_none() {
        let dir = std::env::temp_dir().join(format!("rc-plugin-events-{}", std::process::id()));
        let plugins = dir.join("data/rustcommander/plugins");
        fs::create_dir_all(&plugins).unwrap();
        let status = Command::new("cc")
            .args(["-shared", "-fPIC", "-Iplugins/include", "-Iold/plugins/common/unicode"])
            .arg("tests/fixtures/plugin_events.c")
            .arg("-o")
            .arg(plugins.join("events.so"))
            .status()
            .unwrap();
        assert!(status.success());
        fs::write(dir.join("sample"), b"sample").unwrap();
        let result = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "native_events_follow_f6_and_a_dialog_can_veto_close",
                "--nocapture",
            ])
            .current_dir(&dir)
            .env("HOME", &dir)
            .env("XDG_CONFIG_HOME", dir.join("config"))
            .env("XDG_DATA_HOME", dir.join("data"))
            .env("XDG_CACHE_HOME", dir.join("cache"))
            .env("XDG_DATA_DIRS", dir.join("system-data"))
            .env("RC_EVENT_LOG", dir.join("events.log"))
            .output()
            .unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        return;
    }
    let mut app = App::boot();
    app.left.files.position_on("sample");
    let key = |a: &mut App, k| input::on_input(a, Input::Key(Key::plain(k)));
    key(&mut app, BaseKey::F(3));
    key(&mut app, BaseKey::F(6));
    key(&mut app, BaseKey::Char('z'));
    key(&mut app, BaseKey::Char('x'));
    key(&mut app, BaseKey::F(2));
    assert_eq!(
        fs::read("sample").unwrap(),
        b"xsample",
        "editor input callback consumes z"
    );
    key(&mut app, BaseKey::F(10));
    key(&mut app, BaseKey::F(7));
    key(&mut app, BaseKey::Esc);
    assert!(
        !app.modal.is_empty(),
        "native callback vetoes the first close"
    );
    key(&mut app, BaseKey::Esc);
    assert!(app.modal.is_empty());
    let log = fs::read_to_string(PathBuf::from(std::env::var_os("RC_EVENT_LOG").unwrap())).unwrap();
    let events: Vec<_> = log
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>())
        .collect();
    let codes: Vec<_> = events.iter().map(|v| (v[0], v[1])).collect();
    assert_eq!(
        codes,
        [
            ("v", "0"),
            ("v", "6"),
            ("v", "7"),
            ("v", "1"),
            ("e", "0"),
            ("e", "6"),
            ("e", "1"),
            ("e", "7"),
            ("e", "3"),
            ("d", "-1"),
            ("d", "-1")
        ]
    );
    assert!(events[..4].iter().all(|e| e[2] == events[0][2]));
    assert!(events[4..9].iter().all(|e| e[2] == events[4][2]));
    assert_ne!(events[0][2], events[4][2]);
    assert_eq!(events[9][2], events[10][2]);
}
