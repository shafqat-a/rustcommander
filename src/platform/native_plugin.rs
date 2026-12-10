//! Linux shared libraries implementing the wide Far 3 plugin ABI.
//! A module owns all pointers it returns. The host copies metadata and menu
//! strings before another callback, and keeps the library live for all calls.
use libc::wchar_t;
use libloading::Library;
use std::{
    ffi::c_void,
    mem::size_of,
    path::Path,
    ptr::{self, NonNull},
};

pub type Guid = [u8; 16];

// A Windows UUID has four-byte alignment even on Linux, where our public GUID
// representation is an array of bytes in native struct order.
#[repr(C, align(4))]
struct AbiGuid(Guid);

#[derive(Clone, Debug)]
pub struct MenuEntry {
    pub guid: Guid,
    pub label: String,
}

#[derive(Debug)]
pub struct NativePlugin {
    library: Library,
    module_path: std::path::PathBuf,
    // A plugin may retain the ModuleName pointer from its startup information.
    _module_name: Vec<wchar_t>,
    _catalog: Option<super::native_messages::CatalogLease>,
    pub guid: Guid,
    pub title: String,
    pub description: String,
    pub author: String,
    pub flags: u64,
    pub menu: Vec<MenuEntry>,
    pub config: Vec<MenuEntry>,
    pub disk: Vec<MenuEntry>,
    pub command_prefix: String,
    started: bool,
}

#[repr(C)]
struct GlobalInfo {
    size: usize,
    min_version: [u32; 5],
    version: [u32; 5],
    guid: AbiGuid,
    title: *const wchar_t,
    description: *const wchar_t,
    author: *const wchar_t,
    instance: *mut c_void,
}

#[repr(C)]
struct StartupInfo {
    size: usize,
    module_name: *const wchar_t,
    // Pointer members in PluginStartupInfo order, from Menu through FreeScreen.
    slots: [*const c_void; 33],
}

#[repr(C)]
struct Menu {
    guids: *const AbiGuid,
    strings: *const *const wchar_t,
    count: usize,
}

#[repr(C)]
struct PluginInfo {
    size: usize,
    flags: u64,
    disk: Menu,
    menu: Menu,
    config: Menu,
    prefix: *const wchar_t,
    instance: *mut c_void,
}

#[repr(C)]
struct OpenInfo {
    size: usize,
    from: i32,
    guid: *const AbiGuid,
    data: isize,
    instance: *mut c_void,
}

#[repr(C)]
struct ConfigureInfo {
    size: usize,
    guid: *const AbiGuid,
    instance: *mut c_void,
}

#[repr(C)]
struct ExitInfo {
    size: usize,
    instance: *mut c_void,
}

