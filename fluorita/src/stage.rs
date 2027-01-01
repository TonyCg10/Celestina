//! The viewer and player stage: grow from the cell, poster then bounded decode,
//! slide between items, zoom resharpen, ambient light, idle chrome, filmstrip,
//! transport, decode worker.

use std::{
    cell::Cell,
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Condvar, Mutex},
    thread::JoinHandle,
    time::{Duration, Instant},
};

use celestina_app::{
    controls::{ImageHandle, ThumbState},
    worker::{Delivery, Posts},
    Glide, Key, Rect, UiEvent, View, ViewCx,
};
use celestina_app_kit::media::{IdleClock, Reveal, Shown, Size, Slide, ZoomState};
use celestina_image::{DecodeError, Decoded, MAX_TARGET_DIMENSION, MAX_TARGET_PIXELS};
use celestina_media::{
    media_chrome::{
        arrow_at, chrome_bottom, chrome_top, filmstrip, frames_in, media_arrow, media_button,
        media_capsule, Dir, FILMSTRIP_HEIGHT,
    },
    media_stage::{media_stage, stage_pointer, Layer, Light as LightLayer},
    transport::{
        self, transport, transport_event, TransportEvent, TransportLabels, TransportModel,
        SEEK_STEP, VOLUME_STEP,
    },
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{ambient, type_scale};
use celestina_ui::MotionMs;
use celestina_ui::{view, ListKey, PointerPhase};
use fluorita_core::{Continuation, MediaKind, PlaybackRequest, PlaybackState, Stream};
use fluorita_engine::{Client, SessionSnapshot};
use taffy::{AlignItems, JustifyContent};

use crate::{
    copy,
    gallery::cell_hash,
    image::{ImageDecision, MAX_BYTES},
    library::project::{GalleryRow, MusicRow},
    music::cover_hash,
    player::PlayerEvent,
    thumbnails::{Pictures, Thumbs},
};

/// How long the stage waits for a picture to grow before it opens anyway.
const BEGIN_WITHIN: Duration = Duration::from_millis(250);
/// How long nothing at all shows before the loading word does.
const LOADING_AFTER: Duration = Duration::from_millis(400);
/// A cell this much in view is a place to shrink to; less, the picture fades.
const CELL_VISIBLE: f32 = 0.4;
/// Items whose preview (poster and light) waits for a worker at most.
const PREVIEW_REACH: usize = 1;
/// The chrome's rest before it fades. Token candidate.
pub const IDLE: Duration = Duration::from_millis(2500);
/// The largest zoom a decode follows (screen × 4).
pub const DECODE_FACTOR_MAX: f32 = 4.0;
/// How near the confirmed position must be to a seek's target for it to be done.
const SEEK_SETTLED: Duration = Duration::from_secs(2);
/// The filmstrip shows this many items each side of the current one.
pub const STRIP_REACH: usize = 5;
/// A track's cover: 240 px, at most 40 % of the stage's width.
const COVER: f32 = 240.0;
const COVER_SHARE: f32 = 0.4;
/// The playback error's glyph and the status block's width. Token candidates.
const STATUS_GLYPH: f32 = 40.0;
const STATUS_WIDTH: f32 = 420.0;

/// A track's words.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackLine {
    pub title: String,
    pub artist: String,
    pub album: String,
}

/// One item the stage can show.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub kind: MediaKind,
    pub available: bool,
    pub track: Option<TrackLine>,
}

impl Entry {
    pub fn from_gallery(row: &GalleryRow) -> Entry {
        Entry {
            path: row.path.clone(),
            name: row.name.clone(),
            kind: row.kind,
            available: row.available,
            track: None,
        }
    }

    pub fn from_music(row: &MusicRow) -> Entry {
        Entry {
            path: row.path.clone(),
            name: row.title.clone(),
            kind: MediaKind::Audio,
            available: row.available,
            track: Some(TrackLine {
                title: row.title.clone(),
                artist: row.artist.clone(),
                album: row.album.clone(),
            }),
        }
    }

    /// A file asked for by path (the command line, another launch).
    pub fn from_path(path: PathBuf) -> Option<Entry> {
        let kind = MediaKind::classify_path(&path)?;
        Some(Entry {
            name: fluorita_core::displayed_name(&path),
            path,
            kind,
            available: true,
            track: None,
        })
    }

    fn timed(&self) -> bool {
        self.kind.capabilities().timed
    }

    /// The key of the thumbnail the library loads for it.
    pub fn thumb_key(&self) -> u64 {
        if self.kind == MediaKind::Audio {
            cover_hash(&self.path)
        } else {
            cell_hash(&self.path)
        }
    }
}

/// How the stage opens.
pub struct Opening {
    pub items: Vec<Entry>,
    pub index: usize,
    /// The cell it grows from; none opens at once.
    pub cell: Option<Rect>,
    pub view: Size,
    /// Device px per logical px.
    pub scale: f32,
}

/// The stage's verbs the window's other parts answer (edit, file data,
/// trash).
#[derive(Clone, Debug, PartialEq)]
pub enum Verb {
    Edit(PathBuf),
    FileData(PathBuf),
    Trash(PathBuf),
}

/// What the stage asks of the window.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Decode `path` to at most `max_px` on a worker.
    Decode {
        ticket: u64,
        path: PathBuf,
        max_px: (u32, u32),
    },
    /// Make the poster (the thumbnail at its true shape) and the ambient
    /// light of item `item` on a worker.
    Preview {
        item: usize,
        path: PathBuf,
    },
    /// Open a session for a film or a track.
    Play {
        path: PathBuf,
        kind: MediaKind,
    },
    /// Close the stage's session (a still follows a film).
    Stop,
    Transport(PlaybackRequest),
    /// Open the stream menu over its button.
    Streams,
    SaveFrame {
        path: PathBuf,
        at: Duration,
    },
    Verb(Verb),
    /// The shrink ended: the stage is gone.
    Closed,
}

/// How the item is laid out.
#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    Picture,
    Track {
        cover: f32,
        title: String,
        line: String,
    },
}

/// What the engine confirmed about the stage's session.
#[derive(Clone, Debug, PartialEq)]
pub struct Playback {
    pub state: PlaybackState,
    pub position: Duration,
    pub duration: Duration,
    pub volume: f64,
    pub streams: Vec<Stream>,
    pub audio: Option<i64>,
    pub subtitle: Option<i64>,
    pub speed: f64,
}

impl Default for Playback {
    fn default() -> Playback {
        Playback {
            state: PlaybackState::Opening,
            position: Duration::ZERO,
            duration: Duration::ZERO,
            volume: 1.0,
            streams: Vec::new(),
            audio: None,
            subtitle: None,
            speed: 1.0,
        }
    }
}

/// A light made on a worker, waiting to be uploaded.
#[derive(Clone, Debug, PartialEq)]
pub struct Light {
    pub rgba: Vec<u8>,
    pub size: (u32, u32),
}

/// An item's poster and ambient light, made from its thumbnail: what shows
/// while it slides in and before its decode arrives.
#[derive(Default)]
struct Preview {
    asked: bool,
    arrived: Option<(Light, Light)>,
    poster: Option<ImageHandle>,
    light: Option<ImageHandle>,
}

