use ratatui::{buffer::Buffer, layout::Rect};
use rustcommander::{
    draw, input,
    keys::{BaseKey, Input, Key},
    platform::{env, fs},
    state::{Screen, SideId},
    App,
};
use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let root = env::temp_dir().join(format!(
            "rc-d3-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        for side in ["left", "right"] {
            fs::create_dir(&root.join(side)).unwrap();
        }
        Self(root)
    }
    fn write(&self, name: &str, bytes: &[u8]) {
        fs::write_bytes(&self.0.join(name), bytes).unwrap();
    }
    fn app(&self) -> App {
        App::fresh(self.0.join("left"), self.0.join("right"))
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_tree(&self.0).unwrap();
    }
}
fn key(app: &mut App, base: BaseKey, ctrl: bool) {
    input::on_input(
        app,
        Input::Key(Key {
            base,
            ctrl,
            alt: false,
            shift: false,
        }),
    );
}
fn open_left(app: &mut App, shortcut: char) {
    key(app, BaseKey::Tab, false);
    key(app, BaseKey::Char(shortcut), true);
    assert_eq!(app.active, SideId::Right);
    key(app, BaseKey::Tab, false);
}
fn panel(app: &App) -> String {
    let area = Rect::new(0, 0, 110, 30);
    let mut buf = Buffer::empty(area);
    draw::render(app, area, &mut buf);
    (0..30)
        .map(|y| (0..55).map(|x| buf[(x, y)].symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}
#[test]
fn info_opposite_directory_description_view_edit_sections() {
    use BaseKey::*;
    let f = Fixture::new();
    f.write("left/note.txt", b"WRONG PANEL");
    f.write("right/note.txt", b"RIGHT DESCRIPTION");
    let mut app = f.app();
    app.config.system.folder_info_files = "Missing,note.*".into();
    open_left(&mut app, 'l');
    assert!(panel(&app).contains("RIGHT DESCRIPTION"));
    key(&mut app, F(3), false);
    assert!(
        matches!(app.screens.last(),Some(Screen::Viewer(v)) if v.path==f.0.join("right/note.txt"))
    );
    key(&mut app, Esc, false);
    key(&mut app, F(4), false);
    assert!(
        matches!(app.screens.last(),Some(Screen::Editor(e)) if e.path==f.0.join("right/note.txt"))
    );
    key(&mut app, Esc, false);
    key(&mut app, F(12), true);
    key(&mut app, Down, false);
    key(&mut app, Down, false);
    key(&mut app, Char('-'), false);
    assert!(!panel(&app).contains("RIGHT DESCRIPTION"));
}
#[test]
fn quick_view_scroll_and_opposite_cursor_stay_in_sync() {
    use BaseKey::*;
    let f = Fixture::new();
    let long = (0..200)
        .map(|n| format!("Line {n:03} with enough text to span more than four KiB\n"))
        .collect::<String>();
    f.write("right/a", long.as_bytes());
    f.write("right/b", b"Second file\n");
    let mut app = f.app();
    app.right.files.position_on("a");
    open_left(&mut app, 'q');
    key(&mut app, End, false);
    assert!(panel(&app).contains("Line 199"));
    key(&mut app, Char('+'), false);
    assert!(panel(&app).contains("Second file"));
    assert_eq!(app.active, SideId::Left);
    key(&mut app, F(3), false);
    assert!(matches!(app.screens.last(),Some(Screen::Viewer(v)) if v.path==f.0.join("right/b")));
}

#[test]
fn quick_updates_directory_counts_binary_failures_and_virtual_rows() {
    use rustcommander::{auxpanel, filelist::ItemSource};
    use BaseKey::*;
    let f = Fixture::new();
    fs::create_dir(&f.0.join("right/dir")).unwrap();
    fs::create_dir(&f.0.join("right/dir/nest")).unwrap();
    f.write("right/dir/data", b"1234");
    f.write("right/dir/nest/b", b"56");
    f.write("right/bin", &[0x41, 0, 0xff]);
    f.write("right/missing", b"soon gone");
    let mut app = f.app();
    app.right.files.position_on("dir");
    open_left(&mut app, 'q');
    while auxpanel::advance(&mut app) {}
    let screen = panel(&app);
    assert!(
        screen.contains("Folders: 1") && screen.contains("Files: 2") && screen.contains("Bytes: 6")
    );
    app.right.files.position_on("bin");
    auxpanel::refresh(&mut app);
    assert!(panel(&app).contains("41 00 FF"));
    key(&mut app, F(4), false);
    assert!(!panel(&app).contains("41 00 FF"));
    app.right.files.position_on("missing");
    std::fs::remove_file(f.0.join("right/missing")).unwrap();
    auxpanel::refresh(&mut app);
    assert!(panel(&app).contains("No such file"));
    let current = app.right.files.current_mut().unwrap();
    current.source = ItemSource::Plugin;
    current.info.path = f.0.join("right/bin");
    auxpanel::refresh(&mut app);
    assert!(panel(&app).contains("Preview unavailable"));
    key(&mut app, F(3), false);
    assert!(app.screens.is_empty());
}

#[test]
fn quick_title_follows_opposite_file_and_help_focus() {
    use BaseKey::*;
    let f = Fixture::new();
    f.write("right/a", b"FIRST");
    f.write("right/b", b"NEXT");
    let mut app = f.app();
    app.right.files.position_on("a");
    open_left(&mut app, 'q');
    assert!(panel(&app)
        .lines()
        .next()
        .unwrap()
        .contains("a - Quick view"));
    key(&mut app, Char('+'), false);
    assert!(panel(&app)
        .lines()
        .next()
        .unwrap()
        .contains("b - Quick view"));
    key(&mut app, F(1), false);
    assert!(
        matches!(app.screens.last(), Some(Screen::Help(h)) if h.current().title()=="Quick view panel")
    );
}

#[test]
fn info_sections_round_trip_far_system_key_and_swap_source() {
    use rustcommander::{config::InfoPanelSettings, configdb::ConfigDb};
    use BaseKey::*;
    let f = Fixture::new();
    f.write("right/DirInfo", b"RIGHT DESC");
    f.write("left/DirInfo", b"LEFT DESC");
    let mut app = f.app();
    open_left(&mut app, 'l');
    key(&mut app, F(12), true);
    key(&mut app, Down, false);
    key(&mut app, Char('-'), false);
    assert_eq!(app.config.info_panel.sections, "10111");
    let path = f.0.join("far.db");
    app.config
        .info_panel
        .save(&ConfigDb::open_at(&path).unwrap())
        .unwrap();
    let db = ConfigDb::open_at(&path).unwrap();
    assert_eq!(
        db.get_string("System", "ShowStatusInfo").as_deref(),
        Some("10111")
    );
    assert_eq!(InfoPanelSettings::load(&db).sections, "10111");
    key(&mut app, Char('u'), true);
    let area = Rect::new(0, 0, 110, 30);
    let mut buf = Buffer::empty(area);
    draw::render(&app, area, &mut buf);
    let right = (0..30)
        .map(|y| (55..110).map(|x| buf[(x, y)].symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(right.contains("RIGHT DESC") && !right.contains("LEFT DESC"));
}

#[test]
fn quick_view_large_file_end_and_reload_preserve_current_location() {
    use BaseKey::*;
    let f = Fixture::new();
    let mut bytes = b"Data in an early row\n".repeat(112_000);
    bytes.extend_from_slice(b"LAST PREVIEW LINE\n");
    f.write("right/large.txt", &bytes);
    let mut app = f.app();
    app.right.files.position_on("large.txt");
    open_left(&mut app, 'q');
    assert!(panel(&app).contains("Data in an early row"));
    key(&mut app, End, false);
    assert!(panel(&app).contains("LAST PREVIEW LINE"));
    key(&mut app, Char('r'), true);
    assert!(panel(&app).contains("LAST PREVIEW LINE"));
    key(&mut app, Home, false);
    assert!(panel(&app).contains("Data in an early row"));
}
#[test]
fn quick_scan_escape_preserves_partial_counts() {
    use BaseKey::*;
    let f = Fixture::new();
    fs::create_dir(&f.0.join("right/dir")).unwrap();
    fs::create_dir(&f.0.join("right/dir/nest")).unwrap();
    let mut app = f.app();
    app.right.files.position_on("dir");
    open_left(&mut app, 'q');
    rustcommander::auxpanel::advance(&mut app);
    key(&mut app, Esc, false);
    assert!(panel(&app).contains("Scan interrupted"));
    assert!(!rustcommander::auxpanel::advance(&mut app));
}

#[test]
fn quick_view_search_and_goto_cross_cached_pages() {
    use BaseKey::*;
    let f = Fixture::new();
    let mut bytes = b"Early row 1234567890\n".repeat(110_000);
    bytes.extend_from_slice(b"SEARCH TARGET BEYOND PAGE\n");
    f.write("right/large.txt", &bytes);
    let mut app = f.app();
    app.right.files.position_on("large.txt");
    open_left(&mut app, 'q');
    key(&mut app, F(7), false);
    input::on_input(&mut app, Input::Paste("SEARCH TARGET".into()));
    key(&mut app, Enter, false);
    assert!(panel(&app).contains("SEARCH TARGET BEYOND PAGE"));
    key(&mut app, Home, false);
    input::on_input(
        &mut app,
        Input::Key(Key {
            base: F(8),
            alt: true,
            ctrl: false,
            shift: false,
        }),
    );
    key(&mut app, Backspace, false);
    input::on_input(&mut app, Input::Paste("110001".into()));
    key(&mut app, Enter, false);
    assert!(panel(&app).contains("SEARCH TARGET BEYOND PAGE"));
}

#[cfg(unix)]
#[test]
fn quick_view_refuses_special_files() {
    use BaseKey::*;
    let f = Fixture::new();
    let sock = std::os::unix::net::UnixListener::bind(f.0.join("right/socket")).unwrap();
    let mut app = f.app();
    app.right.files.position_on("socket");
    open_left(&mut app, 'q');
    assert!(panel(&app).contains("Not a regular file"));
    key(&mut app, F(3), false);
    assert!(app.screens.is_empty());
    drop(sock);
}

#[test]
fn passive_panel_toggles_restore_file_cursor_without_moving_focus() {
    use rustcommander::state::PanelView;
    use BaseKey::*;
    let f = Fixture::new();
    f.write("right/remember", b"PASSIVE");
    f.write("left/file", b"ACTIVE");
    let mut app = f.app();
    app.right.files.position_on("remember");
    app.left.files.position_on("file");
    for (shortcut, want) in [('q', PanelView::Quick), ('l', PanelView::Info)] {
        key(&mut app, Char(shortcut), true);
        assert_eq!(app.active, SideId::Left);
        assert_eq!(app.right.view, want);
        assert_eq!(app.left.files.current().unwrap().info.name, "file");
        key(&mut app, Char(shortcut), true);
        assert_eq!(app.right.view, PanelView::Files);
        assert_eq!(app.right.files.current().unwrap().info.name, "remember");
    }
}

#[test]
fn provider_duplicate_rows_expose_only_supplied_metadata() {
    use rustcommander::filelist::{
        provider::{MemoryPanel, PanelItem, PanelListing},
        FileList, ListOpt, Place,
    };
    use BaseKey::*;
    let f = Fixture::new();
    f.write("right/real", b"HOST CONTENT MUST STAY PRIVATE");
    let make = |id, desc: &str| {
        let mut item = PanelItem::new(id, "same");
        item.info.path = f.0.join("right/real");
        item.data.virtual_path = Some(f.0.join("right/real").display().to_string());
        item.description = desc.into();
        item
    };
    let provider = MemoryPanel::new(
        "virtual",
        PanelListing {
            add_parent: false,
            items: vec![
                make(9, "FIRST PROVIDER ROW"),
                make(4, "SECOND PROVIDER ROW"),
            ],
        },
    );
    let mut app = f.app();
    app.right.files = FileList::open(
        Place::Provider(std::sync::Arc::new(provider)),
        ListOpt::default(),
        3,
    );
    open_left(&mut app, 'q');
    let first = panel(&app);
    assert!(first.contains("FIRST PROVIDER ROW") && !first.contains("HOST CONTENT"));
    key(&mut app, Char('+'), false);
    let second = panel(&app);
    assert!(
        second.contains("SECOND PROVIDER ROW")
            && !second.contains("FIRST PROVIDER ROW")
            && !second.contains("HOST CONTENT")
    );
    key(&mut app, F(3), false);
    assert!(app.screens.is_empty());
}

#[test]
fn info_and_quick_follow_opposite_tree_cursor() {
    use BaseKey::*;
    let f = Fixture::new();
    let left = f.0.join("left");
    fs::create_dir(&left.join("one")).unwrap();
    fs::create_dir(&left.join("two")).unwrap();
    f.write("left/one/DirInfo", b"First subtree");
    f.write("left/two/DirInfo", b"Second subtree");
    let mut app = f.app();
    app.config.tree.turn_off_completely = false;
    key(&mut app, Char('t'), true);
    key(&mut app, Tab, false);
    key(&mut app, Down, false);
    assert_eq!(app.right.tree.current().unwrap().path, left.join("one"));
    key(&mut app, Char('q'), true);
    while rustcommander::auxpanel::advance(&mut app) {}
    assert!(panel(&app).contains("Files: 1"));
    key(&mut app, Char('l'), true);
    assert!(panel(&app).contains("First subtree"));
    key(&mut app, Down, false);
    assert_eq!(app.right.tree.current().unwrap().path, left.join("two"));
    assert!(panel(&app).contains("Second subtree"));
}

#[test]
fn info_description_accepts_a_quoted_relative_name_and_pattern() {
    let f = Fixture::new();
    fs::create_dir(&f.0.join("right/notes")).unwrap();
    f.write("right/notes/read, me.txt", b"Nested quoted description");
    f.write("right/DirInfo", b"Later fallback");
    let mut app = f.app();
    app.config.system.folder_info_files = "\"notes/read, me.*\",DirInfo".into();
    open_left(&mut app, 'l');
    assert!(panel(&app).contains("Nested quoted description"));
}

#[test]
fn ctrl_shift_s_switches_file_totals_and_quick_directory_sizes() {
    let f = Fixture::new();
    f.write("left/data", &[0; 1536]);
    fs::create_dir(&f.0.join("right/folder")).unwrap();
    f.write("right/folder/item", &[0; 1536]);
    let mut app = f.app();
    let toggle = |app: &mut App| {
        input::on_input(
            app,
            Input::Key(Key {
                base: BaseKey::Char('S'),
                ctrl: true,
                shift: true,
                alt: false,
            }),
        )
    };
    assert!(panel(&app).contains("1.50 K"));
    toggle(&mut app);
    assert!(panel(&app).contains("1 536"));
    let db = rustcommander::configdb::ConfigDb::open_at(&f.0.join("size.db")).unwrap();
    app.config.panel.save(&db).unwrap();
    assert!(rustcommander::config::PanelSettings::load(&db).show_bytes);
    app.right.files.position_on("folder");
    open_left(&mut app, 'q');
    while rustcommander::auxpanel::advance(&mut app) {}
    assert!(panel(&app).contains("Bytes: 1 536"));
    toggle(&mut app);
    assert!(panel(&app).contains("Bytes: 1.50 KB"));
    key(&mut app, BaseKey::Char('o'), true);
    toggle(&mut app);
    key(&mut app, BaseKey::Char('o'), true);
    while rustcommander::auxpanel::advance(&mut app) {}
    assert!(panel(&app).contains("Bytes: 1.50 KB"));
}

#[test]
fn ctrl_shift_s_reformats_visible_info_without_changing_viewer_position() {
    let f = Fixture::new();
    let description: String = (0..100)
        .map(|n| format!("description row {n:03}\n"))
        .collect();
    f.write("right/DirInfo", description.as_bytes());
    let mut app = f.app();
    app.config.system.folder_info_files = "DirInfo".into();
    open_left(&mut app, 'l');
    key(&mut app, BaseKey::PageDown, false);
    let scaled = panel(&app);
    input::on_input(
        &mut app,
        Input::Key(Key {
            base: BaseKey::Char('S'),
            ctrl: true,
            alt: false,
            shift: true,
        }),
    );
    let grouped = panel(&app);
    let first_row = |text: &str| {
        text.lines()
            .find(|line| line.contains("description row "))
            .unwrap()
            .to_owned()
    };
    assert_eq!(first_row(&scaled), first_row(&grouped));
    let disk = |text: &str| {
        text.lines()
            .find(|line| line.contains("Disk:"))
            .unwrap()
            .to_owned()
    };
    assert_ne!(disk(&scaled), disk(&grouped));
}
