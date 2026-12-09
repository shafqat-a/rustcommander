#![cfg(target_os = "linux")]
use rustcommander::{
    actions, input,
    keys::{BaseKey, Input, Key},
    widgets::Modal,
    App,
};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p = std::env::temp_dir().join(format!("rc-e5-{}-{n}", std::process::id()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn file(&self, name: &str, mode: u32) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, b"content").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        path
    }
    fn app(&self) -> App {
        App::fresh(self.0.clone(), self.0.clone())
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn key(app: &mut App, base: BaseKey) {
    input::on_input(app, Input::Key(Key::plain(base)));
}
fn open(app: &mut App) {
    input::on_input(
        app,
        Input::Key(Key {
            base: BaseKey::Char('a'),
            ctrl: true,
            alt: false,
            shift: false,
        }),
    );
}
fn mode(p: &std::path::Path) -> u32 {
    fs::symlink_metadata(p).unwrap().permissions().mode() & 0o7777
}

#[test]
fn ctrl_a_on_marked_files_applies_read_only_without_losing_distinct_special_bits() {
    let f = Fixture::new();
    let a = f.file("a", 0o4640);
    let b = f.file("b", 0o2550);
    let c = f.file("c", 0o666);
    let mut app = f.app();
    app.left.files.select_mask("a,b", true, false);
    app.left.files.position_on("c");
    open(&mut app);
    assert!(
        matches!(app.modal.last(), Some(Modal::Dialog(_))),
        "Ctrl+A opens the shared attribute dialog"
    );
    key(&mut app, BaseKey::Char('+'));
    key(&mut app, BaseKey::Tab);
    key(&mut app, BaseKey::Enter);
    assert_eq!(mode(&a), 0o4440);
    assert_eq!(mode(&b), 0o2550);
    assert_eq!(mode(&c), 0o666);
}

fn replace_edit(app: &mut App, text: &str) {
    input::on_input(
        app,
        Input::Key(Key {
            base: BaseKey::Char('a'),
            ctrl: true,
            alt: false,
            shift: false,
        }),
    );
    input::on_input(app, Input::Paste(text.into()));
}
fn stamp(path: &std::path::Path) -> ((i64, i64), (i64, i64)) {
    use std::os::unix::fs::MetadataExt;
    let m = fs::symlink_metadata(path).unwrap();
    ((m.atime(), m.atime_nsec()), (m.mtime(), m.mtime_nsec()))
}

#[test]
fn files_menu_timestamp_preserves_other_time_and_validates_before_touching_any_item() {
    let f = Fixture::new();
    let path = f.file("data", 0o1750);
    let before = stamp(&path);
    let mut app = f.app();
    app.left.files.position_on("data");
    actions::run_menu(&mut app, "attr");
    key(&mut app, BaseKey::Tab);
    replace_edit(&mut app, "640");
    key(&mut app, BaseKey::Tab);
    key(&mut app, BaseKey::Tab);
    replace_edit(&mut app, "tomorrow");
    key(&mut app, BaseKey::Enter);
    assert!(matches!(app.modal.last(),Some(Modal::Ask(msg)) if msg.lines[0].contains("RFC 3339")));
    assert_eq!(mode(&path), 0o1750);
    assert_eq!(stamp(&path), before);
    key(&mut app, BaseKey::Enter);
    replace_edit(&mut app, "2016-12-31T23:59:60Z");
    key(&mut app, BaseKey::Enter);
    assert_eq!(
        mode(&path),
        0o1750,
        "invalid filesystem time must not apply mode"
    );
    assert!(matches!(app.modal.last(), Some(Modal::Ask(_))));
    key(&mut app, BaseKey::Enter);
    replace_edit(&mut app, "1970-01-02T01:00:00.123456789+01:00");
    key(&mut app, BaseKey::Enter);
    assert!(app.modal.is_empty());
    assert_eq!(mode(&path), 0o1640);
    assert_eq!(stamp(&path), (before.0, (86_400, 123_456_789)));
}

#[test]
fn symlink_times_change_the_link_only_including_a_dangling_link() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let target = f.file("target", 0o654);
    let link = f.0.join("link");
    symlink(&target, &link).unwrap();
    let dangling = f.0.join("dangling");
    symlink(f.0.join("missing"), &dangling).unwrap();
    let before = stamp(&target);
    let mut app = f.app();
    app.left.files.select_mask("link,dangling", true, false);
    open(&mut app);
    // Only the timestamp fields are enabled for a symlink-only selection.
    replace_edit(&mut app, "1980-01-01T00:00:00Z");
    key(&mut app, BaseKey::Enter);
    assert!(app.modal.is_empty());
    for p in [link, dangling] {
        assert_eq!(stamp(&p).0, (315_532_800, 0));
    }
    assert_eq!(stamp(&target), before);
    assert_eq!(mode(&target), 0o654);
}