/// The pictures of the open item: the decode asked, the one that arrived
/// and waits for upload, the one shown.
#[derive(Default)]
struct Pictured {
    asking: Option<(u64, f32)>,
    arrived: Option<(Decoded, f32)>,
    shown: Option<(ImageHandle, f32)>,
    /// The best factor asked so far for the item.
    best: f32,
    refused: Option<String>,
    /// The picture's px, from its decode: what the zoom fits.
    px: Option<Size>,
}

/// The open stage.
pub struct Stage {
    items: Vec<Entry>,
    index: usize,
    view: Size,
    scale: f32,
    /// The reveal starts when the first picture can show (so the grow is
    /// seen), or [`BEGIN_WITHIN`] after the stage opened.
    reveal: Reveal,
    /// The window's duration ladder.
    ladder: MotionMs,
    begun: bool,
    opened: Instant,
    from_cell: bool,
    slide: Slide,
    reduced: bool,
    /// Where the open item's cell is in the window, kept by the window: the
    /// picture grows from it and shrinks back to it.
    cell: Option<Rect>,
    cell_area: Rect,
    zoom: ZoomState,
    /// The zoom level the last view drew, to tell a new level (which
    /// glides) from a pan (which follows the pointer).
    zoom_seen: Cell<f32>,
    /// The zoom change a decode was last asked for.
    sharpened: Option<Instant>,
    idle: IdleClock,
    ticket: u64,
    pictured: Pictured,
    previews: HashMap<usize, Preview>,
    /// The item just left, held with its sharp picture while it slides out.
    previous: Option<(usize, Pictured)>,
    /// When the sharp picture first showed for the item, and a film's frame.
    sharp_since: Option<Instant>,
    frame_since: Cell<Option<Instant>>,
    /// Handles the window must release.
    released: Vec<ImageHandle>,
    playback: Option<Playback>,
    failure: Option<String>,
    pending_seek: Option<Duration>,
    /// The engine reported the seek in `pending_seek` as under way.
    seek_acked: bool,
    /// The level a mute restores.
    unmuted: f64,
    pub streams_open: bool,
    pub seek_hover: Option<f32>,
    pub focus_in_chrome: bool,
    pub continuation: Continuation,
    /// The time of the frame being built, set by the tick.
    now: Instant,
}

impl Stage {
    /// Opens `opening` at `now`; the asks of its first item.
    pub fn open(
        opening: Opening,
        now: Instant,
        reduced_motion: bool,
        ladder: MotionMs,
    ) -> (Stage, Vec<Ask>) {
        let reveal = Reveal::open(now, opening.cell.is_some(), reduced_motion, &ladder);
        let index = opening.index.min(opening.items.len().saturating_sub(1));
        let mut idle = IdleClock::new(IDLE);
        idle.poke(now);
        let mut stage = Stage {
            items: opening.items,
            index,
            view: opening.view,
            scale: opening.scale.max(0.5),
            reveal,
            ladder,
            begun: false,
            opened: now,
            from_cell: opening.cell.is_some(),
            slide: Slide::at_rest(index),
            reduced: reduced_motion,
            cell: opening.cell,
            cell_area: Rect::whole(opening.view),
            zoom: ZoomState::default(),
            zoom_seen: Cell::new(ZoomState::MIN),
            sharpened: None,
            idle,
            ticket: 0,
            pictured: Pictured::default(),
            previews: HashMap::new(),
            previous: None,
            sharp_since: None,
            frame_since: Cell::new(None),
            released: Vec::new(),
            playback: None,
            failure: None,
            pending_seek: None,
            seek_acked: false,
            unmuted: 1.0,
            streams_open: false,
            seek_hover: None,
            focus_in_chrome: false,
            continuation: Continuation::default(),
            now,
        };
        let asks = stage.enter();
        (stage, asks)
    }

    pub fn index(&self) -> usize {
        self.index
    }

    pub fn current(&self) -> Option<&Entry> {
        self.items.get(self.index)
    }

    pub fn items(&self) -> &[Entry] {
        &self.items
    }

    pub fn playback(&self) -> Option<&Playback> {
        self.playback.as_ref()
    }

    pub fn closing(&self) -> bool {
        self.reveal.closing()
    }

    /// Where the open item's cell is now (none when it is not built) and
    /// the area of the window it can be seen in.
    pub fn set_cell(&mut self, cell: Option<Rect>, area: Rect) {
        self.cell = cell;
        self.cell_area = area;
    }

    /// The stage's size changed with the window.
    pub fn resize(&mut self, view: Size, scale: f32) {
        self.view = view;
        self.scale = scale.max(0.5);
    }

    /// What the reveal shows at `now`: the grow, the backdrop, the picture.
    /// Until it begins the stage shows nothing and the cell stays as it is.
    pub fn revealed(&self, now: Instant) -> Shown {
        if self.begun {
            return self.reveal.at(now);
        }
        Shown {
            grow: 0.0,
            backdrop: 0.0,
            picture: if self.from_cell { 1.0 } else { 0.0 },
        }
    }

    /// Starts the reveal at `now`, once.
    fn begin(&mut self, now: Instant) {
        if !self.begun {
            self.begun = true;
            self.reveal = Reveal::open(now, self.from_cell, self.reduced, &self.ladder);
        }
    }

    /// A picture of the open item can show.
    fn has_base(&self) -> bool {
        self.previews
            .get(&self.index)
            .is_some_and(|p| p.poster.is_some())
            || self.pictured.shown.is_some()
    }

    /// The position among the items at `now`: a whole number at rest.
    pub fn position(&self, now: Instant) -> f32 {
        self.slide.at(now)
    }

    /// `Esc` and the back button: the backdrop goes, then the picture
    /// shrinks back to its cell, or fades where it is when the cell is out
    /// of sight.
    pub fn escape(&mut self, now: Instant) {
        let to_cell = self
            .cell
            .is_some_and(|cell| visible_share(cell, self.cell_area) >= CELL_VISIBLE);
        self.begin(now);
        self.reveal.close(now, to_cell);
    }

    /// A pointer motion, a key or a click: the chrome shows again.
    pub fn poke(&mut self, now: Instant) {
        self.idle.poke(now);
    }

    /// Whether the chrome shows at `now`: after motion, until it rests
    /// [`IDLE`]; always while paused, with a menu open or with the focus in
    /// it.
    pub fn chrome_visible(&self, now: Instant) -> bool {
        let paused = self.playback.as_ref().is_some_and(|playback| {
            self.failure.is_none() && playback.state != PlaybackState::Playing
        });
        paused || self.streams_open || self.focus_in_chrome || self.idle.visible(now)
    }

    /// What is due at `now`: the end of the shrink, a sharper decode 250 ms
    /// after a zoom settled.
    pub fn tick(&mut self, now: Instant) -> Vec<Ask> {
        self.now = now;
        if !self.begun && now.saturating_duration_since(self.opened) >= BEGIN_WITHIN {
            self.begin(now);
        }
        if self.reveal.closing() {
            return if self.reveal.closed(now) {
                vec![Ask::Closed]
            } else {
                Vec::new()
            };
        }
        if self.previous.is_some() && !self.slide.moving(now) {
            self.release_previous();
        }
        let mut asks = Vec::new();
        let still = self
            .current()
            .is_some_and(|entry| entry.kind == MediaKind::Image);
        if let (true, Some(changed)) = (still, self.zoom.settled_since()) {
            let wanted = self.zoom.level.clamp(1.0, DECODE_FACTOR_MAX);
            let settled = now.saturating_duration_since(changed) >= ZoomState::SETTLE;
            if settled && self.sharpened != Some(changed) {
                self.sharpened = Some(changed);
                if wanted > self.pictured.best + 0.01 {
                    asks.extend(self.ask_decode(wanted));
                }
            }
        }
        asks
    }

