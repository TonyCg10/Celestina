//! One watcher at a time answers the gamepad's Guide button: the one that
//! holds `$XDG_RUNTIME_DIR/pirita/guide.lock`.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;

use melibea_client::Request;
use rustix::fs::{flock, FlockOperation};

/// Holds the lock until dropped (the descriptor closes with it).
#[derive(Debug)]
pub struct Lock {
    _file: File,
}

fn open(runtime_dir: &Path) -> io::Result<File> {
    let dir = runtime_dir.join("pirita");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(dir.join("guide.lock"))
}

impl Lock {
    /// Waits until this process owns the lock; run it on a thread of its own.
    pub fn acquire(runtime_dir: &Path) -> io::Result<Self> {
        let file = open(runtime_dir)?;
        flock(&file, FlockOperation::LockExclusive)?;
        Ok(Self { _file: file })
    }

    /// The lock now, or `None` when another watcher holds it.
    pub fn try_acquire(runtime_dir: &Path) -> io::Result<Option<Self>> {
        let file = open(runtime_dir)?;
        match flock(&file, FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => Ok(Some(Self { _file: file })),
            Err(rustix::io::Errno::WOULDBLOCK) => Ok(None),
            Err(errno) => Err(errno.into()),
        }
    }
}

/// What Guide asks Melibea: resume the game this watcher saw paused, else
/// toggle the focused window.
pub fn on_press(last_paused: Option<u64>) -> Request {
    match last_paused {
        Some(id) => Request::Resume {
            window_id: Some(id),
        },
        None => Request::ToggleSuspend { window_id: None },
    }
}
