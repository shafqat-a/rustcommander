#![cfg(target_os = "linux")]
use rustcommander::{
    actions, input,
    jobs::{self, Job},
    keys::{BaseKey, Input, Key},
    widgets::Modal,
    App,
};
use std::{fs, path::PathBuf};
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!(
            "rc-delete-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn job(&self, name: &str, wipe: bool, trash: bool) -> App {
        let mut app = App::fresh(self.0.clone(), self.0.clone());
        let entry = app
            .left
            .files
            .entries
            .iter()
            .find(|e| e.info.name == name)
            .unwrap()
            .clone();
        app.job = Some(Job::Delete(jobs::plan_delete(&[entry], wipe, trash)));
        app
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn tick(app: &mut App) {
    let done = jobs::step(app);
    actions::finish_if_done(app, done);
    actions::poll_job_prompt(app);
}
fn press(app: &mut App, key: BaseKey) {
    input::on_input(app, Input::Key(Key::plain(key)));
}
#[test]
fn hardlink_wipe_prompts_before_data_changes_and_skip_keeps_both_names() {
    let f = Fixture::new();
    let a = f.0.join("a");
    fs::write(&a, "keep").unwrap();
    fs::hard_link(&a, f.0.join("b")).unwrap();
    let mut app = f.job("a", true, false);
    tick(&mut app);
    assert!(matches!(app.modal.last(), Some(Modal::Ask(_))));
    assert_eq!(fs::read(&a).unwrap(), b"keep");
    press(&mut app, BaseKey::Char('s'));
    for _ in 0..4 {
        tick(&mut app);
    }
    assert_eq!(fs::read(&a).unwrap(), b"keep");
    assert_eq!(fs::read(f.0.join("b")).unwrap(), b"keep");
}
#[test]
fn directory_delete_expands_before_removing_children_and_cancel_stops_it() {
    let f = Fixture::new();
    let dir = f.0.join("tree");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("leaf"), "keep").unwrap();
    let mut app = f.job("tree", false, false);
    tick(&mut app);
    assert!(dir.join("leaf").exists());
    press(&mut app, BaseKey::Esc);
    tick(&mut app);
    assert!(dir.join("leaf").exists());
}

#[test]
fn folder_information_reports_allocated_bytes_once_per_inode_and_counts_directory_links() {
    use std::os::unix::fs::{symlink, MetadataExt};
    let f = Fixture::new();
    let root = f.0.join("tree");
    fs::create_dir(&root).unwrap();
    fs::create_dir(root.join("empty")).unwrap();
    symlink("empty", root.join("alias")).unwrap();
    fs::write(root.join("one"), "data").unwrap();
    fs::hard_link(root.join("one"), root.join("two")).unwrap();
    let allocated = fs::metadata(root.join("one")).unwrap().blocks() * 512;
    let mut app = App::fresh(f.0.clone(), f.0.clone());
    app.job = Some(Job::Count(jobs::plan_count(root)));
    for _ in 0..6 {
        tick(&mut app);
    }
    let Some(Modal::Ask(message)) = app.modal.last() else {
        panic!("missing statistics")
    };
    let text = message.lines.join("\n");
    assert!(
        text.contains("2 directories") && text.contains("2 files") && text.contains("8 bytes"),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            "{} bytes allocated",
            rustcommander::interf::thousands(allocated)
        )),
        "{text}"
    );
}

