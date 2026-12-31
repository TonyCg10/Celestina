//! The boot copies' thread: it owns the way to the disk (or, in the fake mode,
//! a snapshot in memory), runs the section's commands in order and answers
//! each with a fresh read. Every read starts processes, so none of it is on
//! the window's loop.

use std::{io, path::PathBuf, sync::mpsc::Receiver};

use cuprita_core::boot::{
    Copy, CopyId, Error, Fallback, Paths, Probe, Problem, Snapshot, Store, System,
};

use super::{Done, Msg};
use crate::{copy, fake::Mode as Backends};

/// What the section asks of the worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Refresh,
    /// Make this copy the backup and pin it.
    Use(String, CopyId),
    Unpin,
    Delete(String, CopyId),
    /// End the worker.
    Stop,
}

/// Where the copies live.
pub trait Backing: Send {
    fn snapshot(&mut self) -> Snapshot;

    /// # Errors
    ///
    /// As [`Store::use_as_backup`].
    fn use_as_backup(&mut self, name: &str, seen: CopyId) -> Result<(), Error>;

    /// # Errors
    ///
    /// As [`Store::unpin`].
    fn unpin(&mut self) -> Result<(), Error>;

    /// # Errors
    ///
    /// As [`Store::delete`].
    fn delete(&mut self, name: &str, seen: CopyId) -> Result<Option<u64>, Error>;
}

impl<P: Probe> Backing for Store<P> {
    fn snapshot(&mut self) -> Snapshot {
        Store::snapshot(self)
    }

    fn use_as_backup(&mut self, name: &str, seen: CopyId) -> Result<(), Error> {
        Store::use_as_backup(self, name, seen)
    }

    fn unpin(&mut self) -> Result<(), Error> {
        Store::unpin(self)
    }

    fn delete(&mut self, name: &str, seen: CopyId) -> Result<Option<u64>, Error> {
        Store::delete(self, name, seen)
    }
}

/// The fake mode's copies: in memory, never a file.
#[derive(Debug)]
pub struct Memory(pub Snapshot);

/// A read with a current copy, a backup and two old ones, one of which does
/// not start.
pub fn sample() -> Snapshot {
    let of = |inode: u64, name: &str, modified: &str, commit: &str| Copy {
        id: CopyId {
            inode,
            ..CopyId::default()
        },
        name: name.to_owned(),
        modified: modified.to_owned(),
        size: 150_000_000,
        version: Ok(format!("v26.04-516-g{commit}")),
        shared: false,
    };
    let mut broken = of(1, "niri.pre-u12-20261220", "2026-12-20T13:12", "");
    broken.version = Err(Problem::MissingLibrary("libdisplay-info.so.3".to_owned()));
    Snapshot {
        fallback: Fallback::NextLogin {
            since: "2026-12-27T23:46".to_owned(),
        },
        current: Some(of(2, "niri", "2026-12-31T15:33", "7d255c4c")),
        previous: Some(of(3, "niri.prev", "2026-12-31T17:20", "c91fadc8")),
        old: vec![
            of(
                4,
                "niri.pre-popup-glass-20261227",
                "2026-12-27T18:03",
                "55f82163",
            ),
            broken,
        ],
        same: false,
        pinned: false,
        pin_honoured: true,
        entry: true,
        hook: true,
        failure: None,
        failure_unread: false,
    }
}

impl Backing for Memory {
    fn snapshot(&mut self) -> Snapshot {
        self.0.clone()
    }

