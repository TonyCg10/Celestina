//! The window's one player slot (session thread, client attach, picture-first
//! close order), MPRIS for the stage's session, and the frame saver.

use std::{
    io, mem,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender},
        Arc, Mutex,
    },
    thread::JoinHandle,
    time::Duration,
};

use celestina_app::worker::Delivery;
use celestina_core::CancellationToken;
use fluorita_core::{MediaKind, PlaybackRequest, PlaybackState, Speed};
use fluorita_engine::{
    backend::FrameStats, run_session, Client, MediaEngine, SessionCommand, SessionHost,
    SessionPlan, SessionRequest, SessionSnapshot,
};

use crate::{copy, glance, mpris};

/// The MPRIS name of the Rust build until the switch: the Qt build keeps
/// `org.mpris.MediaPlayer2.fluorita`.
pub const MPRIS_NAME: &str = "org.mpris.MediaPlayer2.fluorita_rust";

/// Who holds the slot: the stage, or a cell's glance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    Stage,
    Glance,
}

/// What a session thread posts to the loop, stamped with its slot
/// generation.
pub enum PlayerEvent<C> {
    Client {
        generation: u64,
        client: C,
    },
    Snapshot {
        generation: u64,
        snapshot: SessionSnapshot,
    },
    Failed {
        generation: u64,
        message: String,
    },
    /// A frame pacing reading, while the overlay records.
    Pacing {
        generation: u64,
        stats: FrameStats,
    },
}

/// What the slot accepted from the session it holds now.
#[derive(Debug, PartialEq)]
pub enum Accepted {
    /// A client waits to be attached on the next video step.
    Client,
    Snapshot(SessionSnapshot),
    Failed(String),
    Pacing(FrameStats),
}

/// One session to open.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub generation: u64,
    pub purpose: Purpose,
    pub path: PathBuf,
    pub kind: MediaKind,
}

/// A session's inbox and, when it runs on a thread of ours, the thread.
pub struct Session {
    commands: Sender<SessionCommand>,
    thread: Option<JoinHandle<()>>,
}

impl Session {
    /// A session whose thread, if any, is not ours to join.
    pub fn detached(commands: Sender<SessionCommand>) -> Session {
        Session {
            commands,
            thread: None,
        }
    }

    fn send(&self, command: SessionCommand) {
        // A session that already left has nothing to be told.
        let _ = self.commands.send(command);
    }

