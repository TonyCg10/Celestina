//! Following the suite's appearance file (`appearance.toml`) for the window:
//! the text scale and reduced motion, as the shell follows them
//! (`celestina/src/providers/settings.rs`, `follow_appearance`).
//!
//! `celestina_settings::follow` answers the defaults for a file it cannot
//! read, which the window must not take for the person's choice: each value
//! it delivers is checked against the file, and a file that cannot be read
//! as text is sent as [`Reading::Unreadable`], so the window keeps the last
//! values it had.
#![forbid(unsafe_code)]

use std::path::Path;

use celestina_core::atomic_file::{self, ReadError};
use celestina_settings::{Appearance, Follower};

use crate::app::HostMessage;

/// The bound `celestina-settings` reads the appearance file with: a larger
/// file is one it refuses.
const READ_LIMIT: u64 = 64 * 1024;

/// What the follower made of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reading {
    /// The file's values, or the defaults for a file that does not exist.
    Read(Appearance),
    /// The file exists and cannot be read as text: keep the last values.
    Unreadable,
}

/// What `value`, delivered by `celestina_settings::follow`, is worth given
/// what reading the file answered: the defaults of a file that cannot be
/// read, or whose bytes are not text, are not the person's choice.
pub(crate) fn reading(value: Appearance, file: Result<Option<Vec<u8>>, ReadError>) -> Reading {
    match file {
        Ok(None) => Reading::Read(value),
        Ok(Some(bytes)) if std::str::from_utf8(&bytes).is_ok() => Reading::Read(value),
        Ok(Some(_)) | Err(_) => Reading::Unreadable,
    }
}

/// Follows the appearance file on a worker, sending every reading (the
/// current one first) into the loop. Dropping the [`Follower`] stops it.
pub(crate) fn follow<M: Send + 'static>(
    sender: celestina_wayland::Sender<HostMessage<M>>,
) -> Follower {
    celestina_settings::follow(move |appearance| {
        let path = celestina_settings::path();
        // Without a configuration directory the path is relative and
        // `celestina-settings` reads nothing: the defaults are the answer.
        let file = if path.is_absolute() {
            read(&path)
        } else {
            Ok(None)
        };
        let message = HostMessage::Appearance(reading(appearance, file));
        // A loop that is gone drops the follower next; nobody is left to
        // tell.
        let _ = sender.send(message);
    })
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, ReadError> {
    atomic_file::read_bounded(path, READ_LIMIT)
}
