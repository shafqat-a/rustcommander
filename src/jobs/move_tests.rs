use super::*;
use crate::filelist::ListOpt;
use fs::TestScratchDir;

fn plan(src: &Path, dest: &Path, follow: bool) -> Result<Transfer, String> {
    let base = src.parent().unwrap();
    let files = FileList::open(Place::Dir(base.into()), ListOpt::default(), 3);
    let row = files
        .entries
        .into_iter()
        .find(|e| e.info.path == src)
        .unwrap();
    plan_transfer(&[row], dest.to_str().unwrap(), base, true, follow)
}

fn finish(t: &mut Transfer) -> Result<(), String> {
    for _ in 0..200 {
        if step_transfer(t) {
            return t.error.clone().map_or(Ok(()), Err);
        }
        assert!(t.paused.is_none());
    }
    panic!("move did not finish");
}

fn volume_cases(dest: &Path) {
    let source = TestScratchDir::new();
    let src = source.file("folder");
    fs::create_dir(&src.join("child/empty")).unwrap();
    fs::write_bytes(&src.join("child/item"), b"moved").unwrap();
    finish(&mut plan(&src, dest, false).unwrap()).unwrap();
    assert!(!fs::exists(&src));
    assert!(fs::is_dir(&dest.join("child/empty")));
    assert_eq!(fs::read_bytes(&dest.join("child/item")).unwrap(), b"moved");
    let target = source.file("real target");
    fs::create_dir(&target).unwrap();
    fs::write_bytes(&target.join("retained"), b"data").unwrap();
    for follow in [false, true] {
        let link = source.file("source-link");
        fs::symlink(&target, &link, true).unwrap();
        let moved = dest.join(format!("link-{follow}"));
        finish(&mut plan(&link, &moved, follow).unwrap()).unwrap();
        assert!(!fs::exists(&link));
        assert_eq!(fs::metadata(&moved).unwrap().is_symlink, !follow);
        assert_eq!(fs::read_bytes(&target.join("retained")).unwrap(), b"data");
        assert_eq!(fs::read_bytes(&moved.join("retained")).unwrap(), b"data");
    }
}

#[test]
fn move_directories_and_links_on_same_volume() {
    let dest = TestScratchDir::new();
    volume_cases(&dest.file("new"));
}

#[test]
fn move_directories_and_links_across_real_volumes() {
    use std::os::unix::fs::MetadataExt;
    let dir = TestScratchDir::new();
    let shm = Path::new("/dev/shm");
    let Ok(meta) = std::fs::metadata(shm) else {
        return;
    };
    if meta.dev() == std::fs::metadata(&dir.0).unwrap().dev() {
        return;
    }
    let tmp = shm.join(dir.0.file_name().unwrap());
    std::fs::create_dir(&tmp).unwrap();
    let dest = TestScratchDir(tmp);
    volume_cases(&dest.file("new"));
}

#[test]
fn same_object_or_descendant_move_is_rejected_before_mutation() {
    let root = TestScratchDir::new();
    let src = root.file("src");
    fs::create_dir(&src).unwrap();
    let alias = root.file("alias");
    fs::symlink(&src, &alias, true).unwrap();
    for dest in [&root.0, &alias.join("child"), &src.join("child")] {
        assert!(plan(&src, dest, false)
            .and_then(|mut t| finish(&mut t))
            .is_err());
        assert!(fs::read_directory(&src).unwrap().is_empty());
    }
    let f = root.file("file");
    let hard = root.file("hard");
    fs::write_bytes(&f, b"original").unwrap();
    fs::hard_link(&f, &hard).unwrap();
    assert!(plan(&f, &hard, false)
        .and_then(|mut t| {
            t.policy = Policy::Overwrite;
            finish(&mut t)
        })
        .is_err());
    assert_eq!(fs::read_bytes(&f).unwrap(), b"original");
}