    /// How long until something is due: the reveal, a slide, a fade of the
    /// sharp picture, the idle fade, a decode.
    pub fn wake_in(&self, now: Instant) -> Option<Duration> {
        let fading = |since: Option<Instant>| {
            since.is_some_and(|at| now.saturating_duration_since(at) < self.sharpen())
        };
        if !self.begun
            || self.reveal.closing()
            || !self.reveal.settled(now)
            || self.slide.moving(now)
            || self.previous.is_some()
            || fading(self.sharp_since)
            || fading(self.frame_since.get())
        {
            return Some(Duration::ZERO);
        }
        let idle = self
            .idle
            .next_deadline(now)
            .map(|at| at.saturating_duration_since(now));
        let sharpen = self
            .zoom
            .settled_since()
            .filter(|changed| Some(*changed) != self.sharpened)
            .map(|changed| (changed + ZoomState::SETTLE).saturating_duration_since(now));
        idle.into_iter().chain(sharpen).min()
    }

    /// The previous (`by` -1) or next (1) item, whatever the current one is:
    /// the `4` and `6` keys, a film's arrows being taken by its seeking.
    pub fn turn(&mut self, by: isize, now: Instant) -> Vec<Ask> {
        self.poke(now);
        self.step(by, now)
    }

    /// A list key while the stage has the focus.
    pub fn key(&mut self, key: ListKey, now: Instant) -> Vec<Ask> {
        self.poke(now);
        let Some(entry) = self.current() else {
            return Vec::new();
        };
        if !entry.timed() {
            return match key {
                ListKey::Left => self.step(-1, now),
                ListKey::Right => self.step(1, now),
                _ => Vec::new(),
            };
        }
        let Some(playback) = &self.playback else {
            return Vec::new();
        };
        let from = self.pending_seek.unwrap_or(playback.position);
        let request = match key {
            ListKey::Left => PlaybackRequest::Seek(from.saturating_sub(SEEK_STEP)),
            ListKey::Right => {
                PlaybackRequest::Seek((from + SEEK_STEP).min(playback.duration.max(from)))
            }
            ListKey::Up => PlaybackRequest::SetVolume(volume_step(playback.volume, 1.0)),
            ListKey::Down => PlaybackRequest::SetVolume(volume_step(playback.volume, -1.0)),
            _ => return Vec::new(),
        };
        if let PlaybackRequest::Seek(at) = request {
            self.pending_seek = Some(at);
            self.seek_acked = false;
        }
        vec![Ask::Transport(request)]
    }

    /// A letter while the stage has the focus: `M` mutes or restores the
    /// sound of a film or a track.
    pub fn letter(&mut self, letter: char, now: Instant) -> Vec<Ask> {
        self.poke(now);
        if letter != 'm' || self.transport().is_none() {
            return Vec::new();
        }
        self.transport_ask(TransportEvent::Mute)
    }

    /// `Space` and the play button: the opposite of what the engine last
    /// confirmed.
    pub fn play_pause(&mut self) -> Vec<Ask> {
        match (&self.playback, &self.failure) {
            (Some(playback), None) => {
                let request = if playback.state == PlaybackState::Playing {
                    PlaybackRequest::Pause
                } else {
                    PlaybackRequest::Play
                };
                vec![Ask::Transport(request)]
            }
            _ => Vec::new(),
        }
    }

