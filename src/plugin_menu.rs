//! Route Far plugin menu GUIDs in the window that opened F11.
use crate::{
    actions,
    keys::{BaseKey, Key},
    platform::native_plugin::{MenuEntry, NativePlugin},
    state::{App, PanelView, Screen, SideId},
    widgets::{Modal, VItem, VMenu},
};
use std::{ffi::c_void, ptr::NonNull, rc::Rc};

const OPEN_PANELS: i32 = 1;
const OPEN_EDITOR: i32 = 5;
const OPEN_VIEWER: i32 = 6;
const OPEN_DIALOG: i32 = 8;

fn context(app: &App) -> (i32, Option<isize>) {
    if let Some(Modal::Dialog(d)) = app.modal.last() {
        return (OPEN_DIALOG, Some(d.native_id));
    }
    match app.screens.last() {
        Some(Screen::Editor(_)) => (OPEN_EDITOR, None),
        Some(Screen::Viewer(_)) => (OPEN_VIEWER, None),
        _ => (OPEN_PANELS, None),
    }
}

pub(crate) fn is_panel_context(app: &App) -> bool {
    context(app).0 == OPEN_PANELS
}

pub(crate) fn replaces_builtin(app: &App, name: &str) -> bool {
    // GUID bytes are stored in native struct layout as in each plugin's guid.hpp.
    let guid = match name {
        "hello" => [
            0x97, 0x38, 0xd4, 0x56, 0x55, 0x2c, 0x46, 0x45, 0xbf, 0x97, 7, 0x57, 0x69, 0x1f, 0xd5,
            0xd9,
        ],
        "temp" => [
            0x4b, 0x96, 0x7c, 0xb7, 0x1e, 0xe3, 0x4c, 0x4d, 0x8f, 0xe5, 0xd6, 0xb0, 0xc6, 0x85,
            0x3e, 0x7c,
        ],
        "proc" => [
            0x27, 0xa9, 0x26, 0x1e, 0x35, 0x51, 0xc6, 0x48, 0x88, 0xb2, 0x84, 0x5f, 0xb8, 0x94,
            0x54, 0x84,
        ],
        _ => return false,
    };
    app.native_plugins.iter().any(|p| p.guid == guid)
}

fn items(app: &App, configuration: bool) -> Vec<VItem> {
    let (from, _) = context(app);
    let mut items = Vec::new();
    for (i, plugin) in app.native_plugins.iter().enumerate() {
        let visible = match from {
            OPEN_EDITOR => plugin.flags & 4 != 0,
            OPEN_VIEWER => plugin.flags & 8 != 0,
            OPEN_DIALOG => plugin.flags & 32 != 0,
            _ => plugin.flags & 2 == 0,
        };
        if !configuration && !visible {
            continue;
        }
        let entries: &[MenuEntry] = if configuration {
            &plugin.config
        } else {
            &plugin.menu
        };
        for (j, entry) in entries.iter().enumerate() {
            items.push(VItem::item(&format!("native.{i}.{j}"), &entry.label, ""));
        }
    }
    items.sort_by_cached_key(|i| i.label.replace('&', "").to_lowercase());
    items
}
pub(crate) fn add_disks(app: &App, menu: &mut VMenu) {
    let mut rows = Vec::new();
    for (i, p) in app.native_plugins.iter().enumerate() {
        for (j, e) in p.disk.iter().enumerate() {
            rows.push(VItem::item(&format!("native.{i}.{j}"), &e.label, ""));
        }
    }
    if !rows.is_empty() {
        rows.sort_by_cached_key(|i| i.label.to_lowercase());
        menu.items.push(VItem::sep());
        menu.items.append(&mut rows);
    }
}

pub(crate) fn command_items(app: &App) -> Vec<VItem> {
    items(app, false)
}

pub(crate) fn configuration(app: &mut App) {
    let mut rows = items(app, true);
    rows.push(VItem::item("builtins", "Built-in plugin settings", ""));
    app.modal.push(Modal::List(VMenu::new(
        "plugins.configure",
        "Plugins configuration",
        rows,
    )));
}

fn indices(item: &str) -> Option<(usize, usize)> {
    let (module, entry) = item.strip_prefix("native.")?.split_once('.')?;
    Some((module.parse().ok()?, entry.parse().ok()?))
}

#[repr(C)]
struct OpenDlgPluginData {
    size: usize,
    handle: *mut c_void,
}

