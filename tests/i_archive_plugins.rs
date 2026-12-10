#![cfg(target_os = "linux")]
use rustcommander::{
    input,
    keys::{BaseKey, Input, Key},
    state::Screen,
    App,
};
use std::{fs, path::Path, process::Command};

fn key(app: &mut App, k: BaseKey) {
    input::on_input(app, Input::Key(Key::plain(k)));
}
fn child(name: &str, setup: impl FnOnce(&Path, &Path)) -> bool {
    child_via(name, None, setup)
}
fn child_via(name: &str, driver: Option<&str>, setup: impl FnOnce(&Path, &Path)) -> bool {
    if std::env::var_os("RC_ANALYSE_LOG").is_some() {
        return false;
    }
    let root = std::env::temp_dir().join(format!("rc-i-archive-{}-{name}", std::process::id()));
    let plugins = root.join("data/rustcommander/plugins");
    fs::create_dir_all(&plugins).unwrap();
    setup(&root, &plugins);
    let exe = std::env::current_exe().unwrap();
    let mut command = if let Some(script) = driver {
        let mut cmd = Command::new("python3");
        cmd.arg(std::env::current_dir().unwrap().join(script))
            .arg(exe);
        cmd
    } else {
        Command::new(exe)
    };
    let out = command
        .args(["--exact", name, "--nocapture"])
        .current_dir(&root)
        .env("HOME", &root)
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_CACHE_HOME", root.join("cache"))
        .env("XDG_DATA_DIRS", root.join("system"))
        .env("RC_ANALYSE_LOG", root.join("events"))
        .output()
        .unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    true
}
#[test]
fn analysis_handles_close_on_cancel_or_pass_to_selected_plugin() {
    if child(
        "analysis_handles_close_on_cancel_or_pass_to_selected_plugin",
        |root, plugins| {
            let shim = if Path::new("plugins/include/windows.h").exists() {
                "plugins/include"
            } else {
                "plugins/include"
            };
            for i in 1..=2 {
                assert!(Command::new("cc")
                    .args([
                        "-shared",
                        "-fPIC",
                        "-I",
                        shim,
                        "-Iold/plugins/common/unicode"
                    ])
                    .arg(format!("-DTEST_ID={i}"))
                    .arg("tests/fixtures/analyse_plugin.c")
                    .arg("-o")
                    .arg(plugins.join(format!("{i}.so")))
                    .status()
                    .unwrap()
                    .success());
            }
            fs::write(root.join("file"), "sample").unwrap();
            use std::io::Write;
            let mut zip = zip::ZipWriter::new(fs::File::create(root.join("fallback.zip")).unwrap());
            zip.start_file("built-in.txt", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"fallback").unwrap();
            zip.finish().unwrap();
        },
    ) {
        return;
    }
    let mut app = App::boot();
    app.config.plugins_manager.open_file_plugin = true;
    app.left.files.position_on("file");
    key(&mut app, BaseKey::Enter);
    assert!(
        !app.modal.is_empty(),
        "two claiming modules must open a choice"
    );
    key(&mut app, BaseKey::Esc);
    let log = std::env::var_os("RC_ANALYSE_LOG").unwrap();
    let before = fs::read_to_string(&log).unwrap();
    for event in ["1a", "1c", "2a", "2c"] {
        assert!(before.contains(event), "{before}");
    }
    key(&mut app, BaseKey::Enter);
    key(&mut app, BaseKey::Down);
    key(&mut app, BaseKey::Enter);
    assert!(app.left.files.is_provider());
    app.go_parent();
    assert!(!app.left.files.is_provider());
    let after = fs::read_to_string(log).unwrap();
    let tail = &after[before.len()..];
    for event in ["1a", "1c", "2a", "2o", "2p"] {
        assert!(tail.contains(event), "{tail}");
    }
    assert!(!tail.contains("2c"));
    app.left.files.position_on("fallback.zip");
    key(&mut app, BaseKey::Enter);
    assert!(matches!(
        app.left.files.place,
        rustcommander::filelist::Place::Archive { .. }
    ));
    assert!(app
        .left
        .files
        .entries
        .iter()
        .any(|e| e.info.name == "built-in.txt"));
}

