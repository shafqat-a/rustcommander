//! Own native item metadata until the next panel listing and stage documents
//! in an owner-only directory for the lifetime of the viewer/editor screens.
use super::{string, NativePanel, RawItem, UserData};
use crate::filelist::{provider::PanelProvider, Entry, Place};
use std::{
    ffi::{c_void, CString, OsString},
    fs,
    mem::size_of,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

fn wide(s: &str) -> Vec<i32> {
    s.chars().map(|c| c as i32).chain(Some(0)).collect()
}

pub(super) struct TransferRow {
    times: [[u32; 2]; 4],
    size: u64,
    allocation: u64,
    name: Vec<i32>,
    alt: Vec<i32>,
    description: Vec<i32>,
    owner: Vec<i32>,
    columns: Vec<Vec<i32>>,
    flags: u64,
    attributes: usize,
    links: usize,
    crc: usize,
    reserved: [isize; 2],
}

impl TransferRow {
    pub(super) unsafe fn copy(r: &RawItem) -> Self {
        let field = |p: *const i32| {
            if p.is_null() {
                Vec::new()
            } else {
                wide(&unsafe { string(p) })
            }
        };
        let columns =
            if r.custom.is_null() || r.columns > isize::MAX as usize / size_of::<*const i32>() {
                vec![]
            } else {
                unsafe { std::slice::from_raw_parts(r.custom, r.columns) }
                    .iter()
                    .map(|&p| field(p))
                    .collect()
            };
        Self {
            times: r.times,
            size: r.size,
            allocation: r.allocation,
            name: field(r.name),
            alt: field(r.alt),
            description: field(r.description),
            owner: field(r.owner),
            columns,
            flags: r.flags,
            attributes: r.attributes,
            links: r.links,
            crc: r.crc,
            reserved: r.reserved,
        }
    }
    // FCTL_GET*PANELITEM returns a packed PluginPanelItem and its strings in a
    // single caller-owned allocation. All pointers remain valid after this call.
    pub(super) unsafe fn copy_to_caller(
        &self,
        data: *mut c_void,
        user: UserData,
        selected: bool,
    ) -> isize {
        #[repr(C)]
        struct Request {
            size: usize,
            capacity: usize,
            item: *mut RawItem,
        }
        let fields = [&self.name, &self.alt, &self.description, &self.owner];
        let chars = fields
            .into_iter()
            .chain(self.columns.iter())
            .map(Vec::len)
            .sum::<usize>();
        let size = size_of::<RawItem>()
            + self.columns.len() * size_of::<*const i32>()
            + chars * size_of::<i32>();
        if data.is_null() {
            return size as isize;
        }
        let req = unsafe { &*data.cast::<Request>() };
        if req.size < size_of::<Request>() || req.item.is_null() || req.capacity < size {
            return 0;
        }
        let cols = unsafe { req.item.add(1).cast::<*const i32>() };
        let mut next = unsafe { cols.add(self.columns.len()).cast::<i32>() };
        let mut write = |value: &[i32]| -> *const i32 {
            if value.is_empty() {
                return std::ptr::null();
            }
            let ptr = next;
            unsafe {
                std::ptr::copy_nonoverlapping(value.as_ptr(), next, value.len());
                next = next.add(value.len());
            }
            ptr
        };
        let mut item = self.item(user, &[]);
        [item.name, item.alt, item.description, item.owner] = fields.map(|value| write(value));
        item.columns = self.columns.len();
        if item.columns > 0 {
            item.custom = cols;
        }
        for (i, s) in self.columns.iter().enumerate() {
            unsafe {
                cols.add(i).write(write(s));
            }
        }
        item.flags = (item.flags & !0x40000000) | if selected { 0x40000000 } else { 0 };
        unsafe {
            req.item.write(item);
        }
        size as isize
    }
    fn item(&self, user: UserData, columns: &[*const i32]) -> RawItem {
        fn field(v: &[i32]) -> *const i32 {
            if v.is_empty() {
                std::ptr::null()
            } else {
                v.as_ptr()
            }
        }
        RawItem {
            times: self.times,
            size: self.size,
            allocation: self.allocation,
            name: field(&self.name),
            alt: field(&self.alt),
            description: field(&self.description),
            owner: field(&self.owner),
            custom: if columns.is_empty() {
                std::ptr::null()
            } else {
                columns.as_ptr()
            },
            columns: columns.len(),
            flags: self.flags,
            user,
            attributes: self.attributes,
            links: self.links,
            crc: self.crc,
            reserved: self.reserved,
        }
    }
}
#[repr(C)]
struct FilesInfo {
    size: usize,
    handle: *mut c_void,
    item: *mut RawItem,
    count: usize,
    moving: i32,
    directory: *const i32,
    mode: u64,
    instance: *mut c_void,
}

#[derive(Debug)]
pub(super) struct TempDir(pub(super) PathBuf);
impl TempDir {
    pub(super) fn new() -> Result<Self, String> {
        let template = std::env::temp_dir().join("rustcommander-doc-XXXXXX");
        let mut bytes = CString::new(template.as_os_str().as_bytes())
            .map_err(|e| e.to_string())?
            .into_bytes_with_nul();
        if unsafe { libc::mkdtemp(bytes.as_mut_ptr().cast()) }.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        bytes.pop();
        Ok(Self(PathBuf::from(OsString::from_vec(bytes))))
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug)]
pub(crate) struct Document {
    root: TempDir,
    pub(crate) path: PathBuf,
    pub(crate) archive_member: Option<PathBuf>,
    provider: Arc<dyn PanelProvider>,
    key: u64,
    directory: String,
}

impl Document {
    pub(crate) fn extract(
        place: &Place,
        entry: &Entry,
        edit: bool,
    ) -> Option<Result<Rc<Self>, String>> {
        let Place::Provider(provider) = place else {
            return None;
        };
        let native = provider.native_panel()?;
        let key = entry.provider.as_ref()?.key;
        if entry.is_up || entry.info.is_dir {
            return None;
        }
        Some((|| {
            let root = TempDir::new()?;
            let directory = unsafe { string(native.info().dir) };
            let path = native.extract(key, &entry.info.name, &root.0, if edit { 9 } else { 5 })?;
            let archive_member = native.archive_display_path().map(|p| p.join(directory.trim_start_matches('/')).join(&entry.info.name));
            Ok(Rc::new(Self {
                root,
                archive_member,
                path,
                provider: provider.clone(),
                key,
                directory,
            }))
        })())
    }
    pub(crate) fn validate_target(&self, target: &Path) -> Result<(), String> {
        if target == self.path {
            return Ok(());
        }
        let existing = target.ancestors().find_map(|path| path.canonicalize().ok());
        if existing.is_some_and(|path| path.starts_with(&self.root.0)) {
            return Err(
                "Choose a Save As destination outside the temporary plugin directory".into(),
            );
        }
        Ok(())
    }
    pub(crate) fn upload(&self) -> Result<(), String> {
        self.provider
            .native_panel()
            .ok_or("Plugin panel closed")?
            .upload(self.key, &self.directory, &self.path)
    }
}
impl NativePanel {
    pub(super) fn extract(&self, key: u64, name: &str, root: &Path, mode: u64) -> Result<PathBuf, String> {
        type Get = unsafe extern "C" fn(*mut FilesInfo) -> isize;
        let get = unsafe { self.plugin.symbol::<Get>(b"GetFilesW\0") }
            .ok_or("The plugin does not supply file contents")?;
        let rows = self.transfer_rows.borrow();
        let row = rows
            .get(&key)
            .ok_or("The selected plugin item is no longer present")?;
        let user = self
            .user_data
            .borrow()
            .get(&key)
            .copied()
            .unwrap_or_default();
        let columns: Vec<_> = row
            .columns
            .iter()
            .map(|v| {
                if v.is_empty() {
                    std::ptr::null()
                } else {
                    v.as_ptr()
                }
            })
            .collect();
        let mut item = row.item(user, &columns);
        let directory = wide(
            root.to_str()
                .ok_or("The temporary directory path cannot be represented in the plugin ABI")?,
        );
        let mut info = FilesInfo {
            size: size_of::<FilesInfo>(),
            handle: self.handle.as_ptr(),
            item: &mut item,
            count: 1,
            moving: 0,
            directory: directory.as_ptr(),
            mode: self.operation_mode | mode,
            instance: self.plugin.instance(),
        };
        if unsafe { get(&mut info) } != 1 {
            return Err(self.last_error("The plugin could not extract the file"));
        }
        let output = PathBuf::from(unsafe { string(info.directory) })
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if !output.starts_with(root.canonicalize().map_err(|e| e.to_string())?) {
            return Err("The plugin returned a directory outside its temporary folder".into());
        }
        let expected = Path::new(name).file_name();
        let mut only = None;
        let mut ambiguous = false;
        for entry in fs::read_dir(output).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            if !entry.file_type().map_err(|e| e.to_string())?.is_file() {
                continue;
            }
            if Some(entry.file_name().as_os_str()) == expected {
                return Ok(entry.path());
            }
            if only.replace(entry.path()).is_some() {
                ambiguous = true;
            }
        }
        if ambiguous {
            return Err(
                "The plugin extracted multiple files without identifying the selected file".into(),
            );
        }
        only.ok_or("The plugin produced no regular file".into())
    }
    fn last_error(&self, fallback: &str) -> String {
        // Bundled modules can explain a failed Far file-transfer callback.
        type ErrorMessage = unsafe extern "C" fn() -> *const i32;
        let message = unsafe {
            self.plugin.symbol::<ErrorMessage>(b"RustCommanderGetLastErrorW\0")
                .map(|get| string(get()))
        };
        message.filter(|s| !s.is_empty()).unwrap_or_else(|| fallback.into())
    }

    fn upload(&self, key: u64, origin: &str, path: &Path) -> Result<(), String> {
        self.check_writable_backing()?;
        if unsafe { string(self.info().dir) } != origin
            || !self.item_ids.borrow().values().any(|&v| v == key)
        {
            return Err("The originating plugin directory or item changed. Use Save As to retain your edits.".into());
        }
        type Put = unsafe extern "C" fn(*const FilesInfo) -> isize;
        let put = unsafe { self.plugin.symbol::<Put>(b"PutFilesW\0") }
            .ok_or("This plugin cannot accept changes. Use Save As to save a local copy.")?;
        let directory = wide(
            path.parent()
                .and_then(Path::to_str)
                .ok_or("Invalid source directory")?,
        );
        let name = wide(
            path.file_name()
                .and_then(|v| v.to_str())
                .ok_or("Invalid source filename")?,
        );
        // PutFiles receives a filesystem item for the newly saved source.
        let mut item: RawItem = unsafe { std::mem::zeroed() };
        let meta = fs::metadata(path).map_err(|e| e.to_string())?;
        item.name = name.as_ptr();
        item.size = meta.len();
        item.attributes = 0x20;
        use std::os::unix::fs::MetadataExt;
        item.allocation = meta.blocks() * 512;
        item.links = meta.nlink() as usize;
        fn filetime(t: i64, ns: i64) -> [u32; 2] {
            let ticks = ((t as i128 + 11_644_473_600) * 10_000_000 + ns as i128 / 100)
                .clamp(0, u64::MAX as i128) as u64;
            [ticks as u32, (ticks >> 32) as u32]
        }
        item.times[1] = filetime(meta.atime(), meta.atime_nsec());
        item.times[2] = filetime(meta.mtime(), meta.mtime_nsec());
        item.times[3] = filetime(meta.ctime(), meta.ctime_nsec());
        let info = FilesInfo {
            size: size_of::<FilesInfo>(),
            handle: self.handle.as_ptr(),
            item: &mut item,
            count: 1,
            moving: 0,
            directory: directory.as_ptr(),
            mode: 8,
            instance: self.plugin.instance(),
        };
        if matches!(unsafe { put(&info) }, 1 | 2) {
            Ok(())
        } else {
            let message = self.last_error("The plugin could not save this file.");
            Err(format!("{message} Retry or use Save As to retain your edits."))
        }
    }
}

