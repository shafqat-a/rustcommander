//! Far's menu bar: Left, Files, Commands, Options, Right. Item ids are stable command names.

use crate::filelist::{mode_from_digit, view_mode};
use crate::state::{App, PanelView, Side, SideId};
use crate::widgets::{HItem, HMenu, HTab, VItem, VMenu};

pub fn main_menu(app: &App) -> HMenu {
    let right_active = app.active == SideId::Right && app.right.visible;
    let mut menu = HMenu {
        current: if right_active { 4 } else { 0 },
        right_active,
        submenu_open: false,
        first_visible: 0,
        pressed: None,
        tabs: vec![
            panel_tab("Left", "left", &app.left),
            files_tab(),
            commands_tab(),
            options_tab(),
            panel_tab("Right", "right", &app.right),
        ],
    };
    if app.config.tree.turn_off_completely {
        for tab in &mut menu.tabs {
            tab.items.retain(|item| !matches!(item.id.as_str(), "left.tree" | "right.tree" | "findfolder"));
        }
    }
    menu
}

pub fn bar_titles() -> [String; 5] {
    [
        "MMenuLeftTitle",
        "MMenuFilesTitle",
        "MMenuCommandsTitle",
        "MMenuOptionsTitle",
        "MMenuRightTitle",
    ]
    .map(crate::lang::msg)
}

fn panel_tab(title: &str, side: &str, panel: &Side) -> HTab {
    let mode = panel.files.mode;
    let id = |name: &str| format!("{side}.{name}");
    let mut items = vec![
        HItem::item(&id("mode.1"), "&Brief", "Ctrl+1")
            .check(mode == 1 && panel.view == PanelView::Files),
        HItem::item(&id("mode.2"), "&Medium", "Ctrl+2")
            .check(mode == 2 && panel.view == PanelView::Files),
        HItem::item(&id("mode.3"), "&Full", "Ctrl+3")
            .check(mode == 3 && panel.view == PanelView::Files),
        HItem::item(&id("mode.4"), "&Wide", "Ctrl+4")
            .check(mode == 4 && panel.view == PanelView::Files),
        HItem::item(&id("mode.5"), "&Detailed", "Ctrl+5")
            .check(mode == 5 && panel.view == PanelView::Files),
        HItem::item(&id("mode.6"), "D&escriptions", "Ctrl+6")
            .check(mode == 6 && panel.view == PanelView::Files),
        HItem::item(&id("mode.7"), "&Long descriptions", "Ctrl+7")
            .check(mode == 7 && panel.view == PanelView::Files),
        HItem::item(&id("mode.8"), "&Owners", "Ctrl+8")
            .check(mode == 8 && panel.view == PanelView::Files),
        HItem::item(&id("mode.9"), "Lin&ks", "Ctrl+9")
            .check(mode == 9 && panel.view == PanelView::Files),
        HItem::item(&id("mode.0"), "&Alternative full", "Ctrl+0")
            .check(mode == 0 && panel.view == PanelView::Files),
        HItem::sep(),
        HItem::item(&id("info"), "&Info panel", "Ctrl+L").check(panel.view == PanelView::Info),
        HItem::item(&id("tree"), "&Tree panel", "Ctrl+T").check(panel.view == PanelView::Tree),
        HItem::item(&id("quick"), "&Quick view", "Ctrl+Q").check(panel.view == PanelView::Quick),
        HItem::sep(),
        HItem::item(&id("sort"), "&Sort modes", "Ctrl+F12"),
        HItem::item(&id("longnames"), "Show long &names", "Ctrl+N")
            .check(!panel.files.opt.short_names),
        HItem::item(
            &id("toggle"),
            "Panel &on/off",
            if side == "left" { "Ctrl+F1" } else { "Ctrl+F2" },
        ),
        HItem::item(&id("reread"), "&Reread", "Ctrl+R"),
        HItem::item(
            &id("drive"),
            if side == "left" {
                "&Change drive"
            } else {
                "&Change drive"
            },
            if side == "left" { "Alt+F1" } else { "Alt+F2" },
        ),
    ];
    let _ = view_mode(mode);
    let _ = mode_from_digit;
    // Keep the checked mode readable if the view is files.
    let _ = &mut items;
    HTab {
        title: if side == "left" {
            "&Left".into()
        } else {
            "&Right".into()
        },
        items,
        cursor: 0,
    }
    .with_title(title)
}