    /// One confirmed report of the stage's session; at the end of an item,
    /// what the end mode asks.
    pub fn apply(&mut self, snapshot: &SessionSnapshot) -> Vec<Ask> {
        let Some(playback) = self.playback.as_mut() else {
            return Vec::new();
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
        playback.speed = snapshot.speed;
        // A report already in flight when the seek was asked shows the old
        // position: the target stays until the position reaches it.
        let reached = |target: Duration| {
            playback.position.abs_diff(target) <= SEEK_SETTLED
                || snapshot.state == PlaybackState::Ended
        };
        if snapshot.pending && self.pending_seek.is_some() {
            self.seek_acked = true;
        }
        // The engine confirmed the seek and is done with it: it landed where
        // it could, whatever the target was.
        if !snapshot.pending
            && self
                .pending_seek
                .is_none_or(|at| self.seek_acked || reached(at))
        {
            self.pending_seek = None;
            self.seek_acked = false;
        }
        if snapshot.state == PlaybackState::Failed {
            self.failure = Some(snapshot.error.clone().unwrap_or_default());
        }
        if snapshot.state != PlaybackState::Ended {
            return Vec::new();
        }
        let Some(entry) = self.current() else {
            return Vec::new();
        };
        match self
            .continuation
            .next(entry.kind, self.index, self.items.len())
        {
            Some(next) => self.jump(next, self.now),
            None => Vec::new(),
        }
    }

    /// The session could not open or start, or its picture could not be
    /// prepared.
    pub fn failed(&mut self, message: String) {
        self.failure = Some(message);
    }

    /// What the transport shows; none for a still and after a playback
    /// error.
    pub fn transport(&self) -> Option<TransportModel> {
        let entry = self.current()?;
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
            frame_button: entry.kind == MediaKind::Video,
            streams_open: self.streams_open,
            hover: self.seek_hover,
        })
    }

    /// What a transport control asked.
    pub fn transport_ask(&mut self, event: TransportEvent) -> Vec<Ask> {
        let Some(playback) = self.playback.clone() else {
            return Vec::new();
        };
        match event {
            TransportEvent::PlayPause => self.play_pause(),
            TransportEvent::Seek(at) => {
                self.pending_seek = Some(at);
                self.seek_acked = false;
                vec![Ask::Transport(PlaybackRequest::Seek(at))]
            }
            TransportEvent::Volume(level) => {
                vec![Ask::Transport(PlaybackRequest::SetVolume(f64::from(level)))]
            }
            TransportEvent::Mute if playback.volume > 0.0 => {
                self.unmuted = playback.volume;
                vec![Ask::Transport(PlaybackRequest::SetVolume(0.0))]
            }
            TransportEvent::Mute => vec![Ask::Transport(PlaybackRequest::SetVolume(
                if self.unmuted > 0.0 {
                    self.unmuted
                } else {
                    1.0
                },
            ))],
            TransportEvent::Frame => self
                .current()
                .map(|entry| Ask::SaveFrame {
                    path: entry.path.clone(),
                    at: playback.position,
                })
                .into_iter()
                .collect(),
            TransportEvent::Streams => {
                self.streams_open = true;
                vec![Ask::Streams]
            }
        }
    }

    /// The error a person reads: the session's, or the decode's refusal.
    pub fn error(&self) -> Option<&str> {
        self.failure.as_deref().or(self.pictured.refused.as_deref())
    }

    /// How the item is laid out.
    pub fn look(&self) -> Look {
        match self.current() {
            Some(entry) if entry.kind == MediaKind::Audio => {
                let (title, line) = match &entry.track {
                    Some(track) => (
                        track.title.clone(),
                        format!("{} · {}", track.artist, track.album),
                    ),
                    None => (entry.name.clone(), String::new()),
                };
                Look::Track {
                    cover: COVER.min(self.view.0 * COVER_SHARE),
                    title,
                    line,
                }
            }
            _ => Look::Picture,
        }
    }

    /// The ticket of the decode asked last.
    pub fn decode_ticket(&self) -> u64 {
        self.pictured
            .asking
            .map_or(self.ticket, |(ticket, _)| ticket)
    }

    /// A decode answered; false when it was for an item or a zoom since
    /// left.
    pub fn decoded(&mut self, ticket: u64, result: Result<Decoded, String>) -> bool {
        let Some((asked, factor)) = self.pictured.asking else {
            return false;
        };
        if asked != ticket {
            return false;
        }
        self.pictured.asking = None;
        match result {
            Ok(picture) => {
                self.pictured.px = Some((picture.width as f32, picture.height as f32));
                self.pictured.arrived = Some((picture, factor));
            }
            Err(message) if self.pictured.shown.is_none() => {
                self.pictured.refused = Some(message);
            }
            // A sharper decode failed: the softer picture stays.
            Err(message) => eprintln!("fluorita: the sharper picture failed: {message}"),
        }
        true
    }

    /// The poster and the ambient light of `item` answered.
    pub fn previewed(&mut self, item: usize, poster: Light, light: Light) -> bool {
        let Some(preview) = self.previews.get_mut(&item) else {
            return false;
        };
        preview.arrived = Some((poster, light));
        true
    }

    /// Uploads what arrived with `upload`; the handles to release.
    pub fn upload(
        &mut self,
        mut upload: impl FnMut(&[u8], (u32, u32)) -> Option<ImageHandle>,
    ) -> Vec<ImageHandle> {
        if let Some((picture, factor)) = self.pictured.arrived.take() {
            if let Some(handle) = upload(&picture.rgba, (picture.width, picture.height)) {
                if let Some((old, _)) = self.pictured.shown.replace((handle, factor)) {
                    self.released.push(old);
                } else {
                    self.sharp_since = Some(self.now);
                }
            }
        }
        for preview in self.previews.values_mut() {
            let Some((poster, light)) = preview.arrived.take() else {
                continue;
            };
            let mut put = |slot: &mut Option<ImageHandle>, from: &Light| {
                if let Some(handle) = upload(&from.rgba, from.size) {
                    if let Some(old) = slot.replace(handle) {
                        self.released.push(old);
                    }
                }
            };
            put(&mut preview.poster, &poster);
            put(&mut preview.light, &light);
        }
        if self.has_base() {
            self.begin(self.now);
        }
        std::mem::take(&mut self.released)
    }

    /// Every handle the stage holds, for the window to release once it is
    /// gone.
    pub fn into_handles(mut self) -> Vec<ImageHandle> {
        self.drop_pictures();
        self.released
    }

    /// The thumbnails the filmstrip and the poster want.
    pub fn wanted(&self) -> Vec<(u64, PathBuf)> {
        let mut out: Vec<(u64, PathBuf)> = self
            .strip_range()
            .filter_map(|i| self.items.get(i))
            .map(|entry| (entry.thumb_key(), entry.path.clone()))
            .collect();
        if let Some(entry) = self.current() {
            out.push((entry.thumb_key(), entry.path.clone()));
        }
        out
    }

    /// Whether `ev` asks a window that is `full` to change: a double click
    /// on a film turns fullscreen on or off, and `Esc` leaves it before it
    /// closes anything. A photograph keeps its double click for the zoom.
    pub fn fullscreen_ask(&self, ev: &UiEvent, full: bool) -> Option<bool> {
        match ev {
            UiEvent::Pointer(key, press)
                if *key == stage_key()
                    && press.phase == PointerPhase::Press
                    && press.clicks == 2 =>
            {
                self.current()
                    .is_some_and(|entry| entry.kind == MediaKind::Video)
                    .then_some(!full)
            }
            UiEvent::Escape if full => Some(false),
            _ => None,
        }
    }

    /// Feeds a pointer event of the stage's area: zoom, pan, double click.
    pub fn pointer(&mut self, ev: &UiEvent, now: Instant) -> bool {
        self.poke(now);
        self.streams_open = false;
        if !self
            .current()
            .is_some_and(|entry| entry.kind == MediaKind::Image)
        {
            return false;
        }
        let picture = self.picture_px();
        stage_pointer(stage_key(), ev, &mut self.zoom, self.view, picture)
    }

    /// Zooms by `notches` of 1.15 at `anchor` (positive: closer).
    pub fn zoom_wheel(&mut self, notches: f32, anchor: (f32, f32)) {
        let picture = self.picture_px();
        self.zoom.wheel(notches, anchor, self.view, picture);
    }

    /// The zoom level asked for, the one a glide runs to.
    #[cfg(test)]
    pub(crate) fn zoom_level(&self) -> f32 {
        self.zoom.level
    }

    /// When the zoom last changed.
    pub fn zoom_changed_at(&self) -> Option<Instant> {
        self.zoom.settled_since()
    }

    /// A click on the chrome.
    pub fn click(&mut self, key: Key, now: Instant) -> Vec<Ask> {
        self.poke(now);
        self.streams_open = false;
        let Some(entry) = self.current().cloned() else {
            return Vec::new();
        };
        if key == back_key() {
            self.escape(now);
            Vec::new()
        } else if key == arrow_key(Dir::Left) {
            self.step(-1, now)
        } else if key == arrow_key(Dir::Right) {
            self.step(1, now)
        } else if key == zoom_key() {
            let centre = (self.view.0 / 2.0, self.view.1 / 2.0);
            let picture = self.picture_px();
            self.zoom.toggle(centre, self.view, picture);
            Vec::new()
        } else if key == edit_key() {
            vec![Ask::Verb(Verb::Edit(entry.path))]
        } else if key == data_key() {
            vec![Ask::Verb(Verb::FileData(entry.path))]
        } else if key == trash_key() {
            vec![Ask::Verb(Verb::Trash(entry.path))]
        } else if let Some(index) = self
            .strip_range()
            .find(|i| self.items.get(*i).is_some_and(|e| frame_key(e) == key))
        {
            self.jump(index, now)
        } else {
            Vec::new()
        }
    }

    /// The transport's event, when `ev` is one.
    pub fn transport_of(&self, ev: &UiEvent) -> Option<TransportEvent> {
        let model = self.transport()?;
        transport_event(transport_key(), ev, &model, self.view.0)
    }

    fn step(&mut self, by: isize, now: Instant) -> Vec<Ask> {
        let Some(next) = self.index.checked_add_signed(by) else {
            return Vec::new();
        };
        self.jump(next, now)
    }

    /// Moves to `index`: the picture left is held while it slides out.
    fn jump(&mut self, index: usize, now: Instant) -> Vec<Ask> {
        if index >= self.items.len() || index == self.index || self.reveal.closing() {
            return Vec::new();
        }
        let was_timed = self.current().is_some_and(Entry::timed);
        // Turning back to the picture still sliding out keeps its sharp copy.
        let back = match self.previous.take() {
            Some((at, held)) if at == index => Some(held),
            other => {
                self.previous = other;
                None
            }
        };
        self.release_previous();
        let left = std::mem::take(&mut self.pictured);
        self.previous = Some((self.index, left));
        self.index = index;
        self.sharp_since = match back {
            Some(held) => {
                let sharp = held.shown.is_some();
                self.pictured = held;
                sharp
                    .then(|| self.now.checked_sub(self.ladder.normal_time()))
                    .flatten()
            }
            None => None,
        };
        self.frame_since.set(None);
        self.slide.go(index, now, self.reduced, &self.ladder);
        let mut asks = self.enter();
        if was_timed && !self.current().is_some_and(Entry::timed) {
            asks.insert(0, Ask::Stop);
        }
        asks
    }

    /// Shows the current item afresh: its decode or its session, and the
    /// poster and light of it and its neighbours.
    fn enter(&mut self) -> Vec<Ask> {
        self.zoom = ZoomState::default();
        self.sharpened = None;
        self.playback = None;
        self.failure = None;
        self.pending_seek = None;
        self.streams_open = false;
        let Some(entry) = self.current().cloned() else {
            return Vec::new();
        };
        if !entry.available {
            self.failure = Some(copy::FILE_MISSING.to_owned());
            return Vec::new();
        }
        self.trim_previews();
        let previews = self.preview_asks();
        if entry.timed() {
            self.playback = Some(Playback::default());
            let mut asks = vec![Ask::Play {
                path: entry.path,
                kind: entry.kind,
            }];
            asks.extend(previews);
            return asks;
        }
        let mut asks = self.ask_decode(1.0);
        asks.extend(previews);
        asks
    }

    /// Lets go of the previews far from the item (the one sliding out stays),
    /// so a long walk does not pile up textures.
    fn trim_previews(&mut self) {
        let keep = self.previous.as_ref().map(|(at, _)| *at);
        let far: Vec<usize> = self
            .previews
            .keys()
            .copied()
            .filter(|item| item.abs_diff(self.index) > PREVIEW_REACH && Some(*item) != keep)
            .collect();
        for item in far {
            if let Some(preview) = self.previews.remove(&item) {
                self.released.extend(preview.poster);
                self.released.extend(preview.light);
            }
        }
    }

    /// The previews of the item and its neighbours that none asked yet, the
    /// item first. A track has its cover; only its own light is asked.
    fn preview_asks(&mut self) -> Vec<Ask> {
        let reach = self.index.saturating_sub(PREVIEW_REACH)
            ..=(self.index + PREVIEW_REACH).min(self.items.len().saturating_sub(1));
        let mut order: Vec<usize> = reach.collect();
        order.sort_by_key(|item| item.abs_diff(self.index));
        let mut asks = Vec::new();
        for item in order {
            let Some(entry) = self.items.get(item) else {
                continue;
            };
            if (entry.kind == MediaKind::Audio && item != self.index) || !entry.available {
                continue;
            }
            let preview = self.previews.entry(item).or_default();
            if !std::mem::replace(&mut preview.asked, true) {
                asks.push(Ask::Preview {
                    item,
                    path: entry.path.clone(),
                });
            }
        }
        asks
    }

    fn ask_decode(&mut self, factor: f32) -> Vec<Ask> {
        let Some(entry) = self.current() else {
            return Vec::new();
        };
        let path = entry.path.clone();
        self.ticket += 1;
        self.pictured.asking = Some((self.ticket, factor));
        self.pictured.best = self.pictured.best.max(factor);
        vec![Ask::Decode {
            ticket: self.ticket,
            path,
            max_px: self.decode_px(factor),
        }]
    }

    /// The box a decode fits: the view at `factor`, both sides shrunk
    /// together until the area is one the decoder accepts.
    fn decode_px(&self, factor: f32) -> (u32, u32) {
        let wanted = |logical: f32| (logical * self.scale * factor).round().max(1.0);
        let (mut width, mut height) = (wanted(self.view.0), wanted(self.view.1));
        let shrink = (MAX_TARGET_DIMENSION as f32 / width.max(height))
            .min((MAX_TARGET_PIXELS as f32 / (width * height)).sqrt())
            .min(1.0);
        width = (width * shrink).floor().max(1.0);
        height = (height * shrink).floor().max(1.0);
        (width as u32, height as u32)
    }

    fn drop_pictures(&mut self) {
        let old = std::mem::take(&mut self.pictured);
        self.released.extend(old.shown.map(|(handle, _)| handle));
        self.release_previous();
        for preview in self.previews.drain().map(|(_, preview)| preview) {
            self.released.extend(preview.poster);
            self.released.extend(preview.light);
        }
    }

    fn release_previous(&mut self) {
        if let Some((_, old)) = self.previous.take() {
            self.released.extend(old.shown.map(|(handle, _)| handle));
        }
    }

    /// How long the sharp picture takes to show over the poster.
    fn sharpen(&self) -> Duration {
        if self.reduced {
            self.ladder.fast_time()
        } else {
            self.ladder.normal_time()
        }
    }

    fn picture_px(&self) -> Size {
        self.pictured.px.unwrap_or(self.view)
    }

    /// The strip is full from the start: near an end of the list it stays put
    /// and the mark moves, so no frame appears as the items are stepped.
    /// A narrow stage holds fewer, with the current one still among them.
    fn strip_range(&self) -> std::ops::Range<usize> {
        let span = (2 * STRIP_REACH + 1).min(frames_in(self.view.0));
        let first = self
            .index
            .saturating_sub(span / 2)
            .min(self.items.len().saturating_sub(span));
        first..(first + span).min(self.items.len())
    }

    /// The stage keyed [`stage_root`], with the poster and the filmstrip
    /// from `pictures` and a film's picture `video`.
    pub fn view(&self, pictures: &Pictures, video: Option<ImageHandle>, cx: &ViewCx<'_>) -> View {
        let now = self.now;
        let (w, h) = self.view;
        let entry = self.current();
        let poster = entry.and_then(|entry| ready(pictures.state(entry.thumb_key())));
        let still = entry.is_some_and(|entry| entry.kind == MediaKind::Image);
        let shown = self.revealed(now);
        let visible = self.chrome_visible(now) && !self.reveal.closing();
        let rest = cx.glide(
            stage_root(),
            0,
            if visible { 1.0 } else { 0.0 },
            Glide::linear(cx.theme.motion.normal_time()),
        );
        let chrome = self.chrome(pictures, cx);
        let zoom = self.shown_zoom(entry, cx);
        let pos = self.slide.at(now);
        let lo = pos.floor().max(0.0) as usize;
        let frac = pos - lo as f32;
        let upto = if frac > 0.001 { lo + 1 } else { lo };
        let mut layers = Vec::new();
        let mut lights = Vec::new();
        for item in lo..=upto {
            let Some(entry) = self.items.get(item) else {
                continue;
            };
            let id = cell_hash(&entry.path);
            if let Some(handle) = self.previews.get(&item).and_then(|p| p.light) {
                let alpha = if item == lo { 1.0 } else { frac };
                lights.push(LightLayer {
                    item: id,
                    handle,
                    alpha,
                });
            }
            layers.extend(self.layer(item, pos, &shown, &zoom, video, cx));
        }
        let drawn = layers
            .iter()
            .any(|layer| layer.item == entry.map_or(0, |e| cell_hash(&e.path)));
        let mut stage = media_stage(
            stage_root(),
            self.view,
            shown.backdrop,
            lights,
            layers,
            zoom.is_fit(),
            chrome,
            rest * shown.backdrop,
        );
        if let Some(status) = self.status(entry, still, poster, drawn, cx) {
            stage = stage.child(
                centred(Key::named("fluorita-stage-status"), (w, h))
                    .absolute(0.0, 0.0)
                    .opacity_now(shown.backdrop)
                    .child(status),
            );
        }
        stage
    }

    /// The layer of `item` while the stage is at `pos` among its items: where
    /// it grows from its cell, slides, and what shows over its poster.
    fn layer(
        &self,
        item: usize,
        pos: f32,
        shown: &Shown,
        zoom: &ZoomState,
        video: Option<ImageHandle>,
        cx: &ViewCx<'_>,
    ) -> Option<Layer> {
        let now = self.now;
        let entry = self.items.get(item)?;
        if entry.kind == MediaKind::Audio {
            return None;
        }
        let current = item == self.index;
        let held = self.previous.as_ref().filter(|(at, _)| *at == item);
        let own = if current {
            Some(&self.pictured)
        } else {
            held.map(|(_, pictured)| pictured)
        };
        let poster = self.previews.get(&item).and_then(|p| p.poster);
        let frame = if current && entry.kind == MediaKind::Video {
            video
        } else {
            None
        };
        let decoded = own.and_then(|p| p.shown).map(|(handle, _)| handle);
        let sharp = frame.or(decoded);
        let base = poster.or(sharp)?;
        // A film's frame has the video's exact shape; its poster only nearly.
        let px = |handle: ImageHandle| (handle.size.0 as f32, handle.size.1 as f32);
        let size = frame
            .map(px)
            .or_else(|| own.and_then(|p| p.px).filter(|_| decoded.is_some()))
            .unwrap_or_else(|| px(base));
        let view = Rect::whole(self.view);
        let fitted = if current {
            zoom.transform(self.view, size)
        } else {
            ZoomState::default().transform(self.view, size)
        };
        let shift = (item as f32 - pos) * self.view.0;
        let at = |r: Rect| Rect {
            x: r.x + shift,
            ..r
        };
        let (clip, picture, radius) = match self.cell.filter(|_| current && shown.grow < 1.0) {
            Some(cell) => {
                let rest = ZoomState::default().transform(self.view, size);
                let cover = cover_of(cell, size);
                let g = shown.grow;
                (
                    lerp_rect(cell, rest, g),
                    lerp_rect(cover, rest, g),
                    cx.theme.radius_md * (1.0 - g),
                )
            }
            None => (at(view), at(fitted), 0.0),
        };
        let alpha = |since: Option<Instant>| {
            since.map_or(0.0, |at| {
                if self.sharpen().is_zero() {
                    return 1.0;
                }
                (now.saturating_duration_since(at).as_secs_f32() / self.sharpen().as_secs_f32())
                    .clamp(0.0, 1.0)
            })
        };
        let sharp = sharp
            .filter(|handle| Some(*handle) != poster)
            .map(|handle| {
                let fade = if frame.is_some() {
                    if self.frame_since.get().is_none() {
                        self.frame_since.set(Some(now));
                    }
                    alpha(self.frame_since.get())
                } else if current {
                    alpha(self.sharp_since)
                } else {
                    1.0
                };
                (handle, fade)
            });
        Some(Layer {
            item: cell_hash(&entry.path),
            poster: base,
            sharp,
            clip,
            picture,
            radius,
            opacity: shown.picture,
        })
    }

    /// The zoom the picture is drawn at: a new level (a wheel notch, a double
    /// click) glides there and takes the point it zooms about with it; a pan
    /// or a drag at the same level follows the pointer. Each item starts at
    /// rest, so moving on never zooms out of the last one.
    pub(crate) fn shown_zoom(&self, entry: Option<&Entry>, cx: &ViewCx<'_>) -> ZoomState {
        let id = entry.map_or(0, |entry| cell_hash(&entry.path));
        let key = Key::indexed("fluorita-stage-zoom-glide", id);
        let level = self.zoom.level;
        let changed = level != self.zoom_seen.replace(level);
        let moving = Glide::standard(cx.theme.motion.normal_time());
        let shown_level = cx.glide(key, 0, level, moving);
        let travel = if changed || shown_level != level {
            moving
        } else {
            Glide::standard(Duration::ZERO)
        };
        let mut shown = self.zoom;
        shown.level = shown_level;
        shown.centre = (
            cx.glide(key, 1, self.zoom.centre.0, travel),
            cx.glide(key, 2, self.zoom.centre.1, travel),
        );
        shown
    }

    /// What shows in the middle of the stage: a track's cover and words,
    /// the loading word, a refusal or a playback error.
    fn status(
        &self,
        entry: Option<&Entry>,
        still: bool,
        poster: Option<ImageHandle>,
        drawn: bool,
        cx: &ViewCx<'_>,
    ) -> Option<View> {
        let entry = entry?;
        let text = |key: &'static str, words: &str, size: f32, weight: Weight, role: Role| {
            view::text(
                Key::named(key),
                words,
                TextStyle {
                    size: size * cx.text_scale,
                    weight,
                    tabular: false,
                    role,
                },
            )
        };
        if let Some(error) = self.error() {
            let mut block = view::col(Key::named("fluorita-stage-error"))
                .max_width(STATUS_WIDTH)
                .gap(cx.theme.spacing.sm)
                .fades_in();
            block.style.align_items = AlignItems::CENTER;
            if !still {
                block = block
                    .child(
                        view::icon(
                            Key::named("fluorita-stage-error-glyph"),
                            "circle-alert",
                            STATUS_GLYPH,
                        )
                        .tint(Role::Danger),
                    )
                    .child(text(
                        "fluorita-stage-error-name",
                        &entry.name,
                        type_scale::ROW_TITLE,
                        Weight::Semibold,
                        Role::TextHi,
                    ));
            }
            return Some(block.child(text(
                "fluorita-stage-error-text",
                error,
                type_scale::BODY,
                Weight::Regular,
                Role::Danger,
            )));
        }
        if let Look::Track { cover, title, line } = self.look() {
            let mut block = view::col(Key::named("fluorita-stage-track")).gap(cx.theme.spacing.sm);
            block.style.align_items = AlignItems::CENTER;
            let side = cover.round() as u32;
            block = match poster {
                Some(handle) => block.child(
                    view::picture(
                        Key::named("fluorita-stage-cover"),
                        handle.id,
                        handle.size,
                        cx.theme.radius_lg,
                    )
                    .size(cover, cover),
                ),
                None => block.child(
                    centred(Key::named("fluorita-stage-cover-none"), (cover, cover))
                        .fill(Role::ControlFill)
                        .radius(cx.theme.radius_lg)
                        .child(
                            view::icon(
                                Key::named("fluorita-stage-cover-glyph"),
                                "file-music",
                                (side / 4) as f32,
                            )
                            .tint(Role::TextLo),
                        ),
                ),
            };
            block = block.child(text(
                "fluorita-stage-track-title",
                &title,
                type_scale::TITLE,
                Weight::Semibold,
                Role::TextHi,
            ));
            if !line.is_empty() {
                block = block.child(text(
                    "fluorita-stage-track-line",
                    &line,
                    type_scale::BODY,
                    Weight::Regular,
                    Role::TextLo,
                ));
            }
            return Some(block);
        }
        // The poster shows meanwhile; the word only when nothing does.
        let waited = self.now.saturating_duration_since(self.opened) >= LOADING_AFTER;
        let loading = still && !drawn && waited && self.pictured.arrived.is_none();
        loading.then(|| {
            text(
                "fluorita-stage-loading",
                copy::LOADING,
                type_scale::BODY,
                Weight::Semibold,
                Role::TextHi,
            )
            .fades_in()
        })
    }

    fn chrome(&self, pictures: &Pictures, cx: &ViewCx<'_>) -> Vec<View> {
        let Some(entry) = self.current() else {
            return Vec::new();
        };
        let w = self.view.0;
        let caption = |key: &'static str, words: &str, size: f32, weight: Weight| {
            view::text(
                Key::named(key),
                words,
                TextStyle {
                    size,
                    weight,
                    tabular: true,
                    role: Role::MediaScrimInk,
                },
            )
        };
        let left = media_capsule(
            Key::named("fluorita-stage-left"),
            vec![
                media_button(back_key(), "chevron-left", copy::BACK, false),
                caption(
                    "fluorita-stage-name",
                    &entry.name,
                    type_scale::BODY,
                    Weight::Semibold,
                ),
                caption(
                    "fluorita-stage-index",
                    &copy::position(self.index, self.items.len()),
                    type_scale::CAPTION,
                    Weight::Regular,
                ),
                view::row(Key::named("fluorita-stage-left-end")).width(cx.theme.spacing.sm),
            ],
        );
        let mut verbs = Vec::new();
        if entry.kind == MediaKind::Image {
            let zoomed = !self.zoom.is_fit();
            let label = if zoomed {
                copy::ZOOM_OUT
            } else {
                copy::ZOOM_IN
            };
            verbs.push(media_button(zoom_key(), "zoom-in", label, zoomed));
        }
        if entry.kind != MediaKind::Audio {
            let (icon, label) = if entry.kind == MediaKind::Video {
                ("scissors", copy::TRIM)
            } else {
                ("pencil", copy::EDIT)
            };
            verbs.push(media_button(edit_key(), icon, label, false));
        }
        verbs.push(media_button(data_key(), "info", copy::FILE_DATA, false));
        verbs.push(media_button(
            trash_key(),
            "user-trash",
            copy::MOVE_TO_TRASH,
            false,
        ));
        let right = media_capsule(Key::named("fluorita-stage-right"), verbs);
        let mut out = vec![chrome_top(
            Key::named("fluorita-stage-top"),
            w,
            Some(left),
            Some(right),
        )];
        // The arrow an end of the list has no use for fades as the picture
        // slides; faded out, it is not there.
        let ends = [
            (Dir::Left, copy::PREVIOUS, self.index > 0),
            (Dir::Right, copy::NEXT, self.index + 1 < self.items.len()),
        ];
        for (dir, label, there) in ends {
            let shown = cx.glide(
                arrow_key(dir),
                0,
                if there { 1.0 } else { 0.0 },
                Glide::linear(cx.theme.motion.normal_time()),
            );
            if shown > 0.0 {
                let (x, y) = arrow_at(self.view, dir);
                let arrow = media_arrow(arrow_key(dir), dir, label).absolute(x, y);
                out.push(arrow.opacity_now(shown));
            }
        }
        if let Some(model) = self.transport() {
            out.push(chrome_bottom(
                Key::named("fluorita-stage-bottom"),
                self.view,
                transport::HEIGHT,
                transport(transport_key(), &model, w, &labels()),
            ));
        } else if entry.kind == MediaKind::Image && self.items.len() > 1 {
            let range = self.strip_range();
            let current = self.index - range.start;
            let frames: Vec<(Key, ThumbState)> = self.items[range]
                .iter()
                .map(|e| (frame_key(e), pictures.state(e.thumb_key())))
                .collect();
            out.push(chrome_bottom(
                Key::named("fluorita-stage-bottom"),
                self.view,
                FILMSTRIP_HEIGHT,
                filmstrip(
                    cx.theme,
                    Key::named("fluorita-stage-strip"),
                    &frames,
                    current,
                ),
            ));
        }
        out
    }
}

