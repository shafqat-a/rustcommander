use rustcommander::{
    App, actions, input, jobs,
    keys::{BaseKey, Input, Key},
    state::Screen,
    widgets::Modal,
};
use std::path::PathBuf;

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "rc-find-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn app(&self) -> App {
        App::fresh(self.0.clone(), self.0.clone())
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn press(app: &mut App, base: BaseKey) {
    input::on_input(app, Input::Key(Key::plain(base)));
}
fn open(app: &mut App) {
    input::on_input(
        app,
        Input::Key(Key {
            base: BaseKey::F(7),
            alt: true,
            shift: false,
            ctrl: false,
        }),
    );
    assert!(matches!(app.modal.last(),Some(Modal::Dialog(d)) if d.id=="find"));
}
fn mnemonic(app: &mut App, ch: char) {
    input::on_input(
        app,
        Input::Key(Key {
            base: BaseKey::Char(ch),
            ctrl: false,
            alt: true,
            shift: false,
        }),
    );
}
fn finish(app: &mut App) {
    for _ in 0..4096 {
        if app.job.is_none() {
            return;
        }
        let done = jobs::step(app);
        actions::finish_if_done(app, done);
    }
    panic!("find job did not terminate");
}
fn results(app: &App) -> &rustcommander::findfile::FindSession {
    let Some(Screen::Find(session)) = app.screens.last() else {
        panic!("expected search results");
    };
    session
}

#[test]
fn archive_choice_survives_reopening_and_files_are_scanned_before_subdirectories() {
    let f = Fixture::new();
    std::fs::create_dir(f.0.join("nested")).unwrap();
    std::fs::write(f.0.join("nested/child"), b"text").unwrap();
    std::fs::write(f.0.join("sample.zip"), b"not an archive").unwrap();
    let mut app = f.app();
    open(&mut app);
    mnemonic(&mut app, 'a');
    press(&mut app, BaseKey::Enter);
    finish(&mut app);
    let names: Vec<_> = results(&app).hits.iter().map(|h| h.name.as_str()).collect();
    assert_eq!(names, ["sample.zip", "nested", "child"]);
    press(&mut app, BaseKey::Esc);
    open(&mut app);
    let Some(Modal::Dialog(d)) = app.modal.last() else {
        unreachable!()
    };
    assert_eq!(d.checks().get(1), Some(&true));
    mnemonic(&mut app, 'a');
    press(&mut app, BaseKey::Esc);
    open(&mut app);
    let Some(Modal::Dialog(d)) = app.modal.last() else {
        unreachable!()
    };
    assert_eq!(d.checks().get(1), Some(&true));
}

#[test]
fn content_search_finds_utf8_across_block_boundaries_and_excludes_folders() {
    let f = Fixture::new();
    std::fs::create_dir(f.0.join("folder")).unwrap();
    let mut content = vec![b'z'; (2 * 1024 * 1024) + 65535];
    content.extend("Éclair".as_bytes());
    std::fs::write(f.0.join("large"), content).unwrap();
    let mut app = f.app();
    open(&mut app);
    press(&mut app, BaseKey::Tab);
    input::on_input(&mut app, Input::Paste("éCLAIR".into()));
    press(&mut app, BaseKey::Enter);
    finish(&mut app);
    assert_eq!(
        results(&app)
            .hits
            .iter()
            .map(|h| h.name.as_str())
            .collect::<Vec<_>>(),
        ["large"]
    );
    press(&mut app, BaseKey::Enter);
    assert_eq!(
        app.active_side().files.current().unwrap().info.name,
        "large"
    );
}

#[cfg(unix)]
#[test]
fn linked_folders_stop_at_ancestor_cycles_and_can_be_excluded() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let other = Fixture::new();
    std::fs::write(other.0.join("target"), b"").unwrap();
    symlink(&other.0, f.0.join("link")).unwrap();
    symlink(&f.0, other.0.join("loop")).unwrap();
    let mut app = f.app();
    open(&mut app);
    press(&mut app, BaseKey::Enter);
    finish(&mut app);
    assert_eq!(
        results(&app)
            .hits
            .iter()
            .filter(|h| h.name == "target")
            .count(),
        1
    );
    press(&mut app, BaseKey::Esc);
    open(&mut app);
    mnemonic(&mut app, 'l');
    press(&mut app, BaseKey::Enter);
    finish(&mut app);
    assert!(results(&app).hits.iter().all(|h| h.name != "target"));
}

fn scope(app: &mut App, index: usize) {
    for _ in 0..7 {
        press(app, BaseKey::Tab);
    }
    input::on_input(
        app,
        Input::Key(Key {
            base: BaseKey::Down,
            ctrl: true,
            shift: false,
            alt: false,
        }),
    );
    press(app, BaseKey::Home);
    for _ in 0..index {
        press(app, BaseKey::Down);
    }
    press(app, BaseKey::Enter);
    press(app, BaseKey::Enter);
}