trait TitleFix {
    fn with_title(self, title: &str) -> Self;
}
impl TitleFix for HTab {
    fn with_title(mut self, title: &str) -> Self {
        self.title = match title {
            "Left" => "&Left".into(),
            _ => "&Right".into(),
        };
        self
    }
}

fn files_tab() -> HTab {
    HTab {
        title: "&Files".into(),
        cursor: 0,
        items: vec![
            HItem::item("view", "&View", "F3"),
            HItem::item("edit", "&Edit", "F4"),
            HItem::item("copy", "&Copy", "F5"),
            HItem::item("move", "&Rename or move", "F6"),
            HItem::item("link", "Create &link", "Alt+F6"),
            HItem::item("mkdir", "Make &folder", "F7"),
            HItem::item("delete", "&Delete", "F8"),
            HItem::item("wipe", "&Wipe", "Alt+Del"),
            HItem::sep(),
            HItem::item("add", "&Add to archive", "Shift+F1"),
            HItem::item("extract", "E&xtract", "Shift+F2"),
            HItem::item("arc", "Arc&hive commands", "Shift+F3"),
            HItem::sep(),
            HItem::item("attr", "File &attributes", "Ctrl+A"),
            HItem::item("apply", "Appl&y command", "Ctrl+G"),
            HItem::item("describe", "Descri&be", "Ctrl+Z"),
            HItem::sep(),
            HItem::item("select", "&Select group", "+"),
            HItem::item("unselect", "&Unselect group", "-"),
            HItem::item("invert", "&Invert selection", "*"),
            HItem::item("restore", "&Restore selection", "Ctrl+M"),
        ],
    }
}

fn commands_tab() -> HTab {
    HTab {
        title: "&Commands".into(),
        cursor: 0,
        items: vec![
            HItem::item("find", "&Find file", "Alt+F7"),
            HItem::item("history", "&History", "Alt+F8"),
            HItem::item("video", "&Video mode", "Alt+F9"),
            HItem::item("findfolder", "Find &folder", "Alt+F10"),
            HItem::item("viewhs", "&View history", "Alt+F11"),
            HItem::item("foldhs", "Folder h&istory", "Alt+F12"),
            HItem::sep(),
            HItem::item("swap", "&Swap panels", "Ctrl+U"),
            HItem::item("togglepanels", "&Panels on/off", "Ctrl+O"),
            HItem::item("compare", "&Compare folders", ""),
            HItem::sep(),
            HItem::item("usermenu", "&Edit user menu", ""),
            HItem::item("assoc", "File &associations", ""),
            HItem::item("shortcuts", "Folder s&hortcuts", ""),
            HItem::item("filter", "File &filter", "Ctrl+I"),
            HItem::sep(),
            HItem::item("plugins", "Pl&ugin commands", "F11"),
            HItem::item("screens", "&Screens", "F12"),
            HItem::item("procs", "&Process list", "Ctrl+W"),
            HItem::item("hotplug", "Hot&plug list", ""),
            HItem::item("restore-size", "Restore panel &size", "Ctrl+Num5"),
        ],
    }
}

fn options_tab() -> HTab {
    HTab {
        title: "&Options".into(),
        cursor: 0,
        items: vec![
            HItem::item("opt.system", "&System settings", ""),
            HItem::item("opt.panel", "&Panel settings", ""),
            HItem::item("opt.tree", "&Tree settings", ""),
            HItem::item("opt.interface", "&Interface settings", ""),
            HItem::item("opt.language", "&Languages", ""),
            HItem::item("opt.plugcfg", "Pl&ugins configuration", ""),
            HItem::item("opt.plugman", "Plugin &manager", ""),
            HItem::item("opt.dialog", "&Dialog settings", ""),
            HItem::item("opt.vmenu", "&Menu settings", ""),
            HItem::item("opt.cmdline", "&Command line settings", ""),
            HItem::item("opt.complete", "A&utocomplete", ""),
            HItem::item("opt.info", "&Info panel settings", ""),
            HItem::item("opt.masks", "&File mask groups", ""),
            HItem::sep(),
            HItem::item("opt.confirm", "&Confirmations", ""),
            HItem::item("opt.modes", "File panel &modes", ""),
            HItem::item("opt.desc", "File &descriptions", ""),
            HItem::item("opt.folderinfo", "Fol&der information", ""),
            HItem::sep(),
            HItem::item("opt.viewer", "&Viewer settings", ""),
            HItem::item("opt.editor", "&Editor settings", ""),
            HItem::item("opt.codepage", "Code &pages", ""),
            HItem::sep(),
            HItem::item("opt.colors", "&Colors", ""),
            HItem::item("opt.highlight", "Files &highlighting", ""),
            HItem::sep(),
            HItem::item("save", "&Save setup", "Shift+F9"),
        ],
    }
}

