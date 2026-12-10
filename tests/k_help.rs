use ratatui::{buffer::Buffer, layout::Rect};
use rustcommander::{
    draw, input,
    keys::{BaseKey, Input, Key},
    App,
};

fn press(app: &mut App, base: BaseKey) {
    input::on_input(app, Input::Key(Key::plain(base)));
}
fn screen(app: &App) -> String {
    let rect = Rect::new(0, 0, 100, 30);
    let mut buf = Buffer::empty(rect);
    draw::render(app, rect, &mut buf);
    buf.content.iter().map(|c| c.symbol()).collect()
}

#[test]
fn contents_index_links_history_and_help_language_are_available_from_f1() {
    let dir = std::env::temp_dir();
    let mut app = App::fresh(dir.clone(), dir);
    press(&mut app, BaseKey::F(1));
    assert!(screen(&app).contains("File and archive manager"));
    press(&mut app, BaseKey::Enter);
    assert!(screen(&app).contains("Index help file"));
    press(&mut app, BaseKey::Backspace);
    assert!(screen(&app).contains("How to use help"));
    press(&mut app, BaseKey::Tab);
    press(&mut app, BaseKey::Enter);
    assert!(screen(&app).contains("how to use help"));
    press(&mut app, BaseKey::Esc);
    app.config.language.help = "Russian".into();
    press(&mut app, BaseKey::F(1));
    assert!(screen(&app).contains("Программа управления файлами и архивами"));
}

#[test]
fn settings_help_returns_to_the_dialog_after_searching_the_corpus() {
    let dir = std::env::temp_dir();
    let mut app = App::fresh(dir.clone(), dir);
    rustcommander::actions::run_menu(&mut app, "opt.system");
    press(&mut app, BaseKey::F(1));
    assert!(screen(&app).contains("Settings dialog: system"));
    press(&mut app, BaseKey::F(7));
    input::on_input(&mut app, Input::Paste("hexadecimal".into()));
    press(&mut app, BaseKey::Enter);
    assert!(screen(&app).contains("Search results"));
    press(&mut app, BaseKey::Enter);
    assert!(!screen(&app).contains("Search results"));
    press(&mut app, BaseKey::Backspace);
    assert!(screen(&app).contains("Search results"));
    press(&mut app, BaseKey::Esc);
    assert_eq!(app.modal.len(), 1);
}

