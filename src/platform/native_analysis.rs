//! Far's OPEN_ANALYSE retains a probe handle until it is selected or dismissed.
//! OpenW consumes the selected handle. Only unselected probes use CloseAnalyseW.
use super::{fs, native_plugin::NativePlugin};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    mem::size_of,
    path::Path,
    ptr::NonNull,
    rc::Rc,
};

#[repr(C)]
struct AnalyseInfo {
    size: usize,
    filename: *const libc::wchar_t,
    buffer: *mut c_void,
    length: usize,
    mode: u64,
    instance: *mut c_void,
}
#[repr(C)]
struct OpenAnalyseInfo {
    size: usize,
    info: *mut AnalyseInfo,
    handle: *mut c_void,
}
#[repr(C)]
struct CloseAnalyseInfo {
    size: usize,
    handle: *mut c_void,
    instance: *mut c_void,
}
type Analyse = unsafe extern "C" fn(*const AnalyseInfo) -> *mut c_void;
type Close = unsafe extern "C" fn(*const CloseAnalyseInfo);

#[derive(Debug)]
struct Candidate {
    plugin: Rc<NativePlugin>,
    handle: Cell<Option<NonNull<c_void>>>,
}
impl Drop for Candidate {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            unsafe {
                if let Some(close) = self.plugin.symbol::<Close>(b"CloseAnalyseW\0") {
                    close(&CloseAnalyseInfo {
                        size: size_of::<CloseAnalyseInfo>(),
                        handle: handle.as_ptr(),
                        instance: self.plugin.instance(),
                    });
                }
            }
        }
    }
}

#[derive(Debug)]
pub(crate) struct Probes {
    pub(crate) backing: Option<Rc<super::native_panel::transfer::Document>>,
    candidates: Vec<Candidate>,
    filename: Vec<libc::wchar_t>,
    data: RefCell<Vec<u8>>,
    mode: u64,
}
#[derive(Debug)]
pub(crate) enum Opened {
    None,
    Stop,
    Panel(Rc<NativePlugin>, NonNull<c_void>),
}
impl Probes {
    pub(crate) fn collect(
        plugins: &[Rc<NativePlugin>],
        path: &Path,
        all: bool,
        mode: u64,
    ) -> Option<Self> {
        let mut exports = plugins
            .iter()
            .filter_map(|p| unsafe {
                p.symbol::<Analyse>(b"AnalyseW\0")
                    .filter(|_| p.has_open())
                    .map(|analyse| (p, analyse))
            })
            .peekable();
        exports.peek()?;
        let filename = path
            .to_str()?
            .chars()
            .map(|c| c as libc::wchar_t)
            .chain(Some(0))
            .collect();
        let data = fs::read_preview(path, 0, 0x20000).ok()?.0;
        let mut result = Self {
            backing: None,
            candidates: Vec::new(),
            filename,
            data: RefCell::new(data),
            mode,
        };
        for (plugin, analyse) in exports {
            let handle = result.with_info(plugin, |info| unsafe { analyse(info) });
            if let Some(handle) = NonNull::new(handle) {
                result.candidates.push(Candidate {
                    plugin: Rc::clone(plugin),
                    handle: Cell::new(Some(handle)),
                });
                if !all {
                    break;
                }
            }
        }
        (!result.candidates.is_empty()).then_some(result)
    }
    fn with_info<T>(&self, plugin: &NativePlugin, call: impl FnOnce(&mut AnalyseInfo) -> T) -> T {
        let mut buffer = self.data.borrow_mut();
        let mut info = AnalyseInfo {
            size: size_of::<AnalyseInfo>(),
            filename: self.filename.as_ptr(),
            buffer: buffer.as_mut_ptr().cast(),
            length: buffer.len(),
            mode: self.mode,
            instance: plugin.instance(),
        };
        call(&mut info)
    }
    pub(crate) fn titles(&self) -> impl ExactSizeIterator<Item = &str> {
        self.candidates.iter().map(|c| c.plugin.title.as_str())
    }
    pub(crate) fn open(&self, index: usize) -> Opened {
        let Some(c) = self.candidates.get(index) else {
            return Opened::None;
        };
        let Some(handle) = c.handle.take() else {
            return Opened::None;
        };
        let panel = self.with_info(&c.plugin, |info| {
            let data = OpenAnalyseInfo {
                size: size_of::<OpenAnalyseInfo>(),
                info,
                handle: handle.as_ptr(),
            };
            c.plugin.open_raw(9, &[0; 16], &data as *const _ as isize)
        });
        match panel {
            Some(p) if p.as_ptr() as isize == -1 => Opened::Stop,
            Some(p) => Opened::Panel(c.plugin.clone(), p),
            None => Opened::None,
        }
    }
}
