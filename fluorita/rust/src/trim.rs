//! The video trim: one film's span, its track of stills, the handles, the
//! playback of the kept part and the save, in the library window's stage or
//! a window of its own. The child and the landing are `trim/run.rs`; the
//! windows and workers are `trim/host.rs`.

use std::{cell::Cell, path::PathBuf, time::Duration};

use celestina_app::controls::ImageHandle;
use celestina_core::CancellationToken;
use celestina_ui::{CursorShape, Key, KeyMods, ListKey, PointerButton, PointerEvent, PointerPhase};
use fluorita_core::trim::{SourceFacts, Span, TrimError, MIN_SPAN};
use fluorita_core::{PlaybackRequest, SaveChoice};
use fluorita_engine::frame::Rgba;

use crate::edit::tools::Control;
use crate::trim_copy as words;
use track::{Geometry, HANDLE};

pub mod host;
pub mod run;
pub mod track;
mod view;

/// What the top bar leaves above the film, and the block of clocks, track,
/// notice and play button under it. Token candidates.
const SIDE: f32 = celestina_tokens::generated::spacing::LG;
const BOTTOM: f32 = 168.0;
const CLOCKS_HEIGHT: f32 = 20.0;
const PLAY: f32 = 44.0;
const PROGRESS: (f32, f32) = (256.0, 4.0);
const MIN_WIDTH: u32 = 720;
/// A handle moves by one second with Shift held.
const SHIFT_STEP: Duration = Duration::from_secs(1);
/// Taller stills than the track so they stay sharp on a scaled screen.
pub const STILL_HEIGHT: u32 = 104;

pub fn track_key() -> Key {
    Key::named("fluorita-trim-track")
}

pub fn play_key() -> Key {
    Key::named("fluorita-trim-play")
}

pub fn cancel_key() -> Key {
    Key::named("fluorita-trim-cancel")
}

/// One of the two edges of the kept span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    Start,
    End,
}

impl Handle {
    pub fn key(self) -> Key {
        match self {
            Handle::Start => Key::named("fluorita-trim-handle-start"),
            Handle::End => Key::named("fluorita-trim-handle-end"),
        }
    }

    pub fn of(key: Key) -> Option<Handle> {
        [Handle::Start, Handle::End]
            .into_iter()
            .find(|handle| handle.key() == key)
    }
}

/// What a pointer event of the trim's room landed on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Handle(Handle),
    Track,
}

impl Target {
    pub fn of(key: Key) -> Option<Target> {
        if key == track_key() {
            Some(Target::Track)
        } else {
            Handle::of(key).map(Target::Handle)
        }
    }
}

/// A control the trim has besides the editor's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Play,
    Cancel,
}

pub fn pick_of(key: Key) -> Option<Pick> {
    if key == play_key() {
        Some(Pick::Play)
    } else if key == cancel_key() {
        Some(Pick::Cancel)
    } else {
        None
    }
}

/// What the trim asks of the window around it.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Write the span, on a worker.
    Save(SaveChoice),
    Close,
    /// A line for the notice; `true` when it is an error.
    Notice(String, bool),
    /// A request for the player this trim holds.
    Transport(PlaybackRequest),
    FocusRoom,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    Handle { handle: Handle, grab: f32 },
    Scrub,
}

/// The still frames of the track and what has gone up of them.
#[derive(Default)]
struct Stills {
    pending: Option<Vec<Rgba>>,
    shown: Vec<ImageHandle>,
    stale: Vec<ImageHandle>,
}

/// One film being trimmed.
pub struct Trim {
    id: u64,
    path: PathBuf,
    name: String,
    length: Duration,
    frame: Duration,
    fps: Option<u32>,
    start: Duration,
    end: Duration,
    position: Option<Duration>,
    playing: bool,
    container_changes: bool,
    left_out: usize,
    notice: String,
    stills: Stills,
    saving: bool,
    share: f32,
    leaving: bool,
    drag: Option<Drag>,
    cancel: CancellationToken,
    /// The track's width at the last view, which the pointer maths use.
    width: Cell<f32>,
}