    fn finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    fn join(mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Live<C, S> {
    plan: Plan,
    session: Session,
    client: Option<C>,
    surface: Option<S>,
}

type Spawn = Box<dyn Fn(&Plan) -> io::Result<Session>>;

/// The one player of a window. Opening anything closes what it held first;
/// a held picture is dropped at once and its session told to stop on the
/// next video step, after the window freed the picture's render context.
pub struct Slot<C, S> {
    spawn: Spawn,
    generation: u64,
    live: Option<Live<C, S>>,
    /// Sessions whose picture was dropped: stopped on the next video step.
    stopping: Vec<Session>,
    /// What opens once those have stopped.
    queued: Option<Plan>,
    /// Stopped sessions, joined once their thread ended.
    stopped: Vec<Session>,
}

impl<C, S> Slot<C, S> {
    pub fn new(spawn: impl Fn(&Plan) -> io::Result<Session> + 'static) -> Slot<C, S> {
        Slot {
            spawn: Box::new(spawn),
            generation: 0,
            live: None,
            stopping: Vec::new(),
            queued: None,
            stopped: Vec::new(),
        }
    }

    /// The generation of the newest open or close.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Who holds the slot, or is about to.
    pub fn purpose(&self) -> Option<Purpose> {
        self.queued
            .as_ref()
            .or(self.live.as_ref().map(|live| &live.plan))
            .map(|plan| plan.purpose)
    }

    /// The file the slot plays, or is about to.
    pub fn path(&self) -> Option<&Path> {
        self.queued
            .as_ref()
            .or(self.live.as_ref().map(|live| &live.plan))
            .map(|plan| plan.path.as_path())
    }

    /// Opens `path` for `purpose`, closing what the slot held. The message
    /// when no session could start.
    pub fn open(&mut self, purpose: Purpose, path: &Path, kind: MediaKind) -> Option<String> {
        self.retire();
        self.generation += 1;
        let plan = Plan {
            generation: self.generation,
            purpose,
            path: path.to_path_buf(),
            kind,
        };
        if self.stopping.is_empty() {
            self.start(plan)
        } else {
            self.queued = Some(plan);
            None
        }
    }

    /// Closes whatever the slot holds.
    pub fn close(&mut self) {
        self.retire();
        self.queued = None;
        self.generation += 1;
    }

    /// Closes the slot when `purpose` holds it.
    pub fn close_for(&mut self, purpose: Purpose) {
        if self.purpose() == Some(purpose) {
            self.close();
        }
    }

    /// Something waits for the window's next video step: a stop, an open,
    /// or a client to attach.
    pub fn needs_frame(&self) -> bool {
        !self.stopping.is_empty()
            || self.queued.is_some()
            || self
                .live
                .as_ref()
                .is_some_and(|live| live.client.is_some() && live.surface.is_none())
    }

    /// The window's video step (its graveyard already emptied): stops what
    /// waited, opens what was queued, attaches a waiting client with
    /// `attach` and lets its session start. The holder and the message of
    /// whatever failed.
    pub fn video_step(
        &mut self,
        attach: impl FnOnce(C) -> Result<S, String>,
    ) -> Option<(Purpose, String)> {
        for session in mem::take(&mut self.stopping) {
            session.send(SessionCommand::Stop);
            self.stopped.push(session);
        }
        self.reap();
        let mut failure = None;
        if let Some(plan) = self.queued.take() {
            let purpose = plan.purpose;
            failure = self.start(plan).map(|message| (purpose, message));
        }
        if let Some(live) = self.live.as_mut() {
            if let Some(client) = live.client.take() {
                match attach(client) {
                    Ok(surface) => {
                        live.surface = Some(surface);
                        live.session.send(SessionCommand::Start);
                    }
                    Err(_) => {
                        failure = Some((live.plan.purpose, copy::SURFACE_UNAVAILABLE.to_owned()))
                    }
                }
            }
        }
        failure
    }

    /// What the session thread posted; `None` for an old session's word.
    pub fn on_event(&mut self, event: PlayerEvent<C>) -> Option<Accepted> {
        let live = self.live.as_mut()?;
        let current = live.plan.generation;
        match event {
            PlayerEvent::Client { generation, client } if generation == current => {
                if live.surface.is_some() {
                    return None;
                }
                live.client = Some(client);
                Some(Accepted::Client)
            }
            PlayerEvent::Snapshot {
                generation,
                snapshot,
            } if generation == current => Some(Accepted::Snapshot(snapshot)),
            PlayerEvent::Failed {
                generation,
                message,
            } if generation == current => Some(Accepted::Failed(message)),
            PlayerEvent::Pacing { generation, stats } if generation == current => {
                Some(Accepted::Pacing(stats))
            }
            _ => None,
        }
    }

    /// Asks the session for `request`; the engine's report says what came of
    /// it.
    pub fn send(&self, request: PlaybackRequest) {
        if let Some(live) = &self.live {
            live.session.send(SessionCommand::Transport(request));
        }
    }

    /// The live session's inbox, for MPRIS.
    pub fn commands(&self) -> Option<Sender<SessionCommand>> {
        self.live.as_ref().map(|live| live.session.commands.clone())
    }

    /// The attached picture and who holds it.
    pub fn surface_mut(&mut self) -> Option<(Purpose, &mut S)> {
        let live = self.live.as_mut()?;
        let purpose = live.plan.purpose;
        live.surface.as_mut().map(|surface| (purpose, surface))
    }

    fn start(&mut self, plan: Plan) -> Option<String> {
        match (self.spawn)(&plan) {
            Ok(session) => {
                self.live = Some(Live {
                    plan,
                    session,
                    client: None,
                    surface: None,
                });
                None
            }
            Err(error) => {
                eprintln!("fluorita-rust: could not start the playback session: {error}");
                Some(copy::WORKER_NOT_STARTED.to_owned())
            }
        }
    }

    /// Ends the live session: a picture goes now and its session waits for
    /// the next video step; a session with none stops now.
    fn retire(&mut self) {
        let Some(mut live) = self.live.take() else {
            return;
        };
        live.client = None;
        if live.surface.take().is_some() {
            self.stopping.push(live.session);
        } else {
            live.session.send(SessionCommand::Stop);
            self.stopped.push(live.session);
        }
    }

    fn reap(&mut self) {
        let (done, running): (Vec<_>, Vec<_>) = mem::take(&mut self.stopped)
            .into_iter()
            .partition(Session::finished);
        self.stopped = running;
        for session in done {
            session.join();
        }
    }
}

/// The window is going: every picture first, then every session, joined.
impl<C, S> Drop for Slot<C, S> {
    fn drop(&mut self) {
        self.retire();
        for session in self
            .stopping
            .drain(..)
            .chain(self.stopped.drain(..))
            .collect::<Vec<_>>()
        {
            session.send(SessionCommand::Stop);
            session.join();
        }
    }
}

impl<S> Slot<Client, S> {
    /// The slot of the window: each session runs `engine` on a thread of its
    /// own and posts through a delivery from `deliveries`; frame pacing is
    /// sampled while `pacing` is on.
    pub fn with_engine(
        engine: Arc<dyn MediaEngine>,
        pacing: Arc<AtomicBool>,
        deliveries: impl Fn() -> Option<Delivery<PlayerEvent<Client>>> + 'static,
    ) -> Slot<Client, S> {
        Slot::new(move |plan: &Plan| {
            let deliver = deliveries().ok_or_else(|| io::Error::other("no loop to post to"))?;
            let (commands, inbox) = mpsc::channel();
            let engine = Arc::clone(&engine);
            let pacing = Arc::clone(&pacing);
            let plan = plan.clone();
            let thread = std::thread::Builder::new()
                .name("fluorita-player".to_owned())
                .spawn(move || {
                    let host = Host {
                        generation: plan.generation,
                        deliver,
                        pacing,
                    };
                    let glancing = plan.purpose == Purpose::Glance;
                    let shape = move |request: SessionRequest| {
                        if glancing {
                            glance::shape(request)
                        } else {
                            request
                        }
                    };
                    run_session(
                        engine.as_ref(),
                        &SessionPlan {
                            path: &plan.path,
                            kind: plan.kind,
                            shape: &shape,
                        },
                        &inbox,
                        &host,
                    );
                })?;
            Ok(Session {
                commands,
                thread: Some(thread),
            })
        })
    }
}

/// The session thread's side: everything goes to the loop, stamped.
struct Host {
    generation: u64,
    deliver: Delivery<PlayerEvent<Client>>,
    pacing: Arc<AtomicBool>,
}

impl SessionHost for Host {
    fn render_handle(&self, _address: u64) {}

    fn client(&self, client: Client) {
        (self.deliver)(PlayerEvent::Client {
            generation: self.generation,
            client,
        });
    }

    fn snapshot(&self, snapshot: SessionSnapshot) {
        (self.deliver)(PlayerEvent::Snapshot {
            generation: self.generation,
            snapshot,
        });
    }

    fn failed(&self, message: String) {
        (self.deliver)(PlayerEvent::Failed {
            generation: self.generation,
            message,
        });
    }

    fn wants_frame_stats(&self) -> bool {
        self.pacing.load(Ordering::Relaxed)
    }

    fn frame_stats(&self, stats: FrameStats) {
        (self.deliver)(PlayerEvent::Pacing {
            generation: self.generation,
            stats,
        });
    }
}

/// What the desktop reads while the stage plays: started with the first
/// stage session and kept for the process (a panel that saw the player once
/// keeps it), fed only confirmed snapshots. A glance never reaches it.
#[derive(Default)]
pub struct Announcer {
    mpris: Option<mpris::Mpris>,
    /// Where a bus request goes: the stage's session of the moment.
    remote: Arc<Mutex<Option<Sender<SessionCommand>>>>,
    now: mpris::NowPlaying,
}

impl Announcer {
    /// The stage opened `path` with the session behind `commands`.
    pub fn begin(
        &mut self,
        path: &Path,
        kind: MediaKind,
        commands: Option<Sender<SessionCommand>>,
    ) {
        self.reach(commands);
        if self.mpris.is_none() {
            let remote = Arc::clone(&self.remote);
            self.mpris = mpris::Mpris::start(
                MPRIS_NAME,
                Arc::new(move |request: PlaybackRequest| {
                    if let Ok(remote) = remote.lock() {
                        if let Some(sender) = remote.as_ref() {
                            let _ = sender.send(SessionCommand::Transport(request));
                        }
                    }
                }),
            );
        }
        self.now = mpris::NowPlaying {
            state: PlaybackState::Opening,
            path: Some(path.to_path_buf()),
            title: Some(fluorita_core::displayed_stem(path)),
            position: Duration::ZERO,
            duration: None,
            volume: 1.0,
            rate: Speed::NORMAL.rate(),
            seekable: kind.capabilities().seekable,
        };
        self.publish_now();
    }

    /// The stage's session of the moment (it may start a video step after
    /// [`Announcer::begin`], once a glance's picture let go).
    pub fn reach(&mut self, commands: Option<Sender<SessionCommand>>) {
        if let Ok(mut remote) = self.remote.lock() {
            *remote = commands;
        }
    }

    /// A confirmed report of the stage's session.
    pub fn report(&mut self, snapshot: &SessionSnapshot) {
        self.now.state = snapshot.state;
        self.now.rate = snapshot.speed;
        if let Some(position) = snapshot.position {
            self.now.position = position;
        }
        if snapshot.duration.is_some() {
            self.now.duration = snapshot.duration;
        }
        if let Some(volume) = snapshot.volume {
            self.now.volume = volume;
        }
        self.publish_now();
    }

    /// The stage closed: nothing plays and the bus has no session to reach.
    pub fn end(&mut self) {
        self.reach(None);
        if self.mpris.is_some() {
            self.now = mpris::NowPlaying::default();
            self.publish_now();
        }
    }

    fn publish_now(&self) {
        if let Some(mpris) = &self.mpris {
            mpris.publish(self.now.clone());
        }
    }
}

/// The one frame being kept at a time: cancelled and joined with the
/// window.
#[derive(Default)]
pub struct FrameSaver {
    job: Option<(CancellationToken, JoinHandle<()>)>,
}

impl FrameSaver {
    pub fn busy(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|(_, thread)| !thread.is_finished())
    }

    /// Keeps the frame of the film at `path` at `at` beside it; `done` gets
    /// the sentence a person reads. While one is running another ask does
    /// nothing; the error is the sentence when none can start.
    pub fn save(
        &mut self,
        path: &Path,
        at: Duration,
        done: Delivery<String>,
    ) -> Result<(), String> {
        if self.busy() {
            return Ok(());
        }
        if let Some((_, thread)) = self.job.take() {
            let _ = thread.join();
        }
        if !MediaKind::classify_path(path).is_some_and(|kind| kind.capabilities().has_video) {
            return Err(copy::NO_FRAME.to_owned());
        }
        let cancel = CancellationToken::new();
        let token = cancel.clone();
        let path = path.to_path_buf();
        let thread = std::thread::Builder::new()
            .name("fluorita-frame".to_owned())
            .spawn(move || {
                let request = fluorita_engine::FrameRequest {
                    source: &path,
                    at,
                    marker: copy::FRAME_MARKER,
                    deadline: fluorita_engine::FRAME_DEADLINE,
                };
                let said = match fluorita_engine::extract_frame(&request, &token) {
                    Ok(kept) => copy::frame_kept(&fluorita_core::displayed_name(&kept.written)),
                    Err(error) => error.user_message(),
                };
                done(said);
            })
            .map_err(|_| copy::WORKER_NOT_STARTED.to_owned())?;
        self.job = Some((cancel, thread));
        Ok(())
    }
}

impl Drop for FrameSaver {
    fn drop(&mut self) {
        if let Some((cancel, thread)) = self.job.take() {
            cancel.cancel();
            let _ = thread.join();
        }
    }
}
