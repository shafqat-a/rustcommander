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