impl Trim {
    pub fn new(id: u64, path: PathBuf) -> Trim {
        let name = fluorita_core::displayed_name(&path);
        let container_changes = !path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("mp4"));
        let mut trim = Trim {
            id,
            path,
            name,
            length: Duration::ZERO,
            frame: MIN_SPAN,
            fps: None,
            start: Duration::ZERO,
            end: Duration::ZERO,
            position: None,
            playing: false,
            container_changes,
            left_out: 0,
            notice: String::new(),
            stills: Stills::default(),
            saving: false,
            share: 0.0,
            leaving: false,
            drag: None,
            cancel: CancellationToken::new(),
            width: Cell::new(0.0),
        };
        trim.notice = words::notice(trim.container_changes, 0);
        trim
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn start(&self) -> Duration {
        self.start
    }

    pub fn end(&self) -> Duration {
        self.end
    }

    pub fn length(&self) -> Duration {
        self.length
    }

    pub fn is_saving(&self) -> bool {
        self.saving
    }

    pub fn is_leaving(&self) -> bool {
        self.leaving
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn position_now(&self) -> Option<Duration> {
        self.position
    }

    pub fn cancellation(&self) -> &CancellationToken {
        &self.cancel
    }

    /// What the result will leave out, said before it is saved.
    pub fn container_notice(&self) -> &str {
        &self.notice
    }

    /// The span the handles hold, as the domain judges it.
    pub fn span(&self) -> Result<Span, TrimError> {
        Span::framed(self.start, self.end, self.length, self.frame)
    }

    /// Whether there is a span a trim can save and it is not the whole film.
    pub fn is_edited(&self) -> bool {
        !self.length.is_zero() && self.span().is_ok_and(|span| !span.is_whole(self.length))
    }

    /// The player confirmed the film's length. The first one sets the span to
    /// the whole film; a later one keeps the span inside it.
    pub fn set_length(&mut self, length: Duration) {
        if self.saving || length.is_zero() {
            return;
        }
        let first = self.length.is_zero();
        self.length = length;
        if first {
            self.start = Duration::ZERO;
            self.end = length;
        } else {
            self.end = self.end.min(length);
            self.start = self.start.min(self.end);
        }
    }

    /// `ffprobe` described the film: its frame, and what a trim leaves out.
    pub fn described(&mut self, facts: SourceFacts) {
        self.left_out = facts.left_out();
        self.notice = words::notice(self.container_changes, self.left_out);
        if let Some(frame) = facts.frame() {
            self.frame = frame;
            self.fps = Some((1.0 / frame.as_secs_f64()).round() as u32);
            self.move_handle(Handle::Start, self.start);
            self.move_handle(Handle::End, self.end);
        }
    }

    /// The still frames came (or could not).
    pub fn stills_ready(&mut self, result: Result<Vec<Rgba>, String>) {
        match result {
            Ok(frames) => self.stills.pending = Some(frames),
            Err(error) => eprintln!("fluorita-rust: the trim's stills failed: {error}"),
        }
    }

    /// Puts the stills up once; answers the handles to free.
    pub fn upload(
        &mut self,
        mut up: impl FnMut(&[u8], (u32, u32)) -> Option<ImageHandle>,
    ) -> Vec<ImageHandle> {
        if let Some(frames) = self.stills.pending.take() {
            self.stills.stale.append(&mut self.stills.shown);
            self.stills.shown = frames
                .iter()
                .filter_map(|frame| up(&frame.pixels, (frame.width, frame.height)))
                .collect();
        }
        std::mem::take(&mut self.stills.stale)
    }

    /// Every handle the trim holds, for the end of it.
    pub fn into_handles(mut self) -> Vec<ImageHandle> {
        let mut handles = std::mem::take(&mut self.stills.stale);
        handles.append(&mut self.stills.shown);
        handles
    }

    /// Moves an edge, keeping the span at least one frame inside the film.
    pub fn move_handle(&mut self, handle: Handle, to: Duration) {
        if self.saving || self.length.is_zero() {
            return;
        }
        match handle {
            Handle::Start => {
                self.start = to.min(self.end.saturating_sub(self.frame));
            }
            Handle::End => {
                self.end = to
                    .max((self.start + self.frame).min(self.length))
                    .min(self.length);
            }
        }
    }

    /// A key on a focused handle: one frame, with Shift one second, Home and
    /// End to the film's ends.
    pub fn key(&mut self, handle: Handle, key: ListKey, mods: KeyMods) -> Vec<Ask> {
        if self.saving {
            return Vec::new();
        }
        let step = if mods.shift { SHIFT_STEP } else { self.frame };
        let now = match handle {
            Handle::Start => self.start,
            Handle::End => self.end,
        };
        let to = match key {
            ListKey::Left | ListKey::Down => now.saturating_sub(step),
            ListKey::Right | ListKey::Up => now + step,
            ListKey::Home => Duration::ZERO,
            ListKey::End => self.length,
            _ => return Vec::new(),
        };
        self.move_handle(handle, to);
        self.seek_to_edge(handle)
    }

    fn seek_to_edge(&mut self, handle: Handle) -> Vec<Ask> {
        let edge = match handle {
            Handle::Start => self.start,
            Handle::End => self.end,
        };
        self.position = Some(edge);
        vec![Ask::Transport(PlaybackRequest::Seek(edge))]
    }

    /// Plays only the kept span: from its start when the player is outside
    /// it, and a second press pauses.
    pub fn toggle_play(&mut self, at: Option<Duration>) -> Vec<Ask> {
        if self.saving || self.length.is_zero() {
            return Vec::new();
        }
        if self.playing {
            self.playing = false;
            return vec![Ask::Transport(PlaybackRequest::Pause)];
        }
        self.playing = true;
        let inside = at.is_some_and(|at| at >= self.start && at < self.end);
        if inside {
            vec![Ask::Transport(PlaybackRequest::Play)]
        } else {
            self.position = Some(self.start);
            vec![
                Ask::Transport(PlaybackRequest::Seek(self.start)),
                Ask::Transport(PlaybackRequest::Play),
            ]
        }
    }

    /// The player's position: the playhead, and the end of the span stops.
    pub fn position(&mut self, at: Duration) -> Vec<Ask> {
        self.position = Some(at);
        if self.playing && at >= self.end {
            self.playing = false;
            self.position = Some(self.start);
            return vec![
                Ask::Transport(PlaybackRequest::Pause),
                Ask::Transport(PlaybackRequest::Seek(self.start)),
            ];
        }
        Vec::new()
    }

    /// The player ended or paused by itself.
    pub fn stopped(&mut self) {
        self.playing = false;
    }

    /// A press of the bar, the question or the play button.
    pub fn press(&mut self, control: Control) -> Vec<Ask> {
        if self.saving {
            return Vec::new();
        }
        match control {
            Control::SaveEdited => self.save(SaveChoice::Replace),
            Control::SaveBoth => self.save(SaveChoice::Copy),
            Control::Close => self.close_requested(),
            Control::Discard => vec![Ask::Close],
            _ => Vec::new(),
        }
    }

    pub fn pick(&mut self, pick: Pick) -> Vec<Ask> {
        match pick {
            Pick::Play => {
                let at = self.position;
                self.toggle_play(at)
            }
            Pick::Cancel => {
                self.cancel();
                Vec::new()
            }
        }
    }

    fn save(&mut self, choice: SaveChoice) -> Vec<Ask> {
        self.leaving = false;
        match self.span() {
            Ok(span) if !span.is_whole(self.length) => {}
            Ok(_) => return vec![Ask::Notice(TrimError::Unchanged.message_es(), true)],
            Err(error) => return vec![Ask::Notice(error.message_es(), true)],
        }
        self.saving = true;
        self.share = 0.0;
        let mut asks = Vec::new();
        if std::mem::take(&mut self.playing) {
            asks.push(Ask::Transport(PlaybackRequest::Pause));
        }
        asks.push(Ask::Save(choice));
        asks
    }

    /// The span a save was asked for.
    pub fn job(&self) -> Option<(PathBuf, Span)> {
        self.span().ok().map(|span| (self.path.clone(), span))
    }

    pub fn progress(&mut self, share: f64) {
        self.share = share.clamp(0.0, 1.0) as f32;
    }

    pub fn cancel(&mut self) {
        self.cancel.cancel();
    }

    /// The save landed (the file and what to say) or did not (what to say).
    pub fn finished(&mut self, outcome: Result<(PathBuf, String), String>) -> Vec<Ask> {
        self.saving = false;
        self.share = 0.0;
        self.cancel = CancellationToken::new();
        match outcome {
            Ok((_, message)) => vec![Ask::Notice(message, false)],
            Err(message) => vec![Ask::Notice(message, true)],
        }
    }

    pub fn close_requested(&mut self) -> Vec<Ask> {
        if self.saving {
            return Vec::new();
        }
        if self.is_edited() {
            self.leaving = true;
            Vec::new()
        } else {
            vec![Ask::Close]
        }
    }

    /// Escape: the question, then the trim.
    pub fn escape(&mut self) -> Vec<Ask> {
        if self.saving {
            return Vec::new();
        }
        if self.leaving {
            self.leaving = false;
            return vec![Ask::FocusRoom];
        }
        self.close_requested()
    }

    pub fn dismissed(&mut self) -> Vec<Ask> {
        self.leaving = false;
        vec![Ask::FocusRoom]
    }

    fn geometry(&self) -> Geometry {
        Geometry::new(self.width.get(), self.length)
    }

    /// The pointer on a handle or on the track.
    pub fn pointer(&mut self, target: Target, ev: &PointerEvent) -> Vec<Ask> {
        if self.saving || self.length.is_zero() || self.width.get() <= 0.0 {
            return Vec::new();
        }
        let geometry = self.geometry();
        match ev.phase {
            PointerPhase::Press if ev.button == Some(PointerButton::Left) => match target {
                Target::Handle(handle) => {
                    self.drag = Some(Drag::Handle {
                        handle,
                        grab: ev.pos.0,
                    });
                    Vec::new()
                }
                Target::Track => {
                    self.drag = Some(Drag::Scrub);
                    self.scrub(geometry.time_at(ev.pos.0))
                }
            },
            PointerPhase::Drag => match self.drag {
                Some(Drag::Handle { handle, grab }) => {
                    let rect = match handle {
                        Handle::Start => geometry.start_handle(self.start),
                        Handle::End => geometry.end_handle(self.end),
                    };
                    let edge = rect.x + ev.pos.0 - grab
                        + if handle == Handle::Start { HANDLE } else { 0.0 };
                    self.move_handle(handle, geometry.time_at(edge));
                    self.seek_to_edge(handle)
                }
                Some(Drag::Scrub) => self.scrub(geometry.time_at(ev.pos.0)),
                None => Vec::new(),
            },
            PointerPhase::Release | PointerPhase::Cancel => {
                self.drag = None;
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn scrub(&mut self, to: Duration) -> Vec<Ask> {
        self.position = Some(to);
        vec![Ask::Transport(PlaybackRequest::Seek(to))]
    }

    fn cursor(&self) -> CursorShape {
        match self.drag {
            Some(Drag::Handle { .. }) => CursorShape::EwResize,
            _ => CursorShape::Default,
        }
    }
}

pub fn spec_for(path: &std::path::Path) -> celestina_app_kit::window::SecondWindowSpec {
    celestina_app_kit::window::SecondWindowSpec {
        title: crate::editor_copy::window_title(&fluorita_core::displayed_name(path)),
        size: crate::edit::OPEN_SIZE,
        min_size: Some((MIN_WIDTH, crate::edit::MIN_HEIGHT)),
        input: celestina_app_kit::window::WindowInput::Controls,
    }
}