#[test]
fn conflicting_move_preserves_skipped_source_and_unrelated_destination() {
    for choice in [OverwriteChoice::Skip, OverwriteChoice::Cancel] {
        let root = TestScratchDir::new();
        let src = root.file("from/d");
        let dst = root.file("to/d");
        for dir in [&src, &dst] {
            fs::create_dir(dir).unwrap();
        }
        fs::write_bytes(&src.join("conflict"), b"keep").unwrap();
        fs::write_bytes(&dst.join("conflict"), b"old").unwrap();
        fs::write_bytes(&dst.join("unrelated"), b"untouched").unwrap();
        let mut t = plan(&src, dst.parent().unwrap(), false).unwrap();
        while t.paused.is_none() {
            assert!(!step_transfer(&mut t));
        }
        resolve_conflict(&mut t, choice);
        finish(&mut t).unwrap();
        assert_eq!(fs::read_bytes(&src.join("conflict")).unwrap(), b"keep");
        assert_eq!(fs::read_bytes(&dst.join("conflict")).unwrap(), b"old");
        assert_eq!(
            fs::read_bytes(&dst.join("unrelated")).unwrap(),
            b"untouched"
        );
    }
}

#[test]
fn move_keeps_completed_items_when_a_later_source_disappears() {
    let root = TestScratchDir::new();
    let dest = root.file("destination");
    fs::create_dir(&dest).unwrap();
    let names = ["first", "second"];
    for name in names {
        fs::write_bytes(&root.file(name), name.as_bytes()).unwrap();
    }
    let list = FileList::open(Place::Dir(root.0.clone()), ListOpt::default(), 3);
    let rows: Vec<_> = names
        .iter()
        .map(|name| {
            list.entries
                .iter()
                .find(|e| e.info.name == *name)
                .unwrap()
                .clone()
        })
        .collect();
    let mut t = plan_transfer(&rows, dest.to_str().unwrap(), &root.0, true, false).unwrap();
    fs::remove_file(&root.file("second")).unwrap();
    assert!(!step_transfer(&mut t));
    assert_eq!(
        complete_transfer_item(&mut t),
        Some(rows[0].selection_item())
    );
    assert!(step_transfer(&mut t));
    assert!(t.error.is_some());
    assert_eq!(fs::read_bytes(&dest.join("first")).unwrap(), b"first");
    assert!(!fs::exists(&root.file("first")));
    assert!(!fs::exists(&dest.join("second")));
}

#[cfg(target_os = "linux")]
#[test]
fn moved_files_and_directories_keep_linux_metadata_across_devices() {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let source = TestScratchDir::new();
    let shm = Path::new("/dev/shm");
    let Ok(meta) = std::fs::metadata(shm) else {
        return;
    };
    if meta.dev() == source.0.metadata().unwrap().dev() {
        return;
    }
    let dest = shm.join(source.0.file_name().unwrap());
    std::fs::create_dir(&dest).unwrap();
    let dest = TestScratchDir(dest);
    let src = source.file("private");
    fs::create_dir(&src).unwrap();
    let leaf = src.join("leaf");
    fs::write_bytes(&leaf, b"data").unwrap();
    let time = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(7654321);
    for p in [&leaf, &src] {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o750)).unwrap();
        let file = std::fs::File::open(p).unwrap();
        assert_eq!(
            unsafe {
                libc::fsetxattr(
                    file.as_raw_fd(),
                    c"user.rc_test".as_ptr(),
                    b"x".as_ptr().cast(),
                    1,
                    0,
                )
            },
            0
        );
        file.set_modified(time).unwrap();
    }
    finish(&mut plan(&src, &dest.0, false).unwrap()).unwrap();
    for p in [dest.file("private"), dest.file("private/leaf")] {
        let file = std::fs::File::open(&p).unwrap();
        let meta = file.metadata().unwrap();
        assert_eq!(meta.mode() & 0o7777, 0o750);
        assert_eq!(meta.modified().unwrap(), time);
        assert_eq!(
            (meta.uid(), meta.gid()),
            (
                source.0.metadata().unwrap().uid(),
                source.0.metadata().unwrap().gid()
            )
        );
        let mut v = 0u8;
        assert_eq!(
            unsafe {
                libc::fgetxattr(
                    file.as_raw_fd(),
                    c"user.rc_test".as_ptr(),
                    (&mut v as *mut u8).cast(),
                    1,
                )
            },
            1
        );
        assert_eq!(v, b'x');
    }
}

