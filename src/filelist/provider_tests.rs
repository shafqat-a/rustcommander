use super::*;
use crate::keys::{BaseKey, Input, Key};
use crate::state::SideId;
use crate::{actions, draw, input, App};
use provider::{MemoryPanel, PanelItem, PanelListing};
use std::sync::Arc;

fn item(key: u64, name: &str, size: u64) -> PanelItem {
    let mut item = PanelItem::new(key, name);
    item.info.size = size;
    item.description = format!("description {key}");
    item.data.user_data = Some(vec![key as u8]);
    item
}

fn listing(add_parent: bool, items: Vec<PanelItem>) -> PanelListing {
    PanelListing { add_parent, items }
}

#[test]
fn update_plugin_refresh_preserves_duplicate_identity_and_visible_selection_order() {
    let dir = fs::TestScratchDir::new();
    let mut app = App::fresh(dir.0.clone(), dir.0.clone());
    let panel = Arc::new(MemoryPanel::new(
        "Feed",
        listing(
            true,
            vec![item(4, "same", 8), item(2, "same", 9), item(7, "third", 10)],
        ),
    ));
    app.set_panel_provider(SideId::Left, panel.clone());
    app.left.files.apply_sort_mode(SortBy::Unsorted);
    app.left.files.position_on("same");
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Insert)));
    assert_eq!(panel.selected_keys(), [4]);
    assert_eq!(
        app.left
            .files
            .get_item(-1)
            .unwrap()
            .provider
            .as_ref()
            .unwrap()
            .key,
        2
    );
    let updated = panel.clone();
    std::thread::spawn(move || {
        updated.replace(listing(
            true,
            vec![
                item(7, "third", 10),
                item(2, "renamed", 9),
                item(4, "same", 8),
            ],
        ));
    })
    .join()
    .unwrap();
    app.refresh_both();
    assert_eq!(app.left.files.get_item(-2).unwrap().info.name, "renamed");
    assert!(app.left.files.get_item(-3).is_none());
    assert!(app.left.files.get_item(4).is_none());
    let files = &mut app.left.files;
    files.reset_selection(false);
    let selected = files.next_selected().unwrap();
    assert_eq!(selected.provider.as_ref().unwrap().key, 4);
    assert_eq!(
        selected.provider.as_ref().unwrap().user_data.as_deref(),
        Some(&[4][..])
    );
    assert!(files.next_selected().is_none());
    assert_eq!(files.get_item(1).unwrap().info.name, "third");
    files.set_sort_mode(SortBy::Size, false);
    assert_eq!(files.get_item(1).unwrap().info.size, 10);
    files.set_sort_mode(SortBy::Unsorted, false);
    assert_eq!(files.get_item(2).unwrap().info.name, "renamed");
    files.select_all(true);
    assert_eq!(panel.selected_keys().len(), 3);
    files.restore_previous_selection();
    assert_eq!(panel.selected_keys(), [4]);
    files.position_on("..");
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Enter)));
    assert!(matches!(&app.left.files.place, Place::Dir(path) if path == &dir.0));
}

#[test]
fn update_plugin_failure_preserves_listing_then_recovers_and_renders_description() {
    let dir = fs::TestScratchDir::new();
    let mut app = App::fresh(dir.0.clone(), dir.0.clone());
    let panel = Arc::new(MemoryPanel::new(
        "Feed",
        listing(false, vec![item(1, "virtual.txt", 99)]),
    ));
    app.set_panel_provider(SideId::Left, panel.clone());
    assert_eq!(app.left.files.len_view(), 1);
    app.left.files.toggle_select(true);
    panel.replace(listing(true, vec![item(1, "a", 3), item(1, "b", 4)]));
    app.refresh_both();
    assert!(app
        .left
        .files
        .error
        .as_deref()
        .unwrap()
        .contains("duplicate"));
    assert_eq!(app.left.files.current().unwrap().info.name, "virtual.txt");
    assert_eq!(panel.selected_keys(), [1]);
    panel.replace(listing(true, vec![item(1, "virtual.txt", 99)]));
    app.refresh_both();
    assert_eq!(app.left.files.len_view(), 2);
    assert!(app.left.files.error.is_none());
    assert_eq!(panel.selected_keys(), [1]);
    app.right.visible = false;
    app.left.files.set_view_mode(6);
    let rect = ratatui::layout::Rect::new(0, 0, 100, 17);
    let mut buf = ratatui::buffer::Buffer::empty(rect);
    draw::render(&app, rect, &mut buf);
    let text: String = buf.content.iter().map(|cell| cell.symbol()).collect();
    assert!(
        text.contains("Feed") && text.contains("description 1") && text.contains("virtual.txt")
    );
    assert!(!fs::exists(&dir.file("virtual.txt")));
}