pub fn sort_menu(app: &App) -> VMenu {
    sort_menu_for(app, app.active)
}

pub fn sort_menu_for(app: &App, id: SideId) -> VMenu {
    use crate::config::SortBy;
    let opt = &app.side(id).files.opt;
    let item = |id: &str, label: &str, key: &str, on: bool| VItem::item(id, label, key).check(on);
    VMenu::new(
        "sort",
        "Sort by",
        vec![
            item("name", "&Name", "Ctrl+F3", opt.sort == SortBy::Name),
            item("nameonly", "Name &only", "", opt.sort == SortBy::NameOnly),
            item("ext", "E&xtension", "Ctrl+F4", opt.sort == SortBy::Ext),
            item("write", "&Write time", "Ctrl+F5", opt.sort == SortBy::Write),
            item("size", "&Size", "Ctrl+F6", opt.sort == SortBy::Size),
            item("unsorted", "&Unsorted", "Ctrl+F7", opt.sort == SortBy::Unsorted),
            item("create", "&Creation time", "Ctrl+F8", opt.sort == SortBy::Create),
            item("access", "&Access time", "Ctrl+F9", opt.sort == SortBy::Access),
            item("change", "Chan&ge time", "", opt.sort == SortBy::Change),
            item("description", "&Description", "Ctrl+F10", opt.sort == SortBy::Description),
            item("owner", "&Owner", "Ctrl+F11", opt.sort == SortBy::Owner),
            item("allocation", "&Allocated size", "", opt.sort == SortBy::Allocation),
            item("links", "Hard-&link count", "", opt.sort == SortBy::Links),
            item("streams", "S&tream count", "", opt.sort == SortBy::Streams),
            item("streamssize", "Streams si&ze", "", opt.sort == SortBy::StreamsSize),
            VItem::sep(),
            item("reverse", "&Reverse", "", opt.reverse),
            item("dirs", "&Directories first", "", opt.dirs_first),
            item("selected", "Selected &first", "Shift+F12", opt.selected_first),
            item("groups", "Sort &groups", "Shift+F11", opt.group_sort),
        ],
    )
}

pub fn drive_menu(side: SideId) -> VMenu {
    let vols = crate::platform::fs::volumes();
    let mut items = Vec::new();
    for vol in vols {
        let label = if vol.label.is_empty() {
            format!("{}  {}", vol.name, vol.kind.label())
        } else {
            format!("{}  {}  {}", vol.name, vol.label, vol.kind.label())
        };
        let mut item = VItem::item(&crate::platform::path::display(&vol.root), &label, "");
        item.id = crate::platform::path::display(&vol.root);
        items.push(item);
    }
    if items.is_empty() {
        items.push(VItem::item("/", "/", ""));
    }
    let id = match side {
        SideId::Left => "drive.left",
        SideId::Right => "drive.right",
    };
    VMenu::new(id, "Change drive", items)
}

pub(crate) fn app_drive_menu(app:&App, side:SideId)->VMenu {
    let menu=drive_menu(side);
    #[cfg(target_os = "linux")]
    let menu={
        let mut menu=menu;
        crate::plugin_menu::add_disks(app,&mut menu);
        menu
    };
    #[cfg(not(target_os="linux"))]
    let _=app;
    menu
}

pub fn history_menu(id: &str, title: &str, rows: &[String]) -> VMenu {
    let items = if rows.is_empty() {
        vec![VItem::item("", "(empty)", "").disable(true)]
    } else {
        rows.iter().map(|name| VItem::item(name, &name.replace('&', "&&"), "")).collect()
    };
    VMenu::new(id, title, items)
}

pub fn path_menu(id: &str, title: &str, rows: &[std::path::PathBuf]) -> VMenu {
    let names: Vec<_> = rows.iter().map(|path| crate::platform::path::display(path)).collect();
    let mut menu = history_menu(id, title, &names);
    for (index, item) in menu.items.iter_mut().filter(|item| !item.disabled).enumerate() {
        item.id = index.to_string();
    }
    menu
}