/// The rect `size` covers `cell` with, centred: the cell's own crop.
fn cover_of(cell: Rect, size: Size) -> Rect {
    let scale = (cell.w / size.0).max(cell.h / size.1);
    let (w, h) = (size.0 * scale, size.1 * scale);
    Rect {
        x: cell.x + (cell.w - w) / 2.0,
        y: cell.y + (cell.h - h) / 2.0,
        w,
        h,
    }
}

fn lerp_rect(a: Rect, b: Rect, t: f32) -> Rect {
    let lerp = |from: f32, to: f32| from + (to - from) * t;
    Rect {
        x: lerp(a.x, b.x),
        y: lerp(a.y, b.y),
        w: lerp(a.w, b.w),
        h: lerp(a.h, b.h),
    }
}

/// How much of `rect` lies inside `window`, 0..=1.
fn visible_share(rect: Rect, window: Rect) -> f32 {
    let w = (rect.x + rect.w).min(window.x + window.w) - rect.x.max(window.x);
    let h = (rect.y + rect.h).min(window.y + window.h) - rect.y.max(window.y);
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return 0.0;
    }
    (w.max(0.0) * h.max(0.0)) / (rect.w * rect.h)
}

fn ready(state: ThumbState) -> Option<ImageHandle> {
    match state {
        ThumbState::Ready(handle) => Some(handle),
        _ => None,
    }
}

