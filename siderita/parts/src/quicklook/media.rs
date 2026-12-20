//! The quick look of pictures, tracks and films: the stage with its
//! transport, and the one player slot the sheet keeps across steps.

use std::{
    io, mem,
    path::{Path, PathBuf},
    sync::{
        mpsc::{self, Sender},
        Arc,
    },
    thread::JoinHandle,
    time::Duration,
};

use celestina_app::{
    controls::ImageHandle,
    pictures::{decode_file, Decoded, Loader},
    worker::{Delivery, Posts},
    Key, MenuItem, MenuItemKind, UiEvent, View, ViewCx,
};
use celestina_core::CancellationToken;
use celestina_media::{
    media_stage::{stage_pointer, still_stage, ZoomState},
    transport::{
        seek_hover, transport, transport_event, TransportEvent, TransportLabels, TransportModel,
    },
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{icon, spacing};
use celestina_ui::view;
use fluorita_core::{MediaKind, PlaybackRequest, PlaybackState, Stream, StreamKind};
use fluorita_engine::{
    run_session, Client, MediaEngine, ProbeBudget, ProbeReport, SessionCommand, SessionHost,
    SessionPlan, SessionSnapshot,
};
use taffy::{AlignItems, JustifyContent};

use crate::{
    copy,
    message::Message,
    thumbnails::{media_kind, Pictures, Thumbs},
};

/// A picture is decoded to fit this, however large the file (token
/// candidate). No side past 2048 px: `ImageCx::upload` refuses larger, and
/// the sheet would stay empty.
pub const DECODE_PX: (u32, u32) = (2048, 2048);
/// A track's cover: the largest square, and the share of the body's height
/// it may take (token candidates).
/// How long a film's size may take to probe before it plays.
const PROBE_DEADLINE: Duration = Duration::from_secs(2);
const COVER_MAX: f32 = 220.0;
const COVER_SHARE: f32 = 0.5;
/// The glyph of a track with no cover, as a share of the cover's side.
const GLYPH_SHARE: f32 = 0.45;

/// A track's or film's cover is read from the thumbnail cache at this size.
pub const COVER_PX: (u32, u32) = (256, 256);

/// The sheet's own pictures: a still decoded to fit the stage, a cover read
/// from the cache. One at a time, keyed by the sheet's generation.
pub fn pictures() -> Pictures {
    Pictures::with_loader(Loader::with_decode(1, |path, target| {
        if media_kind(path) == Some(MediaKind::Image) {
            let decoded = celestina_image::decode_fitted_file(path, target).ok()?;
            return Some(Decoded {
                size: (decoded.width, decoded.height),
                rgba: decoded.rgba,
            });
        }
        decode_file(&Thumbs::user()?.cached(path)?, target)
    }))
}

/// The slot of a window with an engine behind it.
pub type PlayerSlot = Slot<Client, celestina_video::Player>;

/// The slot of a real run: sessions on `MpvEngine`, their words posted to the
/// loop as [`Message::Player`].
pub fn live_slot(posts: Posts<Message>) -> PlayerSlot {
    Slot::with_engine(Arc::new(fluorita_engine::MpvEngine::new()), move || {
        let post = posts.delivery()?;
        let delivery: Delivery<PlayerEvent<Client>> =
            Box::new(move |event| post(Message::Player(event)));
        Some(delivery)
    })
}

/// What a film's picture is rendered at: the stage's size at `scale` once a
/// view has laid it out, else the film's own size, else the window's buffer
/// (never a 1x1 first frame).
pub fn frame_target(
    body: (f32, f32),
    scale: f32,
    video: Option<(u32, u32)>,
    buffer: (u32, u32),
) -> (u32, u32) {
    if body.0 >= 1.0 && body.1 >= 1.0 {
        return (
            (body.0 * scale).round().max(1.0) as u32,
            (body.1 * scale).round().max(1.0) as u32,
        );
    }
    video.unwrap_or(buffer)
}

/// Attaches the film's client to a render context of the window.
pub fn attach(
    client: Client,
    cx: &celestina_app::VideoCx<'_>,
) -> Result<celestina_video::Player, String> {
    celestina_video::Player::attach(client, cx).map_err(|error| error.to_string())
}

pub fn stage_key() -> Key {
    Key::named("sid-ql-stage")
}

pub fn transport_key() -> Key {
    Key::named("sid-ql-transport")
}

/// What the engine confirmed about the session of the entry shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Playback {
    pub state: PlaybackState,
    pub position: Duration,
    pub duration: Duration,
    pub volume: f64,
    pub streams: Vec<Stream>,
    pub audio: Option<i64>,
    pub subtitle: Option<i64>,
}