#[test]
fn installed_archive_plugins_read_nested_members_and_declined_files_use_fallback() {
    if child(
        "installed_archive_plugins_read_nested_members_and_declined_files_use_fallback",
        |root, plugins| {
            let status = Command::new("python3")
                .args([
                    "tools/build_linux_plugins.py",
                    "--plugin",
                    "arclite",
                    "--plugin",
                    "multiarc",
                    "--output",
                ])
                .arg(plugins)
                .status()
                .unwrap();
            assert!(status.success());
            fs::write(
                root.join("sample.7z"),
                include_bytes!("fixtures/archive_member.7z"),
            )
            .unwrap();
            use std::io::Write;
            let zip = fs::File::create(root.join("zip-without-extension")).unwrap();
            let mut zip = zip::ZipWriter::new(zip);
            zip.start_file(
                "nested/read me.txt",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            zip.write_all(b"zip contents").unwrap();
            zip.finish().unwrap();
            for (name, gzip) in [("sample.tar", false), ("compressed.tgz", true)] {
                let file = fs::File::create(root.join(name)).unwrap();
                let writer: Box<dyn Write> = if gzip {
                    Box::new(flate2::write::GzEncoder::new(
                        file,
                        flate2::Compression::default(),
                    ))
                } else {
                    Box::new(file)
                };
                let mut tar = tar::Builder::new(writer);
                let mut header = tar::Header::new_gnu();
                header.set_size(12);
                header.set_mode(0o644);
                tar.append_data(&mut header, "nested/read me.txt", &b"tar contents"[..])
                    .unwrap();
                tar.finish().unwrap();
            }
            fs::write(root.join("plain"), "regular text").unwrap();
        },
    ) {
        return;
    }
    let mut app = App::boot();
    for (archive, text) in [
        ("zip-without-extension", "zip contents"),
        ("sample.tar", "tar contents"),
        ("compressed.tgz", "tar contents"),
        ("sample.7z", "7z contents"),
    ] {
        app.left.files.position_on(archive);
        key(&mut app, BaseKey::Enter);
        assert!(
            app.left.files.is_provider(),
            "{archive} should be a native plugin panel"
        );
        app.left.files.position_on("nested");
        key(&mut app, BaseKey::Enter);
        app.left.files.position_on("read me.txt");
        key(&mut app, BaseKey::F(3));
        assert!(matches!(app.screens.last(),Some(Screen::Viewer(v)) if v.lines[0]==text));
        key(&mut app, BaseKey::F(10));
        key(&mut app, BaseKey::F(5));
        key(&mut app, BaseKey::Enter);
        assert!(
            app.job.is_some(),
            "F5 must start extraction in {archive}/nested"
        );
        for _ in 0..100 {
            let done = rustcommander::jobs::step(&mut app);
            rustcommander::actions::finish_if_done(&mut app, done);
            if done {
                break;
            }
        }
        let output = app.other_dir().join("read me.txt");
        assert_eq!(fs::read_to_string(&output).unwrap(), text);
        fs::remove_file(output).unwrap();
        app.go_parent();
        app.go_parent();
        assert!(!app.left.files.is_provider());
    }
    input::on_input(
        &mut app,
        Input::Key(Key {
            base: BaseKey::F(7),
            alt: true,
            ctrl: false,
            shift: false,
        }),
    );
    key(&mut app, BaseKey::Tab);
    input::on_input(&mut app, Input::Paste("7z contents".into()));
    input::on_input(
        &mut app,
        Input::Key(Key {
            base: BaseKey::Char('a'),
            alt: true,
            ctrl: false,
            shift: false,
        }),
    );
    key(&mut app, BaseKey::Enter);
    for _ in 0..8192 {
        if app.job.is_none() {
            break;
        }
        let done = rustcommander::jobs::step(&mut app);
        rustcommander::actions::finish_if_done(&mut app, done);
    }
    let Some(Screen::Find(find)) = app.screens.last_mut() else {
        panic!("search result screen")
    };
    find.cursor = find
        .hits
        .iter()
        .position(|h| h.name == "read me.txt" && h.dir.ends_with("sample.7z/nested"))
        .expect("archive text hit");
    key(&mut app, BaseKey::F(3));
    assert!(matches!(app.screens.last(),Some(Screen::Viewer(v)) if v.lines[0]=="7z contents"));
    key(&mut app, BaseKey::F(10));
    key(&mut app, BaseKey::Enter);
    assert!(app.left.files.is_provider());
    assert_eq!(app.left.files.current().unwrap().info.name, "read me.txt");
    app.go_parent();
    app.go_parent();
    app.left.files.position_on("plain");
    key(&mut app, BaseKey::Enter);
    assert!(app.cmdline.text.contains("plain"));
}

#[test]
fn f5_extracts_marked_archive_files_and_directories_with_conflict_handling() {
    use std::io::Write;
    if child(
        "f5_extracts_marked_archive_files_and_directories_with_conflict_handling",
        |root, plugins| {
            assert!(Command::new("python3")
                .args([
                    "tools/build_linux_plugins.py",
                    "--plugin",
                    "arclite",
                    "--output"
                ])
                .arg(plugins)
                .status()
                .unwrap()
                .success());
            let mut zip = zip::ZipWriter::new(fs::File::create(root.join("input.zip")).unwrap());
            let options = zip::write::SimpleFileOptions::default();
            for name in ["tree/sub/file", "marked", "unused", "tree/../outside"] {
                zip.start_file(name, options).unwrap();
                zip.write_all(name.as_bytes()).unwrap();
            }
            zip.add_directory("tree/empty/", options).unwrap();
            zip.finish().unwrap();
            fs::create_dir(root.join("out")).unwrap();
            fs::write(root.join("out/marked"), "original").unwrap();
        },
    ) {
        return;
    }
    let root = std::env::current_dir().unwrap();
    let mut app = App::boot();
    app.config.confirm_overwrite = true;
    key(&mut app, BaseKey::Tab);
    app.enter_dir(root.join("out"));
    key(&mut app, BaseKey::Tab);
    app.left.files.position_on("input.zip");
    key(&mut app, BaseKey::Enter);
    for e in &mut app.left.files.entries {
        e.selected = matches!(e.info.name.as_str(), "tree" | "marked");
    }
    key(&mut app, BaseKey::F(5));
    assert!(!app.modal.is_empty(), "F5 should offer the destination");
    key(&mut app, BaseKey::Esc);
    assert!(app.job.is_none());
    assert!(!root.join("out/tree").exists());
    key(&mut app, BaseKey::F(5));
    key(&mut app, BaseKey::Enter);
    assert!(app.job.is_some());
    assert!(!rustcommander::jobs::step(&mut app));
    key(&mut app, BaseKey::Esc);
    let done = rustcommander::jobs::step(&mut app);
    assert!(done);
    rustcommander::actions::finish_if_done(&mut app, done);
    assert!(!root.join("out/tree").exists());
    assert_eq!(fs::read(root.join("out/marked")).unwrap(), b"original");
    key(&mut app, BaseKey::F(5));
    key(&mut app, BaseKey::Enter);
    let mut conflict = false;
    for _ in 0..100 {
        if app.job.as_ref().is_some_and(|j| j.paused()) {
            assert_eq!(fs::read(root.join("out/marked")).unwrap(), b"original");
            conflict = true;
            rustcommander::actions::poll_job_prompt(&mut app);
            key(&mut app, BaseKey::Enter);
        }
        let done = rustcommander::jobs::step(&mut app);
        rustcommander::actions::finish_if_done(&mut app, done);
        if done {
            break;
        }
    }
    assert!(conflict);
    assert_eq!(fs::read(root.join("out/marked")).unwrap(), b"marked");
    assert_eq!(
        fs::read(root.join("out/tree/sub/file")).unwrap(),
        b"tree/sub/file"
    );
    assert!(root.join("out/tree/empty").is_dir());
    assert!(!root.join("out/unused").exists());
    assert!(!root.join("out/outside").exists());
    fs::remove_dir_all(root.join("out/tree")).unwrap();
    fs::create_dir(root.join("unrelated")).unwrap();
    std::os::unix::fs::symlink("../unrelated", root.join("out/tree")).unwrap();
    app.left.files.position_on("tree");
    key(&mut app, BaseKey::F(5));
    key(&mut app, BaseKey::Enter);
    for _ in 0..100 {
        let done = rustcommander::jobs::step(&mut app);
        rustcommander::actions::finish_if_done(&mut app, done);
        if done {
            break;
        }
    }
    assert!(
        !app.modal.is_empty(),
        "a destination directory symlink must be rejected"
    );
    assert!(!root.join("unrelated/sub").exists());
    key(&mut app, BaseKey::Esc);
    fs::remove_file(root.join("out/tree")).unwrap();
    app.left.files.position_on("unused");
    key(&mut app, BaseKey::F(5));
    key(&mut app, BaseKey::Enter);
    assert!(app.job.is_some());
    assert!(!rustcommander::jobs::step(&mut app));
    fs::rename(root.join("out"), root.join("original-out")).unwrap();
    std::os::unix::fs::symlink("unrelated", root.join("out")).unwrap();
    for _ in 0..100 {
        let done = rustcommander::jobs::step(&mut app);
        rustcommander::actions::finish_if_done(&mut app, done);
        if done {
            break;
        }
    }
    assert!(
        !root.join("unrelated/unused").exists(),
        "a replaced destination root must stop extraction"
    );
}

#[test]
fn arclite_updates_zip_members_through_the_editor_and_passive_panel() {
    use std::io::{Read, Write};
    if child(
        "arclite_updates_zip_members_through_the_editor_and_passive_panel",
        |root, plugins| {
            assert!(Command::new("python3")
                .args([
                    "tools/build_linux_plugins.py",
                    "--plugin",
                    "arclite",
                    "--output"
                ])
                .arg(plugins)
                .status()
                .unwrap()
                .success());
            let mut zip = zip::ZipWriter::new(fs::File::create(root.join("archive")).unwrap());
            zip.set_comment("comment survives updates").unwrap();
            let options = zip::write::SimpleFileOptions::default();
            for (name, data) in [("inside/edit.txt", "original"), ("keep", "unchanged")] {
                zip.start_file(name, options).unwrap();
                zip.write_all(data.as_bytes()).unwrap();
            }
            let mut nested = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            nested.start_file("deep.txt", options).unwrap();
            nested.write_all(b"nested payload").unwrap();
            let nested = nested.finish().unwrap().into_inner();
            zip.start_file("inside/packed.zip", options).unwrap();
            zip.write_all(&nested).unwrap();
            zip.finish().unwrap();
            fs::create_dir_all(root.join("incoming/empty")).unwrap();
            fs::write(root.join("incoming/new"), "added").unwrap();
            fs::write(
                root.join("sample.7z"),
                include_bytes!("fixtures/archive_member.7z"),
            )
            .unwrap();
            use zip::unstable::write::FileOptionsExt;
            let mut encrypted =
                zip::ZipWriter::new(fs::File::create(root.join("locked.zip")).unwrap());
            encrypted
                .start_file(
                    "private.txt",
                    options.with_deprecated_encryption(b"fixture").unwrap(),
                )
                .unwrap();
            encrypted.write_all(b"private").unwrap();
            encrypted.finish().unwrap();
            fs::create_dir(root.join("bad")).unwrap();
            std::os::unix::fs::symlink("../archive", root.join("bad/link")).unwrap();
        },
    ) {
        return;
    }
    let root = std::env::current_dir().unwrap();
    let archive = root.join("archive");
    let contents = |path: &str| {
        let mut zip = zip::ZipArchive::new(fs::File::open(&archive).unwrap()).unwrap();
        assert_eq!(zip.comment(), b"comment survives updates");
        let mut text = String::new();
        zip.by_name(path)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        text
    };
    let mut app = App::boot();
    app.left.files.position_on("archive");
    key(&mut app, BaseKey::Enter);
    app.left.files.position_on("inside");
    key(&mut app, BaseKey::Enter);
    app.left.files.position_on("edit.txt");
    key(&mut app, BaseKey::F(4));
    input::on_input(&mut app, Input::Paste("edited ".into()));
    key(&mut app, BaseKey::F(2));
    assert_eq!(contents("inside/edit.txt"), "edited original");
    key(&mut app, BaseKey::F(10));
    app.left.files.position_on("packed.zip");
    key(&mut app, BaseKey::Enter);
    assert!(
        app.left
            .files
            .entries
            .iter()
            .any(|e| e.info.name == "deep.txt"),
        "Enter should mount an archive member"
    );
    app.left.files.position_on("deep.txt");
    key(&mut app, BaseKey::F(3));
    assert!(
        matches!(app.screens.last(), Some(Screen::Viewer(v)) if v.lines[0] == "nested payload")
    );
    key(&mut app, BaseKey::F(10));
    key(&mut app, BaseKey::Tab);
    app.right.files.position_on("incoming");
    key(&mut app, BaseKey::F(5));
    key(&mut app, BaseKey::Enter);
    assert!(
        matches!(app.modal.last(), Some(rustcommander::widgets::Modal::Ask(m)) if m.lines.join(" ").contains("Nested archives are read-only"))
    );
    key(&mut app, BaseKey::Esc);
    key(&mut app, BaseKey::Tab);
    app.go_parent();
    assert_eq!(app.left.files.current().unwrap().info.name, "packed.zip");

    key(&mut app, BaseKey::Tab);
    app.right.files.position_on("incoming");
    key(&mut app, BaseKey::F(5));
    key(&mut app, BaseKey::Enter);
    assert_eq!(contents("inside/incoming/new"), "added");
    assert_eq!(contents("keep"), "unchanged");
    assert!(zip::ZipArchive::new(fs::File::open(&archive).unwrap())
        .unwrap()
        .by_name("inside/incoming/empty/")
        .is_ok());
    assert!(app
        .left
        .files
        .entries
        .iter()
        .any(|e| e.info.name == "incoming"));
    fs::write(root.join("incoming/new"), "replacement").unwrap();
    key(&mut app, BaseKey::F(5));
    assert!(
        matches!(app.modal.last(), Some(rustcommander::widgets::Modal::Ask(m)) if m.lines.join(" ").contains("replaced"))
    );
    key(&mut app, BaseKey::Esc);
    assert_eq!(contents("inside/incoming/new"), "added");
    key(&mut app, BaseKey::F(5));
    key(&mut app, BaseKey::Enter);
    assert_eq!(contents("inside/incoming/new"), "replacement");
    let before = fs::read(&archive).unwrap();
    app.right.files.position_on("bad");
    key(&mut app, BaseKey::F(5));
    key(&mut app, BaseKey::Enter);
    assert!(!app.modal.is_empty());
    assert_eq!(fs::read(&archive).unwrap(), before);
    key(&mut app, BaseKey::Esc);
    key(&mut app, BaseKey::Tab);
    app.go_parent();
    app.go_parent();
    app.left.files.position_on("sample.7z");
    key(&mut app, BaseKey::Enter);
    let original = fs::read(root.join("sample.7z")).unwrap();
    key(&mut app, BaseKey::Tab);
    app.right.files.position_on("incoming");
    key(&mut app, BaseKey::F(5));
    key(&mut app, BaseKey::Enter);
    assert!(!app.modal.is_empty());
    assert_eq!(fs::read(root.join("sample.7z")).unwrap(), original);
    assert!(
        matches!(app.modal.last(), Some(rustcommander::widgets::Modal::Ask(m)) if m.lines.join(" ").contains("read-only"))
    );
    key(&mut app, BaseKey::Esc);
    key(&mut app, BaseKey::Tab);
    app.go_parent();
    app.left.files.position_on("locked.zip");
    key(&mut app, BaseKey::Enter);
    let encrypted = fs::read(root.join("locked.zip")).unwrap();
    key(&mut app, BaseKey::Tab);
    app.right.files.position_on("incoming");
    key(&mut app, BaseKey::F(5));
    key(&mut app, BaseKey::Enter);
    assert!(
        matches!(app.modal.last(), Some(rustcommander::widgets::Modal::Ask(m)) if m.lines.join(" ").contains("Encrypted ZIP"))
    );
    assert_eq!(fs::read(root.join("locked.zip")).unwrap(), encrypted);
    key(&mut app, BaseKey::Esc);
    key(&mut app, BaseKey::Tab);
    app.go_parent();
    app.left.files.position_on("archive");
    key(&mut app, BaseKey::Enter);
    fs::copy(&archive, root.join("replaced")).unwrap();
    fs::rename(root.join("replaced"), &archive).unwrap();
    key(&mut app, BaseKey::Tab);
    app.right.files.position_on("incoming");
    key(&mut app, BaseKey::F(5));
    key(&mut app, BaseKey::Enter);
    assert!(
        matches!(app.modal.last(), Some(rustcommander::widgets::Modal::Ask(m)) if m.lines.join(" ").contains("changed since opening"))
    );
    assert_eq!(fs::read(&archive).unwrap(), before);
}

#[test]
fn encrypted_zip_reads_prompt_without_exposing_or_remembering_the_password() {
    use std::io::Write;
    use zip::unstable::write::FileOptionsExt;
    if child_via(
        "encrypted_zip_reads_prompt_without_exposing_or_remembering_the_password",
        Some("tests/fixtures/archive_password.py"),
        |root, plugins| {
            assert!(Command::new("python3")
                .args([
                    "tools/build_linux_plugins.py",
                    "--plugin",
                    "arclite",
                    "--output"
                ])
                .arg(plugins)
                .status()
                .unwrap()
                .success());
            let mut zip = zip::ZipWriter::new(fs::File::create(root.join("private.zip")).unwrap());
            let opts = zip::write::SimpleFileOptions::default()
                .with_deprecated_encryption(b"archive-test-only")
                .unwrap();
            zip.start_file("member", opts).unwrap();
            zip.write_all(b"decrypted contents").unwrap();
            zip.finish().unwrap();
        },
    ) {
        return;
    }
    let mut app = App::boot();
    app.left.files.position_on("private.zip");
    key(&mut app, BaseKey::Enter);
    app.left.files.position_on("member");
    crossterm::terminal::enable_raw_mode().unwrap();
    for (n, error) in [Some("cancel"), Some("password"), None]
        .into_iter()
        .enumerate()
    {
        eprintln!("READ-ATTEMPT-{n}");
        key(&mut app, BaseKey::F(3));
        if let Some(expected) = error {
            assert!(
                matches!(app.modal.last(), Some(rustcommander::widgets::Modal::Ask(m)) if m.lines.join(" ").to_lowercase().contains(expected))
            );
            assert!(app.screens.is_empty());
            key(&mut app, BaseKey::Esc);
        } else {
            assert!(
                matches!(app.screens.last(), Some(Screen::Viewer(v)) if v.lines[0] == "decrypted contents")
            );
        }
    }
    crossterm::terminal::disable_raw_mode().unwrap();
}