#[test]
fn provider_virtual_paths_never_become_disk_job_or_viewer_targets() {
    let dir = fs::TestScratchDir::new();
    let disk = dir.file("untouched");
    fs::write_bytes(&disk, b"private contents").unwrap();
    let mut app = App::fresh(dir.0.clone(), dir.0.clone());
    let mut row = item(5, "virtual", 10);
    row.data.virtual_path = Some(disk.to_string_lossy().into_owned());
    row.info.path = disk.clone();
    let panel = Arc::new(MemoryPanel::new("Feed", listing(false, vec![row])));
    app.set_panel_provider(SideId::Left, panel.clone());
    assert!(app
        .left
        .files
        .current()
        .unwrap()
        .info
        .path
        .as_os_str()
        .is_empty());
    for key in [
        BaseKey::Enter,
        BaseKey::F(3),
        BaseKey::F(4),
        BaseKey::F(5),
        BaseKey::F(8),
    ] {
        input::on_input(&mut app, Input::Key(Key::plain(key)));
        assert!(
            app.job.is_none()
                && app.screens.is_empty()
                && app.modal.is_empty()
                && app.shell.is_none()
        );
    }
    actions::run_menu(&mut app, "compare");
    assert_eq!(panel.selected_keys(), [5]);
    assert_eq!(fs::read_bytes(&disk).unwrap(), b"private contents");
}

#[test]
fn provider_keeps_disk_startup_paths_and_panel_mode_when_setup_is_saved() {
    let dir = fs::TestScratchDir::new();
    let mut app = App::fresh(dir.0.clone(), dir.0.clone());
    app.left.files.set_view_mode(3);
    let panel = Arc::new(MemoryPanel::new("Ephemeral", listing(false, vec![])));
    app.set_panel_provider(SideId::Left, panel);
    app.left.files.set_view_mode(7);
    app.sync_config_from_panels();
    assert_eq!(app.config.left_path.as_ref(), Some(&dir.0));
    assert_eq!(app.config.left_mode, 3);
}

#[test]
fn provider_row_highlight_uses_supplied_metadata_and_quick_view_avoids_host_files() {
    use crate::config::HighlightRule;
    let dir = fs::TestScratchDir::new();
    let mut app = App::fresh(dir.0.clone(), dir.0.clone());
    let mut rule = HighlightRule::from_form(&["*.txt".into(), "!".into(), "10".into()], &[false]);
    rule.size_used = true;
    rule.size_above = "100".into();
    app.config.highlights = vec![rule];
    app.config.panel.highlight = true;
    let mut large = item(12, "large.txt", 150);
    large.data.virtual_path = Some(dir.file("secret").display().to_string());
    let panel = Arc::new(MemoryPanel::new(
        "Sizes",
        listing(false, vec![item(11, "small.txt", 10), large]),
    ));
    app.set_panel_provider(SideId::Left, panel);
    app.left.files.position_on("large.txt");
    app.right.view = crate::state::PanelView::Quick;
    fs::write_bytes(&dir.file("secret"), b"private fixture").unwrap();
    crate::auxpanel::refresh(&mut app);
    let rect = ratatui::layout::Rect::new(0, 0, 100, 18);
    let mut buf = ratatui::buffer::Buffer::empty(rect);
    draw::render(&app, rect, &mut buf);
    let text: String = buf.content.iter().map(|cell| cell.symbol()).collect();
    assert!(
        text.contains("!large") && !text.contains("!small"),
        "{text}"
    );
    assert!(text.contains("Preview unavailable") && !text.contains("private fixture"));
}