/// What the transport asks of the sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    Request(PlaybackRequest),
    /// The streams button: the sheet opens the menu of [`Media::streams_menu`].
    Streams,
}

/// The pictures the sheet draws, as the app holds them.
#[derive(Clone, Copy, Debug, Default)]
pub struct Shown {
    /// The picture, or a track's or film's cover.
    pub picture: Option<ImageHandle>,
    /// A film's moving picture.
    pub video: Option<ImageHandle>,
}

/// An image, a track or a film in the sheet.
#[derive(Debug)]
pub struct Media {
    kind: MediaKind,
    pub zoom: ZoomState,
    playback: Option<Playback>,
    failure: Option<String>,
    pending_seek: Option<Duration>,
    /// The level a mute restores.
    unmuted: f64,
    hover: Option<f32>,
    /// What each row of the open streams menu picks.
    picks: Vec<Option<(StreamKind, Option<i64>)>>,
}

impl Media {
    /// A still shows no transport; a track or a film waits for its session.
    pub fn new(kind: MediaKind) -> Media {
        let timed = kind != MediaKind::Image;
        Media {
            kind,
            zoom: ZoomState::default(),
            playback: timed.then(|| Playback {
                state: PlaybackState::Opening,
                position: Duration::ZERO,
                duration: Duration::ZERO,
                volume: 1.0,
                streams: Vec::new(),
                audio: None,
                subtitle: None,
            }),
            failure: None,
            pending_seek: None,
            unmuted: 1.0,
            hover: None,
            picks: Vec::new(),
        }
    }

    pub fn kind(&self) -> MediaKind {
        self.kind
    }

    /// Whether this entry plays (a track or a film).
    pub fn timed(&self) -> bool {
        self.kind != MediaKind::Image
    }

    pub fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    /// The session could not start, or its picture could not be prepared.
    pub fn failed(&mut self, message: String) {
        self.failure = Some(message);
    }

    /// One confirmed report of the session.
    pub fn apply(&mut self, snapshot: &SessionSnapshot) {
        let Some(playback) = self.playback.as_mut() else {
            return;
        };
        playback.state = snapshot.state;
        if let Some(position) = snapshot.position {
            playback.position = position;
        }
        if let Some(duration) = snapshot.duration {
            playback.duration = duration;
        }
        if let Some(volume) = snapshot.volume {
            playback.volume = volume;
        }
        playback.streams.clone_from(&snapshot.streams);
        playback.audio = snapshot.audio;
        playback.subtitle = snapshot.subtitle;
        if !snapshot.pending {
            self.pending_seek = None;
        }
        if snapshot.state == PlaybackState::Failed {
            self.failure = Some(snapshot.error.clone().unwrap_or_default());
        }
    }

    /// What the transport shows; none for a still and after an error.
    pub fn transport(&self) -> Option<TransportModel> {
        let playback = self.playback.as_ref()?;
        if self.failure.is_some() || playback.state == PlaybackState::Failed {
            return None;
        }
        Some(TransportModel {
            position: playback.position,
            duration: playback.duration,
            buffered: None,
            pending_seek: self.pending_seek,
            playing: playback.state == PlaybackState::Playing,
            volume: playback.volume as f32,
            muted: playback.volume <= 0.0,
            frame_button: false,
            streams_open: false,
            hover: self.hover,
        })
    }