#[test]
fn current_only_and_selected_folders_use_the_saved_scope_and_preserve_marks() {
    let f = Fixture::new();
    for dir in ["marked", "other"] {
        std::fs::create_dir(f.0.join(dir)).unwrap();
        std::fs::write(f.0.join(dir).join("inside"), b"").unwrap();
    }
    std::fs::write(f.0.join("outside"), b"").unwrap();
    let mut app = f.app();
    app.left.files.position_on("marked");
    app.left.files.toggle_select(true);
    open(&mut app);
    scope(&mut app, 5);
    finish(&mut app);
    assert!(results(&app).hits.iter().all(|h| h.dir == f.0));
    assert_eq!(results(&app).hits.len(), 3);
    press(&mut app, BaseKey::Enter);
    assert_eq!(app.left.files.real_selected_count(), 1);
    open(&mut app);
    scope(&mut app, 6);
    finish(&mut app);
    let hits = &results(&app).hits;
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].path, f.0.join("marked/inside"));
}

#[test]
fn results_scroll_and_stopping_a_live_search_preserves_completed_hits() {
    let f = Fixture::new();
    for n in 0..70 {
        std::fs::write(f.0.join(format!("row-{n}")), b"").unwrap();
    }
    let mut app = f.app();
    input::on_input(&mut app, Input::Resize(60, 12));
    open(&mut app);
    press(&mut app, BaseKey::Enter);
    for _ in 0..25 {
        assert!(!jobs::step(&mut app));
    }
    let partial = results(&app).hits.len();
    assert!(partial > 1 && partial < 70);
    press(&mut app, BaseKey::Esc);
    finish(&mut app);
    assert_eq!(results(&app).hits.len(), partial);
    assert!(!results(&app).scanning);
    press(&mut app, BaseKey::End);
    assert_eq!(results(&app).cursor, partial - 1);
    assert!(results(&app).scroll > 0);
    press(&mut app, BaseKey::PageUp);
    assert!(results(&app).cursor < partial - 1);
}

#[test]
fn negated_search_returns_only_files_without_text_and_remembers_the_option() {
    let f = Fixture::new();
    std::fs::write(f.0.join("yes"), "value").unwrap();
    std::fs::write(f.0.join("no"), "different").unwrap();
    std::fs::create_dir(f.0.join("empty-dir")).unwrap();
    let mut app = f.app();
    open(&mut app);
    press(&mut app, BaseKey::Tab);
    input::on_input(&mut app, Input::Paste("value".into()));
    mnemonic(&mut app, 'n');
    press(&mut app, BaseKey::Enter);
    finish(&mut app);
    assert_eq!(
        results(&app)
            .hits
            .iter()
            .map(|h| h.name.as_str())
            .collect::<Vec<_>>(),
        ["no"]
    );
    press(&mut app, BaseKey::Esc);
    open(&mut app);
    let Some(Modal::Dialog(d)) = app.modal.last() else {
        unreachable!()
    };
    assert_eq!(d.checks().get(4), Some(&true));
}

#[test]
fn accepted_mask_survives_cancel_and_invalid_mask_keeps_the_editable_draft() {
    let f = Fixture::new();
    std::fs::write(f.0.join("example.log"), "").unwrap();
    let mut app = f.app();
    open(&mut app);
    input::on_input(
        &mut app,
        Input::Key(Key {
            base: BaseKey::Char('a'),
            ctrl: true,
            alt: false,
            shift: false,
        }),
    );
    input::on_input(&mut app, Input::Paste("*.log".into()));
    press(&mut app, BaseKey::Enter);
    finish(&mut app);
    assert_eq!(results(&app).mask, "*.log");
    press(&mut app, BaseKey::Esc);
    open(&mut app);
    input::on_input(
        &mut app,
        Input::Key(Key {
            base: BaseKey::Char('a'),
            ctrl: true,
            alt: false,
            shift: false,
        }),
    );
    input::on_input(&mut app, Input::Paste("<undefined-mask-group>".into()));
    press(&mut app, BaseKey::Enter);
    assert!(matches!(app.modal.last(), Some(Modal::Ask(_))));
    press(&mut app, BaseKey::Esc);
    assert!(matches!(app.modal.last(),Some(Modal::Dialog(d)) if d.id=="find"));
    press(&mut app, BaseKey::Esc);
    open(&mut app);
    press(&mut app, BaseKey::Enter);
    finish(&mut app);
    assert_eq!(results(&app).mask, "*.log");
}

