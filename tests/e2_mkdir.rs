use rustcommander::{
    App,
    input::on_input,
    keys::{BaseKey, Input, Key},
    platform::{env, fs},
    widgets::Modal,
};

fn fixture(test: impl FnOnce(&mut App, &std::path::Path)) {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = env::temp_dir().join(format!("rc-e2-{n}"));
    fs::create_dir(&dir).unwrap();
    test(&mut App::fresh(dir.clone(), dir.clone()), &dir);
    fs::remove_tree(&dir).unwrap();
}
fn press(app: &mut App, base: BaseKey) {
    on_input(app, Input::Key(Key::plain(base)));
}
fn paste(app: &mut App, text: &str) {
    on_input(app, Input::Paste(text.into()));
}
fn open(app: &mut App) {
    press(app, BaseKey::F(7));
}
fn multi(app: &mut App) {
    on_input(
        app,
        Input::Key(Key {
            base: BaseKey::Char('m'),
            ctrl: false,
            alt: true,
            shift: false,
        }),
    );
}
#[test]
fn f7_creates_quoted_multiple_nested_names_and_refreshes_both_file_lists() {
    fixture(|app, dir| {
        open(app);
        paste(app, "alpha/one; \"be,ta\" ,最後");
        multi(app);
        press(app, BaseKey::Enter);
        for name in ["alpha/one", "be,ta", "最後"] {
            assert!(dir.join(name).is_dir(), "{name}");
        }
        assert_eq!(app.left.files.current().unwrap().info.name, "最後");
        assert!(
            app.right
                .files
                .entries
                .iter()
                .any(|e| e.info.name == "be,ta")
        );
    });
}
#[test]
fn mkdir_cancel_and_skip_preserve_existing_items_and_continue_in_order() {
    fixture(|app, dir| {
        fs::write_bytes(&dir.join("existing"), b"keep").unwrap();
        open(app);
        paste(app, "never");
        press(app, BaseKey::Esc);
        assert!(!dir.join("never").exists());
        open(app);
        paste(app, "first;existing;later");
        multi(app);
        press(app, BaseKey::Enter);
        assert!(dir.join("first").is_dir());
        assert!(!dir.join("later").exists());
        assert!(matches!(app.modal.last(), Some(Modal::Ask(_))));
        press(app, BaseKey::Right);
        press(app, BaseKey::Enter);
        assert!(dir.join("later").is_dir());
        assert_eq!(fs::read_bytes(&dir.join("existing")).unwrap(), b"keep");
    });
}
#[test]
fn single_name_preserves_spaces_and_delimiters_and_posix_links_keep_relative_target() {
    fixture(|app, dir| {
        open(app);
        paste(app, " a,b;c ");
        press(app, BaseKey::Enter);
        assert!(dir.join(" a,b;c ").is_dir());
        open(app);
        paste(app, "sym");
        press(app, BaseKey::Tab);
        press(app, BaseKey::End);
        press(app, BaseKey::Tab);
        paste(app, " a,b;c ");
        press(app, BaseKey::Enter);
        assert_eq!(
            std::fs::read_link(dir.join("sym")).unwrap(),
            std::path::Path::new(" a,b;c ")
        );
    });
}

#[test]
fn retry_existing_leaf_after_external_removal_and_skip_all_later_conflicts() {
    fixture(|app, dir| {
        for name in ["retry", "skip1", "skip2"] {
            fs::write_bytes(&dir.join(name), b"keep").unwrap();
        }
        open(app);
        paste(app, "retry; skip1; skip2; after/end");
        multi(app);
        press(app, BaseKey::Enter);
        assert!(matches!(app.modal.last(),Some(Modal::Ask(m)) if m.id=="mkdir.error"));
        fs::remove_file(&dir.join("retry")).unwrap();
        press(app, BaseKey::Enter);
        assert!(dir.join("retry").is_dir());
        assert!(
            matches!(app.modal.last(),Some(Modal::Ask(m)) if m.lines.iter().any(|l|l.ends_with("skip1")))
        );
        press(app, BaseKey::Right);
        press(app, BaseKey::Right);
        press(app, BaseKey::Enter);
        assert!(app.modal.is_empty());
        assert!(dir.join("after/end").is_dir());
        assert_eq!(app.left.files.current().unwrap().info.name, "after");
        assert_eq!(fs::read_bytes(&dir.join("skip2")).unwrap(), b"keep");
    });
}