    /// What a transport control asks, when `ev` is one.
    pub fn transport_ask(&mut self, ev: &UiEvent, width: f32) -> Option<Ask> {
        if let Some(hover) = seek_hover(transport_key(), ev) {
            self.hover = hover;
            return None;
        }
        let model = self.transport()?;
        let playback = self.playback.as_ref()?;
        let request = match transport_event(transport_key(), ev, &model, width)? {
            TransportEvent::PlayPause if playback.state == PlaybackState::Playing => {
                PlaybackRequest::Pause
            }
            TransportEvent::PlayPause => PlaybackRequest::Play,
            TransportEvent::Seek(at) => {
                self.pending_seek = Some(at);
                PlaybackRequest::Seek(at)
            }
            TransportEvent::Volume(level) => PlaybackRequest::SetVolume(f64::from(level)),
            TransportEvent::Mute if playback.volume > 0.0 => {
                self.unmuted = playback.volume;
                PlaybackRequest::SetVolume(0.0)
            }
            TransportEvent::Mute => PlaybackRequest::SetVolume(self.unmuted.max(0.05)),
            TransportEvent::Streams => return Some(Ask::Streams),
            TransportEvent::Frame => return None,
        };
        Some(Ask::Request(request))
    }

    /// The menu of the audio tracks (when there are two or more) and the
    /// subtitles the file holds; empty when there is nothing to choose.
    pub fn streams_menu(&mut self) -> Vec<MenuItem> {
        self.picks.clear();
        let Some(playback) = self.playback.as_ref() else {
            return Vec::new();
        };
        let of = |kind: StreamKind| playback.streams.iter().filter(move |s| s.kind == kind);
        let mut items = Vec::new();
        let mut section = |title: &str, rows: Vec<(String, bool, (StreamKind, Option<i64>))>| {
            items.push(MenuItem {
                label: title.to_owned(),
                kind: MenuItemKind::Action,
                enabled: false,
                ..MenuItem::default()
            });
            self.picks.push(None);
            for (label, current, pick) in rows {
                items.push(MenuItem {
                    label,
                    kind: MenuItemKind::Choice { current },
                    enabled: true,
                    ..MenuItem::default()
                });
                self.picks.push(Some(pick));
            }
        };
        if of(StreamKind::Audio).count() > 1 {
            let rows = of(StreamKind::Audio)
                .enumerate()
                .map(|(i, s)| {
                    (
                        stream_label(s, i),
                        playback.audio == Some(s.id),
                        (StreamKind::Audio, Some(s.id)),
                    )
                })
                .collect();
            section(copy::QL_STREAMS_AUDIO, rows);
        }
        if of(StreamKind::Subtitle).count() > 0 {
            let mut rows = vec![(
                copy::QL_NO_SUBTITLES.to_owned(),
                playback.subtitle.is_none(),
                (StreamKind::Subtitle, None),
            )];
            rows.extend(of(StreamKind::Subtitle).enumerate().map(|(i, s)| {
                (
                    stream_label(s, i),
                    playback.subtitle == Some(s.id),
                    (StreamKind::Subtitle, Some(s.id)),
                )
            }));
            section(copy::QL_STREAMS_SUBTITLES, rows);
        }
        items
    }

    /// The request the row `index` of the streams menu stands for.
    pub fn stream_pick(&self, index: usize) -> Option<PlaybackRequest> {
        let (kind, id) = (*self.picks.get(index)?)?;
        Some(PlaybackRequest::SelectStream { kind, id })
    }