pub(crate) fn choose(app: &mut App, menu: &str, item: &str) {
    let Some((i, j)) = indices(item) else { return };
    let Some(plugin) = app.native_plugins.get(i).cloned() else {
        return;
    };
    if menu == "plugins.configure" {
        if let Some(entry) = plugin.config.get(j) {
            plugin.configure(&entry.guid);
        }
        return;
    }
    let side = match menu {
        "drive.left" => Some(SideId::Left),
        "drive.right" => Some(SideId::Right),
        _ => None,
    };
    let entries = if side.is_some() {
        &plugin.disk
    } else {
        &plugin.menu
    };
    let Some(entry) = entries.get(j) else {
        return;
    };
    let (from, dialog) = match side {
        Some(SideId::Left) => (0, None),
        Some(SideId::Right) => (10, None),
        None => context(app),
    };
    let dlg = OpenDlgPluginData {
        size: std::mem::size_of::<OpenDlgPluginData>(),
        handle: dialog.unwrap_or_default() as *mut _,
    };
    let data = if dialog.is_some() {
        &dlg as *const _ as isize
    } else {
        0
    };
    if plugin.guid == crate::platform::native_macro::ID { crate::platform::native_macro::prepare(app); }
    if let Some(handle) = plugin.open(from, &entry.guid, data) {
        if from == OPEN_PANELS || side.is_some() {
            mount(app, side.unwrap_or(app.active), plugin, handle);
        } else {
            plugin.close_panel(handle);
        }
    }
}

fn mount(app: &mut App, target: SideId, plugin: Rc<NativePlugin>, handle: NonNull<c_void>) {
    let side = app.side_mut(target);
    // A fresh handle from this module's OpenW is moved into the FileList.
    match unsafe { side.files.open_native_panel(plugin, handle) } {
        Ok(()) => {
            side.change_view(PanelView::Files);
            side.visible = true;
            if !app.side(target.other()).visible {
                app.active = target;
            }
            crate::input::ensure_file_visible(app, target);
        }
        Err(msg) => actions::warn(app, "Plugin panel", &msg),
    }
}

pub(crate) fn command_line(app: &mut App, command: &str) -> bool {
    let Some((prefix, _)) = command.split_once(':') else {
        return false;
    };
    if prefix.is_empty()
        || prefix.starts_with(['/', '\\'])
        || (prefix.len() == 1 && prefix.as_bytes()[0].is_ascii_alphabetic())
    {
        return false;
    }
    let mut candidates = Vec::new();
    for (i, p) in app.native_plugins.iter().enumerate() {
        if p.command_prefix
            .split(':')
            .any(|s| s.eq_ignore_ascii_case(prefix))
            && p.has_open()
        {
            candidates.push(i);
            if !app.config.plugins_manager.prefix {
                break;
            }
        }
    }
    match candidates.as_slice() {
        [] => return false,
        [i] => open_command(app, *i, command),
        _ => {
            let rows = candidates
                .into_iter()
                .map(|i| {
                    VItem::item(
                        &format!("{i}:{command}"),
                        &app.native_plugins[i].title.replace('&', "&&"),
                        "",
                    )
                })
                .collect();
            app.modal.push(Modal::List(VMenu::new(
                "plugins.prefix",
                "Select plugin",
                rows,
            )));
        }
    }
    true
}

#[repr(C)]
struct OpenCommandLineInfo {
    size: usize,
    line: *const libc::wchar_t,
}

pub(crate) fn prefix_pick(app: &mut App, item: &str) {
    if let Some((index, line)) = item.split_once(':') {
        if let Ok(index) = index.parse() {
            open_command(app, index, line);
        }
    }
}

fn open_command(app: &mut App, index: usize, line: &str) {
    let Some(plugin) = app.native_plugins.get(index).cloned() else {
        return;
    };
    let command = if plugin.flags & 16 != 0 {
        line
    } else {
        line.split_once(':').map_or(line, |(_, args)| args)
    };
    let text: Vec<_> = command
        .chars()
        .map(|c| c as libc::wchar_t)
        .chain(Some(0))
        .collect();
    let data = OpenCommandLineInfo {
        size: std::mem::size_of::<OpenCommandLineInfo>(),
        line: text.as_ptr(),
    };
    if let Some(handle) = plugin.open(4, &[0; 16], &data as *const _ as isize) {
        mount(app, app.active, plugin, handle);
    }
}

