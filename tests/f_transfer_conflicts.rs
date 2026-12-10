use rustcommander::{
    actions,
    dialog::Control,
    input::on_input,
    jobs,
    keys::{BaseKey, Input, Key},
    platform::{env, fs},
    widgets::Modal,
    App,
};
use std::path::{Path, PathBuf};
struct Fixture {
    root: PathBuf,
    src: PathBuf,
    dst: PathBuf,
    app: App,
}
impl Fixture {
    fn new() -> Self {
        let root = env::temp_dir().join(format!(
            "rc-trans-conflict-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let src = root.join("source");
        let dst = root.join("dest");
        fs::create_dir(&src).unwrap();
        fs::create_dir(&dst).unwrap();
        for d in [&src, &dst] {
            fs::write_bytes(
                &d.join("one.txt"),
                if d == &src { b"source" } else { b"target" },
            )
            .unwrap();
        }
        let mut app = App::fresh(src.clone(), dst.clone());
        app.config.confirm_overwrite = true;
        Self {
            root,
            src,
            dst,
            app,
        }
    }
    fn key(&mut self, k: BaseKey) {
        on_input(&mut self.app, Input::Key(Key::plain(k)));
    }
    fn start(&mut self, moving: bool) {
        self.app.refresh_both();
        self.app.left.files.position_on("one.txt");
        self.app.left.files.toggle_select(false);
        self.key(BaseKey::F(if moving { 6 } else { 5 }));
        self.key(BaseKey::Enter);
        self.pump();
    }
    fn pump(&mut self) {
        for _ in 0..100 {
            if self.app.job.is_none() {
                break;
            }
            if self.app.job.as_ref().unwrap().paused() {
                actions::poll_job_prompt(&mut self.app);
                break;
            }
            let done = jobs::step(&mut self.app);
            actions::finish_if_done(&mut self.app, done);
        }
    }
    fn rename(&mut self) -> String {
        self.key(BaseKey::Char('e'));
        let Some(Modal::Dialog(d)) = self.app.modal.last() else {
            panic!("missing Rename input")
        };
        assert_eq!(d.title, "Rename");
        d.items()
            .find_map(|(_, i)| {
                if let Control::Edit(e) = &i.control {
                    Some(e.text.clone())
                } else {
                    None
                }
            })
            .unwrap()
    }
    fn paste(&mut self, s: &str) {
        on_input(&mut self.app, Input::Paste(s.into()));
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_tree(&self.root).unwrap();
    }
}
#[test]
fn copy_and_move_rename_only_the_destination_and_keep_its_original_description() {
    for moving in [false, true] {
        let mut f = Fixture::new();
        fs::write_bytes(
            &f.src.join("descript.ion"),
            b"\xef\xbb\xbfone.txt Source description\n",
        )
        .unwrap();
        fs::write_bytes(
            &f.dst.join("descript.ion"),
            b"\xef\xbb\xbfone.txt Destination description\n",
        )
        .unwrap();
        f.app.left.files.opt.diz.update_mode = 2;
        f.app.left.files.opt.diz.save_in_utf = true;
        f.start(moving);
        let proposed = f.rename();
        assert_eq!(Path::new(&proposed), f.dst.join("one (2).txt"));
        f.key(BaseKey::Enter);
        f.pump();
        assert!(f.app.job.is_none());
        assert!(f.app.modal.is_empty(), "{:?}", f.app.modal);
        assert_eq!(fs::read_bytes(&f.dst.join("one.txt")).unwrap(), b"target");
        assert_eq!(
            fs::read_bytes(&f.dst.join("one (2).txt")).unwrap(),
            b"source"
        );
        assert_eq!(f.src.join("one.txt").exists(), !moving);
        assert!(f.app.left.files.selected_snapshot().is_empty());
        let diz = String::from_utf8(fs::read_bytes(&f.dst.join("descript.ion")).unwrap()).unwrap();
        assert!(diz.contains("one.txt Destination description"));
        assert!(diz.contains("\"one (2).txt\" Source description"), "{diz}");
    }
}
#[test]
fn repeated_rename_conflict_and_cancel_preserve_originals_and_mark() {
    let mut f = Fixture::new();
    fs::write_bytes(&f.dst.join("one (2).txt"), b"occupied").unwrap();
    f.start(true);
    assert_eq!(Path::new(&f.rename()), f.dst.join("one (3).txt"));
    f.paste("one (2).txt");
    f.key(BaseKey::Enter);
    f.pump();
    f.rename();
    f.key(BaseKey::Esc);
    actions::poll_job_prompt(&mut f.app);
    assert!(matches!(f.app.modal.last(),Some(Modal::Ask(a)) if a.id=="overwrite"));
    f.key(BaseKey::Esc);
    f.pump();
    assert_eq!(fs::read_bytes(&f.src.join("one.txt")).unwrap(), b"source");
    assert_eq!(
        fs::read_bytes(&f.dst.join("one (2).txt")).unwrap(),
        b"occupied"
    );
    assert_eq!(f.app.left.files.selected_snapshot(), ["one.txt"]);
}

#[test]
fn renamed_destination_can_change_directory_and_remember_that_directory_for_later_conflicts() {
    let mut f = Fixture::new();
    for dir in [&f.src, &f.dst] {
        fs::write_bytes(
            &dir.join("two.txt"),
            if dir == &f.src {
                b"two source"
            } else {
                b"two target"
            },
        )
        .unwrap();
    }
    fs::write_bytes(
        &f.src.join("descript.ion"),
        b"\xef\xbb\xbfone.txt SrcOne\ntwo.txt SrcTwo\n",
    )
    .unwrap();
    let other = f.root.join("chosen");
    fs::create_dir(&other).unwrap();
    fs::write_bytes(&other.join("two.txt"), b"occupied").unwrap();
    f.app.left.files.opt.diz.update_mode = 2;
    f.app.left.files.opt.diz.save_in_utf = true;
    f.app.refresh_both();
    f.app.left.files.position_on("two.txt");
    f.app.left.files.toggle_select(false);
    f.start(true);
    f.rename();
    f.paste(other.join("custom name.txt").to_str().unwrap());
    f.key(BaseKey::Tab);
    f.key(BaseKey::Char(' '));
    f.key(BaseKey::Enter);
    f.pump();
    assert!(f.app.job.is_none());
    assert!(f.app.modal.is_empty(), "{:?}", f.app.modal);
    assert_eq!(
        fs::read_bytes(&other.join("custom name.txt")).unwrap(),
        b"source"
    );
    assert_eq!(
        fs::read_bytes(&other.join("two (2).txt")).unwrap(),
        b"two source"
    );
    assert_eq!(
        fs::read_bytes(&f.dst.join("two.txt")).unwrap(),
        b"two target"
    );
    assert_eq!(fs::read_bytes(&other.join("two.txt")).unwrap(), b"occupied");
    let text = String::from_utf8(fs::read_bytes(&other.join("Descript.ion")).unwrap()).unwrap();
    assert!(text.contains("SrcOne") && text.contains("SrcTwo"), "{text}");
    assert!(f.app.left.files.selected_snapshot().is_empty());
}
#[test]
fn source_replaced_during_rename_dialog_is_never_moved_or_unmarked() {
    let mut f = Fixture::new();
    f.start(true);
    let dst = f.rename();
    std::fs::rename(f.src.join("one.txt"), f.src.join("saved-original")).unwrap();
    fs::write_bytes(&f.src.join("one.txt"), b"replacement").unwrap();
    f.key(BaseKey::Enter);
    f.pump();
    assert!(!Path::new(&dst).exists());
    assert_eq!(
        fs::read_bytes(&f.src.join("one.txt")).unwrap(),
        b"replacement"
    );
    assert_eq!(
        fs::read_bytes(&f.src.join("saved-original")).unwrap(),
        b"source"
    );
    assert_eq!(fs::read_bytes(&f.dst.join("one.txt")).unwrap(), b"target");
    assert_eq!(f.app.left.files.selected_snapshot(), ["one.txt"]);
}

#[test]
fn copy_to_new_directory_yields_progress_and_cancel_keeps_the_source_mark() {
    let mut f = Fixture::new();
    let bytes = vec![17; 5 * 1024 * 1024];
    fs::write_bytes(&f.src.join("one.txt"), &bytes).unwrap();
    f.app.refresh_both();
    f.app.left.files.position_on("one.txt");
    f.app.left.files.toggle_select(false);
    f.key(BaseKey::F(5));
    f.paste(&format!("{}/", f.dst.join("new/nested").display()));
    f.key(BaseKey::Enter);
    let done = jobs::step(&mut f.app);
    assert!(!done && !f.app.job.as_ref().unwrap().paused());
    let line = f.app.job.as_ref().unwrap().line();
    assert!(line.contains('%'), "{line}");
    assert!(!f.dst.join("new/nested/one.txt").exists());
    f.key(BaseKey::Esc);
    f.pump();
    assert!(!f.dst.join("new/nested/one.txt").exists());
    assert_eq!(
        fs::read_directory(&f.dst.join("new/nested")).unwrap().len(),
        0
    );
    assert_eq!(f.app.left.files.selected_snapshot(), ["one.txt"]);
    assert_eq!(fs::read_bytes(&f.src.join("one.txt")).unwrap(), bytes);
}

#[test]
fn append_and_move_appends_bytes_before_removing_the_source() {
    for moving in [false, true] {
        let mut f = Fixture::new();
        f.start(moving);
        let Some(Modal::Ask(ask)) = f.app.modal.last() else {
            panic!("overwrite prompt")
        };
        assert!(ask.buttons.iter().any(|b| b.contains("ppend")));
        f.key(BaseKey::Char('p'));
        f.pump();
        assert!(f.app.job.is_none());
        assert_eq!(
            fs::read_bytes(&f.dst.join("one.txt")).unwrap(),
            b"targetsource"
        );
        assert_eq!(f.src.join("one.txt").exists(), !moving);
    }
}

#[test]
fn copy_multiple_destinations_parses_quoted_directories_and_clears_mark_after_both() {
    let mut f = Fixture::new();
    f.app.config.multi_copy = true;
    f.app.left.files.position_on("one.txt");
    f.app.left.files.toggle_select(false);
    f.key(BaseKey::F(5));
    f.paste(&format!(
        "\"{}/a,b/\";{}/second/",
        f.dst.display(),
        f.dst.display()
    ));
    f.key(BaseKey::Enter);
    f.pump();
    for dir in ["a,b", "second"] {
        assert_eq!(
            fs::read_bytes(&f.dst.join(dir).join("one.txt")).unwrap(),
            b"source"
        );
    }
    assert!(f.app.left.files.selected_snapshot().is_empty());
}

#[test]
fn move_with_copy_filter_leaves_excluded_children_at_source() {
    use rustcommander::filefilterparams::{FilterArea, FFF_INCLUDE};
    let mut f = Fixture::new();
    let dir = f.src.join("group");
    fs::create_dir(&dir).unwrap();
    fs::write_bytes(&dir.join("included.txt"), b"yes").unwrap();
    fs::write_bytes(&dir.join("excluded.log"), b"no").unwrap();
    let mut rule = rustcommander::filefilter::extension_rule("*.txt");
    rule.set_flags(FilterArea::Copy, FFF_INCLUDE);
    std::sync::Arc::make_mut(&mut f.app.config.panel_filters)
        .rules
        .push(rule);
    f.app.refresh_both();
    f.app.left.files.position_on("group");
    f.app.left.files.toggle_select(false);
    f.key(BaseKey::F(6));
    f.key(BaseKey::Tab);
    f.key(BaseKey::Tab);
    f.key(BaseKey::Char(' '));
    f.key(BaseKey::Enter);
    f.pump();
    assert!(dir.join("excluded.log").exists());
    assert!(!dir.join("included.txt").exists());
    assert!(!f.dst.join("group/excluded.log").exists());
    assert_eq!(
        fs::read_bytes(&f.dst.join("group/included.txt")).unwrap(),
        b"yes"
    );
}

#[test]
fn file_created_while_copying_prompts_before_publication() {
    let mut f = Fixture::new();
    fs::write_bytes(&f.src.join("one.txt"), &vec![7; 1024 * 1024]).unwrap();
    std::fs::remove_file(f.dst.join("one.txt")).unwrap();
    f.app.refresh_both();
    f.app.left.files.position_on("one.txt");
    f.key(BaseKey::F(5));
    f.key(BaseKey::Enter);
    assert!(!jobs::step(&mut f.app));
    fs::write_bytes(&f.dst.join("one.txt"), b"new occupant").unwrap();
    f.pump();
    assert!(matches!(f.app.modal.last(), Some(Modal::Ask(a)) if a.id == "overwrite"));
    assert_eq!(
        fs::read_bytes(&f.dst.join("one.txt")).unwrap(),
        b"new occupant"
    );
    f.key(BaseKey::Esc);
    f.pump();
    assert_eq!(fs::read_directory(&f.dst).unwrap().len(), 1);
}

#[test]
fn cancelling_overwrite_or_append_preserves_existing_destination_and_recovers_stage() {
    for moving in [false, true] {
        for append in [false, true] {
            if moving && !append {
                continue;
            } // A same-device rename completes in one step.
            let mut f = Fixture::new();
            fs::write_bytes(&f.src.join("one.txt"), &vec![3; 2 * 1024 * 1024]).unwrap();
            f.start(moving);
            if append {
                f.key(BaseKey::Char('p'));
            } else {
                f.key(BaseKey::Enter);
            }
            assert!(!jobs::step(&mut f.app));
            assert_eq!(fs::read_bytes(&f.dst.join("one.txt")).unwrap(), b"target");
            f.key(BaseKey::Esc);
            f.pump();
            assert_eq!(fs::read_bytes(&f.dst.join("one.txt")).unwrap(), b"target");
            assert_eq!(fs::read_directory(&f.dst).unwrap().len(), 1);
            assert_eq!(f.app.left.files.selected_snapshot(), ["one.txt"]);
        }
    }
}

#[test]
fn progress_window_draws_recursive_totals_and_current_file_progress() {
    use ratatui::{buffer::Buffer, layout::Rect};
    let mut f = Fixture::new();
    let dir = f.src.join("group");
    fs::create_dir(&dir).unwrap();
    fs::write_bytes(&dir.join("content"), &vec![3; 1024 * 1024]).unwrap();
    f.app.config.interface.copy_show_total = true;
    f.app.refresh_both();
    f.app.left.files.position_on("group");
    f.key(BaseKey::F(5));
    f.key(BaseKey::Enter);
    assert!(!jobs::step(&mut f.app));
    assert!(!jobs::step(&mut f.app));
    let area = Rect::new(0, 0, 100, 30);
    let mut buf = Buffer::empty(area);
    rustcommander::draw::render(&f.app, area, &mut buf);
    let text = (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "Current file: 25%",
        "Total: 25%",
        "262 144 / 1 048 576",
        "0 / 2",
    ] {
        assert!(text.contains(expected), "{expected}\n{text}");
    }
}