    /// The pointer over a still's stage: zoom and pan. True when they
    /// changed.
    pub fn pointer(&mut self, ev: &UiEvent, view: (f32, f32), picture: (f32, f32)) -> bool {
        stage_pointer(stage_key(), ev, &mut self.zoom, view, picture)
    }

    /// The stage `size` px, with the transport over it for a track or a
    /// film.
    pub fn view(&self, size: (f32, f32), shown: &Shown, cx: &ViewCx<'_>) -> View {
        let w = size.0;
        let transport_view = self.transport().map(|model| {
            celestina_media::media_chrome::chrome_bottom(
                Key::named("sid-ql-bottom"),
                size,
                celestina_media::transport::HEIGHT,
                transport(transport_key(), &model, w, &labels()),
            )
        });
        let picture = match self.kind {
            MediaKind::Image => shown.picture,
            MediaKind::Video => shown.video,
            MediaKind::Audio => None,
        };
        let chrome: Vec<View> = transport_view.into_iter().collect();
        let opacity = if chrome.is_empty() { 0.0 } else { 1.0 };
        // One file per sheet: its pictures replace each other in place.
        let mut stage = still_stage(
            stage_key(),
            0,
            size,
            picture,
            None,
            &self.zoom,
            chrome,
            opacity,
        );
        if let Some(status) = self.status(size, shown, cx) {
            stage = stage.child(status);
        }
        stage
    }

    /// What shows in the middle: a track's cover or glyph with its state,
    /// a still's or a film's error.
    fn status(&self, size: (f32, f32), shown: &Shown, cx: &ViewCx<'_>) -> Option<View> {
        let (w, h) = size;
        let text = |key: &'static str, words: &str, role: Role| {
            view::text(
                Key::named(key),
                words,
                TextStyle {
                    size: cx.theme.type_scale.body,
                    weight: Weight::Regular,
                    tabular: false,
                    role,
                },
            )
        };
        let mut block = view::col(Key::named("sid-ql-status"))
            .size(w, h)
            .absolute(0.0, 0.0)
            .gap(spacing::MD);
        block.style.align_items = AlignItems::CENTER;
        block.style.justify_content = JustifyContent::CENTER;
        if self.kind == MediaKind::Audio {
            let side = w.min(h * COVER_SHARE).clamp(0.0, COVER_MAX);
            block = block.child(match shown.picture {
                Some(cover) => view::picture(
                    Key::named("sid-ql-cover"),
                    cover.id,
                    cover.size,
                    cx.theme.radius_lg,
                )
                .size(side, side),
                None => view::icon(
                    Key::named("sid-ql-cover-none"),
                    "file-music",
                    side * GLYPH_SHARE,
                )
                .tint(Role::TextLo),
            });
        }
        if let Some(error) = self.failure.as_deref() {
            block = block
                .child(
                    view::icon(Key::named("sid-ql-error-glyph"), "circle-alert", icon::MD)
                        .tint(Role::Danger),
                )
                .child(text("sid-ql-error", error, Role::Danger));
            return Some(block);
        }
        match self.playback.as_ref().map(|playback| playback.state) {
            Some(PlaybackState::Opening) if self.kind == MediaKind::Audio => {
                Some(block.child(text("sid-ql-state", copy::QL_OPENING, Role::TextLo)))
            }
            Some(PlaybackState::Ended) if self.kind == MediaKind::Audio => {
                Some(block.child(text("sid-ql-state", copy::QL_ENDED, Role::TextLo)))
            }
            _ => (self.kind == MediaKind::Audio).then_some(block),
        }
    }
}

/// A stream's name: title and language, either alone, or its place.
fn stream_label(stream: &Stream, position: usize) -> String {
    if stream.is_anonymous() {
        copy::ql_stream_position(position)
    } else if stream.title.is_empty() {
        stream.language.clone()
    } else if stream.language.is_empty() {
        stream.title.clone()
    } else {
        format!("{} · {}", stream.title, stream.language)
    }
}

