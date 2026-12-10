//! Built-in help. Topics follow Far's help map: panels, keys, viewer, editor, command line.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    Main,
    TreePanel,
    FindFolder,
    InfoPanel,
    QuickView,
    Keys,
    Panels,
    Menus,
    LeftRightMenu,
    FilesMenu,
    CommandsMenu,
    OptionsMenu,
    Viewer,
    Editor,
    Cmdline,
    Find,
    Plugins,
    Options,
}

impl Topic {
    pub fn title(self) -> &'static str {
        match self {
            Self::Main => "rustcommander",
            Self::TreePanel => "Tree panel",
            Self::FindFolder => "Find folder",
            Self::InfoPanel => "Information panel",
            Self::QuickView => "Quick view panel",
            Self::Keys => "Keys",
            Self::Panels => "Panels",
            Self::Menus => "Menus",
            Self::LeftRightMenu => "Left and right menus",
            Self::FilesMenu => "Files menu",
            Self::CommandsMenu => "Commands menu",
            Self::OptionsMenu => "Options menu",
            Self::Viewer => "Viewer",
            Self::Editor => "Editor",
            Self::Cmdline => "Command line",
            Self::Find => "Find file",
            Self::Plugins => "Plugins",
            Self::Options => "Options",
        }
    }

    fn anchor(self) -> &'static str {
        match self {
            Self::Main => "Contents",
            Self::TreePanel => "TreePanel",
            Self::FindFolder => "FindFolder",
            Self::InfoPanel => "InfoPanel",
            Self::QuickView => "QViewPanel",
            Self::Keys => "KeyRef",
            Self::Panels => "Panels",
            Self::Menus => "Menus",
            Self::LeftRightMenu => "LeftRightMenu",
            Self::FilesMenu => "FilesMenu",
            Self::CommandsMenu => "CmdMenu",
            Self::OptionsMenu | Self::Options => "OptMenu",
            Self::Viewer => "Viewer",
            Self::Editor => "Editor",
            Self::Cmdline => "CmdLineCmd",
            Self::Find => "FindFile",
            Self::Plugins => "Plugins",
        }
    }
}

mod catalog;
use catalog::{Catalog, Page, Segment};
use std::sync::Arc;

#[derive(Clone, Debug)]
struct PluginBook {
    guid: [u8; 16],
    title: String,
    catalog: Arc<Catalog>,
}

#[derive(Clone, Debug)]
struct Location {
    book: Option<usize>,
    search: Option<(std::sync::Arc<Page>, String)>,
    anchor: String,
    selected: usize,
    scroll: usize,
}

#[derive(Clone, Debug)]
pub struct Help {
    catalog: &'static Catalog,
    plugins: Vec<PluginBook>,
    book: Option<usize>,
    directory: Page,
    expanded: Option<Page>,
    context: Topic,
    anchor: String,
    selected: usize,
    pub scroll: usize,
    history: Vec<Location>,
    results: std::sync::Arc<Page>,
    pub query: String,
    layout: std::cell::RefCell<Option<(usize, std::sync::Arc<Vec<Vec<Segment>>>)>>,
}

