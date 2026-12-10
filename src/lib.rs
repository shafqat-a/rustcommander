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
mod command_template;
pub mod dialog;
pub mod dizlist;
pub mod editor;
pub mod encoding;
pub mod filelist;
pub mod filefilter;
mod filtermenu;
pub mod filefilterparams;
pub mod filemasks;
pub mod findfile;
pub mod helptext;
mod fastfind;
mod grabber;
pub mod hilight;
pub mod input;
pub mod interf;
pub mod jobs;
pub mod keys;
pub mod lang;
pub mod manager;
#[cfg(target_os = "linux")]
mod plugin_events;
#[cfg(target_os = "linux")]
mod plugin_menu;
pub mod menus;
pub mod mkdir;
mod links;
pub mod palette;
pub mod platform;
mod poscache;
pub mod state;
pub mod tree;
mod search_regex;
pub mod viewer;
mod user_menu;
pub mod widgets;

pub use state::App;