#[test]
fn directory_move_rejects_a_mount_or_its_parent_before_moving_children() {
    let root = TestScratchDir::new();
    let src = root.file("work");
    let mount = src.join("mounted");
    fs::create_dir(&mount).unwrap();
    fs::write_bytes(&mount.join("original"), b"safe").unwrap();
    for path in [&src, &mount] {
        let dest = root.file("destination");
        fs::create_dir(&dest.join(path.file_name().unwrap())).unwrap();
        let mut t = plan(path, &dest, false).unwrap();
        t.mounts = Some(vec![mount.clone()]);
        assert!(finish(&mut t).is_err());
        assert_eq!(fs::read_bytes(&mount.join("original")).unwrap(), b"safe");
        assert!(fs::read_directory(&dest.join(path.file_name().unwrap()))
            .unwrap()
            .is_empty());
    }
}

#[test]
fn merging_directory_move_refuses_a_replaced_source_parent() {
    let root = TestScratchDir::new();
    let src = root.file("work");
    let dest = root.file("dst");
    fs::create_dir(&src).unwrap();
    fs::write_bytes(&src.join("leaf"), b"planned").unwrap();
    fs::create_dir(&dest.join("work")).unwrap();
    let mut t = plan(&src, &dest, false).unwrap();
    assert!(!step_transfer(&mut t));
    std::fs::rename(&src, root.file("original work")).unwrap();
    fs::create_dir(&src).unwrap();
    fs::write_bytes(&src.join("leaf"), b"replacement").unwrap();
    assert!(finish(&mut t).is_err());
    assert_eq!(fs::read_bytes(&src.join("leaf")).unwrap(), b"replacement");
    assert!(!fs::exists(&dest.join("work/leaf")));
}

#[test]
fn merge_cannot_write_through_destination_link_or_new_source_link() {
    let roots = TestScratchDir::new();
    let src = roots.file("folder");
    let dest = roots.file("to");
    let external = roots.file("external");
    for dir in [&src, &dest, &external] {
        fs::create_dir(dir).unwrap();
    }
    fs::write_bytes(&src.join("inside"), b"source").unwrap();
    fs::symlink(&external, &dest.join("folder"), true).unwrap();
    assert!(finish(&mut plan(&src, &dest, false).unwrap()).is_err());
    assert!(fs::exists(&src.join("inside")));
    assert!(fs::read_directory(&external).unwrap().is_empty());

    let mut t = plan(&src, &roots.file("renamed"), false).unwrap();
    std::fs::rename(&src, roots.file("before")).unwrap();
    fs::symlink(&external, &src, true).unwrap();
    assert!(finish(&mut t).is_err());
    assert!(fs::metadata(&src).unwrap().is_symlink);
    assert!(!fs::exists(&roots.file("renamed")));
}

#[test]
fn moving_link_over_its_own_target_preserves_data_and_unrelated_links_can_move() {
    let root = TestScratchDir::new();
    let target = root.file("content");
    let source = root.file("link");
    fs::write_bytes(&target, b"keep").unwrap();
    fs::symlink(&target, &source, false).unwrap();
    let mut t = plan(&source, &target, false).unwrap();
    t.policy = Policy::Overwrite;
    assert!(finish(&mut t).is_err());
    assert_eq!(fs::read_bytes(&target).unwrap(), b"keep");
    assert!(fs::metadata(&source).unwrap().is_symlink);
    let independent = root.file("other-link");
    fs::symlink(&target, &independent, false).unwrap();
    let mut t = plan(&source, &independent, false).unwrap();
    t.policy = Policy::Overwrite;
    finish(&mut t).unwrap();
    assert!(!fs::exists(&source));
    assert!(fs::metadata(&independent).unwrap().is_symlink);
    assert_eq!(fs::read_bytes(&target).unwrap(), b"keep");
}

#[test]
fn rename_suggestion_splits_the_last_dot_and_skips_occupied_names() {
    let tmp = TestScratchDir::new();
    for (name, expected) in [
        (".profile", " (2).profile"),
        ("a.tar.gz", "a.tar (2).gz"),
        ("file.", "file (2)."),
        ("plain", "plain (2)"),
    ] {
        let path = tmp.file(name);
        fs::write_bytes(&path, b"occupied").unwrap();
        assert_eq!(
            suggest_rename(&path, path.parent().unwrap()),
            tmp.file(expected)
        );
    }
}
