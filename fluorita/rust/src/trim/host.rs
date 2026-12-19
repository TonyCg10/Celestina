//! The trims a window holds (one over the main stage, one window per film)
//! and the workers they start: the film's description, the track's stills and
//! the save.

use std::path::{Path, PathBuf};
use std::thread;

use celestina_app::{controls::ImageHandle, worker::Delivery};
use celestina_app_kit::window::WindowId;
use celestina_core::CancellationToken;
use celestina_ui::UiEvent;
use fluorita_core::trim::{SourceFacts, Span};
use fluorita_core::{MediaKind, PlaybackRequest, SaveChoice};
use fluorita_engine::{frame, Client, DesktopTrash, EngineResult};

use super::track::STILLS;
use super::{
    pick_of,
    run::{choose_encoder, probe_source, run, Failure, Seams, Tool, TrimJob},
    spec_for, track_key, Ask, Handle, Target, Trim, STILL_HEIGHT,
};
use crate::edit::{
    desk::{Desk, Place},
    tools,
};
use crate::player::{Accepted, Purpose, Slot};
use crate::{editor_copy as editor_words, trim_copy as words};

/// The player of a trim's own window.
pub type Player = Slot<Client, celestina_video::Player>;

/// What a worker is to do for a trim; the app starts it on a thread.
pub enum Work {
    Describe {
        id: u64,
        path: PathBuf,
        cancel: CancellationToken,
    },
    Stills {
        id: u64,
        path: PathBuf,
        cancel: CancellationToken,
    },
    Save {
        id: u64,
        path: PathBuf,
        span: Span,
        choice: SaveChoice,
        cancel: CancellationToken,
    },
}

/// What a trim's worker tells the loop.
pub enum TrimPost {
    Described {
        id: u64,
        facts: SourceFacts,
    },
    Stills {
        id: u64,
        result: EngineResult<Vec<frame::Rgba>>,
    },
    Progress {
        id: u64,
        share: f64,
    },
    Saved {
        id: u64,
        outcome: Result<(PathBuf, String), String>,
    },
    /// The player session of a trim's window.
    Player {
        id: u64,
        event: crate::player::PlayerEvent<Client>,
    },
}

/// Whether `path` is a film the trim opens.
pub fn trimmable(path: &Path) -> bool {
    MediaKind::classify_path(path) == Some(MediaKind::Video)
}

struct Hosted {
    place: Place,
    trim: Trim,
    /// A window's trim plays in a player of its own; the main stage's trim
    /// uses the app's.
    player: Option<Player>,
    picture: Option<ImageHandle>,
}

#[derive(Default)]
pub struct Trims {
    /// Makes the player of the window of trim `id`.
    maker: Option<Box<dyn Fn(u64) -> Player>>,
    list: Vec<Hosted>,
    next: u64,
    work: Vec<Work>,
    transport: Vec<PlaybackRequest>,
    released: Vec<ImageHandle>,
    closed: bool,
    /// The main window's trim is new: its track takes the focus.
    focus_main: bool,
}

impl Trims {
    pub fn with_player(maker: Box<dyn Fn(u64) -> Player>) -> Trims {
        Trims {
            maker: Some(maker),
            ..Trims::default()
        }
    }

    /// Whether the trim of `window` (the main one when none) holds a player
    /// of its own.
    pub fn has_player(&self, window: Option<WindowId>) -> bool {
        let place = window.map_or(Place::Main, Place::Window);
        self.list
            .iter()
            .any(|h| h.place == place && h.player.is_some())
    }

    /// The film's picture in `window`.
    pub fn picture(&self, window: WindowId) -> Option<ImageHandle> {
        self.list
            .iter()
            .find(|h| h.place == Place::Window(window))
            .and_then(|h| h.picture)
    }

    /// A window's player waits for a frame.
    pub fn needs_frame(&self) -> bool {
        self.list
            .iter()
            .any(|h| h.player.as_ref().is_some_and(Slot::needs_frame))
    }