fn centred(key: Key, (w, h): Size) -> View {
    let mut node = view::col(key).size(w, h);
    node.style.align_items = AlignItems::CENTER;
    node.style.justify_content = JustifyContent::CENTER;
    node
}

fn volume_step(level: f64, sign: f64) -> f64 {
    let next = (level + sign * f64::from(VOLUME_STEP)).clamp(0.0, 1.0);
    (next * 100.0).round() / 100.0
}

/// The transport's words.
pub fn labels() -> TransportLabels<'static> {
    TransportLabels {
        play: copy::PLAY,
        pause: copy::PAUSE,
        mute: copy::MUTE,
        unmute: copy::UNMUTE,
        frame: copy::SAVE_FRAME,
        streams: copy::STREAMS,
    }
}

pub fn stage_root() -> Key {
    Key::named("fluorita-stage")
}

/// The pointer area that takes the stage's wheel, clicks, drags and, with
/// the focus, its keys.
pub fn stage_key() -> Key {
    celestina_media::media_stage::stage_key(stage_root())
}

pub fn transport_key() -> Key {
    Key::named("fluorita-transport")
}

pub fn back_key() -> Key {
    Key::named("fluorita-stage-back")
}

pub fn zoom_key() -> Key {
    Key::named("fluorita-stage-zoom")
}