fn labels() -> TransportLabels<'static> {
    TransportLabels {
        play: copy::QL_PLAY,
        pause: copy::QL_PAUSE,
        mute: copy::QL_MUTE,
        unmute: copy::QL_UNMUTE,
        frame: "",
        streams: copy::QL_STREAMS,
    }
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
    /// The film's own size in px, probed before it plays.
    Size {
        generation: u64,
        size: (u32, u32),
    },
}

/// The words of a real session.
pub type LiveEvent = PlayerEvent<Client>;

/// What the slot accepted from the session it holds now.
#[derive(Debug, PartialEq)]
pub enum Accepted {
    /// A client waits to be attached on the next video step.
    Client,
    Snapshot(SessionSnapshot),
    Failed(String),
    /// The film's own size in px.
    Size((u32, u32)),
}

/// A session's inbox and, when it runs on a thread of ours, the thread.
pub struct Session {
    commands: Sender<SessionCommand>,
    thread: Option<JoinHandle<()>>,
}

impl Session {
    pub fn new(commands: Sender<SessionCommand>, thread: Option<JoinHandle<()>>) -> Session {
        Session { commands, thread }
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
    generation: u64,
    path: PathBuf,
    session: Session,
    client: Option<C>,
    surface: Option<S>,
}

/// What one session is opened for.
type Spawn = Box<dyn Fn(u64, &Path, MediaKind) -> io::Result<Session>>;

/// The one player of the sheet. Opening anything closes what it held; a
/// held picture is dropped at once and its session is told to stop on the
/// next video step, after the window freed the picture's render context.
pub struct Slot<C, S> {
    spawn: Spawn,
    generation: u64,
    live: Option<Live<C, S>>,
    /// Sessions whose picture was dropped: stopped on the next video step.
    stopping: Vec<Session>,
    /// What opens once those have stopped.
    queued: Option<(u64, PathBuf, MediaKind)>,
    /// Stopped sessions, joined once their thread ended.
    stopped: Vec<Session>,
}

impl<C, S> std::fmt::Debug for Slot<C, S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Slot")
            .field("generation", &self.generation)
            .field("open", &self.path())
            .finish()
    }
}

impl<C, S> Slot<C, S> {
    pub fn new(spawn: impl Fn(u64, &Path, MediaKind) -> io::Result<Session> + 'static) -> Self {
        Slot {
            spawn: Box::new(spawn),
            generation: 0,
            live: None,
            stopping: Vec::new(),
            queued: None,
            stopped: Vec::new(),
        }
    }

