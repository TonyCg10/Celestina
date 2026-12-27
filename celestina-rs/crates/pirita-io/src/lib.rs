//! Pirita's host IO: bounded children, copies, downloads, extraction, Wine,
//! winetricks and the bwrap sandbox. Every function here blocks; call it
//! from a worker. No window or D-Bus here: those stay in `pirita`. The gamepad
//! reader (`pad`) and the watcher's host side (`watch`) are here; glyphs and views are not.

pub mod bottles_override;
pub mod bottles_sync;
pub mod child;
pub mod copy;
pub mod covers;
pub mod download;
pub mod extract;
pub mod manage;
pub mod pad;
pub mod paths;
pub mod prefix;
pub mod prefix_tool;
pub mod sandbox;
pub mod steamgriddb;
pub mod tools;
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
