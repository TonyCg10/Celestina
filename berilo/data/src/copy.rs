//! The copy of the settings a person exports and brings back: `ajustes.toml`'s own text, read as untrusted.

use std::path::Path;

use berilo_settings::{file, Loaded, Settings};

/// Writes the settings to the file the person chose, 0600. Nothing else of
/// Berilo goes in it.
pub fn export(path: &Path, settings: &Settings) -> std::io::Result<()> {
    berilo_core::store::write_private(path, file::to_text(settings)?.as_bytes())
}

/// Reads a chosen copy: a regular file of at most [`file::MAX_FILE_BYTES`]
/// that is a settings file. `None` otherwise.
pub fn import(path: &Path) -> Option<Loaded> {
    // Asked before opening: opening a pipe would wait for its writer.
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let bytes = berilo_core::store::read_bounded(path, file::MAX_FILE_BYTES).ok()?;
    let loaded = file::parse(std::str::from_utf8(&bytes).ok()?);
    (!loaded.bad.iter().any(|key| key == file::FILE)).then_some(loaded)
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt};

    use berilo_settings::{History, OnExit, OwnEngine};

    use super::*;

    type Checked<T = ()> = Result<T, Box<dyn std::error::Error>>;

    fn dir(tag: &str) -> Checked<std::path::PathBuf> {
        let dir = std::env::temp_dir().join(format!("berilo-copy-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    #[test]
    fn export_then_import_is_identity() -> Checked {
        let dir = dir("identity")?;
        let path = dir.join("copia.toml");
        let mut settings = Settings {
            history: History::Always,
            on_exit: OnExit::Clear,
            blocker: false,
            never_sleep: vec!["a.example".into()],
            own_rules: vec!["||ads.example^".into()],
            own_lists: vec!["https://lists.example/a.txt".into()],
            ..Settings::default()
        };
        assert!(settings
            .add_engine(OwnEngine::new("zz", "Zeta", "https://z.example/?q={}").ok_or("engine")?));
        export(&path, &settings)?;
        let mode = fs::metadata(&path)?.permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let back = import(&path).ok_or("import")?;
        assert_eq!(back.settings, settings);
        assert!(back.bad.is_empty());
        let _ = fs::remove_dir_all(dir);
        Ok(())
    }

    #[test]
    fn a_copy_too_long_not_a_file_or_not_settings_is_refused() -> Checked {
        let dir = dir("refused")?;
        let path = dir.join("copia.toml");
        assert!(import(&path).is_none());
        assert!(import(&dir).is_none());
        fs::write(&path, "#".repeat(file::MAX_FILE_BYTES as usize + 1))?;
        assert!(import(&path).is_none());
        fs::write(&path, "[[[ not toml")?;
        assert!(import(&path).is_none());
        fs::write(&path, "blocker = false\nnonsense = 1\n")?;
        let loaded = import(&path).ok_or("import")?;
        assert!(!loaded.settings.blocker);
        assert_eq!(loaded.bad, ["nonsense"]);
        let _ = fs::remove_dir_all(dir);
        Ok(())
    }
}