pub(crate) fn shortcut(app: &mut App, key: Key) -> bool {
    if key == Key::plain(BaseKey::F(11))
        && (matches!(app.modal.last(), Some(Modal::Dialog(_)))
            || (app.modal.is_empty()
                && matches!(
                    app.screens.last(),
                    Some(Screen::Editor(_) | Screen::Viewer(_))
                )))
    {
        actions::run_menu(app, "plugins");
        return true;
    }
    if key.base == BaseKey::F(1) && key.shift && !key.ctrl && !key.alt {
        if let Some(Modal::List(menu)) = app.modal.last() {
            if matches!(menu.id.as_str(), "plugins" | "plugins.configure") {
                let help = menu.items.get(menu.cursor).and_then(|item| indices(&item.id))
                    .and_then(|(i,_)| app.native_plugins.get(i))
                    .and_then(|p| crate::helptext::Help::plugin(app, p.guid, &app.config.language.help, menu.id == "plugins.configure"));
                if let Some(help) = help {app.modal.push(Modal::Help(help));}
                return true;
            }
        }
    }
    if key.base != BaseKey::F(9) || !key.shift || key.ctrl {
        return false;
    }
    let Some(Modal::List(menu)) = app.modal.last() else {
        return false;
    };
    if menu.id != "plugins" {
        return false;
    }
    if key.alt {
        configuration(app);
        return true;
    }
    if let Some((i, j)) = menu.items.get(menu.cursor).and_then(|e| indices(&e.id)) {
        if let Some(plugin) = app.native_plugins.get(i) {
            if let Some(entry) = plugin.menu.get(j) {
                plugin.configure(&entry.guid);
            }
        }
    }
    true
}

pub(crate) fn analyse_file(app:&mut App,path:&std::path::Path)->bool {
    analyse_path(app, path, None)
}

pub(crate) fn analyse_archive_member(app: &mut App, entry: &crate::filelist::Entry) -> bool {
    use crate::platform::native_panel::transfer::Document;
    let place = &app.active_side().files.place;
    if !matches!(place, crate::filelist::Place::Provider(p) if p.native_panel().and_then(|n| n.archive_path()).is_some()) {
        return false;
    }
    match Document::extract(place, entry, false) {
        Some(Ok(doc)) => analyse_path(app, &doc.path, Some(doc.clone())),
        Some(Err(message)) => { actions::warn(app, "Open archive member", &message); true }
        None => false,
    }
}

fn analyse_path(app: &mut App, path: &std::path::Path, backing: Option<Rc<crate::platform::native_panel::transfer::Document>>) -> bool {
    let options=&app.config.plugins_manager;
    let Some(mut probes)=crate::platform::native_analysis::Probes::collect(&app.native_plugins,path,options.open_file_plugin,0) else{return false};
    let standard = options.standard_association && backing.is_none();
    probes.backing = backing;
    if options.open_file_plugin && (probes.titles().len()>1 || (options.even_if_only_one_plugin && standard)) {
        let mut items: Vec<_>=probes.titles().enumerate().map(|(i,t)|VItem::item(&i.to_string(),t,"")).collect();
        if standard {
            items.push(VItem::sep());
            items.push(VItem::item("standard","Standard association",""));
        }
        app.archive_probes=Some(Rc::new(probes));
        app.modal.push(Modal::List(VMenu::new("plugins.analyse","Choose plugin",items)));
        return true;
    }
    mount_analysis(app,&probes,0)
}

fn mount_analysis(app:&mut App,probes:&crate::platform::native_analysis::Probes,index:usize)->bool {
    use crate::platform::native_analysis::Opened;
    match probes.open(index) {
        Opened::None=>false,
        Opened::Stop=>true,
        Opened::Panel(plugin,handle)=>{
            let side=app.active_side_mut();
            let mut panel = crate::platform::native_panel::NativePanel::new(plugin,handle);
            panel.keep_archive_backing(probes.backing.clone());
            match side.files.mount_native_panel(panel) {
                Ok(())=>side.change_view(PanelView::Files),
                Err(message)=>actions::warn(app,"Plugin panel",&message),
            }
            true
        }
    }
}

pub(crate) fn analysis_pick(app:&mut App,item:&str) {
    let Some(probes)=app.archive_probes.take() else{return};
    if item.parse().ok().is_some_and(|i|mount_analysis(app,&probes,i)){return;}
    if probes.backing.is_none() {
        if let Some(entry)=app.active_side().files.current().cloned(){actions::run_file_or_insert(app,&entry);}
    }
}