#[test]
fn cancel_after_partial_success_and_empty_list_and_existing_directory() {
    fixture(|app, dir| {
        fs::create_dir(&dir.join("exists")).unwrap();
        open(app);
        paste(app, "yes;exists;never");
        multi(app);
        press(app, BaseKey::Enter);
        assert!(dir.join("yes").is_dir());
        assert!(matches!(app.modal.last(),Some(Modal::Ask(m)) if m.id=="mkdir.error"));
        press(app, BaseKey::Esc);
        assert!(!dir.join("never").exists());
        open(app);
        paste(app, " , ; \"\"");
        press(app, BaseKey::Enter);
        assert!(
            matches!(app.modal.last(),Some(Modal::Ask(m)) if m.lines.iter().any(|l| l=="Incorrect folders list"))
        );
    });
}

#[test]
fn junction_reports_unsupported_without_creating_any_directories() {
    fixture(|app, dir| {
        open(app);
        paste(app, "unused/leaf");
        press(app, BaseKey::Tab);
        press(app, BaseKey::F(4));
        press(app, BaseKey::Down);
        press(app, BaseKey::Enter);
        press(app, BaseKey::Tab);
        paste(app, "dest");
        press(app, BaseKey::Enter);
        assert!(
            matches!(app.modal.last(),Some(Modal::Ask(m)) if m.lines.iter().any(|l|l.contains("junction")))
        );
        assert!(!dir.join("unused").exists());
        press(app, BaseKey::Esc);
        assert!(app.modal.is_empty());
    });
}

#[test]
fn f7_from_tree_targets_the_current_directory_and_virtual_sources_are_inert() {
    fixture(|app, dir| {
        let subtree = dir.join("selected");
        fs::create_dir(&subtree).unwrap();
        fs::create_dir(&subtree.join("child")).unwrap();
        app.tree_mount_roots = Some(vec![dir.to_path_buf()]);
        app.tree_cache_dir = Some(dir.join("private-cache"));
        app.config.tree.turn_off_completely = false;
        rustcommander::actions::run_menu(app, "left.tree");
        press(app, BaseKey::Down);
        let selected = app.left.tree.current().unwrap().path.clone();
        assert_eq!(selected, subtree);
        open(app);
        paste(app, "nested");
        press(app, BaseKey::Enter);
        assert!(selected.join("nested").is_dir());
        assert!(!dir.join("nested").exists());
        app.left.view = rustcommander::state::PanelView::Files;
        app.left.files.place = rustcommander::filelist::Place::Archive {
            path: dir.join("unused.zip"),
            prefix: String::new(),
        };
        open(app);
        assert!(app.modal.is_empty());
    });
}

#[test]
fn popup_cancel_keeps_none_selected_and_skips_the_disabled_target() {
    fixture(|app, dir| {
        open(app);
        paste(app, "λx");
        press(app, BaseKey::Left);
        press(app, BaseKey::Delete);
        press(app, BaseKey::Char('界'));
        press(app, BaseKey::Tab);
        press(app, BaseKey::F(4));
        press(app, BaseKey::End);
        press(app, BaseKey::Esc);
        press(app, BaseKey::Tab);
        press(app, BaseKey::Char(' '));
        press(app, BaseKey::Enter);
        assert!(dir.join("λ界").is_dir());
        assert!(app.config.multi_make_dir);
    });
}

#[test]
fn choosing_a_symbolic_link_never_replaces_an_existing_link() {
    fixture(|app, dir| {
        fs::create_symbolic_link(&dir.join("here"), std::path::Path::new("old-target"), true)
            .unwrap();
        open(app);
        paste(app, "here");
        press(app, BaseKey::Tab);
        press(app, BaseKey::End);
        press(app, BaseKey::Tab);
        paste(app, "new-target");
        press(app, BaseKey::Enter);
        assert!(matches!(app.modal.last(),Some(Modal::Ask(m)) if m.id=="mkdir.error"));
        press(app, BaseKey::Esc);
        assert_eq!(
            std::fs::read_link(dir.join("here")).unwrap(),
            std::path::Path::new("old-target")
        );
    });
}

#[test]
fn history_picker_can_replace_the_folder_name_or_return_to_its_draft() {
    fixture(|app, dir| {
        app.config.new_folder_history[0] = "earlier folder".into();
        let history = |app: &mut App| on_input(app, Input::Key(Key {
            base: BaseKey::Down, ctrl: true, alt: false, shift: false,
        }));
        open(app);
        paste(app, "new draft");
        history(app);
        assert!(matches!(app.modal.last(), Some(Modal::List(_))));
        press(app, BaseKey::Esc);
        history(app);
        press(app, BaseKey::Enter);
        press(app, BaseKey::Enter);
        assert!(dir.join("earlier folder").is_dir());
        assert!(!dir.join("new draft").exists());
    });
}