pub fn edit_key() -> Key {
    Key::named("fluorita-stage-edit")
}

pub fn data_key() -> Key {
    Key::named("fluorita-stage-data")
}

pub fn trash_key() -> Key {
    Key::named("fluorita-stage-trash")
}

pub fn arrow_key(dir: Dir) -> Key {
    match dir {
        Dir::Left => Key::named("fluorita-stage-previous"),
        Dir::Right => Key::named("fluorita-stage-next"),
    }
}

fn frame_key(entry: &Entry) -> Key {
    Key::indexed("fluorita-stage-frame", cell_hash(&entry.path))
}

/// The bounded decode of a still for the stage, on a worker: the Qt budget's
/// words when it is refused.
pub fn decode_still(path: &std::path::Path, max_px: (u32, u32)) -> Result<Decoded, String> {
    let bytes = std::fs::metadata(path).map_or(0, |meta| meta.len());
    if bytes > MAX_BYTES {
        return Err(ImageDecision::judge(bytes, None).message());
    }
    match celestina_image::decode_fitted_file(path, max_px) {
        Ok(picture) => match ImageDecision::judge(bytes, Some(picture.source_px)) {
            ImageDecision::Show { .. } => Ok(picture),
            refused => Err(refused.message()),
        },
        Err(DecodeError::UnsupportedExtension { .. }) => Err(copy::UNKNOWN_KIND.to_owned()),
        Err(_) => Err(copy::UNDECODABLE.to_owned()),
    }
}