#[test]
fn batch_reports_replaced_file_and_still_applies_to_later_items() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let replaced = f.file("a", 0o664);
    let next = f.file("z", 0o775);
    let victim = f.file("third", 0o644);
    let mut app = f.app();
    app.left.files.select_mask("a,z", true, false);
    open(&mut app);
    fs::rename(&replaced, f.0.join("original")).unwrap();
    symlink(&victim, &replaced).unwrap();
    key(&mut app, BaseKey::Char(' ')); // Writable -> Read only
    key(&mut app, BaseKey::Tab);
    key(&mut app, BaseKey::Enter);
    assert!(
        matches!(app.modal.last(),Some(Modal::Ask(msg)) if msg.lines.iter().any(|line| line.contains("item changed")))
    );
    assert_eq!(mode(&next), 0o555);
    assert_eq!(mode(&victim), 0o644);
}

#[test]
fn parent_and_archive_rows_are_ineligible_and_escape_discards_the_draft() {
    let f = Fixture::new();
    let path = f.file("one", 0o640);
    let mut app = f.app();
    app.left.files.position_on("..");
    open(&mut app);
    assert!(app.modal.is_empty());
    app.left.files.position_on("one");
    open(&mut app);
    key(&mut app, BaseKey::Char(' '));
    key(&mut app, BaseKey::Esc);
    assert!(app.modal.is_empty());
    assert_eq!(mode(&path), 0o640);
    app.left.files.place = rustcommander::filelist::Place::Archive {
        path: path.clone(),
        prefix: "".into(),
    };
    actions::run_menu(&mut app, "attr");
    assert!(app.modal.is_empty());
}

#[test]
fn mixed_symlink_and_regular_batch_reports_unsupported_permission_but_sets_both_times() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let target = f.file("target", 0o664);
    let good = f.file("file", 0o644);
    let link = f.0.join("link");
    symlink(&target, &link).unwrap();
    let before = stamp(&target);
    let mut app = f.app();
    app.left.files.select_mask("file,link", true, false);
    open(&mut app);
    key(&mut app, BaseKey::Char(' '));
    for _ in 0..3 {
        key(&mut app, BaseKey::Tab);
    }
    replace_edit(&mut app, "1980-01-01T00:00:00Z");
    key(&mut app, BaseKey::Enter);
    assert!(
        matches!(app.modal.last(),Some(Modal::Ask(msg)) if msg.lines.iter().any(|line| line.contains("symbolic link permissions")))
    );
    assert_eq!(mode(&good), 0o444);
    assert_eq!(stamp(&good).1, (315_532_800, 0));
    assert_eq!(stamp(&link).1, (315_532_800, 0));
    assert_eq!(mode(&target), 0o664);
    assert_eq!(stamp(&target), before);
}

#[test]
fn temporary_panel_directory_link_with_trailing_separator_preserves_target_permissions() {
    use rustcommander::filelist::{FileList, ListOpt, Place};
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let folder = f.0.join("target");
    fs::create_dir(&folder).unwrap();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o750)).unwrap();
    let link = f.0.join("alias");
    symlink(&folder, &link).unwrap();
    let mut app = f.app();
    app.left.files = FileList::open(
        Place::Temp {
            title: "Results".into(),
            items: vec![link.join("")],
        },
        ListOpt::default(),
        3,
    );
    app.left.files.position_on("alias");
    open(&mut app);
    assert!(matches!(app.modal.last(), Some(Modal::Dialog(_))));
    key(&mut app, BaseKey::Left);
    key(&mut app, BaseKey::Enter);
    assert_eq!(mode(&folder), 0o750);
}

#[test]
fn tree_attributes_apply_to_the_highlighted_directory_from_each_entry_point() {
    let f = Fixture::new();
    let marked = f.file("marked", 0o640);
    let dir = f.0.join("directory");
    fs::create_dir(&dir).unwrap();
    let mut app = f.app();
    app.config.tree.turn_off_completely = false;
    app.tree_mount_roots = Some(vec![f.0.clone()]);
    app.tree_cache_dir = Some(f.0.join("private-cache"));
    app.left.files.select_mask("marked", true, false);
    actions::run_menu(&mut app, "left.tree");
    key(&mut app, BaseKey::Down);
    assert_eq!(app.left.tree.current().unwrap().path, dir);

    for (entry, permissions) in [("F4", "710"), ("Ctrl+A", "750"), ("menu", "700")] {
        match entry {
            "F4" => key(&mut app, BaseKey::F(4)),
            "Ctrl+A" => open(&mut app),
            _ => actions::run_menu(&mut app, "attr"),
        }
        assert!(
            matches!(app.modal.last(), Some(Modal::Dialog(d)) if d.id == "attr"),
            "{entry}"
        );
        key(&mut app, BaseKey::Tab);
        replace_edit(&mut app, permissions);
        key(&mut app, BaseKey::Enter);
        assert_eq!(mode(&dir), u32::from_str_radix(permissions, 8).unwrap());
        assert_eq!(mode(&marked), 0o640);
    }
}

