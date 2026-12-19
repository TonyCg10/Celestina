//! Starred paths (favourites): a set of path keys in
//! `$XDG_CONFIG_HOME/siderita/favorites.conf`.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The XDG config file starred paths live in, if a config home is resolvable.
/// One absolute path key per line — a set, so the file is order-free and a
/// repeated star costs nothing. Records written before ADR 0008 hold the raw
/// path and are migrated on load by `pathkey::normalize`, so a star on a name
/// that is not valid UTF-8 survives a restart.
fn config_file() -> Option<PathBuf> {
    crate::settings::config_dir().map(|dir| file_in(&dir))
}

/// The starred paths' file in Siderita's config folder `dir`.
pub fn file_in(dir: &Path) -> PathBuf {
    dir.join("favorites.conf")
}

/// Loads the starred paths. Any error yields an empty set — a star is a mark on
/// a file, never something the listing depends on.
pub fn load() -> BTreeSet<String> {
    match config_file() {
        Some(path) => load_from(&path),
        None => BTreeSet::new(),
    }
}

/// Persists the starred paths, creating the config directory if needed. Writes
/// only Siderita's own config, never the user's files.
pub fn save(paths: &BTreeSet<String>) -> io::Result<()> {
    match config_file() {
        Some(path) => save_to(&path, paths),
        None => Ok(()),
    }
}

pub fn load_from(path: &Path) -> BTreeSet<String> {
    let Ok(content) = fs::read_to_string(path) else {
        return BTreeSet::new();
    };
    content
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(crate::pathkey::normalize)
        .collect()
}

pub fn save_to(path: &Path, paths: &BTreeSet<String>) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut text = String::new();
    for entry in paths {
        // A path cannot hold a newline, but a corrupt config could; dropping the
        // line is better than writing a file that reads back as two paths.
        if entry.contains(['\n', '\r']) {
            continue;
        }
        // Marked, so the reader knows this is a key and does not have to infer
        // it from the codec.
        text.push_str(&crate::pathkey::persist(entry));
        text.push('\n');
    }
    celestina_core::atomic_file::replace(path, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_file(label: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        Ok(std::env::temp_dir().join(format!(
            "siderita-fav-{label}-{}-{nonce}/favorites.conf",
            std::process::id()
        )))
    }

    #[test]
    fn save_then_load_round_trips() -> Result<(), Box<dyn std::error::Error>> {
        let file = temp_file("roundtrip")?;
        let items: BTreeSet<String> = ["/home/u/Documents".to_owned(), "/etc".to_owned()]
            .into_iter()
            .collect();
        save_to(&file, &items)?;
        assert_eq!(load_from(&file), items);
        let _ = fs::remove_dir_all(file.parent().ok_or("none")?);
        Ok(())
    }

    #[test]
    fn blank_lines_are_ignored() -> Result<(), Box<dyn std::error::Error>> {
        let file = temp_file("blanks")?;
        fs::create_dir_all(file.parent().ok_or("none")?)?;
        fs::write(&file, "\n/a\n   \n/b\n")?;
        let loaded = load_from(&file);
        assert_eq!(loaded.len(), 2);
        assert!(loaded.contains("/a") && loaded.contains("/b"));
        let _ = fs::remove_dir_all(file.parent().ok_or("none")?);
        Ok(())
    }

    #[test]
    fn a_saved_key_holding_a_literal_percent_escape_reads_back_as_itself(
    ) -> Result<(), Box<dyn std::error::Error>> {
        // The key for a folder whose name ends in the characters `%20`. The
        // written mark is what keeps load from re-encoding it into the key for
        // `/home/u/100 ` and losing the star.
        let file = temp_file("literal-escape")?;
        let items: BTreeSet<String> = ["/home/u/100%2520".to_owned()].into_iter().collect();
        save_to(&file, &items)?;
        assert_eq!(load_from(&file), items);
        let _ = fs::remove_dir_all(file.parent().ok_or("temp parent")?);
        Ok(())
    }

    #[test]
    fn legacy_unmarked_records_still_load() -> Result<(), Box<dyn std::error::Error>> {
        let file = temp_file("legacy")?;
        fs::create_dir_all(file.parent().ok_or("temp parent")?)?;
        fs::write(&file, "/home/u/mis fotos\n")?;
        assert!(load_from(&file).contains("/home/u/mis%20fotos"));
        let _ = fs::remove_dir_all(file.parent().ok_or("temp parent")?);
        Ok(())
    }

    #[test]
    fn missing_file_loads_empty() {
        assert!(load_from(Path::new("/nonexistent/siderita/favorites.conf")).is_empty());
    }
}