/// The ambient light from a thumbnail (`rgba`, `size` px) for a stage of
/// `view_px`: cover-cropped to a quarter of the stage, blurred (σ 12),
/// desaturated and dimmed as the style's ambient tokens say. The view
/// layer has no filter, so the stage draws this as it is.
pub fn ambient_light(rgba: &[u8], size: (u32, u32), view_px: (u32, u32)) -> Light {
    const SIGMA: f32 = 12.0;
    let target = ((view_px.0 / 4).max(1), (view_px.1 / 4).max(1));
    let empty = || Light {
        rgba: vec![0; (target.0 * target.1 * 4) as usize],
        size: target,
    };
    let Some(source) = image::RgbaImage::from_raw(size.0, size.1, rgba.to_vec()) else {
        return empty();
    };
    if size.0 == 0 || size.1 == 0 {
        return empty();
    }
    let scale = (target.0 as f32 / size.0 as f32).max(target.1 as f32 / size.1 as f32);
    let resized = (
        ((size.0 as f32 * scale).ceil() as u32).max(target.0),
        ((size.1 as f32 * scale).ceil() as u32).max(target.1),
    );
    let scaled = image::imageops::resize(
        &source,
        resized.0,
        resized.1,
        image::imageops::FilterType::Triangle,
    );
    let cropped = image::imageops::crop_imm(
        &scaled,
        (resized.0 - target.0) / 2,
        (resized.1 - target.1) / 2,
        target.0,
        target.1,
    )
    .to_image();
    let mut light = image::imageops::blur(&cropped, SIGMA);
    let keep = 1.0 + ambient::SATURATION;
    let bright = 1.0 + ambient::BRIGHTNESS;
    for px in light.pixels_mut() {
        let [r, g, b, _] = px.0.map(|c| f32::from(c) / 255.0);
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let tone = |c: f32| {
            ((luma + (c - luma) * keep) * bright * 255.0)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        px.0 = [tone(r), tone(g), tone(b), 255];
    }
    Light {
        rgba: light.into_raw(),
        size: target,
    }
}

/// What the stage's workers and its session post to the loop.
pub enum StagePost {
    Player(PlayerEvent<Client>),
    Decoded {
        ticket: u64,
        result: Result<Decoded, String>,
    },
    Previewed {
        item: usize,
        poster: Light,
        light: Light,
    },
    FrameSaved(String),
}

/// The newest decode (an older one still waiting is replaced) and the
/// previews waiting, oldest first: the stage asks the shown item's first, and
/// when too many wait the oldest go.
#[derive(Default)]
struct Jobs {
    decode: Option<(u64, PathBuf, (u32, u32))>,
    previews: Vec<(usize, PathBuf, (u32, u32))>,
    quit: bool,
}

/// How many previews wait at most.
const PREVIEWS_WAITING: usize = 6;

type Shared = Arc<(Mutex<Jobs>, Condvar)>;

/// The stage's one decode thread: the previews (poster and ambient light)
/// first, then the full picture, newest first, so stepping fast through a folder decodes only where it
/// stops.
#[derive(Default)]
pub struct StageWorker {
    shared: Shared,
    thread: Option<JoinHandle<()>>,
}

impl StageWorker {
    /// Queues the decode of a still.
    pub fn decode(
        &mut self,
        ticket: u64,
        path: PathBuf,
        max_px: (u32, u32),
        posts: &Posts<StagePost>,
    ) {
        self.queue(posts, |jobs| jobs.decode = Some((ticket, path, max_px)));
    }

    /// Queues the poster and the ambient light of item `item` for a stage of
    /// `view_px`.
    pub fn preview(
        &mut self,
        item: usize,
        path: PathBuf,
        view_px: (u32, u32),
        posts: &Posts<StagePost>,
    ) {
        self.queue(posts, |jobs| {
            jobs.previews.push((item, path, view_px));
            if jobs.previews.len() > PREVIEWS_WAITING {
                jobs.previews.remove(0);
            }
        });
    }

    fn queue(&mut self, posts: &Posts<StagePost>, put: impl FnOnce(&mut Jobs)) {
        if self.thread.is_none() {
            let Some(deliver) = posts.delivery() else {
                return;
            };
            let shared = Arc::clone(&self.shared);
            self.thread = std::thread::Builder::new()
                .name("fluorita-stage".to_owned())
                .spawn(move || work(&shared, &deliver))
                .ok();
        }
        let (lock, wake) = &*self.shared;
        if let Ok(mut jobs) = lock.lock() {
            put(&mut jobs);
            wake.notify_one();
        }
    }
}

impl Drop for StageWorker {
    fn drop(&mut self) {
        let (lock, wake) = &*self.shared;
        if let Ok(mut jobs) = lock.lock() {
            jobs.quit = true;
            wake.notify_one();
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

enum Job {
    Decode((u64, PathBuf, (u32, u32))),
    Preview((usize, PathBuf, (u32, u32))),
}

fn work(shared: &Shared, deliver: &Delivery<StagePost>) {
    let (lock, wake) = &**shared;
    let thumbs = Thumbs::user();
    loop {
        let job = {
            let Ok(mut jobs) = lock.lock() else {
                return;
            };
            loop {
                if jobs.quit {
                    return;
                }
                if !jobs.previews.is_empty() {
                    break Job::Preview(jobs.previews.remove(0));
                }
                if let Some(job) = jobs.decode.take() {
                    break Job::Decode(job);
                }
                jobs = match wake.wait(jobs) {
                    Ok(jobs) => jobs,
                    Err(_) => return,
                };
            }
        };
        let post = match job {
            Job::Decode((ticket, path, max_px)) => StagePost::Decoded {
                ticket,
                result: decode_still(&path, max_px),
            },
            Job::Preview((item, path, view_px)) => {
                let Some((poster, light)) = thumbs
                    .as_ref()
                    .and_then(|thumbs| thumbs.cached(&path))
                    .and_then(|png| celestina_image::decode_thumbnail_file(&png, LIGHT_SOURCE).ok())
                    .map(|thumb| {
                        let size = (thumb.width, thumb.height);
                        let light = ambient_light(&thumb.rgba, size, view_px);
                        (
                            Light {
                                rgba: thumb.rgba,
                                size,
                            },
                            light,
                        )
                    })
                else {
                    continue;
                };
                StagePost::Previewed {
                    item,
                    poster,
                    light,
                }
            }
        };
        if !deliver(post) {
            return;
        }
    }
}

/// The thumbnail side the ambient light is made from.
const LIGHT_SOURCE: u32 = 256;
