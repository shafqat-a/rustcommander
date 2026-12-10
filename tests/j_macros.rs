//! A profile macro runs through the shipped native LuaMacro and the normal input path.
#![cfg(target_os = "linux")]
use rustcommander::{
    input,
    keys::{BaseKey, Input, Key},
    state::Screen,
    App,
};
use std::{fs, process::Command};

#[test]
fn far_luamacro_runs_profile_script_and_yields_keys_to_real_editor() {
    if std::env::var_os("RC_MACRO_CHILD").is_none() {
        let dir = std::env::temp_dir().join(format!("rc-luamacro-{}", std::process::id()));
        let config = dir.join("config/rustcommander/Macros/scripts/nested");
        let plugin = dir.join("data/rustcommander/plugins/luamacro");
        fs::create_dir_all(&config).unwrap();
        fs::create_dir_all(&plugin).unwrap();
        fs::write(dir.join("example.txt"), "doc").unwrap();
        let target = plugin.parent().unwrap().join("fixture");
        fs::create_dir_all(&target).unwrap();
        assert!(Command::new("c++")
            .args([
                "-std=c++17",
                "-shared",
                "-fPIC",
                "-Iplugins/include",
                "-Iold/plugins/common/unicode",
                "tests/fixtures/macro_call.cpp",
                "-o"
            ])
            .arg(target.join("calls.so"))
            .status()
            .unwrap()
            .success());
        fs::write(
            config.join("extra.moon"),
            "Macro area: 'Common', key: 'CtrlY', action: -> print 'moon'",
        )
        .unwrap();
        fs::write(config.join("workflow.lua"), r#"
            Macro {area="Shell"; key="CtrlF"; flags="RunAfterFARStart"; action=function()
              assert(mf.msave("example", "startup", {status="ready"})); print("started")
            end}
            Macro {area="Shell"; key="CtrlG"; flags="EmptyCommandLine NoFolders";
                   condition=function() return Area.Shell and APanel.Current=="example.txt" and mf.mload("example","startup").status=="ready" end; action=function()
                Keys("F4 End")
                print(" λ" .. (3 * 7))
                Keys("F2 F10")
            end}
            Macro {area="Shell"; key="CtrlN"; action=function()
              local old=Far.DisableHistory(4)
              Keys("F3 F10")
              Far.DisableHistory(11)
              Keys("F7"); print("hidden-dir"); Keys("Enter")
              print("cd hidden-dir"); Keys("Enter")
              Far.DisableHistory(old)
              print("cd .."); Keys("Enter")
            end}
            Macro {area="Shell"; key="CtrlK"; action=function()
              local id="81A88F93-1014-4650-BCC5-7923726B7CB4"
              for _,call in ipairs({Plugin.Call,Plugin.SyncCall}) do
                assert(call("bad-id")==false and call("11111111-0000-0000-0000-000000000001")==false)
                assert(call(id,"no")==false and call(id,"yes")==true)
                local text,flag,none,num,int,bin=call(id,"λ",7.5,true,nil,{__binary="a\0b"})
                assert(text=="Ж" and flag==false and none==nil and num==7.5)
                assert(int==bit64.new("9007199254740993") and bin.__binary=="a\0b")
              end
              print("plugin calls completed")
            end}
            Macro {area="Editor"; key="CtrlG"; action=function() print(editor.GetFileName():match("[^/]+$")) end}
        "#).unwrap();
        assert!(Command::new("python3")
            .args([
                "tools/build_linux_plugins.py",
                "--plugin",
                "luamacro",
                "--output"
            ])
            .arg(plugin.parent().unwrap())
            .status()
            .unwrap()
            .success());
        let out = Command::new("/proc/self/exe")
            .args([
                "--exact",
                "far_luamacro_runs_profile_script_and_yields_keys_to_real_editor",
                "--nocapture",
            ])
            .env("XDG_CONFIG_HOME", dir.join("config"))
            .env("XDG_CACHE_HOME", dir.join("cache"))
            .env("XDG_DATA_HOME", dir.join("data"))
            .env("XDG_DATA_DIRS", dir.join("empty"))
            .env("RC_MACRO_CHILD", "1")
            .env("HOME", &dir)
            .current_dir(&dir)
            .output()
            .unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    }
    let mut app = App::boot();
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::F(11))));
    assert!(
        matches!(app.modal.last(), Some(rustcommander::widgets::Modal::List(menu)) if menu.items.iter().any(|entry|entry.label=="Macro Browser"))
    );
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Esc)));
    while input::poll_macro(&mut app) {}
    assert_eq!(app.cmdline.text, "started");
    app.cmdline.clear();
    fs::write(
        "config/rustcommander/Macros/scripts/reload.lua",
        r#"Macro {area="Shell"; key="CtrlU"; action=function() print("reloaded") end}"#,
    )
    .unwrap();
    input::on_input(&mut app, Input::Paste("macro:load".into()));
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Enter)));
    input::on_input(
        &mut app,
        Input::Key(Key {
            base: BaseKey::Char('u'),
            ctrl: true,
            alt: false,
            shift: false,
        }),
    );
    while input::poll_macro(&mut app) {}
    assert_eq!(app.cmdline.text, "reloaded");
    app.cmdline.clear();
    let ctrl = |c| Key {
        base: BaseKey::Char(c),
        ctrl: true,
        shift: false,
        alt: false,
    };
    input::on_input(&mut app, Input::Key(ctrl('k')));
    while input::poll_macro(&mut app) {}
    assert_eq!(app.cmdline.text, "plugin calls completed");
    assert_eq!(fs::read_to_string("macro-call-released").unwrap(), "xx");
    app.cmdline.clear();
    // Record the two physical keys, bind Ctrl+B, save, and reload the profile.
    for key in [ctrl('.'), Key::char('a'), Key::char('b'), ctrl('.')] {
        input::on_input(&mut app, Input::Key(key));
    }
    assert!(
        matches!(app.modal.last(),Some(rustcommander::widgets::Modal::Ask(m)) if m.title=="Assign macro key")
    );
    input::on_input(&mut app, Input::Key(ctrl('b')));
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Enter)));
    assert!(app.modal.is_empty());
    app.save().unwrap();
    assert!(std::path::Path::new("config/rustcommander/Macros/internal/Shell_CtrlB.lua").is_file());
    for command in ["macro:save", "macro:load"] {
        app.cmdline.clear();
        input::on_input(&mut app, Input::Paste(command.into()));
        input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Enter)));
    }
    input::on_input(&mut app, Input::Key(ctrl('b')));
    while input::poll_macro(&mut app) {}
    assert_eq!(app.cmdline.text, "ab");
    app.cmdline.clear();
    // Cancelling an empty recording at the overwrite prompt preserves the binding.
    let enter = Key::plain(BaseKey::Enter);
    for key in [
        ctrl('.'),
        ctrl('.'),
        ctrl('b'),
        enter,
        Key::plain(BaseKey::Esc),
        ctrl('b'),
    ] {
        input::on_input(&mut app, Input::Key(key));
    }
    while input::poll_macro(&mut app) {}
    assert_eq!(app.cmdline.text, "ab");
    app.cmdline.clear();
    app.config.auto_save = true;
    for key in [ctrl('.'), ctrl('.'), ctrl('b'), enter, enter] {
        input::on_input(&mut app, Input::Key(key));
    }
    let files = fs::read_dir("config/rustcommander/Macros/internal").unwrap();
    assert_eq!(files.count(), 0);
    app.left.files.position_on("example.txt");
    let history_before = app.config.history_view.clone();
    input::on_input(&mut app, Input::Key(ctrl('n')));
    while input::poll_macro(&mut app) {}
    assert!(std::path::Path::new("hidden-dir").is_dir());
    assert_eq!(app.config.history_view, history_before);
    assert!(app.config.new_folder_history[0].is_empty());
    assert!(!app.config.history_cmd.iter().any(|c| c == "cd hidden-dir"));
    assert!(app.config.history_cmd.iter().any(|c| c == "cd .."));
    assert!(!app
        .config
        .history_folder
        .iter()
        .any(|p| p.ends_with("hidden-dir")));
    app.left.files.position_on("example.txt");
    let key = Key {
        base: BaseKey::Char('g'),
        ctrl: true,
        alt: false,
        shift: false,
    };
    input::on_input(&mut app, Input::Key(key));
    while input::poll_macro(&mut app) {}
    assert_eq!(fs::read_to_string("example.txt").unwrap(), "doc λ21");
    assert!(app.modal.is_empty());
    input::on_input(&mut app, Input::Paste("lua: print(12*4)".into()));
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Enter)));
    while input::poll_macro(&mut app) {}
    assert_eq!(app.cmdline.text, "48");
    input::on_input(&mut app, Input::Key(key));
    while input::poll_macro(&mut app) {}
    assert!(app.screens.last().is_none());
    assert!(!app.modal.is_empty());
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Esc)));
    app.cmdline.clear();
    input::on_input(
        &mut app,
        Input::Key(Key {
            base: BaseKey::Char('y'),
            ..key
        }),
    );
    while input::poll_macro(&mut app) {}
    assert_eq!(app.cmdline.text, "moon");
    app.cmdline.clear();
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::F(4))));
    input::on_input(&mut app, Input::Key(key));
    while input::poll_macro(&mut app) {}
    assert!(
        matches!(app.screens.last(),Some(Screen::Editor(e)) if e.lines[0].contains("example.txt"))
    );
    let special = Key {
        shift: true,
        ..ctrl('.')
    };
    for key in [
        Key::char('z'),
        special,
        Key::char('z'),
        special,
        ctrl('l'),
        enter,
    ] {
        input::on_input(&mut app, Input::Key(key));
    }
    assert!(
        matches!(app.modal.last(),Some(rustcommander::widgets::Modal::Dialog(d)) if d.id=="macro.settings")
    );
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Tab)));
    input::on_input(&mut app, Input::Paste("Special editor recording".into()));
    input::on_input(&mut app, Input::Key(enter));
    assert!(app.modal.is_empty());
    input::on_input(&mut app, Input::Key(ctrl('l')));
    while input::poll_macro(&mut app) {}
    assert!(
        matches!(app.screens.last(),Some(Screen::Editor(e)) if e.lines[0].matches('z').count()==2)
    );
    let saved =
        fs::read_to_string("config/rustcommander/Macros/internal/Editor_CtrlL.lua").unwrap();
    assert!(saved.contains("NoSendKeysToPlugins") && saved.contains("Special editor recording"));
}