// All pointers in these calls are supplied by an in-process native module,
// which is trusted to honor its C ABI and return valid terminated strings.
pub(super) unsafe fn wide_string(p: *const wchar_t) -> String {
    if p.is_null() {
        return String::new();
    }
    let text = unsafe { std::slice::from_raw_parts(p, libc::wcslen(p)) };
    text.iter()
        .map(|&c| char::from_u32(c as u32).unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

impl Menu {
    unsafe fn entries(&self) -> Result<Vec<MenuEntry>, String> {
        if self.count == 0 {
            return Ok(Vec::new());
        }
        if self.guids.is_null()
            || self.strings.is_null()
            || self.count > isize::MAX as usize / size_of::<AbiGuid>()
        {
            return Err("Invalid plugin menu array".into());
        }
        let mut items = Vec::new();
        items
            .try_reserve(self.count)
            .map_err(|err| err.to_string())?;
        for index in 0..self.count {
            unsafe {
                let label = *self.strings.add(index);
                if label.is_null() {
                    return Err("Missing plugin menu label".into());
                }
                items.push(MenuEntry {
                    guid: (*self.guids.add(index)).0,
                    label: wide_string(label),
                });
            }
        }
        Ok(items)
    }
}

impl NativePlugin {
    pub(crate) fn help_source(&self, language: &str) -> Option<String> {
        let mut paths: Vec<_> = std::fs::read_dir(self.module_path.parent()?)
            .ok()?
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("hlf"))
            })
            .collect();
        paths.sort();
        let mut english = None;
        for path in paths {
            let Ok(text) = std::fs::read_to_string(path) else {
                continue;
            };
            let Some(name) = text
                .trim_start_matches('\u{feff}')
                .lines()
                .find_map(|line| line.strip_prefix(".Language="))
                .and_then(|v| v.split(',').next())
            else {
                continue;
            };
            if name.trim().eq_ignore_ascii_case(language) {
                return Some(text);
            }
            if name.trim().eq_ignore_ascii_case("English") {
                english = Some(text);
            }
        }
        english
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        Self::load_unique(path, &Default::default())?.ok_or_else(|| "Duplicate plugin GUID".into())
    }

    pub(crate) fn load_unique(
        path: &Path,
        known: &std::collections::HashSet<Guid>,
    ) -> Result<Option<Self>, String> {
        let path = std::fs::canonicalize(path).map_err(|err| err.to_string())?;
        let module_name = path
            .to_string_lossy()
            .chars()
            .map(|c| c as wchar_t)
            .chain(Some(0))
            .collect();
        let library = unsafe { Library::new(&path) }.map_err(|err| err.to_string())?;
        let mut plugin = Self {
            library,
            module_path: path.clone(),
            _module_name: module_name,
            _catalog: None,
            guid: [0; 16],
            title: String::new(),
            description: String::new(),
            author: String::new(),
            flags: 0,
            menu: Vec::new(),
            config: Vec::new(),
            disk: Vec::new(),
            command_prefix: String::new(),
            started: false,
        };
        unsafe {
            let read = plugin
                .symbol::<unsafe extern "C" fn(*mut GlobalInfo)>(b"GetGlobalInfoW\0")
                .ok_or("Missing GetGlobalInfoW")?;
            // Every omitted field in these C aggregates is a pointer or integer
            // with a valid all-zero representation, as in Far's {sizeof(info)}.
            let mut info: GlobalInfo = std::mem::zeroed();
            info.size = size_of::<GlobalInfo>();
            read(&mut info);
            if info.size < size_of::<GlobalInfo>() || info.guid.0 == [0; 16] {
                return Err("Invalid Far plugin identity".into());
            }
            if known.contains(&info.guid.0) {
                return Ok(None);
            }
            let [major, minor, revision, build, _] = info.min_version;
            // Source revision 9d4608d, build from old/far/vbuild.m4.
            if (major, minor, build, revision) > (3, 0, 6744, 0) {
                return Err("Plugin requires a newer Far version".into());
            }
            plugin.guid = info.guid.0;
            plugin.title = wide_string(info.title);
            plugin.description = wide_string(info.description);
            plugin.author = wide_string(info.author);
            if plugin.title.is_empty() || plugin.description.is_empty() || plugin.author.is_empty()
            {
                return Err("Missing Far plugin metadata".into());
            }

            plugin._catalog = Some(super::native_messages::register(&plugin.guid, &path));
            if let Some(set) =
                plugin.symbol::<unsafe extern "C" fn(*const StartupInfo)>(b"SetStartupInfoW\0")
            {
                let mut startup = StartupInfo {
                    size: size_of::<StartupInfo>(),
                    module_name: plugin._module_name.as_ptr(),
                    slots: [ptr::null(); 33],
                };
                startup.slots[1] = super::native_messages::message as *const c_void;
                startup.slots[2] = super::native_messages::get_msg as *const c_void;
                startup.slots[3] = super::native_panel::panel_control as *const c_void;
                startup.slots[13] = super::native_events::editor_control as *const c_void;
                startup.slots[17] = super::native_password::input_box as *const c_void;
                startup.slots[19] = super::native_dialog::init as *const c_void;
                startup.slots[20] = super::native_dialog::run as *const c_void;
                startup.slots[21] = super::native_dialog::free as *const c_void;
                startup.slots[22] = super::native_dialog::send as *const c_void;
                startup.slots[23] = super::native_dialog::def_proc as *const c_void;
                startup.slots[24] = super::native_events::viewer_control as *const c_void;
                if plugin.guid == super::native_macro::ID {
                    startup.slots[0] = super::native_menu::menu as *const c_void;
                    startup.slots[11] = super::native_macro::open_editor as *const c_void;
                    startup.slots[28] = super::native_macro::control as *const c_void;
                    startup.slots[30] = &super::native_macro::PRIVATE as *const _ as *const c_void;
                }
                set(&startup);
            }
            plugin.started = true;
            if let Some(get) =
                plugin.symbol::<unsafe extern "C" fn(*mut PluginInfo)>(b"GetPluginInfoW\0")
            {
                let mut info: PluginInfo = std::mem::zeroed();
                info.size = size_of::<PluginInfo>();
                get(&mut info);
                if info.size < size_of::<PluginInfo>() {
                    return Err("Invalid PluginInfo size".into());
                }
                plugin.menu = info.menu.entries()?;
                plugin.disk = info.disk.entries()?;
                plugin.config = info.config.entries()?;
                plugin.flags = info.flags;
                plugin.command_prefix = wide_string(info.prefix);
            }
        }
        Ok(Some(plugin))
    }

    /// The caller supplies the export's precise C function signature and must
    /// keep this plugin alive for every use of the returned function pointer.
    pub(crate) unsafe fn symbol<T: Copy>(&self, name: &[u8]) -> Option<T> {
        unsafe { self.library.get::<T>(name).ok().map(|s| *s) }
    }

    // native_plugin_module::opaque() in old/far/plclass.hpp.
    pub(crate) fn instance(&self) -> *mut c_void {
        ptr::null_mut()
    }

    pub(crate) fn has_open(&self) -> bool {
        unsafe {
            self.symbol::<unsafe extern "C" fn(*const OpenInfo) -> *mut c_void>(b"OpenW\0")
                .is_some()
        }
    }

    pub fn open(&self, from: i32, guid: &Guid, data: isize) -> Option<NonNull<c_void>> {
        self.open_raw(from,guid,data).filter(|p|p.as_ptr() as isize != -1)
    }
    pub(super) fn open_raw(&self, from:i32,guid:&Guid,data:isize)->Option<NonNull<c_void>> {
        let guid = AbiGuid(*guid);
        let info = OpenInfo {
            size: size_of::<OpenInfo>(),
            from,
            guid: &guid,
            data,
            instance: self.instance(),
        };
        let raw = unsafe {
            self.symbol::<unsafe extern "C" fn(*const OpenInfo) -> *mut c_void>(b"OpenW\0")?(&info)
        };
        NonNull::new(raw)
    }

    pub fn configure(&self, guid: &Guid) -> bool {
        let guid = AbiGuid(*guid);
        let info = ConfigureInfo {
            size: size_of::<ConfigureInfo>(),
            guid: &guid,
            instance: self.instance(),
        };
        unsafe {
            self.symbol::<unsafe extern "C" fn(*const ConfigureInfo) -> isize>(b"ConfigureW\0")
                .is_some_and(|f| f(&info) != 0)
        }
    }
}

impl Drop for NativePlugin {
    fn drop(&mut self) {
        if self.started {
            unsafe {
                if let Some(exit) =
                    self.symbol::<unsafe extern "C" fn(*const ExitInfo)>(b"ExitFARW\0")
                {
                    exit(&ExitInfo {
                        size: size_of::<ExitInfo>(),
                        instance: self.instance(),
                    });
                }
            }
            super::native_dialog::release_owner(&self.guid);
        }
    }
}
