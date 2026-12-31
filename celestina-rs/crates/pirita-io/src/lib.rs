//! Pirita's host IO: bounded children, copies, downloads, extraction, Wine,
//! winetricks and the bwrap sandbox. Every function here blocks; call it
//! from a worker. No window here: it stays in `pirita`, as does D-Bus but for the
//! tray item (`tray`) and the controller lease (`controller`). The gamepad
//! reader (`pad`) and the watcher's host side (`watch`) are here; glyphs and views are not.

pub mod adding;
pub mod bottles_override;
pub mod bottles_sync;
pub mod child;
pub mod controller;
pub mod copy;
pub mod covers;
pub mod download;
pub mod extract;
pub mod import;
pub mod library;
pub mod listing;
pub mod manage;
pub mod native;
pub mod own_exe;
pub mod pad;
pub mod paths;
pub mod preferences;
pub mod prefix;
pub mod prefix_tool;
pub mod runners;
pub mod sandbox;
pub mod script;
pub mod shortcuts;
pub mod steamgriddb;
pub mod tools;
pub mod tray;
pub mod watch;
pub mod wine;
pub mod winetricks;

/// The host's environment as text; a variable that is not UTF-8 is left out
/// rather than ending the program (`std::env::vars` panics on one).
pub fn host_env() -> Vec<(String, String)> {
    std::env::vars_os()
        .filter_map(|(key, value)| Some((key.into_string().ok()?, value.into_string().ok()?)))
        .collect()
}