impl Help {
    pub fn open(topic: Topic) -> Self {
        Self::localized(topic, "English")
    }
    pub fn localized(topic: Topic, language: &str) -> Self {
        let catalog = catalog::language(language);
        let anchor = catalog
            .resolve(topic.anchor())
            .unwrap_or("Contents")
            .to_string();
        Self {
            catalog,
            plugins: Vec::new(),
            book: None,
            directory: Default::default(),
            expanded: None,
            context: topic,
            anchor,
            selected: 0,
            scroll: 0,
            history: Vec::new(),
            results: Default::default(),
            query: String::new(),
            layout: Default::default(),
        }
    }
    pub fn current(&self) -> Topic {
        self.context
    }
    fn current_catalog(&self) -> &Catalog {
        self.book.map_or(self.catalog, |i| &self.plugins[i].catalog)
    }
    #[cfg(target_os = "linux")]
    fn load_books(
        &mut self,
        modules: &[std::rc::Rc<crate::platform::native_plugin::NativePlugin>],
        language: &str,
    ) {
        if !self.directory.title.is_empty() {
            return;
        }
        self.directory.title = "Plugin help".into();
        for module in modules {
            let Some(text) = module.help_source(language) else {
                continue;
            };
            let catalog = Catalog::parse(&text);
            if catalog.resolve("Contents").is_none() {
                continue;
            }
            let title = text
                .lines()
                .find_map(|l| l.strip_prefix(".PluginContents="))
                .unwrap_or(&module.title)
                .trim()
                .to_owned();
            self.plugins.push(PluginBook {
                guid: module.guid,
                title,
                catalog: Arc::new(catalog),
            });
        }
        self.plugins.sort_by_cached_key(|p| p.title.to_lowercase());
        for (i, p) in self.plugins.iter().enumerate() {
            self.directory.add_link(&p.title, &i.to_string());
        }
        if self.plugins.is_empty() {
            self.directory.add_line("No plugin help files found.");
        }
    }
    #[cfg(target_os = "linux")]
    pub(crate) fn plugin_index(
        &mut self,
        modules: &[std::rc::Rc<crate::platform::native_plugin::NativePlugin>],
        language: &str,
    ) {
        self.load_books(modules, language);
        if self.anchor != "!plugins" {
            self.go("!plugins".into());
            self.book = None;
        }
    }
    #[cfg(target_os = "linux")]
    pub(crate) fn plugin(
        app: &crate::App,
        guid: [u8; 16],
        language: &str,
        configuration: bool,
    ) -> Option<Self> {
        let mut help = Self::localized(Topic::Plugins, language);
        help.load_books(&app.native_plugins, language);
        let index = help.plugins.iter().position(|p| p.guid == guid)?;
        let catalog = &help.plugins[index].catalog;
        let anchor = configuration
            .then(|| {
                catalog
                    .resolve("Config")
                    .or_else(|| catalog.resolve("Configure"))
            })
            .flatten()
            .unwrap_or("Contents");
        help.anchor = catalog.resolve(anchor)?.into();
        help.book = Some(index);
        Some(help)
    }
    fn page(&self) -> &Page {
        if let Some(page) = &self.expanded {
            return page;
        }
        if self.anchor == "!plugins" {
            return &self.directory;
        }
        if self.anchor.is_empty() {
            &self.results
        } else {
            &self.current_catalog().pages[&self.anchor]
        }
    }
    pub fn title(&self) -> &str {
        &self.page().title
    }
    pub(crate) fn selected(&self) -> usize {
        self.selected
    }
    fn go(&mut self, anchor: String) {
        self.expanded = None;
        self.layout.take();
        self.history.push(Location {
            book: self.book,
            search: self
                .anchor
                .is_empty()
                .then(|| (self.results.clone(), self.query.clone())),
            anchor: std::mem::replace(&mut self.anchor, anchor),
            selected: self.selected,
            scroll: self.scroll,
        });
        self.scroll = 0;
        self.selected = 0;
    }
    pub(crate) fn follow(&mut self) -> Option<String> {
        let target = self.page().links.get(self.selected)?;
        if self.anchor == "!plugins" {
            if let Ok(index) = target.parse::<usize>() {
                let Some(anchor) = self
                    .plugins
                    .get(index)
                    .and_then(|p| p.catalog.resolve("Contents"))
                    .map(str::to_owned)
                else {
                    return None;
                };
                self.go(anchor);
                self.book = Some(index);
            }
        } else if let Some(target) = target.strip_prefix(':') {
            if let Some(anchor) = self.catalog.resolve(target) {
                self.go(anchor.into());
                self.book = None;
            }
        } else if let Some(anchor) = self.current_catalog().resolve(target).map(str::to_owned) {
            self.go(anchor);
        } else if let Some((scheme, _)) = target.split_once(':') {
            if ["https", "http", "mailto", "news"]
                .iter()
                .any(|s| scheme.eq_ignore_ascii_case(s))
                && !target.chars().any(char::is_control)
            {
                return Some(target.replace("~~", "~").replace("##", "#"));
            }
        }
        None
    }
    pub(crate) fn contents(&mut self) {
        if self.anchor != "Contents" {
            self.go("Contents".into());
        }
    }
    pub(crate) fn help_on_help(&mut self) {
        if self.book.is_some() || self.anchor != "Help" {
            self.go("Help".into());
            self.book = None;
        }
    }
    pub(crate) fn back(&mut self) {
        if let Some(loc) = self.history.pop() {
            self.expanded = None;
            self.layout.take();
            if let Some((results, query)) = loc.search {
                self.results = results;
                self.query = query;
            }
            self.book = loc.book;
            self.anchor = loc.anchor;
            self.selected = loc.selected;
            self.scroll = loc.scroll;
        }
    }
    pub(crate) fn rows(&self, width: usize) -> std::sync::Arc<Vec<Vec<Segment>>> {
        let mut cache = self.layout.borrow_mut();
        if let Some((cached_width, rows)) = &*cache {
            if *cached_width == width {
                return rows.clone();
            }
        }
        let rows = std::sync::Arc::new(self.page().wrap(width.max(1)));
        *cache = Some((width, rows.clone()));
        rows
    }
    pub(crate) fn next(&mut self, reverse: bool, width: usize, height: usize) {
        let n = self.page().links.len();
        if n == 0 {
            return;
        }
        self.selected = if reverse {
            (self.selected + n - 1) % n
        } else {
            (self.selected + 1) % n
        };
        if let Some(row) = self
            .rows(width)
            .iter()
            .position(|row| row.iter().any(|s| s.link == Some(self.selected)))
        {
            self.scroll = self
                .scroll
                .min(row)
                .max(row.saturating_sub(height.saturating_sub(1)));
        }
    }
    pub(crate) fn search(&mut self, query: &str) {
        if query.trim().is_empty() {
            return;
        }
        let needle = query.trim().to_lowercase();
        let mut hits: Vec<_> = self
            .current_catalog()
            .pages
            .iter()
            .filter(|(id, p)| id.as_str() != "Index" && p.contains(&needle))
            .collect();
        hits.sort_by_key(|(_, p)| p.title.to_lowercase());
        let mut page = Page {
            title: format!("Search results — {query}"),
            ..Default::default()
        };
        for (id, p) in hits {
            page.add_link(&p.title, id);
        }
        if page.links.is_empty() {
            page.add_line("No topics found");
        }
        self.go(String::new());
        self.results = page.into();
        self.query = query.into();
    }
    pub(crate) fn click(&mut self, row: usize, x: usize, width: usize) -> Option<String> {
        let rows = self.rows(width);
        let Some(line) = rows.get(row + self.scroll) else {
            return None;
        };
        let mut left = 0;
        for seg in line {
            left += unicode_width::UnicodeWidthStr::width(seg.text.as_str());
            if x < left {
                if let Some(i) = seg.link {
                    self.selected = i;
                    return self.follow();
                }
                break;
            }
        }
        None
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn expand_macros(app: &mut crate::App) {
    use crate::{state::Screen, widgets::Modal};
    let help = match app.modal.last_mut() {
        Some(Modal::Help(help)) => help,
        Some(_) => return,
        None => match app.screens.last_mut() {
            Some(Screen::Help(help)) => help,
            _ => return,
        },
    };
    if help.expanded.is_some() || help.page().macro_areas.is_empty() {
        return;
    }
    let Some(plugin) = app
        .native_plugins
        .iter()
        .find(|p| p.guid == crate::platform::native_macro::ID)
    else {
        return;
    };
    let mut page = help.page().clone();
    for (offset, area) in page.macro_areas.drain(..).rev() {
        let mut rows = Vec::new();
        for (keys, description) in crate::platform::native_macro::help_bindings(plugin, &area) {
            let mut names = keys.split_whitespace().peekable();
            while let Some(name) = names.next() {
                let mut row = vec![Segment {
                    text: format!(" {name:<20} "),
                    highlight: true,
                    ..Default::default()
                }];
                if names.peek().is_none() {
                    row.push(Segment {
                        text: description.clone(),
                        ..Default::default()
                    });
                }
                rows.push(row);
            }
        }
        page.lines.splice(offset..offset, rows);
    }
    help.layout.take();
    help.expanded = Some(page);
}

pub(crate) fn modal_topic(modal: &crate::widgets::Modal, language: &str) -> Option<Help> {
    use crate::widgets::Modal;
    let id = match modal {
        Modal::Dialog(d) => &d.id,
        Modal::Form(f) => &f.id,
        Modal::List(m) => &m.id,
        Modal::Ask(m) => &m.id,
        _ => return None,
    };
    let anchor = match id.as_str() {
        "opt.system" => "SystemSettings",
        "opt.panel" => "PanelSettings",
        "opt.tree" => "TreeSettings",
        "opt.interface" => "InterfSettings",
        "opt.plugcfg" | "plugins.configure" => "PluginsConfig",
        "opt.plugman" => "PluginsManagerSettings",
        "opt.dialog" => "DialogSettings",
        "opt.vmenu" => "VMenuSettings",
        "opt.cmdline" => "CmdlineSettings",
        "opt.complete" => "AutoCompleteSettings",
        "opt.info" => "InfoPanelSettings",
        "opt.masks" => "MaskGroupsSettings",
        "opt.confirm" => "ConfirmDlg",
        "opt.modes" => "PanelViewModes",
        "opt.desc" | "describe" => "FileDiz",
        "opt.viewer" => "ViewerSettings",
        "opt.editor" => "EditorSettings",
        "opt.colors" | "colors" => "ColorGroups",
        "opt.highlight" => "Highlight",
        "find" => "FindFile",
        "copy" | "move" => "CopyFiles",
        "mkdir" => "MakeFolder",
        "attr" => "FileAttrDlg",
        "filter" => "FiltersMenu",
        "hotplug" => "HotPlugList",
        "shortcuts" => "FolderShortcuts",
        "plugins" => "ChoosePluginMenu",
        "assoc" => "FileAssoc",
        "apply" => "ApplyCmd",
        "screens" => "ScrSwitch",
        "drive.left" | "drive.right" => "DriveDlg",
        "usermenu" => "UserMenu",
        "help.search" => "Help",
        "macro.settings" => "KeyMacroSetting",
        "macro.assign" | "macro.replace" => "KeyMacroAssign",
        _ => return None,
    };
    let mut help = Help::localized(Topic::Main, language);
    help.anchor = help.catalog.resolve(anchor)?.into();
    Some(help)
}