#[test]
fn from_root_search_starts_at_the_containing_volume_not_the_active_subfolder() {
    let f = Fixture::new();
    let inner = f.0.join("inside");
    std::fs::create_dir(&inner).unwrap();
    std::fs::write(f.0.join("top"), b"").unwrap();
    let mut app = App::fresh(inner.clone(), inner);
    app.tree_mount_roots = Some(vec![f.0.clone()]);
    open(&mut app);
    scope(&mut app, 3);
    finish(&mut app);
    assert!(results(&app).hits.iter().any(|h| h.path == f.0.join("top")));
}

#[test]
fn path_scope_is_nonrecursive_and_scope_preferences_round_trip_through_setup() {
    let f = Fixture::new();
    if std::env::var_os("RC_FIND_PATH_CHILD").is_none() {
        let other = Fixture::new();
        let profile = Fixture::new();
        std::fs::create_dir(f.0.join("nested")).unwrap();
        std::fs::write(f.0.join("nested/hidden"), b"").unwrap();
        std::fs::write(f.0.join("one"), b"").unwrap();
        std::fs::write(other.0.join("two"), b"").unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "path_scope_is_nonrecursive_and_scope_preferences_round_trip_through_setup",
            ])
            .env("RC_FIND_PATH_CHILD", "1")
            .env("XDG_CONFIG_HOME", &profile.0)
            .env("XDG_CACHE_HOME", &profile.0)
            .env("XDG_DATA_HOME", &profile.0)
            .env("PATH", std::env::join_paths([&f.0, &other.0]).unwrap())
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let mut app = f.app();
    open(&mut app);
    scope(&mut app, 2);
    finish(&mut app);
    let mut names = results(&app)
        .hits
        .iter()
        .map(|h| h.name.as_str())
        .collect::<Vec<_>>();
    names.sort();
    assert_eq!(names, ["nested", "one", "two"]);
    app.config.save().unwrap();
    let mut app = App::boot();
    open(&mut app);
    press(&mut app, BaseKey::Enter);
    finish(&mut app);
    let mut names = results(&app)
        .hits
        .iter()
        .map(|h| h.name.as_str())
        .collect::<Vec<_>>();
    names.sort();
    assert_eq!(names, ["nested", "one", "two"]);
}

#[test]
fn live_search_renders_the_results_without_covering_them_with_a_second_job_window() {
    let f = Fixture::new();
    std::fs::write(f.0.join("visible-row"), b"text").unwrap();
    let mut app = f.app();
    open(&mut app);
    press(&mut app, BaseKey::Enter);
    while results(&app).hits.is_empty() {
        assert!(!jobs::step(&mut app));
    }
    let area = ratatui::layout::Rect::new(0, 0, 80, 24);
    let mut buffer = ratatui::buffer::Buffer::empty(area);
    rustcommander::draw::render(&app, area, &mut buffer);
    let content = buffer
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>();
    assert!(content.contains("visible-row") && content.contains("1 hits"));
    assert!(!content.contains('┌'));
    press(&mut app, BaseKey::F(3));
    assert!(matches!(app.screens.last(), Some(Screen::Viewer(_))));
    finish(&mut app);
    press(&mut app, BaseKey::Esc);
    assert_eq!(results(&app).hits.len(), 1);
}

#[test]
fn missing_explicit_root_reports_an_error_while_vanished_subdirectories_are_skipped() {
    let f = Fixture::new();
    let mut app = f.app();
    open(&mut app);
    press(&mut app, BaseKey::Tab);
    press(&mut app, BaseKey::Tab);
    input::on_input(
        &mut app,
        Input::Key(Key {
            base: BaseKey::Char('a'),
            ctrl: true,
            alt: false,
            shift: false,
        }),
    );
    input::on_input(
        &mut app,
        Input::Paste(f.0.join("missing-root").display().to_string()),
    );
    press(&mut app, BaseKey::Enter);
    finish(&mut app);
    assert!(
        matches!(app.modal.last(), Some(Modal::Ask(m)) if m.lines.iter().any(|s|s.contains("missing-root")))
    );
    press(&mut app, BaseKey::Esc);
    press(&mut app, BaseKey::Esc);
    std::fs::create_dir(f.0.join("vanished")).unwrap();
    std::fs::create_dir(f.0.join("survives")).unwrap();
    std::fs::write(f.0.join("survives/keep"), b"").unwrap();
    open(&mut app);
    press(&mut app, BaseKey::Enter);
    while !results(&app).hits.iter().any(|h| h.name == "vanished") {
        assert!(!jobs::step(&mut app));
    }
    std::fs::remove_dir(f.0.join("vanished")).unwrap();
    finish(&mut app);
    assert!(app.modal.is_empty());
    assert!(results(&app).hits.iter().any(|h| h.name == "keep"));
}
