//! Operating-system redirection layer.
//!
//! Everything under [`crate::platform`] is the only code allowed to talk to the
//! host: files, processes, clipboard, environment, drives, and the terminal.
//! The file manager above this module is the same on Windows, Linux, and macOS.
//!
//! Layout follows Far Manager's `platform.*` split (`os::fs`, `os::env`, …).

pub mod chrono;
pub mod clipboard;
pub mod console;
pub mod env;
pub mod fs;
pub mod path;
pub mod process;
pub mod security;

pub fn init() {
    env::ensure_dirs();
}