#[test]
fn provider_error_and_explicit_parent_have_no_disk_fallback() {
    #[derive(Debug)]
    struct Unavailable;
    impl provider::PanelProvider for Unavailable {
        fn title(&self) -> &str {
            "Unavailable"
        }
        fn listing(&self) -> Result<PanelListing, String> {
            Err("upstream is offline".into())
        }
        fn selection_changed(&self, _: &[u64]) {}
    }
    let mut files = FileList::open(
        Place::Provider(Arc::new(Unavailable)),
        ListOpt::default(),
        3,
    );
    assert_eq!(files.error.as_deref(), Some("upstream is offline"));
    assert!(files.current().is_none());
    let mut parent = item(9, "..", 0);
    parent.info.is_dir = true;
    for add_parent in [true, false] {
        let panel = Arc::new(MemoryPanel::new(
            "Parent",
            listing(add_parent, vec![parent.clone()]),
        ));
        files.set_provider(panel.clone());
        assert_eq!(files.len_view(), 1);
        assert!(files.current().unwrap().is_up);
        assert!(!files.toggle_select(true));
        assert!(panel.selected_keys().is_empty());
    }
}

#[test]
fn provider_metadata_uses_shared_panel_filters_and_compare_only_sees_visible_rows() {
    use crate::filefilter::PanelFilters;
    use crate::filefilterparams::{FileFilterParams, FilterArea, FFF_EXCLUDE, FFF_INCLUDE};

    let dir = fs::TestScratchDir::new();
    let mut app = App::fresh(dir.0.clone(), dir.0.clone());
    let left = Arc::new(MemoryPanel::new(
        "Left feed",
        listing(
            true,
            vec![
                item(1, "large.txt", 100),
                item(2, "small.txt", 4),
                item(3, "hidden.bin", 100),
            ],
        ),
    ));
    let right = Arc::new(MemoryPanel::new(
        "Right feed",
        listing(false, vec![item(9, "large.txt", 100)]),
    ));
    app.set_panel_provider(SideId::Left, left.clone());
    app.set_panel_provider(SideId::Right, right.clone());

    let mut rule = FileFilterParams::default();
    rule.set_mask(true, "*.txt");
    rule.set_size(true, "10", "");
    rule.set_flags(FilterArea::PanelLeft, FFF_INCLUDE);
    rule.set_flags(FilterArea::PanelRight, FFF_EXCLUDE);
    let mut filters = PanelFilters::default();
    filters.rules.push(rule);
    let filters = Arc::new(filters);
    app.left.files.opt.filters = filters.clone();
    app.right.files.opt.filters = filters;
    app.refresh_both();

    let left_list = &app.left.files;
    assert!(left_list.filter_is_enabled());
    assert_eq!(left_list.len_view(), 2);
    assert!(left_list.get_item(0).unwrap().is_up);
    assert_eq!(left_list.get_item(1).unwrap().info.name, "large.txt");
    assert!(left_list.filtered_extensions.contains(".bin"));
    assert_eq!(app.right.files.len_view(), 0);

    actions::run_menu(&mut app, "compare");
    assert_eq!(
        left.selected_keys(),
        [1],
        "the hidden counterpart cannot match"
    );
    assert!(
        right.selected_keys().is_empty(),
        "a hidden row cannot be marked by Compare"
    );
    app.left.files.clear_selection();
    app.left.files.select_all(true);
    assert_eq!(
        left.selected_keys(),
        [1],
        "Ctrl+Plus and Compare share visibility"
    );
    app.left.files.reset_selection(false);
    assert_eq!(
        app.left
            .files
            .next_selected()
            .unwrap()
            .provider
            .as_ref()
            .unwrap()
            .key,
        1
    );
    assert!(app.left.files.next_selected().is_none());
}

