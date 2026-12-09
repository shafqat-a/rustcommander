use rustcommander::{
    actions,
    dialog::Control,
    input::on_input,
    keys::{BaseKey, Input, Key},
    platform::{env, fs},
    widgets::Modal,
    App,
};
use std::path::{Path, PathBuf};
struct Fixture {
    root: PathBuf,
    left: PathBuf,
    right: PathBuf,
    app: App,
}
impl Fixture {
    fn new() -> Self {
        let root = env::temp_dir().join(format!(
            "rc-link-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let left = root.join("source");
        let right = root.join("target panel");
        fs::create_dir(&left).unwrap();
        fs::create_dir(&right).unwrap();
        fs::write_bytes(&left.join("a & file"), b"one").unwrap();
        fs::write_bytes(&left.join("b"), b"two").unwrap();
        fs::create_dir(&left.join("dir")).unwrap();
        let mut app = App::fresh(left.clone(), right.clone());
        app.tree_mount_roots = Some(vec![left.clone(), right.clone()]);
        app.tree_cache_dir = Some(root.join("private-cache"));
        Self {
            root,
            left,
            right,
            app,
        }
    }
    fn open(&mut self, name: &str) {
        self.app.left.files.position_on(name);
        on_input(
            &mut self.app,
            Input::Key(Key {
                base: BaseKey::F(6),
                alt: true,
                ctrl: false,
                shift: false,
            }),
        );
    }
    fn key(&mut self, k: BaseKey) {
        on_input(&mut self.app, Input::Key(Key::plain(k)));
    }
    fn paste(&mut self, s: &str) {
        on_input(&mut self.app, Input::Paste(s.into()));
    }
    fn mode(&mut self, n: usize) {
        self.key(BaseKey::Tab);
        self.key(BaseKey::F(4));
        self.key(BaseKey::Home);
        for _ in 0..n {
            self.key(BaseKey::Down);
        }
        self.key(BaseKey::Enter);
        self.key(BaseKey::Enter);
    }
    fn defaults(&self) -> (String, usize) {
        let Some(Modal::Dialog(d)) = self.app.modal.last() else {
            panic!("expected typed Link dialog")
        };
        let edit = d
            .items()
            .find_map(|(_, i)| {
                if let Control::Edit(e) = &i.control {
                    Some(e.text.clone())
                } else {
                    None
                }
            })
            .unwrap();
        let combo = d
            .items()
            .find_map(|(_, i)| {
                if let Control::Combo(c) = &i.control {
                    assert_eq!(c.items.len(), 5);
                    Some(c.selected)
                } else {
                    None
                }
            })
            .unwrap();
        (edit, combo)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_tree(&self.root).unwrap();
    }
}
#[test]
fn alt_f6_and_files_menu_default_to_passive_directory_and_file_hard_link() {
    let mut f = Fixture::new();
    f.open("a & file");
    assert_eq!(f.defaults(), (format!("{}/", f.right.display()), 0));
    f.key(BaseKey::Esc);
    actions::run_menu(&mut f.app, "link");
    f.key(BaseKey::Enter);
    fs::write_bytes(&f.right.join("a & file"), b"shared").unwrap();
    assert_eq!(fs::read_bytes(&f.left.join("a & file")).unwrap(), b"shared");
    f.app.right.visible = false;
    f.open("b");
    assert_eq!(f.defaults(), ("b".into(), 0));
    f.key(BaseKey::Enter);
    assert!(matches!(f.app.modal.last(), Some(Modal::Ask(_))));
    assert_eq!(fs::read_bytes(&f.left.join("b")).unwrap(), b"two");
}
#[test]
fn selected_hard_links_stop_on_collision_and_keep_unfinished_marks() {
    let mut f = Fixture::new();
    for n in ["a & file", "b"] {
        f.app.left.files.position_on(n);
        f.app.left.files.toggle_select(false);
    }
    fs::write_bytes(&f.right.join("b"), b"original").unwrap();
    f.open("..");
    f.key(BaseKey::Enter);
    assert!(matches!(f.app.modal.last(), Some(Modal::Ask(_))));
    assert_eq!(fs::read_bytes(&f.right.join("a & file")).unwrap(), b"one");
    assert_eq!(fs::read_bytes(&f.right.join("b")).unwrap(), b"original");
    assert_eq!(f.app.left.files.selected_snapshot(), vec!["b"]);
}
#[test]
fn explicit_symlink_kinds_and_dangling_destinations_preserve_targets() {
    let mut f = Fixture::new();
    for (i, name) in [(2, "auto"), (3, "file link"), (4, "folder link")] {
        f.open("b");
        f.paste(name);
        f.mode(i);
        assert_eq!(
            std::fs::read_link(f.left.join(name)).unwrap(),
            f.left.join("b")
        );
    }
    fs::symlink(Path::new("missing"), &f.right.join("occupied"), false).unwrap();
    f.open("b");
    f.paste(&f.right.join("occupied").to_string_lossy().to_string());
    f.mode(2);
    assert_eq!(
        std::fs::read_link(f.right.join("occupied")).unwrap(),
        Path::new("missing")
    );
    assert!(matches!(f.app.modal.last(), Some(Modal::Ask(_))));
}
#[test]
fn junction_is_reported_without_creating_parent_and_parent_row_is_inert() {
    let mut f = Fixture::new();
    f.open("..");
    assert!(f.app.modal.is_empty());
    f.open("dir");
    assert_eq!(f.defaults().1, 1);
    f.paste("new/junction");
    f.key(BaseKey::Enter);
    assert!(!f.left.join("new").exists());
    assert!(matches!(f.app.modal.last(), Some(Modal::Ask(_))));
}

#[test]
fn folder_hard_link_mode_builds_directories_and_shares_files_without_following_directory_symlinks()
{
    let mut f = Fixture::new();
    let sub = f.left.join("dir/nested");
    fs::create_dir(&sub).unwrap();
    fs::write_bytes(&sub.join("content"), b"sample").unwrap();
    fs::symlink(Path::new(".."), &sub.join("loop"), true).unwrap();
    f.open("dir");
    f.mode(0);
    assert!(f.app.modal.is_empty());
    fs::write_bytes(&f.right.join("dir/nested/content"), b"same inode").unwrap();
    assert_eq!(fs::read_bytes(&sub.join("content")).unwrap(), b"same inode");
    assert_eq!(
        std::fs::read_link(f.right.join("dir/nested/loop")).unwrap(),
        Path::new("..")
    );
    f.open("dir");
    f.paste("dir/new/deeper");
    f.mode(0);
    assert!(matches!(f.app.modal.last(), Some(Modal::Ask(_))));
    assert!(!f.left.join("dir/new").exists());
}

#[test]
fn quoted_multiple_destinations_resolve_from_source_and_virtual_panels_stay_inert() {
    let mut f = Fixture::new();
    f.open("b");
    f.paste(r#""first; set/b one";"second, set/b two""#);
    on_input(
        &mut f.app,
        Input::Key(Key {
            base: BaseKey::Char('m'),
            alt: true,
            ctrl: false,
            shift: false,
        }),
    );
    f.key(BaseKey::Enter);
    assert!(f.app.config.multi_copy);
    for p in ["first; set/b one", "second, set/b two"] {
        assert_eq!(fs::read_bytes(&f.left.join(p)).unwrap(), b"two");
    }
    f.app.right.files.place = rustcommander::filelist::Place::Archive {
        path: f.right.join("fake.zip"),
        prefix: String::new(),
    };
    f.open("b");
    assert!(f.app.modal.is_empty());
    f.app.right.files.place = rustcommander::filelist::Place::Dir(f.right.clone());
    f.app.left.view = rustcommander::state::PanelView::Info;
    f.open("b");
    assert!(f.app.modal.is_empty());
}
#[test]
fn tree_link_uses_selected_folder_and_copy_filter_matches_selected_source_rows() {
    use rustcommander::filefilterparams::{FileFilterParams, FilterArea, FFF_INCLUDE};
    let mut f = Fixture::new();
    let mut rule = FileFilterParams::default();
    rule.set_mask(true, "b");
    rule.set_flags(FilterArea::Copy, FFF_INCLUDE);
    std::sync::Arc::make_mut(&mut f.app.config.panel_filters)
        .rules
        .push(rule);
    for n in ["a & file", "b"] {
        f.app.left.files.position_on(n);
        f.app.left.files.toggle_select(false);
    }
    f.open("..");
    on_input(
        &mut f.app,
        Input::Key(Key {
            base: BaseKey::Char('u'),
            alt: true,
            ctrl: false,
            shift: false,
        }),
    );
    f.key(BaseKey::Enter);
    assert!(f.right.join("b").exists());
    assert!(!f.right.join("a & file").exists());
    assert_eq!(f.app.left.files.selected_snapshot(), vec!["a & file"]);
    fs::create_dir(&f.right.join("pick")).unwrap();
    f.app.config.tree.turn_off_completely = false;
    actions::run_menu(&mut f.app, "left.tree");
    f.key(BaseKey::Down);
    let selected = f.app.left.tree.current().unwrap().path.clone();
    actions::run_menu(&mut f.app, "link");
    f.paste(&f.left.join("tree selected").to_string_lossy().to_string());
    f.mode(2);
    assert_eq!(
        std::fs::read_link(f.left.join("tree selected")).unwrap(),
        selected
    );
}

#[test]
fn newly_created_real_directories_update_open_and_saved_tree_after_partial_link_failure() {
    let mut f = Fixture::new();
    f.app.config.tree.turn_off_completely = false;
    let cache = f.left.join("tree3.far");
    let utf16 = |s: &str| {
        s.encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<u8>>()
    };
    fs::write_bytes(&cache, &utf16("/\n/dir\n")).unwrap();
    actions::run_menu(&mut f.app, "right.tree");
    let drain = |app: &mut App| {
        let timeout = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while rustcommander::tree::poll(app) {
            assert!(std::time::Instant::now() < timeout);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    };
    drain(&mut f.app);
    fs::create_dir(&f.left.join("dir/source-nested")).unwrap();
    f.open("dir");
    f.paste("new/tree");
    f.mode(0);
    f.open("b");
    f.paste("more/link; b");
    on_input(
        &mut f.app,
        Input::Key(Key {
            base: BaseKey::Char('m'),
            alt: true,
            ctrl: false,
            shift: false,
        }),
    );
    f.key(BaseKey::Enter);
    assert!(matches!(f.app.modal.last(), Some(Modal::Ask(_))));
    drain(&mut f.app);
    let bytes = fs::read_bytes(&cache).unwrap();
    let text = String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    for dir in ["new", "new/tree", "new/tree/source-nested", "more"] {
        assert!(
            f.app
                .right
                .tree
                .rows
                .iter()
                .any(|r| r.path == f.left.join(dir)),
            "missing open row {dir}"
        );
        assert!(
            text.lines().any(|line| line == format!("/{dir}")),
            "missing cached row {dir}: {text}"
        );
    }
    assert!(!text.contains("/more/link"));
}

#[test]
fn link_picker_active_passive_free_cancel_and_multiple_names() {
    let mut f = Fixture::new();
    f.app.config.tree.turn_off_completely = false;
    fs::create_dir(&f.right.join("picked; dir")).unwrap();
    f.open("b");
    f.paste("untouched");
    f.key(BaseKey::F(10));
    let Some(Modal::Folder(p)) = f.app.modal.last() else {
        panic!("active picker")
    };
    assert_eq!(p.tree.current().unwrap().path, f.left);
    f.key(BaseKey::F(10));
    assert_eq!(f.defaults().0, "untouched");
    let modkey = |app: &mut App, alt, shift| {
        on_input(
            app,
            Input::Key(Key {
                base: BaseKey::F(10),
                ctrl: false,
                alt,
                shift,
            }),
        )
    };
    modkey(&mut f.app, true, false);
    f.key(BaseKey::Down);
    f.key(BaseKey::Enter);
    let chosen = f.right.join("picked; dir");
    assert_eq!(f.defaults().0, format!("{}/", chosen.display()));
    let dest = format!("\"{}/\";earlier", chosen.display());
    on_input(
        &mut f.app,
        Input::Key(Key {
            base: BaseKey::Char('a'),
            ctrl: true,
            alt: false,
            shift: false,
        }),
    );
    f.paste(&dest);
    on_input(
        &mut f.app,
        Input::Key(Key {
            base: BaseKey::Char('m'),
            ctrl: false,
            alt: true,
            shift: false,
        }),
    );
    modkey(&mut f.app, false, true);
    let Some(Modal::Folder(p)) = f.app.modal.last() else {
        panic!("free picker")
    };
    assert_eq!(p.tree.current().unwrap().path, chosen);
    f.key(BaseKey::Enter);
    assert_eq!(f.defaults().0, format!("{dest};\"{}/\"", chosen.display()));
    f.key(BaseKey::Esc);
    assert!(f.app.modal.is_empty());
    assert!(!chosen.join("b").exists());
}

#[test]
fn tree_button_opens_copy_and_link_pickers_and_is_hidden_when_disabled() {
    let mut f = Fixture::new();
    for (action, enabled) in [
        ("copy", false),
        ("link", false),
        ("copy", true),
        ("link", true),
    ] {
        f.app.left.files.position_on("b");
        f.app.config.tree.turn_off_completely = !enabled;
        actions::run_menu(&mut f.app, action);
        let Some(Modal::Dialog(d)) = f.app.modal.last() else {
            panic!("expected button dialog")
        };
        assert_eq!(d.items().any(|(_, i)| i.label == "F10-&Tree"), enabled);
        if enabled {
            on_input(
                &mut f.app,
                Input::Key(Key {
                    base: BaseKey::Char('t'),
                    alt: true,
                    ctrl: false,
                    shift: false,
                }),
            );
            assert!(matches!(f.app.modal.last(), Some(Modal::Folder(_))));
            f.key(BaseKey::F(10));
            assert!(matches!(f.app.modal.last(), Some(Modal::Dialog(_))));
        }
        f.key(BaseKey::Esc);
        assert!(f.app.modal.is_empty());
        assert!(f.app.job.is_none());
    }
}

fn assert_link_error(app: &App) {
    let Some(Modal::Ask(prompt)) = app.modal.last() else {
        panic!("expected link operation error")
    };
    assert_eq!(prompt.id, "link.error");
    let labels: Vec<_> = prompt
        .buttons
        .iter()
        .map(|s| s.replace('&', "").to_ascii_lowercase())
        .collect();
    assert_eq!(labels, ["retry", "skip", "skip all", "cancel"]);
}
#[test]
fn retry_exact_nested_hard_link_after_repair_skips_already_completed_work() {
    let mut f = Fixture::new();
    let from = f.left.join("dir");
    let to = f.right.join("dir");
    fs::create_dir(&to.join("inner")).unwrap();
    fs::create_dir(&from.join("inner")).unwrap();
    fs::write_bytes(&from.join("inner/blocked"), b"new").unwrap();
    fs::write_bytes(&from.join("beside"), b"sibling").unwrap();
    fs::write_bytes(&to.join("inner/blocked"), b"keep").unwrap();
    f.open("dir");
    f.mode(0);
    assert_link_error(&f.app);
    assert_eq!(fs::read_bytes(&to.join("inner/blocked")).unwrap(), b"keep");
    // Retry while it still exists; the same destination stays current.
    f.key(BaseKey::Enter);
    assert_link_error(&f.app);
    fs::remove_file(&to.join("inner/blocked")).unwrap();
    f.key(BaseKey::Enter);
    assert!(f.app.modal.is_empty());
    assert_eq!(fs::read_bytes(&to.join("beside")).unwrap(), b"sibling");
    fs::write_bytes(&to.join("inner/blocked"), b"shared").unwrap();
    assert_eq!(
        fs::read_bytes(&from.join("inner/blocked")).unwrap(),
        b"shared"
    );
}
#[test]
fn skip_and_skip_all_keep_failed_sources_marked_across_multiple_destinations() {
    for skip_all in [false, true] {
        let mut f = Fixture::new();
        fs::write_bytes(&f.left.join("z"), b"three").unwrap();
        f.app.refresh_both();
        for n in ["a & file", "b", "z"] {
            f.app.left.files.position_on(n);
            f.app.left.files.toggle_select(false);
        }
        let out = f.left.join("first");
        fs::create_dir(&out).unwrap();
        for n in ["a & file", "b"] {
            fs::write_bytes(&out.join(n), b"keep").unwrap();
        }
        f.open("..");
        f.paste("first/;second/");
        on_input(
            &mut f.app,
            Input::Key(Key {
                base: BaseKey::Char('m'),
                ctrl: false,
                alt: true,
                shift: false,
            }),
        );
        f.key(BaseKey::Enter);
        assert_link_error(&f.app);
        f.key(BaseKey::Right);
        if skip_all {
            f.key(BaseKey::Right);
        }
        f.key(BaseKey::Enter);
        if !skip_all {
            assert_link_error(&f.app);
            f.key(BaseKey::Right);
            f.key(BaseKey::Enter);
        }
        assert!(f.app.modal.is_empty());
        assert_eq!(fs::read_bytes(&out.join("a & file")).unwrap(), b"keep");
        assert_eq!(fs::read_bytes(&out.join("b")).unwrap(), b"keep");
        assert_eq!(fs::read_bytes(&out.join("z")).unwrap(), b"three");
        for n in ["a & file", "b", "z"] {
            assert!(f.left.join("second").join(n).exists());
        }
        let mut selected = f.app.left.files.selected_snapshot();
        selected.sort();
        assert_eq!(selected, ["a & file", "b"]);
    }
}
#[test]
fn escapes_or_cancel_leave_completed_links_and_never_resume_old_batch() {
    for escape in [false, true] {
        let mut f = Fixture::new();
        fs::write_bytes(&f.left.join("z"), b"last").unwrap();
        f.app.refresh_both();
        for n in ["a & file", "b", "z"] {
            f.app.left.files.position_on(n);
            f.app.left.files.toggle_select(false);
        }
        fs::write_bytes(&f.right.join("b"), b"keep").unwrap();
        f.open("..");
        f.key(BaseKey::Enter);
        assert_link_error(&f.app);
        if escape {
            f.key(BaseKey::Esc);
        } else {
            for _ in 0..3 {
                f.key(BaseKey::Right);
            }
            f.key(BaseKey::Enter);
        }
        assert!(f.app.modal.is_empty());
        assert!(f.right.join("a & file").exists());
        assert!(!f.right.join("z").exists());
        assert_eq!(fs::read_bytes(&f.right.join("b")).unwrap(), b"keep");
        assert_eq!(f.app.left.files.selected_snapshot().len(), 2);
        actions::run_menu(&mut f.app, "link");
        f.key(BaseKey::Esc);
        assert!(!f.right.join("z").exists());
    }
}

#[test]
fn nested_destination_symlink_is_a_skippable_error_and_its_target_is_untouched() {
    let mut f = Fixture::new();
    fs::create_dir(&f.left.join("dir/child")).unwrap();
    fs::write_bytes(&f.left.join("dir/child/private"), b"source").unwrap();
    fs::create_dir(&f.right.join("dir")).unwrap();
    let elsewhere = f.root.join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    fs::symlink(&elsewhere, &f.right.join("dir/child"), true).unwrap();
    f.open("dir");
    f.mode(0);
    assert_link_error(&f.app);
    f.key(BaseKey::Right);
    f.key(BaseKey::Enter);
    assert!(f.app.modal.is_empty());
    assert!(!elsewhere.join("private").exists());
    assert_eq!(
        std::fs::read_link(f.right.join("dir/child")).unwrap(),
        elsewhere
    );
}

#[test]
fn link_filter_button_opens_copy_filters_without_losing_the_destination_draft() {
    use rustcommander::filefilterparams::{FilterArea, FFF_EXCLUDE};
    let mut f = Fixture::new();
    f.app.config.auto_save = false;
    f.open("dir");
    f.paste("draft destination");
    let alt = |app: &mut App, c| on_input(app, Input::Key(Key {
        base: BaseKey::Char(c), alt: true, ctrl: false, shift: false,
    }));
    alt(&mut f.app, 'e');
    assert!(matches!(f.app.modal.last(), Some(Modal::Dialog(_))));
    alt(&mut f.app, 'u');
    alt(&mut f.app, 'e');
    assert!(matches!(f.app.modal.last(), Some(Modal::List(_))));
    f.key(BaseKey::Home);
    f.key(BaseKey::Char('-'));
    f.key(BaseKey::Enter);
    assert_eq!(f.defaults().0, "draft destination");
    assert_eq!(f.app.config.panel_filters.folders.flags(FilterArea::Copy), FFF_EXCLUDE);
}
