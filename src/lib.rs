//! Far-style file manager. The panels, menus, and jobs call [`platform`] for
//! every host operation, so the same code runs on Windows, Linux, and macOS.

pub mod actions;
#[cfg(target_os = "linux")]
mod file_attributes;
pub mod archive;
pub mod auxpanel;
pub mod colors;
pub mod cmdline;
pub mod config;
pub mod configdb;
pub mod draw;
mod command_history;
pub mod dialog;
pub mod dizlist;
pub mod editor;
pub mod filelist;
pub mod filefilter;
mod filtermenu;
pub mod filefilterparams;
pub mod filemasks;
pub mod findfile;
pub mod helptext;
pub mod hilight;
pub mod input;
pub mod interf;
pub mod jobs;
pub mod keys;
pub mod lang;
pub mod manager;
pub mod menus;
pub mod mkdir;
mod links;
pub mod palette;
pub mod platform;
pub mod state;
pub mod tree;
pub mod viewer;
mod user_menu;
pub mod widgets;

pub use state::App;