#[test]
fn replacing_scanned_directory_with_link_preserves_an_external_name_for_the_same_inode() {
    let f = Fixture::new();
    let tree = f.0.join("tree");
    let outside = f.0.join("outside");
    fs::create_dir(&tree).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(tree.join("leaf"), "keep").unwrap();
    fs::hard_link(tree.join("leaf"), outside.join("leaf")).unwrap();
    let mut app = f.job("tree", false, false);
    tick(&mut app);
    fs::rename(&tree, f.0.join("original")).unwrap();
    std::os::unix::fs::symlink(&outside, &tree).unwrap();
    tick(&mut app);
    assert!(outside.join("leaf").exists());
    assert!(matches!(app.modal.last(), Some(Modal::Ask(_))));
}
#[test]
fn approved_wipe_is_cancellable_between_blocks_and_truncates_other_names_only_after_completion() {
    let f = Fixture::new();
    let source = f.0.join("a");
    let alias = f.0.join("b");
    fs::write(&source, vec![0x7b; 160000]).unwrap();
    fs::hard_link(&source, &alias).unwrap();
    let mut app = f.job("a", true, false);
    tick(&mut app);
    press(&mut app, BaseKey::Enter);
    tick(&mut app);
    let partial = fs::read(&alias).unwrap();
    assert_eq!(partial[0], 0);
    assert_eq!(*partial.last().unwrap(), 0x7b);
    press(&mut app, BaseKey::Esc);
    tick(&mut app);
    assert!(source.exists());
    let mut app = f.job("a", true, false);
    tick(&mut app);
    press(&mut app, BaseKey::Enter);
    for _ in 0..10 {
        tick(&mut app);
    }
    assert!(!source.exists());
    assert_eq!(fs::metadata(alias).unwrap().len(), 0);
}

#[test]
fn sparse_wipe_finishes_without_allocating_or_writing_holes() {
    use std::os::unix::fs::FileExt;
    let f = Fixture::new();
    let path = f.0.join("sparse");
    let file = fs::File::create(&path).unwrap();
    file.set_len(1 << 30).unwrap();
    file.write_all_at(b"tail", (1 << 30) - 4).unwrap();
    drop(file);
    let mut app = f.job("sparse", true, false);
    for _ in 0..8 {
        tick(&mut app);
    }
    assert!(
        !path.exists(),
        "one allocated extent should finish in eight ticks"
    );
}

#[test]
fn retry_after_restoring_same_file_resumes_then_processes_remaining_items() {
    let f = Fixture::new();
    for p in ["first", "next"] {
        fs::write(f.0.join(p), "x").unwrap();
    }
    let mut app = App::fresh(f.0.clone(), f.0.clone());
    let entries: Vec<_> = ["first", "next"]
        .iter()
        .map(|n| {
            app.left
                .files
                .entries
                .iter()
                .find(|e| &e.info.name == n)
                .unwrap()
                .clone()
        })
        .collect();
    app.job = Some(Job::Delete(jobs::plan_delete(&entries, false, false)));
    fs::rename(f.0.join("first"), f.0.join("hold")).unwrap();
    tick(&mut app);
    assert!(matches!(app.modal.last(), Some(Modal::Ask(_))));
    fs::rename(f.0.join("hold"), f.0.join("first")).unwrap();
    press(&mut app, BaseKey::Enter);
    for _ in 0..6 {
        tick(&mut app);
    }
    assert!(!f.0.join("first").exists());
    assert!(!f.0.join("next").exists());
}

#[test]
fn failed_recycle_allows_permanent_deletion_only_for_the_confirmed_item() {
    let f = Fixture::new();
    if std::env::var_os("RC_RECYCLE_FALLBACK_TEST").is_none() {
        let blocker = f.0.join("not-a-directory");
        fs::write(&blocker, "x").unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "failed_recycle_allows_permanent_deletion_only_for_the_confirmed_item",
            ])
            .env("RC_RECYCLE_FALLBACK_TEST", "1")
            .env("XDG_DATA_HOME", &blocker)
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    for p in ["first", "next"] {
        fs::write(f.0.join(p), "x").unwrap();
    }
    let mut app = App::fresh(f.0.clone(), f.0.clone());
    let entries: Vec<_> = ["first", "next"]
        .iter()
        .map(|n| {
            app.left
                .files
                .entries
                .iter()
                .find(|e| &e.info.name == n)
                .unwrap()
                .clone()
        })
        .collect();
    app.job = Some(Job::Delete(jobs::plan_delete(&entries, false, true)));
    tick(&mut app);
    assert!(matches!(app.modal.last(),Some(Modal::Ask(m)) if m.title=="Cannot recycle"));
    press(&mut app, BaseKey::Enter);
    tick(&mut app);
    tick(&mut app);
    assert!(!f.0.join("first").exists());
    assert!(f.0.join("next").exists());
    assert!(matches!(app.modal.last(),Some(Modal::Ask(m)) if m.title=="Cannot recycle"));
    press(&mut app, BaseKey::Esc);
    tick(&mut app);
    assert!(f.0.join("next").exists());
}