    fn use_as_backup(&mut self, name: &str, seen: CopyId) -> Result<(), Error> {
        let snapshot = &mut self.0;
        let chosen = snapshot
            .current
            .iter()
            .chain(&snapshot.old)
            .find(|copy| copy.name == name)
            .cloned()
            .ok_or(Error::Name)?;
        if chosen.id != seen {
            return Err(Error::Changed);
        }
        if chosen.version.is_err() {
            return Err(Error::Broken);
        }
        if let Some(mut outgoing) = snapshot.previous.take() {
            outgoing.name = "niri.pre-c91fadc8-20261231".to_owned();
            snapshot.old.insert(0, outgoing);
        }
        snapshot.previous = Some(Copy {
            name: "niri.prev".to_owned(),
            ..chosen
        });
        snapshot.same = name == "niri";
        snapshot.pinned = true;
        Ok(())
    }

    fn unpin(&mut self) -> Result<(), Error> {
        self.0.pinned = false;
        Ok(())
    }

    fn delete(&mut self, name: &str, seen: CopyId) -> Result<Option<u64>, Error> {
        let at = self.0.old.iter().position(|copy| copy.name == name);
        let at = at.ok_or(Error::Name)?;
        if self.0.old[at].id != seen {
            return Err(Error::Changed);
        }
        let gone = self.0.old.remove(at);
        Ok((!gone.shared).then_some(gone.size))
    }
}

/// The backing `mode` asks for.
///
/// # Errors
///
/// The real one needs `HOME`.
pub fn backing(mode: Backends) -> io::Result<Box<dyn Backing>> {
    match mode {
        Backends::Fake => Ok(Box::new(Memory(sample()))),
        Backends::Real => {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is not set"))?;
            let state = std::env::var_os("XDG_STATE_HOME")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute());
            Ok(Box::new(Store::new(
                Paths::of(&home, state.as_deref()),
                System,
            )))
        }
    }
}

fn refusal(command: &Command, error: &Error) -> String {
    let why = std::error::Error::source(error).map(ToString::to_string);
    eprintln!(
        "cuprita: boot: {error}{}",
        why.map(|why| format!(": {why}")).unwrap_or_default()
    );
    let denied = matches!(
        error,
        Error::Io { source, .. } if source.kind() == io::ErrorKind::PermissionDenied
    );
    copy::boot_refusal(command, error, denied)
}

/// One command's answers: what it did or why not, then a fresh read.
pub fn run(backing: &mut dyn Backing, epoch: u64, command: &Command) -> Vec<Msg> {
    let outcome = match command {
        Command::Refresh | Command::Stop => None,
        Command::Use(name, id) => Some(backing.use_as_backup(name, *id).map(|()| Done::Chosen)),
        Command::Unpin => Some(backing.unpin().map(|()| Done::Unpinned)),
        Command::Delete(name, id) => Some(backing.delete(name, *id).map(Done::Deleted)),
    };
    let mut out = Vec::new();
    match outcome {
        Some(Ok(done)) => out.push(Msg::Done { epoch, done }),
        Some(Err(error)) => out.push(Msg::Refused {
            epoch,
            text: refusal(command, &error),
        }),
        None => {}
    }
    out.push(Msg::Loaded {
        epoch,
        snapshot: Box::new(backing.snapshot()),
    });
    out
}

/// Tells the section the thread ended without `Stop` (it unwound).
struct Watchdog<'a, F: Fn(Msg)> {
    post: &'a F,
    epoch: u64,
    clean: bool,
}

impl<F: Fn(Msg)> Drop for Watchdog<'_, F> {
    fn drop(&mut self) {
        if !self.clean {
            (self.post)(Msg::Lost { epoch: self.epoch });
        }
    }
}

/// Takes commands until `Stop` (or every sender is gone) and posts the answers.
pub fn serve(
    mut backing: Box<dyn Backing>,
    epoch: u64,
    commands: &Receiver<Command>,
    post: impl Fn(Msg),
) {
    let mut watchdog = Watchdog {
        post: &post,
        epoch,
        clean: false,
    };
    while let Ok(command) = commands.recv() {
        if command == Command::Stop {
            break;
        }
        for msg in run(backing.as_mut(), epoch, &command) {
            post(msg);
        }
    }
    watchdog.clean = true;
}
