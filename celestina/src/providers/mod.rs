//! The shell's worker threads. Each provider owns its blocking IO on a named
//! thread started through [`Worker`], publishes [`crate::message::Message`]
//! values into the loop and, when it takes commands, receives them through
//! its own bounded queue (design §5.1).

pub mod access;
pub mod audio;
pub mod brightness;
pub mod calisto;
pub mod desktop;
pub mod duty;
pub mod file_look;
pub mod keybinds;
pub mod keyring;
pub mod magnetita;
pub mod melibea;
pub mod niri;
pub mod niri_casts;
pub mod niri_mode;
pub mod niri_move;
pub mod niri_unresponsive;
pub mod nm_agent;
mod notification_owners;
mod notification_picture;
pub mod notifications;
pub mod places;
pub mod polkit;
pub mod restart;
pub mod session_restore;
pub mod settings;
pub mod sysmon;
pub mod tile_sizes;
pub mod tray;
pub mod turmalina;
pub mod updates;
pub mod wallpaper;
pub mod weather;
pub mod worker;

pub use worker::{Reaper, Worker};