#[test]
fn delete_show_total_counts_before_removal_and_reports_file_percentage() {
    let f = Fixture::new();
    let dir = f.0.join("dir");
    fs::create_dir(&dir).unwrap();
    for p in ["a", "b"] {
        fs::write(dir.join(p), "x").unwrap();
    }
    let mut app = App::fresh(f.0.clone(), f.0.clone());
    app.config.interface.del_show_total = true;
    app.config.confirm_delete = false;
    app.config.confirmations.delete_folder = false;
    app.config.use_trash = false;
    app.left.files.position_on("dir");
    press(&mut app, BaseKey::F(8));
    tick(&mut app);
    assert!(dir.join("a").exists());
    assert!(dir.join("b").exists());
    let line = app.job.as_ref().unwrap().line();
    assert!(line.contains("0/3"), "{line}");
    for _ in 0..10 {
        tick(&mut app);
    }
    assert!(!dir.exists());
}

#[test]
fn f3_folder_information_follows_configured_directory_links_and_stops_cycles() {
    let f = Fixture::new();
    let root = f.0.join("tree");
    let other = f.0.join("other");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&other).unwrap();
    std::os::unix::fs::symlink(&other, root.join("link")).unwrap();
    std::os::unix::fs::symlink(&root, other.join("back")).unwrap();
    fs::write(other.join("file"), "data").unwrap();
    for (follow, expected) in [(false, "0 files"), (true, "1 files")] {
        let mut app = App::fresh(f.0.clone(), f.0.clone());
        app.config.system.scan_junction = follow;
        app.left.files.position_on("tree");
        press(&mut app, BaseKey::F(3));
        for _ in 0..8 {
            tick(&mut app);
        }
        let Some(Modal::Ask(message)) = app.modal.last() else {
            panic!("scan did not finish")
        };
        assert!(
            message.lines.iter().any(|s| s == expected),
            "{:?}",
            message.lines
        );
    }
}

#[test]
fn nested_folder_skip_preserves_its_parent_and_readonly_skip_all_continues_other_files() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    let root = f.0.join("tree");
    fs::create_dir_all(root.join("nested")).unwrap();
    fs::write(root.join("nested/keep"), "keep").unwrap();
    for p in ["ro1", "ro2", "normal"] {
        let path = root.join(p);
        fs::write(&path, "x").unwrap();
        if p.starts_with("ro") {
            fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
        }
    }
    let mut app = App::fresh(f.0.clone(), f.0.clone());
    app.left.files.select_mask("tree", true, true);
    app.config.confirm_delete = false;
    app.config.use_trash = false;
    app.config.confirmations.ro = true;
    app.config.confirmations.delete_folder = true;
    press(&mut app, BaseKey::F(8));
    let mut folders = 0;
    let mut readonly = 0;
    for _ in 0..32 {
        tick(&mut app);
        if let Some(Modal::Ask(m)) = app.modal.last() {
            match m.title.as_str() {
                "Nonempty directory" => {
                    folders += 1;
                    let key = if folders == 1 {
                        BaseKey::Enter
                    } else {
                        BaseKey::Char('s')
                    };
                    press(&mut app, key);
                }
                "Read-only file" => {
                    readonly += 1;
                    press(&mut app, BaseKey::Char('k'));
                }
                title => panic!("{title}"),
            }
        }
        if app.job.is_none() {
            break;
        }
    }
    assert_eq!((folders, readonly), (2, 1));
    assert!(
        root.join("nested/keep").exists() && root.join("ro1").exists() && root.join("ro2").exists()
    );
    assert!(!root.join("normal").exists());
    assert!(app.left.files.is_selected_name("tree"));
}