    /// The video step of a trim's window: its own player renders there.
    pub fn video(&mut self, window: WindowId, cx: &mut celestina_app::VideoCx<'_>) {
        let Some(h) = self
            .list
            .iter_mut()
            .find(|h| h.place == Place::Window(window))
        else {
            return;
        };
        let Some(player) = h.player.as_mut() else {
            return;
        };
        let failed = player.video_step(|client| {
            celestina_video::Player::attach(client, cx).map_err(|error| error.to_string())
        });
        if let Some((_, message)) = failed {
            eprintln!("fluorita-rust: the trim's player: {message}");
        }
        let buffer = cx.buffer();
        h.picture = player
            .surface_mut()
            .and_then(|(_, surface)| surface.frame(cx, buffer));
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    fn add(&mut self, place: Place, path: &Path) -> u64 {
        self.next += 1;
        let trim = Trim::new(self.next, path.to_path_buf());
        self.work.push(Work::Describe {
            id: self.next,
            path: path.to_path_buf(),
            cancel: trim.cancellation().clone(),
        });
        self.work.push(Work::Stills {
            id: self.next,
            path: path.to_path_buf(),
            cancel: trim.cancellation().clone(),
        });
        self.list.push(Hosted {
            place,
            trim,
            player: None,
            picture: None,
        });
        self.next
    }

    pub fn take_work(&mut self) -> Vec<Work> {
        std::mem::take(&mut self.work)
    }

    /// The requests the trims made of the player since the last call.
    pub fn take_transport(&mut self) -> Vec<PlaybackRequest> {
        std::mem::take(&mut self.transport)
    }

    pub fn take_released(&mut self) -> Vec<ImageHandle> {
        std::mem::take(&mut self.released)
    }

    pub fn take_closed(&mut self) -> bool {
        std::mem::take(&mut self.closed)
    }

    pub fn take_focus_main(&mut self) -> bool {
        std::mem::take(&mut self.focus_main)
    }

    /// A trim in a window of its own for `path`; the open one is raised.
    /// `true` when it is new, and the player must open the film.
    pub fn in_window(&mut self, path: &Path, desk: &mut dyn Desk) -> Option<bool> {
        if let Some(open) = self.list.iter().find(|h| h.trim.path() == path) {
            if let Place::Window(id) = open.place {
                desk.raise(id);
            }
            return Some(false);
        }
        if !trimmable(path) {
            return None;
        }
        let window = desk.open(spec_for(path));
        let id = self.add(Place::Window(window), path);
        if let (Some(maker), Some(h)) = (self.maker.as_ref(), self.list.last_mut()) {
            let mut player = maker(id);
            if let Some(message) = player.open(Purpose::Stage, path, MediaKind::Video) {
                desk.notice(message, true);
            }
            h.player = Some(player);
        }
        desk.focus(track_key());
        Some(true)
    }

    /// A trim over the main window's stage; `true` when it is new.
    pub fn in_main(&mut self, path: &Path) -> Option<bool> {
        if self.list.iter().any(|h| h.trim.path() == path) {
            return Some(false);
        }
        if self.main().is_some() || !trimmable(path) {
            return None;
        }
        self.add(Place::Main, path);
        self.focus_main = true;
        Some(true)
    }

    pub fn main(&self) -> Option<&Trim> {
        self.get(None)
    }

    pub fn get(&self, window: Option<WindowId>) -> Option<&Trim> {
        let place = window.map_or(Place::Main, Place::Window);
        self.list.iter().find(|h| h.place == place).map(|h| &h.trim)
    }

    fn at(&mut self, window: Option<WindowId>) -> Option<&mut Hosted> {
        let place = window.map_or(Place::Main, Place::Window);
        self.list.iter_mut().find(|h| h.place == place)
    }

    fn by_id(&mut self, id: u64) -> Option<&mut Hosted> {
        self.list.iter_mut().find(|h| h.trim.id() == id)
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Trim> {
        self.list.iter_mut().map(|h| &mut h.trim)
    }

    /// Whether a save runs, for the frames' sake.
    pub fn busy(&self) -> bool {
        self.list.iter().any(|h| h.trim.is_saving())
    }

    /// What a worker found.
    pub fn post(&mut self, post: TrimPost, desk: &mut dyn Desk) {
        match post {
            TrimPost::Described { id, facts } => {
                if let Some(h) = self.by_id(id) {
                    h.trim.described(facts);
                }
            }
            TrimPost::Stills { id, result } => {
                if let Some(h) = self.by_id(id) {
                    h.trim
                        .stills_ready(result.map_err(|error| error.to_string()));
                }
            }
            TrimPost::Progress { id, share } => {
                if let Some(h) = self.by_id(id) {
                    h.trim.progress(share);
                }
            }
            TrimPost::Player { id, event } => {
                if let Some(h) = self.by_id(id) {
                    let accepted = h.player.as_mut().and_then(|p| p.on_event(event));
                    match accepted {
                        Some(Accepted::Snapshot(snapshot)) => {
                            if let Some(length) = snapshot.duration {
                                h.trim.set_length(length);
                            }
                            let asks = snapshot
                                .position
                                .map_or_else(Vec::new, |at| h.trim.position(at));
                            if snapshot.state == fluorita_core::PlaybackState::Ended {
                                h.trim.stopped();
                            }
                            self.apply(id, asks, desk);
                        }
                        Some(Accepted::Failed(message)) => desk.notice(message, true),
                        _ => {}
                    }
                }
            }
            TrimPost::Saved { id, outcome } => {
                let asks = self.by_id(id).map(|h| h.trim.finished(outcome));
                if let Some(asks) = asks {
                    self.apply(id, asks, desk);
                }
            }
        }
    }

    /// The player's position and length for the trim of `path`.
    pub fn playback(
        &mut self,
        path: &Path,
        length: Option<std::time::Duration>,
        at: Option<std::time::Duration>,
        ended: bool,
    ) {
        let Some(h) = self
            .list
            .iter_mut()
            .find(|h| h.place == Place::Main && h.trim.path() == path)
        else {
            return;
        };
        if let Some(length) = length {
            h.trim.set_length(length);
        }
        let asks = at.map_or_else(Vec::new, |at| h.trim.position(at));
        if ended {
            h.trim.stopped();
        }
        for ask in asks {
            if let Ask::Transport(request) = ask {
                self.transport.push(request);
            }
        }
    }

    pub fn apply(&mut self, id: u64, asks: Vec<Ask>, desk: &mut dyn Desk) {
        for ask in asks {
            match ask {
                Ask::Notice(text, error) => desk.notice(text, error),
                Ask::Transport(request) => match self.by_id(id).and_then(|h| h.player.as_ref()) {
                    Some(player) => player.send(request),
                    None => self.transport.push(request),
                },
                Ask::FocusRoom => desk.focus(track_key()),
                Ask::Close => self.close(id, desk),
                Ask::Save(choice) => {
                    let job = self.by_id(id).and_then(|h| {
                        h.trim
                            .job()
                            .map(|(path, span)| (path, span, h.trim.cancellation().clone()))
                    });
                    match job {
                        Some((path, span, cancel)) => self.work.push(Work::Save {
                            id,
                            path,
                            span,
                            choice,
                            cancel,
                        }),
                        None => {
                            if let Some(h) = self.by_id(id) {
                                h.trim.finished(Err(String::new()));
                            }
                            desk.notice(editor_words::NOTHING_TO_SAVE.to_owned(), true);
                        }
                    }
                }
            }
        }
    }

    pub fn close(&mut self, id: u64, desk: &mut dyn Desk) {
        if let Some(at) = self.list.iter().position(|h| h.trim.id() == id) {
            let old = self.list.remove(at);
            old.trim.cancellation().cancel();
            if let Place::Window(window) = old.place {
                desk.close(window);
            }
            self.released.extend(old.trim.into_handles());
            self.closed = true;
        }
    }

    /// The compositor closed the window: its trim goes with it.
    pub fn window_closed(&mut self, window: WindowId) {
        if let Some(at) = self
            .list
            .iter()
            .position(|h| h.place == Place::Window(window))
        {
            let old = self.list.remove(at);
            old.trim.cancellation().cancel();
            self.released.extend(old.trim.into_handles());
            self.closed = true;
        }
    }

    /// The window asked to close: `true` when it may.
    pub fn close_requested(&mut self, window: WindowId, desk: &mut dyn Desk) -> bool {
        let Some(h) = self.at(Some(window)) else {
            return true;
        };
        let id = h.trim.id();
        let asks = h.trim.close_requested();
        if asks.contains(&Ask::Close) {
            return true;
        }
        self.apply(id, asks, desk);
        false
    }

    pub fn event(&mut self, window: Option<WindowId>, ev: UiEvent, desk: &mut dyn Desk) {
        let Some(h) = self.at(window) else {
            return;
        };
        let id = h.trim.id();
        let trim = &mut h.trim;
        let asks = match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                if let Some(pick) = pick_of(key) {
                    trim.pick(pick)
                } else if let Some(control) = tools::hit(key) {
                    trim.press(control)
                } else if Target::of(key).is_some() {
                    trim.pick(super::Pick::Play)
                } else {
                    Vec::new()
                }
            }
            UiEvent::Escape => trim.escape(),
            UiEvent::Key(key, lk, mods) => {
                Handle::of(key).map_or_else(Vec::new, |handle| trim.key(handle, lk, mods))
            }
            UiEvent::Pointer(key, pointer) => {
                Target::of(key).map_or_else(Vec::new, |target| trim.pointer(target, &pointer))
            }
            _ => Vec::new(),
        };
        self.apply(id, asks, desk);
    }

