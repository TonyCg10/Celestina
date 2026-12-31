//! Pirita's host IO tests: children, copies, downloads, Wine, winetricks and
//! the sandbox runner, over temporary folders and fake tools; nothing runs a
//! real Wine, curl, winetricks or bwrap.

mod bottles_sync;
mod import;
mod io;
mod library;
mod listing;
mod manage;
mod migration;
mod native;
mod sandbox;
mod script;
mod shortcuts;
