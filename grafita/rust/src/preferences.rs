//! Text size and wrap for the whole window, over [`grafita_core::preferences`].
//! Written off the loop by a [`PreferenceWriter`] once the changes stop.

use std::path::PathBuf;

use grafita_core::preferences::{self, PreferenceWriter, Preferences, STORE_QUIET};

/// The window's preferences and the writer that keeps them.
pub struct Settings {
    stored: Preferences,
    /// `None` when there is nowhere to keep them: the window still works and
    /// forgets on exit.
    writer: Option<PreferenceWriter>,
}

impl Settings {
    /// Reads the user's store, so the first frame already has their size.
    pub fn load() -> Self {
        Self::at(preferences::storage())
    }

    /// Reads and later writes `store`; `None` keeps everything in memory.
    pub fn at(store: Option<PathBuf>) -> Self {
        let stored = store
            .as_deref()
            .map_or_else(Preferences::default, Preferences::load_from);
        let writer = store.and_then(|store| {
            PreferenceWriter::new(store, STORE_QUIET)
                .map_err(|error| {
                    eprintln!("grafita-rust: preferences will not be remembered: {error}")
                })
                .ok()
        });
        Self { stored, writer }
    }

    pub const fn font_size(&self) -> u32 {
        self.stored.font_size()
    }

    pub const fn wrap(&self) -> bool {
        self.stored.wrap()
    }

    /// One size step; `false` at a limit, where nothing is written.
    pub fn nudge(&mut self, steps: i32) -> bool {
        let mut next = self.stored;
        next.nudge_font_size(steps);
        self.adopt(next)
    }

    pub fn toggle_wrap(&mut self) -> bool {
        let mut next = self.stored;
        next.toggle_wrap();
        self.adopt(next)
    }

    fn adopt(&mut self, next: Preferences) -> bool {
        if next == self.stored {
            return false;
        }
        self.stored = next;
        if let Some(writer) = &self.writer {
            writer.submit(next);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::Settings;

    #[test]
    fn text_size_and_wrap_survive_a_relaunch() {
        let dir = std::env::temp_dir().join(format!("grafita-rust-prefs-{}", std::process::id()));
        let store = dir.join("preferences");
        let _ = std::fs::remove_dir_all(&dir);
        let (size, wrap) = {
            let mut settings = Settings::at(Some(store.clone()));
            assert!(settings.nudge(2));
            assert!(settings.toggle_wrap());
            (settings.font_size(), settings.wrap())
            // Dropping the writer writes what is still waiting.
        };
        let again = Settings::at(Some(store));
        assert_eq!((again.font_size(), again.wrap()), (size, wrap));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_limit_writes_nothing() {
        let mut settings = Settings::at(None);
        while settings.nudge(1) {}
        assert!(!settings.nudge(1));
    }
}
