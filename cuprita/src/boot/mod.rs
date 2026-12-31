//! The Arranque section: the niri fallback copies (`niri`, `niri.prev`, the
//! old `niri.pre-*`), the state of the session fallback, choosing and pinning
//! the backup, and deleting old copies. The domain is `cuprita_core::boot`.

pub mod view;
pub mod worker;

use std::{
    io,
    sync::{
        mpsc::{channel, Sender},
        Arc,
    },
};

use celestina_app::{Key, Notice, NoticeKind, UiEvent, View, ViewCx};
use celestina_app_pieces::{cancel_key, confirm_key};
use cuprita_core::boot::{Copy, CopyId, Snapshot};

use crate::{
    app::Message,
    copy,
    fake::Mode as Backends,
    section::{Reaction, SectionMessage, SectionView},
    worker::{Start, Workers},
};

use worker::{Backing, Command};

/// The prefix of the keys of the dialog that asks before a change.
const PREFIX: &str = "cuprita-boot";

pub fn retry_key() -> Key {
    Key::named("cuprita-boot-retry")
}

pub fn save_key() -> Key {
    Key::named("cuprita-boot-save")
}

pub fn unpin_key() -> Key {
    Key::named("cuprita-boot-unpin")
}

pub fn use_key(name: &str) -> Key {
    Key::named(&format!("cuprita-boot-use/{name}"))
}

pub fn delete_key(name: &str) -> Key {
    Key::named(&format!("cuprita-boot-delete/{name}"))
}

/// What the dialog asks about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Make `niri` itself the backup.
    Save(CopyId),
    /// Make this old copy the backup.
    Use(String, CopyId),
    Delete(String, CopyId),
}

/// What a command that worked did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Done {
    Chosen,
    Unpinned,
    /// The bytes freed; `None` when another name keeps the file.
    Deleted(Option<u64>),
}

/// What the section's thread tells it.
#[derive(Debug)]
pub enum Msg {
    Loaded {
        epoch: u64,
        snapshot: Box<Snapshot>,
    },
    Done {
        epoch: u64,
        done: Done,
    },
    /// A command the disk refused: the sentence the page shows.
    Refused {
        epoch: u64,
        text: String,
    },
    /// The thread ended without being stopped.
    Lost {
        epoch: u64,
    },
}

/// What the section shows.
#[derive(Debug, Default)]
pub struct State {
    pub snapshot: Option<Snapshot>,
    /// The worker could not start or ended.
    pub broken: bool,
    /// The last refusal, until the next command.
    pub refused: Option<String>,
    epoch: u64,
}

/// The way to the worker thread. Dropping it stops the thread.
#[derive(Debug)]
pub struct Link(Sender<Command>);

impl Link {
    pub fn new(commands: Sender<Command>) -> Link {
        Link(commands)
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        // A thread that is gone has nobody to stop.
        let _ = self.0.send(Command::Stop);
    }
}

/// The Arranque page of the window.
pub struct Page {
    backing: Arc<dyn Fn() -> io::Result<Box<dyn Backing>> + Send + Sync>,
    state: State,
    ask: Option<Ask>,
    workers: Workers,
    link: Option<Link>,
}

impl Page {
    pub fn new(mode: Backends, workers: Workers) -> Page {
        Page::with_backing(workers, Arc::new(move || worker::backing(mode)))
    }

    pub fn with_backing(
        workers: Workers,
        backing: Arc<dyn Fn() -> io::Result<Box<dyn Backing>> + Send + Sync>,
    ) -> Page {
        Page {
            backing,
            state: State::default(),
            ask: None,
            workers,
            link: None,
        }
    }