#[repr(C)]
struct DeleteFiles {
    size: usize,
    handle: *mut c_void,
    items: *mut RawItem,
    count: usize,
    mode: u64,
    instance: *mut c_void,
}

impl NativePanel {
    pub(crate) fn delete_keys(&self, keys: &[u64]) -> Result<bool, String> {
        self.check_writable_backing()?;
        type Delete = unsafe extern "C" fn(*const DeleteFiles) -> isize;
        let delete = unsafe { self.plugin.symbol::<Delete>(b"DeleteFilesW\0") }
            .ok_or("This plugin does not support deletion")?;
        if keys.is_empty() {
            return Ok(false);
        }
        let rows = self.transfer_rows.borrow();
        let users = self.user_data.borrow();
        let selected: Vec<_> = keys
            .iter()
            .map(|k| rows.get(k).ok_or("Plugin listing changed"))
            .collect::<Result<_, _>>()?;
        let columns: Vec<Vec<_>> = selected
            .iter()
            .map(|row| row.columns.iter().map(|s| s.as_ptr()).collect())
            .collect();
        let mut items: Vec<_> = selected
            .iter()
            .zip(keys)
            .zip(&columns)
            .map(|((row, key), cols)| row.item(users.get(key).copied().unwrap_or_default(), cols))
            .collect();
        let info = DeleteFiles {
            size: size_of::<DeleteFiles>(),
            handle: self.handle.as_ptr(),
            items: items.as_mut_ptr(),
            count: items.len(),
            mode: 0,
            instance: self.plugin.instance(),
        };
        // The plugin presents its own confirmation and error messages.
        Ok(unsafe { delete(&info) } != 0)
    }