    pub fn dismissed(&mut self, window: Option<WindowId>, desk: &mut dyn Desk) {
        if let Some(h) = self.at(window) {
            let id = h.trim.id();
            let asks = h.trim.dismissed();
            self.apply(id, asks, desk);
        }
    }

    /// A shortcut of the trim's window; `false` when it holds none.
    pub fn shortcut(
        &mut self,
        window: Option<WindowId>,
        control: tools::Control,
        desk: &mut dyn Desk,
    ) -> bool {
        let Some(h) = self.at(window) else {
            return false;
        };
        let id = h.trim.id();
        let asks = h.trim.press(control);
        self.apply(id, asks, desk);
        true
    }
}

/// Starts `work` on a thread; one that will not start answers as a failure.
pub fn start(work: Work, post: Delivery<crate::app::EditPost>) {
    use crate::app::EditPost;
    let send = move |trim: TrimPost| {
        let _ = post(EditPost::Other(trim));
    };
    let name = match &work {
        Work::Describe { .. } => "fluorita-trim-probe",
        Work::Stills { .. } => "fluorita-trim-stills",
        Work::Save { .. } => "fluorita-trim",
    };
    let spawned = thread::Builder::new().name(name.to_owned()).spawn(move || {
        match work {
            Work::Describe { id, path, cancel } => {
                match probe_source(&Tool::probe(), &path, &cancel) {
                    Ok(facts) => send(TrimPost::Described { id, facts }),
                    Err(error) => {
                        eprintln!("fluorita-rust: the film could not be described: {error}");
                    }
                }
            }
            Work::Stills { id, path, cancel } => {
                let result = frame::stills(&path, STILLS, STILL_HEIGHT, &cancel);
                send(TrimPost::Stills { id, result });
            }
            Work::Save {
                id,
                path,
                span,
                choice,
                cancel,
            } => {
                let tool = Tool::system();
                let on_progress = |share: f64| send(TrimPost::Progress { id, share });
                let outcome = choose_encoder(&tool)
                    .map_err(Failure::from)
                    .and_then(|encoder| {
                        let job = TrimJob {
                            source: path,
                            span,
                            encoder,
                            choice,
                        };
                        let seams = Seams {
                            bin: &DesktopTrash,
                            adopt: &crate::adopt::request,
                        };
                        run(&job, &tool, &seams, &cancel, &on_progress)
                    });
                let outcome = match outcome {
                    Ok(landed) => Ok((landed.written.clone(), words::saved(&landed))),
                    Err(failure) => {
                        eprintln!(
                            "fluorita-rust: the trim did not land: {}",
                            words::detail(&failure)
                        );
                        Err(words::failure(&failure))
                    }
                };
                send(TrimPost::Saved { id, outcome });
            }
        };
    });
    if let Err(error) = spawned {
        eprintln!("fluorita-rust: the trim's worker did not start: {error}");
    }
}