#[test]
fn provider_filter_edit_survives_return_to_disk_panel() {
    use BaseKey::*;
    let dir = fs::TestScratchDir::new();
    fs::write_bytes(&dir.0.join("on-disk.log"), b"a").unwrap();
    fs::write_bytes(&dir.0.join("on-disk.txt"), b"b").unwrap();
    let mut app = App::fresh(dir.0.clone(), dir.0.clone());
    app.config.auto_save = false;
    let panel = Arc::new(MemoryPanel::new(
        "Feed",
        listing(
            true,
            vec![item(1, "virtual.log", 1), item(2, "virtual.txt", 1)],
        ),
    ));
    app.set_panel_provider(SideId::Left, panel);
    let press = |app: &mut App, base| input::on_input(app, Input::Key(Key::plain(base)));
    input::on_input(
        &mut app,
        Input::Key(Key {
            base: Char('i'),
            ctrl: true,
            alt: false,
            shift: false,
        }),
    );
    press(&mut app, Insert);
    input::on_input(&mut app, Input::Paste("Logs".into()));
    press(&mut app, Tab);
    press(&mut app, Tab);
    input::on_input(&mut app, Input::Paste("*.log".into()));
    press(&mut app, Enter);
    press(&mut app, Char('+'));
    press(&mut app, Enter);
    assert_eq!(app.left.files.len_view(), 2);
    assert_eq!(app.left.files.get_item(1).unwrap().info.name, "virtual.log");
    app.left.files.position_on("..");
    press(&mut app, Enter);
    assert!(!app.left.files.is_provider());
    assert_eq!(app.left.files.len_view(), 2);
    assert_eq!(app.left.files.get_item(1).unwrap().info.name, "on-disk.log");
}

#[test]
fn swap_follows_provider_focus_and_restores_disk_panel_on_the_new_side() {
    let left = fs::TestScratchDir::new();
    let right = fs::TestScratchDir::new();
    fs::write_bytes(&left.file("selected.txt"), b"source").unwrap();
    let mut app = App::fresh(left.0.clone(), right.0.clone());
    app.left.files.position_on("selected.txt");
    let panel = Arc::new(MemoryPanel::new("Feed", listing(true, vec![item(91, "virtual", 0)])));
    app.set_panel_provider(SideId::Left, panel.clone());
    app.left.files.position_on("virtual");
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Insert)));
    input::on_input(&mut app, Input::Key(Key { base: BaseKey::Char('u'), ctrl: true, alt: false, shift: false }));
    assert_eq!(app.active, SideId::Right);
    assert!(app.active_side().files.is_provider());
    assert_eq!(panel.selected_keys(), [91]);
    app.right.files.position_on("..");
    input::on_input(&mut app, Input::Key(Key::plain(BaseKey::Enter)));
    assert_eq!(app.active_side().files.current().unwrap().info.name, "selected.txt");
    assert_eq!(app.right.files.opt.filter_area, crate::filefilterparams::FilterArea::PanelRight);
    assert_eq!(app.work_dir(), left.0);
}

#[test]
fn file_lookup_by_basename_returns_the_visible_provider_identity() {
    let dir = fs::TestScratchDir::new();
    let mut app = App::fresh(dir.0.clone(), dir.0.clone());
    app.set_panel_provider(
        SideId::Left,
        Arc::new(MemoryPanel::new(
            "Lookup",
            listing(
                false,
                vec![item(4, "first/REPORT", 2), item(7, "second/report", 2)],
            ),
        )),
    );
    let list = &mut app.left.files;
    list.apply_sort_mode(SortBy::Unsorted);
    assert_eq!(list.find_file("REPORT", false), None);
    assert_eq!(list.find_file("report", true), Some(1));
    assert_eq!(list.find_file("Report", true), Some(0));
    list.position_on("SECOND/REPORT");
    let copy = list.current().unwrap().clone();
    let provider = copy.provider.unwrap();
    assert_eq!(provider.key, 7);
    assert_eq!(provider.user_data.as_deref(), Some(&[7][..]));
}