    /// A slot that never opens: no engine behind it (tests).
    pub fn unavailable() -> Self {
        Slot::new(|_, _, _| Err(io::Error::other("no player in this window")))
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The file the slot plays, or is about to.
    pub fn path(&self) -> Option<&Path> {
        match (&self.queued, &self.live) {
            (Some((_, path, _)), _) => Some(path),
            (None, Some(live)) => Some(&live.path),
            _ => None,
        }
    }

    /// Opens `path`, closing what the slot held. The message when no
    /// session could start.
    pub fn open(&mut self, path: &Path, kind: MediaKind) -> Option<String> {
        self.retire();
        self.generation += 1;
        let plan = (self.generation, path.to_path_buf(), kind);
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

    /// The window's video step: stops what waited, opens what was queued,
    /// attaches a waiting client with `attach` and lets its session start.
    /// The message of whatever failed.
    pub fn video_step(&mut self, attach: impl FnOnce(C) -> Result<S, String>) -> Option<String> {
        for session in mem::take(&mut self.stopping) {
            session.send(SessionCommand::Stop);
            self.stopped.push(session);
        }
        self.reap();
        let mut failure = None;
        if let Some(plan) = self.queued.take() {
            failure = self.start(plan);
        }
        if let Some(live) = self.live.as_mut() {
            if let Some(client) = live.client.take() {
                match attach(client) {
                    Ok(surface) => {
                        live.surface = Some(surface);
                        live.session.send(SessionCommand::Start);
                    }
                    Err(_) => failure = Some(copy::QL_SURFACE.to_owned()),
                }
            }
        }
        failure
    }

    /// What the session thread posted; `None` for an old session's word.
    pub fn on_event(&mut self, event: PlayerEvent<C>) -> Option<Accepted> {
        let live = self.live.as_mut()?;
        match event {
            PlayerEvent::Client { generation, client } if generation == live.generation => {
                if live.surface.is_some() {
                    return None;
                }
                live.client = Some(client);
                Some(Accepted::Client)
            }
            PlayerEvent::Snapshot {
                generation,
                snapshot,
            } if generation == live.generation => Some(Accepted::Snapshot(snapshot)),
            PlayerEvent::Failed {
                generation,
                message,
            } if generation == live.generation => Some(Accepted::Failed(message)),
            PlayerEvent::Size { generation, size } if generation == live.generation => {
                Some(Accepted::Size(size))
            }
            _ => None,
        }
    }

    pub fn send(&self, request: PlaybackRequest) {
        if let Some(live) = &self.live {
            live.session.send(SessionCommand::Transport(request));
        }
    }

    pub fn surface_mut(&mut self) -> Option<&mut S> {
        self.live.as_mut()?.surface.as_mut()
    }

    fn start(&mut self, (generation, path, kind): (u64, PathBuf, MediaKind)) -> Option<String> {
        match (self.spawn)(generation, &path, kind) {
            Ok(session) => {
                self.live = Some(Live {
                    generation,
                    path,
                    session,
                    client: None,
                    surface: None,
                });
                None
            }
            Err(error) => {
                eprintln!("siderita: could not start the playback session: {error}");
                Some(copy::QL_NOT_STARTED.to_owned())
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
        let sessions: Vec<Session> = self
            .stopping
            .drain(..)
            .chain(self.stopped.drain(..))
            .collect();
        for session in sessions {
            session.send(SessionCommand::Stop);
            session.join();
        }
    }
}

impl<S> Slot<Client, S> {
    /// The slot of the window: each session runs `engine` on a thread of
    /// its own and posts through a delivery from `deliveries`.
    pub fn with_engine(
        engine: Arc<dyn MediaEngine>,
        deliveries: impl Fn() -> Option<Delivery<PlayerEvent<Client>>> + 'static,
    ) -> Slot<Client, S> {
        Slot::new(move |generation, path: &Path, kind| {
            let deliver = deliveries().ok_or_else(|| io::Error::other("no loop to post to"))?;
            let (commands, inbox) = mpsc::channel();
            let engine = Arc::clone(&engine);
            let path = path.to_path_buf();
            let thread = std::thread::Builder::new()
                .name("siderita-player".to_owned())
                .spawn(move || {
                    if kind == MediaKind::Video {
                        let budget = ProbeBudget {
                            deadline: PROBE_DEADLINE,
                        };
                        let probed = engine.probe(&path, budget, &CancellationToken::new());
                        if let Ok(ProbeReport {
                            width: Some(w),
                            height: Some(h),
                            ..
                        }) = probed
                        {
                            deliver(PlayerEvent::Size {
                                generation,
                                size: (w, h),
                            });
                        }
                    }
                    let host = Host {
                        generation,
                        deliver,
                    };
                    let shape = |request| request;
                    run_session(
                        engine.as_ref(),
                        &SessionPlan {
                            path: &path,
                            kind,
                            shape: &shape,
                        },
                        &inbox,
                        &host,
                    );
                })?;
            Ok(Session::new(commands, Some(thread)))
        })
    }
}

/// The session thread's side: everything goes to the loop, stamped.
struct Host {
    generation: u64,
    deliver: Delivery<PlayerEvent<Client>>,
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
}

#[cfg(test)]
mod tests;
