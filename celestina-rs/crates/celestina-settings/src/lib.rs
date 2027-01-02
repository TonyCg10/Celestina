//! The suite's shared settings: the appearance file, the wallpaper palette and
//! the shell's `shell.json`.
//!
//! `~/.config/celestina/appearance.toml` holds the appearance choices every
//! first-party window honours: reduced motion, the text scale, the density and the
//! roundness; its `[material]`
//! table holds the liquid glass material's app and shell values ([`material`]),
//! and [`niri_material`] writes the compositor's share to niri's config directory. This crate is the one owner of that file. It
//! reads and writes it ([`load`], [`load_stored`], [`save`]), watches it
//! ([`watch`]), and applies the `CELESTINA_REDUCED_MOTION` development and
//! accessibility override. The tone the shell publishes from the wallpapers
//! lives in [`palette`], and [`look::follow_look`] follows both files. It has
//! no Qt: each application runs [`watch`] or [`look::follow_look`] on a worker
//! and queues the values to its window, which binds `CelestinaTheme.reducedMotion`
//! and `CelestinaTheme.textScale` to them.
//!
//! [`shell_file`] owns `shell.json`, the shell's own file: its schema, its caps
//! and the one way to write it, [`shell_file::update`], which the shell and
//! Cuprita both use. It takes a lock on a sibling file, re-reads the file and
//! changes only the keys its change moved, so two writers do not undo each
//! other and a key this schema does not know survives.

#![forbid(unsafe_code)]

mod appearance;
pub mod island;
pub mod look;
pub mod material;
pub mod motion;
pub mod niri_material;
pub mod palette;
mod quiet;
pub mod shell_file;
mod watch;

pub use celestina_tokens::{Density, Roundness};

pub use appearance::{
    env_forces_reduced_motion, load, load_stored, load_stored_strict, path, save, Appearance,
    TextScale,
};
pub use material::{load_material, save_material, Material};
pub use motion::{
    AnimationSpeed, ContentChange, CornerRadius, EdgeHeight, Feel, ScreenCorners, ScrollEdgeMode,
    ShadeStrength,
};
pub use niri_material::{
    niri_material_path, render_niri_material, write_niri_material, write_niri_material_to,
};
pub use quiet::QuietWatch;
pub use watch::{follow, watch, Follower, WatchHandle};

use std::error::Error;
use std::fmt;
use std::io;
use std::path::PathBuf;

/// Why a settings file could not be written or watched.
#[derive(Debug)]
pub enum SettingsError {
    /// Neither `$XDG_CONFIG_HOME` nor `$HOME` is an absolute path, so there is
    /// no configuration directory to use.
    NoConfigHome,
    /// Neither `$XDG_STATE_HOME` nor `$HOME` is an absolute path, so there is
    /// no state directory to use.
    NoStateHome,
    /// The existing file could not be read before it was rewritten.
    Read {
        path: PathBuf,
        source: celestina_core::atomic_file::ReadError,
    },
    /// The existing file is not UTF-8, so its other lines cannot be kept.
    NotText { path: PathBuf },
    /// The file is UTF-8 but not an appearance file the reader accepts
    /// (`line` is 1-based): a caller that would rewrite it must not.
    Malformed {
        path: PathBuf,
        line: usize,
        reason: &'static str,
    },
    /// The file or its directory could not be written.
    Write { path: PathBuf, source: io::Error },
    /// The directory could not be watched.
    Watch {
        path: PathBuf,
        source: notify_debouncer_full::notify::Error,
    },
}

impl fmt::Display for SettingsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoConfigHome => formatter.write_str(
                "no configuration directory: neither XDG_CONFIG_HOME nor HOME is absolute",
            ),
            Self::NoStateHome => formatter
                .write_str("no state directory: neither XDG_STATE_HOME nor HOME is absolute"),
            Self::Read { path, .. } => write!(formatter, "cannot read {}", path.display()),
            Self::NotText { path } => write!(formatter, "{} is not UTF-8", path.display()),
            Self::Malformed { path, line, reason } => {
                write!(formatter, "{} line {line}: {reason}", path.display())
            }
            Self::Write { path, .. } => write!(formatter, "cannot write {}", path.display()),
            Self::Watch { path, .. } => write!(formatter, "cannot watch {}", path.display()),
        }
    }
}

impl Error for SettingsError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::NoConfigHome
            | Self::NoStateHome
            | Self::NotText { .. }
            | Self::Malformed { .. } => None,
            Self::Read { source, .. } => Some(source),
            Self::Write { source, .. } => Some(source),
            Self::Watch { source, .. } => Some(source),
        }
    }
}
