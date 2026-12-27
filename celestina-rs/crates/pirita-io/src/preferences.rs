//! `preferences.toml` beside Pirita's data: what the window remembers of
//! how the person likes it (hide on opening a game).

use std::{
    io,
    path::{Path, PathBuf},
};

use celestina_core::atomic_file;

/// Far above what the file holds.
const MAX_BYTES: u64 = 4096;
const HIDE_ON_LAUNCH: &str = "hide_on_launch";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub hide_on_launch: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            hide_on_launch: true,
        }
    }
}

/// The file under Pirita's data folder.
pub fn path(data: &Path) -> PathBuf {
    data.join("preferences.toml")
}

/// The file as a table; a missing, unreadable or malformed one is empty.
fn table(path: &Path) -> toml::value::Table {
    atomic_file::read_bounded(path, MAX_BYTES)
        .ok()
        .flatten()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|text| match text.parse::<toml::Value>() {
            Ok(toml::Value::Table(table)) => Some(table),
            _ => None,
        })
        .unwrap_or_default()
}

/// A missing, unreadable or malformed file is the defaults.
pub fn load(path: &Path) -> Preferences {
    let mut preferences = Preferences::default();
    if let Some(value) = table(path)
        .get(HIDE_ON_LAUNCH)
        .and_then(toml::Value::as_bool)
    {
        preferences.hide_on_launch = value;
    }
    preferences
}

/// Writes the file whole, keeping the keys it does not know.
///
/// # Errors
///
/// The filesystem's failure to write.
pub fn save(path: &Path, preferences: Preferences) -> io::Result<()> {
    let mut table = table(path);
    table.insert(
        HIDE_ON_LAUNCH.to_owned(),
        toml::Value::Boolean(preferences.hide_on_launch),
    );
    let text = toml::to_string(&table).map_err(|error| io::Error::other(error.to_string()))?;
    atomic_file::replace(path, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preference_survives_a_round_trip_and_keeps_other_keys() {
        let dir = std::env::temp_dir().join(format!("pirita-preferences-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = path(&dir);
        assert!(load(&file).hide_on_launch);
        assert!(std::fs::create_dir_all(&dir).is_ok());
        assert!(std::fs::write(&file, "other = 3\n").is_ok());
        let off = Preferences {
            hide_on_launch: false,
        };
        assert!(save(&file, off).is_ok());
        assert_eq!(load(&file), off);
        assert!(std::fs::read_to_string(&file).is_ok_and(|text| text.contains("other = 3")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