#[test]
fn mixed_read_only_can_preserve_each_mode_or_make_all_files_writable() {
    let f = Fixture::new();
    let writable = f.file("w", 0o620);
    let readonly = f.file("r", 0o440);
    let mut app = f.app();
    app.left.files.select_mask("r,w", true, false);
    open(&mut app);
    for shortcut in ['+', '*'] {
        key(&mut app, BaseKey::Char(shortcut));
    }
    key(&mut app, BaseKey::Enter);
    assert_eq!(mode(&writable), 0o620);
    assert_eq!(mode(&readonly), 0o440);
    open(&mut app);
    key(&mut app, BaseKey::Char(' '));
    key(&mut app, BaseKey::Enter);
    assert_eq!(mode(&readonly), 0o640);
    assert_eq!(mode(&writable), 0o620);
}

#[test]
fn recursive_attribute_changes_reach_children_and_leave_link_targets_alone() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let nested = f.0.join("branch/inner");
    fs::create_dir_all(&nested).unwrap();
    let child = f.file("branch/inner/file", 0o644);
    let outside = f.file("other", 0o666);
    symlink(&outside, nested.join("link")).unwrap();
    let mut app = f.app();
    app.left.files.position_on("branch");
    open(&mut app);
    key(&mut app, BaseKey::Char('+'));
    for _ in 0..6 { key(&mut app, BaseKey::Tab); }
    key(&mut app, BaseKey::Char('+'));
    key(&mut app, BaseKey::Enter);
    assert_eq!(mode(&child), 0o444);
    assert_eq!(mode(&outside), 0o666);
    for path in [f.0.join("branch"), nested] {
        let m = mode(&path);
        fs::set_permissions(path, fs::Permissions::from_mode(m | 0o700)).unwrap();
    }
}

#[test]
fn invalid_owner_preserves_draft_and_validates_before_chmod() {
    let f = Fixture::new();
    let path = f.file("data", 0o644);
    let mut app = f.app();
    app.left.files.position_on("data");
    open(&mut app);
    key(&mut app, BaseKey::Char('+'));
    for _ in 0..4 { key(&mut app, BaseKey::Tab); }
    replace_edit(&mut app, "4294967295");
    key(&mut app, BaseKey::Enter);
    assert_eq!(mode(&path), 0o644);
    assert!(matches!(app.modal.last(),Some(Modal::Ask(msg)) if msg.lines[0].contains("Owner")));
}

#[test]
fn group_change_updates_the_selected_link_inode_and_preserves_its_target() {
    use std::os::unix::fs::{symlink, MetadataExt};
    let f = Fixture::new();
    let target = f.file("target", 0o644);
    let link = f.0.join("link");
    symlink(&target, &link).unwrap();
    let initial = fs::symlink_metadata(&link).unwrap().gid();
    let count = unsafe { libc::getgroups(0, std::ptr::null_mut()) };
    assert!(count >= 0);
    let mut groups = vec![0; count as usize];
    assert_eq!(unsafe { libc::getgroups(count, groups.as_mut_ptr()) }, count);
    let Some(group) = groups.into_iter().find(|g| *g != initial) else { return };
    let mut app = f.app();
    app.left.files.position_on("link");
    open(&mut app);
    for _ in 0..3 { key(&mut app, BaseKey::Tab); }
    replace_edit(&mut app, &group.to_string());
    key(&mut app, BaseKey::Enter);
    assert!(app.modal.is_empty());
    assert_eq!(fs::symlink_metadata(&link).unwrap().gid(), group);
    assert_eq!(fs::metadata(&target).unwrap().gid(), initial);
}

#[test]
fn owner_name_is_resolved_before_applying_other_changes() {
    use std::os::unix::fs::MetadataExt;
    let f = Fixture::new();
    let path = f.file("entry", 0o640);
    let uid = fs::metadata(&path).unwrap().uid();
    let passwd = fs::read_to_string("/etc/passwd").unwrap();
    let name = passwd.lines().find_map(|line| {
        let mut fields = line.split(':');
        let name = fields.next()?;
        (fields.nth(1)?.parse::<u32>().ok()? == uid).then_some(name)
    });
    let Some(name) = name else { return };
    let mut app = f.app();
    app.left.files.position_on("entry");
    open(&mut app);
    key(&mut app, BaseKey::Char('+'));
    for _ in 0..4 { key(&mut app, BaseKey::Tab); }
    replace_edit(&mut app, name);
    key(&mut app, BaseKey::Enter);
    assert!(app.modal.is_empty());
    assert_eq!(fs::metadata(&path).unwrap().uid(), uid);
    assert_eq!(mode(&path), 0o440);
}
