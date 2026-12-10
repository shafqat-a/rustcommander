//! Linux export names for the LuaFar adapter. C++ receives the Far SDK records.
use std::ffi::c_void;
extern "C" {
    fn lm_global(info: *mut c_void);
    fn lm_start(info: *const c_void);
    fn lm_info(info: *mut c_void);
    fn lm_open(info: *const c_void) -> *mut c_void;
    fn lm_exit(info: *const c_void);
}

#[no_mangle]
pub unsafe extern "C" fn GetGlobalInfoW(info: *mut c_void) {
    lm_global(info)
}
#[no_mangle]
pub unsafe extern "C" fn SetStartupInfoW(info: *const c_void) {
    lm_start(info)
}
#[no_mangle]
pub unsafe extern "C" fn GetPluginInfoW(info: *mut c_void) {
    lm_info(info)
}
#[no_mangle]
pub unsafe extern "C" fn OpenW(info: *const c_void) -> *mut c_void {
    lm_open(info)
}
#[no_mangle]
pub unsafe extern "C" fn ExitFARW(info: *const c_void) {
    lm_exit(info)
}
