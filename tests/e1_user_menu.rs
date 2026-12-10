#![cfg(target_os = "linux")]
use rustcommander::{
    input,
    keys::{BaseKey, Input, Key},
    widgets::Modal,
    App,
};
#[test]
fn user_menu_edits_multiple_command_lines_and_preserves_file_on_cancel() {
    if std::env::var_os("RC_USER_MENU_TEST").is_none() {
        let dir = std::env::temp_dir().join(format!("rc-user-menu-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "user_menu_edits_multiple_command_lines_and_preserves_file_on_cancel",
            ])
            .env("RC_USER_MENU_TEST", "1")
            .env("XDG_CONFIG_HOME", &dir)
            .env("XDG_DATA_HOME", &dir)
            .env("XDG_CACHE_HOME", &dir)
            .status()
            .unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        assert!(status.success());
        return;
    }
    let dir = rustcommander::platform::env::config_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("usermenu.txt");
    let initial = "# keep this comment\r\n&First | echo one\r\n#| ordinary comment\r\n\r\n&Other | echo two | cat\r\n";
    std::fs::write(&path, initial).unwrap();
    let mut app = App::fresh(dir.clone(), dir);
    let key = |app: &mut App, base| input::on_input(app, Input::Key(Key::plain(base)));
    let paste = |app: &mut App, text: &str| input::on_input(app, Input::Paste(text.into()));
    key(&mut app, BaseKey::F(2));
    assert_eq!(app.config.user_menu[0].command, "echo one");
    key(&mut app, BaseKey::F(4));
    assert!(matches!(app.modal.last(), Some(Modal::Dialog(_))));
    paste(&mut app, "discard me");
    key(&mut app, BaseKey::Esc);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), initial);
    key(&mut app, BaseKey::Insert);
    paste(&mut app, "&Build");
    key(&mut app, BaseKey::Tab);
    paste(&mut app, "echo first");
    key(&mut app, BaseKey::Enter);
    paste(&mut app, "echo second | cat");
    let mut accept = Key::plain(BaseKey::Enter);
    accept.ctrl = true;
    input::on_input(&mut app, Input::Key(accept));
    assert!(matches!(app.modal.last(), Some(Modal::List(_))));
    assert_eq!(
        app.config.user_menu[0].command,
        "echo first\necho second | cat"
    );
    let stored = std::fs::read_to_string(&path).unwrap();
    assert!(stored.starts_with(
        "# keep this comment\r\nB:   Build\r\n     echo first\r\n     echo second | cat\r\n"
    ));
    assert!(stored.ends_with(&initial[initial.find("&First").unwrap()..]));
    key(&mut app, BaseKey::Esc);
    key(&mut app, BaseKey::F(2));
    key(&mut app, BaseKey::F(4));
    key(&mut app, BaseKey::Tab);
    key(&mut app, BaseKey::Down);
    key(&mut app, BaseKey::End);
    paste(&mut app, " -n");
    input::on_input(&mut app, Input::Key(accept));
    assert_eq!(
        app.config.user_menu[0].command,
        "echo first\necho second | cat -n"
    );
    key(&mut app, BaseKey::Enter);
    assert_eq!(
        app.shell.as_ref().unwrap().line,
        "echo first\necho second | cat -n"
    );
}

#[test]
fn process_single_menu_enters_nested_group_and_runs_its_function_key_command() {
    const TEST: &str = "process_single_menu_enters_nested_group_and_runs_its_function_key_command";
    if std::env::var_os("RC_NESTED_USERMENU").is_none() {
        let dir = std::env::temp_dir().join(format!("rc-nested-menu-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", TEST])
            .env("RC_NESTED_USERMENU", "1")
            .env("XDG_CONFIG_HOME", &dir)
            .status()
            .unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        assert!(status.success());
        return;
    }
    let dir = rustcommander::platform::env::config_dir();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("usermenu.txt"),
        "T: Tools\n{\n--: Commands\nF7: Build\n     echo nested\n}\nO: Other\n     echo root\n",
    )
    .unwrap();
    let mut app = App::fresh(dir.clone(), dir);
    let key = |app: &mut App, base| input::on_input(app, Input::Key(Key::plain(base)));
    key(&mut app, BaseKey::F(2));
    key(&mut app, BaseKey::Right);
    assert!(matches!(app.modal.last(), Some(Modal::List(menu)) if menu.items[0].separator));
    key(&mut app, BaseKey::Left);
    assert_eq!(app.modal.len(), 1);
    key(&mut app, BaseKey::Enter);
    key(&mut app, BaseKey::F(7));
    assert!(app.modal.is_empty());
    assert_eq!(app.shell.take().unwrap().line, "echo nested");
    key(&mut app, BaseKey::F(2));
    key(&mut app, BaseKey::Delete);
    assert!(matches!(app.modal.last(), Some(Modal::Ask(_))));
    key(&mut app, BaseKey::Esc);
    assert!(std::fs::read_to_string(
        rustcommander::platform::env::config_dir().join("usermenu.txt")
    )
    .unwrap()
    .contains("Tools"));
    key(&mut app, BaseKey::Delete);
    key(&mut app, BaseKey::Enter);
    assert_eq!(
        std::fs::read_to_string(rustcommander::platform::env::config_dir().join("usermenu.txt"))
            .unwrap(),
        "O: Other\n     echo root\n"
    );
}