    /// A page over a worker the caller runs (the tests'), at epoch `epoch`.
    pub fn linked_to(link: Link, epoch: u64, workers: Workers) -> Page {
        let mut page = Page::new(Backends::Fake, workers);
        page.state.epoch = epoch;
        page.link = Some(link);
        page
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn ask(&self) -> Option<&Ask> {
        self.ask.as_ref()
    }

    /// The copy called `name` among those read.
    fn copy_named(&self, name: &str) -> Option<&Copy> {
        let snapshot = self.state.snapshot.as_ref()?;
        snapshot
            .current
            .iter()
            .chain(&snapshot.old)
            .find(|copy| copy.name == name)
    }

    fn fail(&mut self) {
        self.link = None;
        self.ask = None;
        self.state.snapshot = None;
        self.state.broken = true;
    }

    fn start(&mut self) {
        let (commands, inbox) = channel();
        self.state.epoch += 1;
        self.state.broken = false;
        self.state.snapshot = None;
        let epoch = self.state.epoch;
        let backing = Arc::clone(&self.backing);
        let started = self.workers.serve(move |post| {
            let post = |msg| post(Message::Section(SectionMessage::Boot(msg)));
            match backing() {
                Ok(backing) => worker::serve(backing, epoch, &inbox, post),
                Err(error) => {
                    eprintln!("cuprita: boot worker: {error}");
                    post(Msg::Lost { epoch });
                }
            }
        });
        match started {
            Ok(Start::Running) => {
                self.link = Some(Link::new(commands));
                self.send(Command::Refresh);
            }
            Ok(Start::Full | Start::NoLoop) => {
                eprintln!("cuprita: boot worker: not started");
                self.fail();
            }
            Err(error) => {
                eprintln!("cuprita: boot worker: {error}");
                self.fail();
            }
        }
    }

    fn send(&mut self, command: Command) {
        let sent = self
            .link
            .as_ref()
            .is_some_and(|link| link.0.send(command).is_ok());
        if !sent {
            self.fail();
        }
    }

    fn command(&mut self, command: Command) {
        self.state.refused = None;
        self.send(command);
    }

    fn confirmed(&mut self) {
        match self.ask.take() {
            Some(Ask::Save(id)) => self.command(Command::Use("niri".to_owned(), id)),
            Some(Ask::Use(name, id)) => self.command(Command::Use(name, id)),
            Some(Ask::Delete(name, id)) => self.command(Command::Delete(name, id)),
            None => {}
        }
    }

    fn pressed(&mut self, key: Key) -> Reaction {
        if key == retry_key() {
            self.link = None;
            self.start();
            return Reaction::Yes;
        }
        if self.ask.is_some() {
            if key == confirm_key(PREFIX) {
                self.confirmed();
                return Reaction::Yes;
            }
            if key == cancel_key(PREFIX) {
                self.ask = None;
                return Reaction::Yes;
            }
            return Reaction::No;
        }
        let Some(snapshot) = &self.state.snapshot else {
            return Reaction::No;
        };
        if let Some(current) = &snapshot.current {
            if key == save_key() && !snapshot.same {
                self.ask = Some(Ask::Save(current.id));
                return Reaction::Yes;
            }
        }
        if key == unpin_key() && snapshot.pinned {
            self.command(Command::Unpin);
            return Reaction::Yes;
        }
        let asked = snapshot.old.iter().find_map(|copy| {
            if key == use_key(&copy.name) && copy.version.is_ok() {
                Some(Ask::Use(copy.name.clone(), copy.id))
            } else {
                (key == delete_key(&copy.name)).then(|| Ask::Delete(copy.name.clone(), copy.id))
            }
        });
        if asked.is_some() {
            self.ask = asked;
            return Reaction::Yes;
        }
        Reaction::No
    }
}

impl SectionView for Page {
    fn view(&self, cx: &ViewCx<'_>) -> View {
        view::page(self, cx)
    }

    fn event(&mut self, ev: UiEvent) -> Reaction {
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => self.pressed(key),
            _ => Reaction::No,
        }
    }

    fn message(&mut self, msg: SectionMessage) -> Option<Notice> {
        let SectionMessage::Boot(msg) = msg else {
            return None;
        };
        match msg {
            Msg::Loaded { epoch, snapshot } if epoch == self.state.epoch => {
                self.state.snapshot = Some(*snapshot);
                // A dialog about a copy that is gone has nothing to ask.
                let gone = match &self.ask {
                    Some(Ask::Use(name, _) | Ask::Delete(name, _)) => {
                        self.copy_named(name).is_none()
                    }
                    Some(Ask::Save(_)) | None => false,
                };
                if gone {
                    self.ask = None;
                }
                None
            }
            Msg::Done { epoch, done } if epoch == self.state.epoch => Some(Notice {
                icon: "info",
                text: copy::boot_done(done),
                kind: NoticeKind::Info,
            }),
            Msg::Refused { epoch, text } if epoch == self.state.epoch => {
                self.state.refused = Some(text);
                None
            }
            Msg::Lost { epoch } if epoch == self.state.epoch => {
                self.fail();
                None
            }
            _ => None,
        }
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        view::dialog_of(self, cx)
    }

    fn modal_open(&self) -> bool {
        self.ask.is_some()
    }

    fn dismiss_modal(&mut self) -> Reaction {
        if self.ask.take().is_some() {
            Reaction::Yes
        } else {
            Reaction::No
        }
    }

    fn shown(&mut self) {
        if self.link.is_some() {
            self.send(Command::Refresh);
        } else {
            self.start();
        }
    }

    fn hidden(&mut self) {
        self.ask = None;
    }

    fn status(&self) -> Option<String> {
        if self.state.broken {
            Some(copy::BOOT_UNAVAILABLE_STATUS.to_owned())
        } else if self.state.snapshot.is_none() {
            Some(copy::BOOT_READING_STATUS.to_owned())
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests;