#[test]
fn panel_navigation_draws_endpoints_and_keeps_the_visible_cursor_in_page_order() {
    use BaseKey::*;
    let dir = fs::TestScratchDir::new();
    let mut app = App::fresh(dir.0.clone(), dir.0.clone());
    let items = (0..30)
        .map(|i| item(i + 1, &format!("item{i:02}"), i))
        .collect();
    let provider = Arc::new(MemoryPanel::new("Navigation", listing(false, items)));
    app.set_panel_provider(SideId::Left, provider.clone());
    app.left.files.set_view_mode(3);
    input::on_input(&mut app, Input::Resize(100, 12));
    let area = ratatui::layout::Rect::new(0, 0, app.cols, app.rows);
    let rect = draw::layout(&app, area).left.unwrap();
    let rows = draw::file_rows(rect, &app.config.panel);
    let press = |app: &mut App, base| input::on_input(app, Input::Key(Key::plain(base)));
    let verify = |app: &App, position, first| {
        let files = &app.left.files;
        assert_eq!((files.cursor, files.scroll), (position, first));
        let mut buffer = ratatui::buffer::Buffer::empty(area);
        draw::render(app, area, &mut buffer);
        let y = draw::file_first_row(rect, &app.config.panel) + (position - first) as u16;
        let line: String = (rect.x..rect.right())
            .map(|x| buffer[(x, y)].symbol())
            .collect();
        assert!(line.contains(&format!("item{position:02}")), "{line}");
    };
    assert_eq!(app.left.files.len_view(), 30);
    press(&mut app, End);
    verify(&app, 29, 30 - rows);
    press(&mut app, Home);
    verify(&app, 0, 0);
    for _ in 0..rows {
        press(&mut app, Down);
    }
    verify(&app, rows, 1);
    press(&mut app, PageDown);
    verify(&app, rows * 2 - 1, rows);
    press(&mut app, PageUp);
    verify(&app, rows, 1);

    provider.replace(listing(false, vec![]));
    app.refresh_both();
    for base in [End, Home, Up, Down, PageUp, PageDown] {
        press(&mut app, base);
        let files = &app.left.files;
        assert_eq!((files.len_view(), files.cursor, files.scroll), (0, 0, 0));
    }
}

#[test]
fn file_panel_wheel_scrolls_the_viewport_and_cursor_together_with_alt_single_rows() {
    use crate::keys::{Mouse, MouseKind};
    let dir = fs::TestScratchDir::new();
    let mut app = App::fresh(dir.0.clone(), dir.0.clone());
    let items = (0..30)
        .map(|i| item(i + 1, &format!("item{i:02}"), i))
        .collect();
    app.set_panel_provider(
        SideId::Left,
        Arc::new(MemoryPanel::new("Wheel", listing(false, items))),
    );
    app.left.files.set_view_mode(3);
    input::on_input(&mut app, Input::Resize(100, 12));
    let wheel = |app: &mut App, kind, alt| {
        input::on_input(
            app,
            Input::Mouse(Mouse {
                x: 12,
                y: 4,
                kind,
                alt,
                ctrl: false,
                shift: false,
            }),
        )
    };
    let pos = |app: &App| (app.left.files.cursor, app.left.files.scroll);
    wheel(&mut app, MouseKind::ScrollDown, false);
    assert_eq!(pos(&app), (3, 3));
    wheel(&mut app, MouseKind::ScrollDown, true);
    assert_eq!(pos(&app), (4, 4));
    wheel(&mut app, MouseKind::ScrollUp, true);
    assert_eq!(pos(&app), (3, 3));
    for _ in 0..12 {
        wheel(&mut app, MouseKind::ScrollDown, false);
    }
    let area = ratatui::layout::Rect::new(0, 0, app.cols, app.rows);
    let rect = draw::layout(&app, area).left.unwrap();
    assert_eq!(
        pos(&app),
        (29, 30 - draw::file_rows(rect, &app.config.panel))
    );
    for _ in 0..12 {
        wheel(&mut app, MouseKind::ScrollUp, false);
    }
    assert_eq!(pos(&app), (0, 0));
}