    pub(crate) fn put_disk_items(&self, dir: &Path, entries: &[Entry]) -> Result<(), String> {
        self.check_writable_backing()?;
        type Put = unsafe extern "C" fn(*const FilesInfo) -> isize;
        let put = unsafe { self.plugin.symbol::<Put>(b"PutFilesW\0") }
            .ok_or("This plugin does not accept files")?;
        let directory = wide(
            dir.to_str()
                .ok_or("Source path cannot be represented by this plugin")?,
        );
        let names: Vec<_> = entries
            .iter()
            .map(|e| {
                e.info
                    .path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(wide)
                    .ok_or("Source name cannot be represented by this plugin")
            })
            .collect::<Result<_, _>>()?;
        let mut items: Vec<_> = entries
            .iter()
            .zip(&names)
            .map(|(e, n)| {
                let mut r: RawItem = unsafe { std::mem::zeroed() };
                r.name = n.as_ptr();
                r.size = e.info.size;
                r.allocation = e.info.allocation_size;
                r.attributes = if e.info.is_dir { 16 } else { 32 };
                r.links = e.info.attributes.nlink as usize;
                r
            })
            .collect();
        let info = FilesInfo {
            size: size_of::<FilesInfo>(),
            handle: self.handle.as_ptr(),
            item: items.as_mut_ptr(),
            count: items.len(),
            moving: 0,
            directory: directory.as_ptr(),
            mode: 0,
            instance: self.plugin.instance(),
        };
        if matches!(unsafe { put(&info) }, 1 | 2) {
            Ok(())
        } else {
            Err(self.last_error("The plugin could not accept the selected files"))
        }
    }
}
