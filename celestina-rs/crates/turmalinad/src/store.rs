//! The settings file `$XDG_CONFIG_HOME/turmalina/devices.toml`: loaded
//! bounded, written `0600` to a sibling and renamed, unknown keys kept.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use celestina_core::atomic_file;
use turmalina_core::settings::SETTINGS_MAX;
use turmalina_core::Settings;

use crate::lock::LockOk;
use crate::log::log;

pub(crate) struct Store {
    path: PathBuf,
    settings: Mutex<Settings>,
    /// A file that did not parse is never written over: its keys would be lost.
    writable: bool,
}

impl Store {
    pub(crate) fn load(path: &Path) -> Store {
        let (settings, writable) = match atomic_file::read_bounded(path, SETTINGS_MAX as u64) {
            Ok(None) => (Settings::default(), true),
            Ok(Some(bytes)) => match String::from_utf8(bytes)
                .map_err(|e| e.to_string())
                .and_then(|text| Settings::parse(&text).map_err(|e| e.to_string()))
            {
                Ok(settings) => (settings, true),
                Err(error) => {
                    log(
                        "settings",
                        &format!("{} kept as it is: {error}", path.display()),
                    );
                    (Settings::default(), false)
                }
            },
            Err(error) => {
                log(
                    "settings",
                    &format!("{} unreadable: {error}", path.display()),
                );
                (Settings::default(), false)
            }
        };
        Store {
            path: path.to_path_buf(),
            settings: Mutex::new(settings),
            writable,
        }
    }

    pub(crate) fn read<R>(&self, f: impl FnOnce(&Settings) -> R) -> R {
        f(&self.settings.lock_ok())
    }

    /// Edits the settings and writes them; the edit stays in memory when the
    /// write fails, and the error is the caller's to report.
    pub(crate) fn edit<R>(&self, f: impl FnOnce(&mut Settings) -> R) -> Result<R, String> {
        let mut settings = self.settings.lock_ok();
        let result = f(&mut settings);
        if !self.writable {
            return Err(format!(
                "{} did not parse; not written over",
                self.path.display()
            ));
        }
        let text = settings.to_toml().map_err(|e| e.to_string())?;
        let published =
            atomic_file::replace_private(&self.path, text.as_bytes()).map_err(|e| e.to_string())?;
        if !published.is_durable() {
            log("settings", "written, but the folder could not be synced");
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discover::hidraw::tests::Tree;
    use std::os::unix::fs::PermissionsExt;
    use turmalina_core::DeviceId;

    #[test]
    fn settings_write_is_atomic() -> Result<(), Box<dyn std::error::Error>> {
        let tree = Tree::new("store-atomic");
        let path = tree.0.join("turmalina/devices.toml");
        std::fs::create_dir_all(tree.0.join("turmalina"))?;
        std::fs::write(&path, "future = 1\nhidden = []\n")?;
        let store = Store::load(&path);
        store.edit(|s| s.hidden.insert(DeviceId::usb(1, 2, None)))?;
        let text = std::fs::read_to_string(&path)?;
        assert!(text.contains("future = 1"), "{text}");
        assert!(text.contains("usb:0001:0002"), "{text}");
        let names: Vec<_> = std::fs::read_dir(tree.0.join("turmalina"))?
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(names.len(), 1, "a temporary file stayed: {names:?}");
        // A truncated file does not parse: it is never written over.
        std::fs::write(&path, "hidden = [\"usb:00")?;
        let store = Store::load(&path);
        assert!(store.edit(|s| s.hidden.clear()).is_err());
        assert_eq!(std::fs::read_to_string(&path)?, "hidden = [\"usb:00");
        Ok(())
    }

    #[test]
    fn settings_file_is_0600() -> Result<(), Box<dyn std::error::Error>> {
        let tree = Tree::new("store-mode");
        let path = tree.0.join("turmalina/devices.toml");
        Store::load(&path).edit(|_| ())?;
        let mode = std::fs::metadata(&path)?.permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        Ok(())
    }
}
