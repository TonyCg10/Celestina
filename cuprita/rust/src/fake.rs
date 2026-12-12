//! Which backends the window drives: `CUPRITA_FAKE=1` selects the scripted
//! fakes of `cuprita-core` (as the Qt build does), anything else the real
//! clients. The sections of the later units take the [`Mode`] to build their
//! backend; this unit only reads it.

use std::ffi::{OsStr, OsString};

/// The environment variable that selects the fakes.
pub const VARIABLE: &str = "CUPRITA_FAKE";

/// Fake or real backends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// NetworkManager, BlueZ and PipeWire.
    Real,
    /// The scripted backends of `cuprita_core::fake`.
    Fake,
}

impl Mode {
    /// The mode `CUPRITA_FAKE` asks for.
    pub fn from_env() -> Mode {
        Mode::from_value(std::env::var_os(VARIABLE))
    }

    /// The mode a value of the variable asks for: only `1` selects the fakes.
    pub fn from_value(value: Option<OsString>) -> Mode {
        if value.as_deref() == Some(OsStr::new("1")) {
            Mode::Fake
        } else {
            Mode::Real
        }
    }
}

/// The two outputs the fake mode's Apariencia section knows.
pub const OUTPUTS: [&str; 2] = ["DP-1", "HDMI-A-1"];

/// How long the fake mode waits before decoding each tile, in milliseconds:
/// a way to look at the loading tiles. Absent, none.
pub const TILE_DELAY_VARIABLE: &str = "CUPRITA_FAKE_TILE_DELAY_MS";

/// The fake mode's wallpaper folder: twelve small pictures and one file that
/// is not a picture (the grid's unreadable tile), kept in the package. The
/// fake mode reads these files and writes none.
pub fn wallpaper_folder() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/wallpapers")
}