fn panel_screen_name(side: &Side) -> String {
    use crate::filelist::Place;

    match side.view {
        PanelView::Files => {
            let files = &side.files;
            let Some(row) = files.current() else { return String::new() };
            match &files.place {
                Place::Dir(dir) => dir.join(&row.info.name).display().to_string(),
                Place::Temp { .. } => row.info.path.display().to_string(),
                Place::Provider(provider) => format!("{} / {}", provider.title(), row.info.name),
                Place::Archive { path, .. } => {
                    format!("{}:/{}", path.display(), row.inner.as_deref().unwrap_or(&row.info.name))
                }
            }
        }
        PanelView::Quick | PanelView::Info => side.auxiliary.screen_name(),
        PanelView::Tree => side.tree.current().map(|row| row.path.display().to_string()).unwrap_or_default(),
        PanelView::Procs => side.procs.current().map(|row| row.name.clone()).unwrap_or_default(),
    }
}

pub fn screen_menu(app: &App) -> VMenu {
    use crate::lang::msg;
    use crate::state::Screen;

    let mut rows = vec![("panels".to_owned(), msg("MScreensPanels"), panel_screen_name(app.active_side()), false)];
    for (i, screen) in app.screens.iter().enumerate() {
        let (kind, name, dirty) = match screen {
            Screen::Viewer(v) => (msg("MScreensView"), v.path.display().to_string(), false),
            Screen::Editor(e) => (msg("MScreensEdit"), e.path.display().to_string(), e.dirty),
            Screen::Help(h) => (msg("MHelpType"), h.title().into(), false),
            Screen::Find(f) => ("Find".into(), format!("{} ({})", f.mask, f.hits.len()), false),
        };
        rows.push((format!("screen.{i}"), kind, name, dirty));
    }
    let width = rows.iter().map(|(_, kind, _, _)| kind.chars().count()).max().unwrap_or(0);
    let items = rows.into_iter().enumerate().map(|(index, (id, kind, name, dirty))| {
        let hotkey = u32::try_from(index).ok().and_then(|i| char::from_digit(i, 36))
            .map_or_else(|| " ".into(), |c| format!("&{}", c.to_ascii_uppercase()));
        let marker = if dirty { '*' } else { ' ' };
        let name = name.replace('&', "&&");
        VItem::item(&id, &format!("{hotkey}  {kind:<width$} {marker} {name}"), "")
    }).collect();
    let mut menu = VMenu::new("screens", &msg("MScreensTitle"), items);
    menu.cursor = app.screens.current_index().map_or(0, |i| i + 1);
    menu
}

fn show_builtin_plugin(app:&App, name:&str)->bool {
    #[cfg(target_os = "linux")]
    { !crate::plugin_menu::replaces_builtin(app, name) }
    #[cfg(not(target_os = "linux"))]
    { let _=(app,name); true }
}

pub fn plugin_menu(app: &App) -> VMenu {
    #[cfg(not(target_os = "linux"))]
    let mut items = Vec::new();
    #[cfg(target_os = "linux")]
    let mut items = crate::plugin_menu::command_items(app);
    #[cfg(target_os = "linux")]
    {
        if !crate::plugin_menu::is_panel_context(app) {
            if items.is_empty() {items.push(VItem::item("", "(no plugins)", "").disable(true));}
            return VMenu::new("plugins", "Plugin commands", items);
        }
    }
    if app.config.plugin_hello && show_builtin_plugin(app, "hello") {
        items.push(VItem::item("hello", "&Hello plugin", ""));
    }
    if app.config.plugin_temp && show_builtin_plugin(app, "temp") {
        items.push(VItem::item("tmp.open", "&Temporary panel", ""));
        items.push(VItem::item(
            "tmp.add",
            "&Add selected to temporary panel",
            "",
        ));
        items.push(VItem::item("tmp.clear", "&Clear temporary panel", ""));
    }
    if app.config.plugin_proc && show_builtin_plugin(app, "proc") {
        items.push(VItem::item("proc", "&Process list", ""));
    }
    items.push(VItem::item("arc", "&Archive commands", ""));
    if items.is_empty() {
        items.push(VItem::item("", "(no plugins)", "").disable(true));
    }
    VMenu::new("plugins", "Plugin commands", items)
}

pub fn user_menu(app: &App) -> VMenu {
    let mut items: Vec<VItem> = app
        .config
        .user_menu
        .iter()
        .enumerate()
        .map(|(i, item)| VItem::item(&format!("{i}"), &item.label, ""))
        .collect();
    if items.is_empty() {
        items.push(VItem::item("", "(empty — edit it from Commands)", "").disable(true));
    }
    VMenu::new("usermenu", "User menu", items)
}

#[cfg(test)]
mod shell_bar_tests;
