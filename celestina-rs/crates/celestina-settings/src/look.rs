//! The suite's look: the appearance choices and the wallpaper's tone, followed
//! together.
//!
//! An application that tints its surfaces needs both files — the appearance
//! file says whether the wallpaper tint is on, the palette file says which
//! tone — and needs to hear about a change of either. [`follow_look`] watches
//! both through the one debouncer path of [`crate::follow`] and delivers a
//! fresh [`Look`] when the pair of answers changes.

use std::path::{Path, PathBuf};

use crate::appearance::{load_from, located};
use crate::palette;
use crate::watch::{follow_with, watch_files};
use crate::{Appearance, Follower, SettingsError};

/// What an application paints with: its appearance, and the wallpaper tone to
/// tint with.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Look {
    pub appearance: Appearance,
    /// The palette's `default` tone while `appearance.wallpaper_tint` is on;
    /// `None` when the tint is off, the palette is missing or it is malformed.
    pub tone: Option<[u8; 3]>,
}

impl Look {
    /// The tone as a window's adapter hands it to QML: `#rrggbb`, or empty
    /// for no tone.
    #[must_use]
    pub fn tone_hex(&self) -> String {
        self.tone.map(palette::hex).unwrap_or_default()
    }
}

/// Reads both files. Without a state directory there is no palette to read.
fn read(appearance: &Path, palette_file: Option<&Path>) -> Look {
    let appearance = load_from(appearance);
    let tone = if appearance.wallpaper_tint {
        palette_file.and_then(|file| palette::load_from(file).default)
    } else {
        None
    };
    Look { appearance, tone }
}

fn watch_look(
    appearance: PathBuf,
    palette_file: Option<PathBuf>,
    on_change: impl Fn(Look) + Send + 'static,
) -> Result<crate::WatchHandle, SettingsError> {
    // The palette's directory is the private state directory: made `0700`
    // here, before `watch_files` would create it with the umask. A failure
    // is left to `watch_files`, which logs it and follows the appearance.
    if let Some(directory) = palette_file.as_deref().and_then(Path::parent) {
        if let Err(error) = celestina_core::xdg::ensure_private_dir(directory) {
            eprintln!(
                "celestina-settings: {} is not made private: {error}",
                directory.display()
            );
        }
    }
    let mut files = vec![appearance.clone()];
    files.extend(palette_file.clone());
    watch_files(
        &files,
        move || read(&appearance, palette_file.as_deref()),
        on_change,
    )
}

/// Follows the appearance and the wallpaper palette for a window, on a thread
/// of its own.
///
/// As [`crate::follow`]: the watch starts first, then the current [`Look`] is
/// delivered, then `deliver` runs on the watcher's thread whenever the look
/// changes. Both directories are created if they are missing (the palette's
/// private, `0700`, as the state directory is), so a palette
/// that is first published after the application started is still followed.
/// A palette directory that cannot be created is logged and only the
/// appearance file is followed; a watch that cannot start is logged and the
/// first delivery still happens.
pub fn follow_look(deliver: impl Fn(Look) + Clone + Send + 'static) -> Follower {
    let appearance = located();
    let palette_file = palette::located();
    follow_with(
        "look",
        "the look (the appearance and palette files)",
        deliver,
        {
            let appearance = appearance.clone();
            let palette_file = palette_file.clone();
            move |on_change| match appearance {
                Some(appearance) => watch_look(appearance, palette_file, on_change),
                None => Err(SettingsError::NoConfigHome),
            }
        },
        move || match appearance {
            Some(appearance) => read(&appearance, palette_file.as_deref()),
            None => Look {
                appearance: Appearance::default(),
                tone: None,
            },
        },
    )
}

#[cfg(test)]
mod tests {
    use super::Look;
    use crate::Appearance;

    #[test]
    fn the_tone_crosses_to_a_window_as_text_and_no_tone_as_nothing() {
        let mut look = Look {
            appearance: Appearance::default(),
            tone: Some([201, 186, 166]),
        };
        assert_eq!(look.tone_hex(), "#c9baa6");
        look.tone = None;
        assert_eq!(look.tone_hex(), "");
    }
}