#[cfg(target_os = "linux")]
#[test]
fn installed_plugin_help_uses_profile_language_and_link_history() {
    use rustcommander::widgets::Modal;
    use std::{fs, process::Command};
    let dir = std::env::temp_dir().join(format!("rc-help-plugin-{}", std::process::id()));
    if std::env::var_os("RC_PLUGIN_HELP_CHILD").is_none() {
        fs::create_dir_all(&dir).unwrap();
        assert!(Command::new("python3")
            .args([
                "tools/build_linux_plugins.py",
                "--plugin",
                "tmppanel",
                "--plugin",
                "luamacro",
                "--plugin",
                "arclite",
                "--output"
            ])
            .arg(dir.join("data/rustcommander/plugins"))
            .status()
            .unwrap()
            .success());
        let scripts = dir.join("config/rustcommander/Macros/scripts");
        fs::create_dir_all(&scripts).unwrap();
        fs::write(scripts.join("help.lua"),r#"Macro {area="Shell"; key="CtrlU"; description="Shell help example"; action=function() end}"#).unwrap();
        use std::os::unix::fs::PermissionsExt;
        let opener = dir.join("xdg-open");
        fs::write(
            &opener,
            "#!/bin/sh\nprintf '%s' \"$1\" > \"$HOME/opened-url\"\n",
        )
        .unwrap();
        fs::set_permissions(&opener, fs::Permissions::from_mode(0o700)).unwrap();
        let result = Command::new("/proc/self/exe")
            .args([
                "--exact",
                "installed_plugin_help_uses_profile_language_and_link_history",
            ])
            .env("RC_PLUGIN_HELP_CHILD", "1")
            .env("PATH", &dir)
            .env("HOME", &dir)
            .env("XDG_DATA_HOME", dir.join("data"))
            .env("XDG_DATA_DIRS", dir.join("system"))
            .env("XDG_CONFIG_HOME", dir.join("config"))
            .current_dir(&dir)
            .output()
            .unwrap();
        fs::remove_dir_all(dir).unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stdout)
        );
        return;
    }
    let mut app = App::boot();
    press(&mut app, BaseKey::F(1));
    let shift = |n| {
        Input::Key(Key {
            base: BaseKey::F(n),
            shift: true,
            alt: false,
            ctrl: false,
        })
    };
    input::on_input(&mut app, shift(2));
    assert!(screen(&app).contains("Temporary panel"));
    press(&mut app, BaseKey::Enter);
    assert!(screen(&app).contains("7-Zip"));
    app.config.help_url_rule = 0;
    press(&mut app, BaseKey::Enter);
    assert!(app.modal.is_empty());
    app.config.help_url_rule = 2;
    press(&mut app, BaseKey::Enter);
    assert!(matches!(app.modal.last(),Some(Modal::Ask(msg)) if msg.title == "Open help link"));
    press(&mut app, BaseKey::Esc);
    assert!(!std::path::Path::new("opened-url").exists());
    app.config.help_url_rule = 1;
    press(&mut app, BaseKey::Enter);
    for _ in 0..100 {
        if fs::read_to_string("opened-url")
            .as_deref()
            .is_ok_and(|v| v == "http://7-zip.org")
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(
        fs::read_to_string("opened-url").unwrap(),
        "http://7-zip.org"
    );
    press(&mut app, BaseKey::Backspace);
    press(&mut app, BaseKey::Tab);
    press(&mut app, BaseKey::Enter);
    assert!(screen(&app).contains("grouping files"));
    press(&mut app, BaseKey::Enter);
    assert!(screen(&app).contains("To put files"));
    press(&mut app, BaseKey::Backspace);
    press(&mut app, BaseKey::Backspace);
    press(&mut app, BaseKey::Backspace);
    assert!(screen(&app).contains("File and archive manager"));
    press(&mut app, BaseKey::Esc);
    press(&mut app, BaseKey::F(1));
    press(&mut app, BaseKey::F(7));
    input::on_input(
        &mut app,
        Input::Paste("following macro keys are available in file panels".into()),
    );
    press(&mut app, BaseKey::Enter);
    press(&mut app, BaseKey::Enter);
    assert!(screen(&app).contains("Shell help example"));
    assert!(screen(&app).contains("CtrlU"));
    press(&mut app, BaseKey::Esc);
    app.config.language.help = "Russian".into();
    press(&mut app, BaseKey::F(11));
    let Some(Modal::List(m)) = app.modal.last_mut() else {
        panic!("missing plugin menu")
    };
    m.cursor = m
        .items
        .iter()
        .position(|i| i.label == "Temporary panel")
        .unwrap();
    input::on_input(&mut app, shift(1));
    assert!(screen(&app).contains("Временная панель"));
}

#[test]
fn help_zoom_and_help_on_help_preserve_the_current_topic() {
    let mut app = App::fresh(std::env::temp_dir(), std::env::temp_dir());
    app.config.show_clock = false;
    press(&mut app, BaseKey::F(1));
    let reduced = screen(&app);
    press(&mut app, BaseKey::F(5));
    assert_ne!(reduced, screen(&app), "F5 changes the help window extent");
    press(&mut app, BaseKey::F(5));
    assert_eq!(reduced, screen(&app));
    press(&mut app, BaseKey::F(1));
    assert!(screen(&app).contains("how to use help"));
    press(&mut app, BaseKey::Backspace);
    assert!(screen(&app).contains("File and archive manager"));
}