#[test]
fn linux_wipe_primitive_truncates_a_linked_regular_file_and_unlinks_symlinks_themselves() {
    let f = Fixture::new();
    let first = f.0.join("first");
    let other = f.0.join("other");
    let link = f.0.join("link");
    fs::write(&first, "data").unwrap();
    fs::hard_link(&first, &other).unwrap();
    std::os::unix::fs::symlink(&first, &link).unwrap();
    rustcommander::platform::fs::wipe(&link).unwrap();
    assert_eq!(fs::read(&first).unwrap(), b"data");
    rustcommander::platform::fs::wipe(&first).unwrap();
    assert_eq!(fs::metadata(&other).unwrap().len(), 0);
}

#[test]
fn wipe_progress_renders_per_file_bar_and_separate_total_bar() {
    use ratatui::{buffer::Buffer, layout::Rect};
    let f = Fixture::new();
    let p = f.0.join("large");
    fs::write(&p, vec![1; 131072]).unwrap();
    let mut app = App::fresh(f.0.clone(), f.0.clone());
    app.cols = 96;
    app.rows = 26;
    app.config.interface.del_show_total = true;
    app.config.confirm_delete = false;
    app.left.files.position_on("large");
    let mut wipe = Key::plain(BaseKey::Delete);
    wipe.alt = true;
    input::on_input(&mut app, Input::Key(wipe));
    tick(&mut app);
    let rect = Rect::new(0, 0, app.cols, app.rows);
    let mut b = Buffer::empty(rect);
    rustcommander::draw::render(&app, rect, &mut b);
    let rows: Vec<String> = (0..app.rows)
        .map(|y| (0..app.cols).map(|x| b[(x, y)].symbol()).collect())
        .collect();
    assert!(
        rows.iter().any(|r| r.contains("50%") && r.contains('█')),
        "{rows:?}"
    );
    assert!(rows.iter().any(|r| r.contains("0%") && !r.contains("50%")));
}

#[test]
fn replacing_file_while_initial_confirmation_is_open_keeps_replacement() {
    let f = Fixture::new();
    let path = f.0.join("first");
    fs::write(&path, "old").unwrap();
    let mut app = App::fresh(f.0.clone(), f.0.clone());
    app.config.use_trash = false;
    app.config.confirm_delete = true;
    app.left.files.position_on("first");
    press(&mut app, BaseKey::F(8));
    fs::rename(&path, f.0.join("old")).unwrap();
    fs::write(&path, "replacement").unwrap();
    press(&mut app, BaseKey::Enter);
    tick(&mut app);
    assert_eq!(fs::read(path).unwrap(), b"replacement");
    assert!(matches!(app.modal.last(), Some(Modal::Ask(_))));
}
#[test]
fn recycle_confirmation_identifies_link_target_and_action_without_touching_referent() {
    let f = Fixture::new();
    fs::write(f.0.join("target"), "keep").unwrap();
    std::os::unix::fs::symlink("target", f.0.join("alias")).unwrap();
    let mut app = App::fresh(f.0.clone(), f.0.clone());
    app.config.use_trash = true;
    app.config.confirm_delete = true;
    app.left.files.position_on("alias");
    press(&mut app, BaseKey::F(8));
    let Some(Modal::Ask(m)) = app.modal.last() else {
        panic!("missing confirmation")
    };
    assert!(m.lines.iter().any(|line| line.contains("target")));
    assert_eq!(m.buttons[0], "&Recycle");
    press(&mut app, BaseKey::Esc);
    assert_eq!(fs::read(f.0.join("target")).unwrap(), b"keep");
}
