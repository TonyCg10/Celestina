//! The corner preview (spec §5.2): after a capture saved to a file and after
//! a finished recording, the result shows in a small glass layer at the
//! bottom right of the focused output.
//!
//! [`Preview`] is the whole state: what is shown, the five seconds' clock
//! with its pause, the pointer, the error line and the phase of the in and
//! out motion. It decides nothing about the window: a key press, a click or
//! a report of the engine's worker is an event it answers with [`Ask`]s,
//! which the app turns into layer, worker and drag calls, so the whole
//! behaviour is tested without a window. The view is [`view::layer`].

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use celestina_app::{
    controls::{ImageHandle, ThumbState},
    ImageCx, Key, LayerId, LayerOutput, LayerSpec, UiEvent,
};
use celestina_app::{Anchoring, Margin};
use celestina_core::{file_uri, pathkey};
use celestina_tokens::generated::spacing;
use celestina_ui::MotionMs;
use selenita_core::EntryKind;
use selenita_engine::{capture::Report, preview::Preview as Published};

pub mod view;

#[cfg(test)]
mod tests;

/// The layer's width, logical px, and the bounds of its height. Token
/// candidates: the approved preview's sizes; no token names them.
pub const WIDTH: f32 = 240.0;
pub const LOWEST_HEIGHT: f32 = 140.0;
pub const HIGHEST_HEIGHT: f32 = 240.0;

/// Height over width of what a recording without a poster shows: the
/// screen's usual shape (the Qt build's fallback). Token candidate.
pub const FALLBACK_ASPECT: f64 = 9.0 / 16.0;

/// The distance from the output's bottom and right edges (`spacing.xxl`).
pub const MARGIN: f32 = spacing::XXL; // style: allow fixed layer placement

/// How long the preview stays with nobody on it. Token candidate: the
/// approved preview's five seconds.
pub const HOLD: Duration = Duration::from_secs(5);

/// What a drag offers: the file, as a copy.
pub const DRAG_MIME: &str = "text/uri-list";

/// The card, the node a click edits and a drag carries.
pub fn card_key() -> Key {
    Key::named("selenita-preview-card")
}

/// The × button.
pub fn close_key() -> Key {
    Key::named("selenita-preview-close")
}

/// The layer's height for a picture of `aspect` (height over width): the
/// width times the aspect, kept within the bounds. No aspect is the
/// screen's usual shape.
pub fn height_for(aspect: Option<f64>) -> u32 {
    let aspect = aspect
        .filter(|aspect| aspect.is_finite() && *aspect > 0.0)
        .unwrap_or(FALLBACK_ASPECT);
    let height = (f64::from(WIDTH) * aspect).round();
    height.clamp(f64::from(LOWEST_HEIGHT), f64::from(HIGHEST_HEIGHT)) as u32
}

/// What the preview asks of the app.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Open the layer as `LayerSpec` says, then tell [`Preview::opened`] its
    /// id.
    Open(LayerSpec),
    /// Close the layer: `None` when the app never told its id.
    Close(Option<LayerId>),
    /// Hand the file (its path key) to Fluorita through the worker's
    /// `edit(key)`; the answer comes back as a [`Report`]. When the worker
    /// cannot be reached, tell [`Preview::edit_failed`].
    Edit(String),
    /// Start the drag from the card: `AppCx::start_drag(key, mime, bytes)`.
    Drag {
        key: Key,
        mime: &'static str,
        bytes: Vec<u8>,
    },
    /// Decode `path` for a frame of `size` logical px (covering it) and give
    /// the uploaded picture back with [`Preview::picture_loaded`]. A newer
    /// `serial` drops the older one.
    Load {
        serial: u64,
        path: PathBuf,
        size: (u32, u32),
    },
    /// The layer looks different: draw it again.
    Redraw,
}

/// Where the in and out motion is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Entering(Instant),
    Shown,
    Leaving(Instant),
}

/// What is on screen.
#[derive(Debug)]
struct Current {
    published: Published,
    height: u32,
    phase: Phase,
    /// The time the five seconds run counted, since the last time they
    /// started over.
    held_for: Duration,
    /// The time of the last tick.
    last: Instant,
    /// The pointer is over the card, or over the ×.
    over_card: bool,
    over_close: bool,
    /// A drag from the card is under way.
    dragging: bool,
    /// The file went to the worker and no answer came yet.
    editing: bool,
    /// Why Fluorita did not open, in Spanish; it stays until the preview is
    /// closed.
    error: Option<String>,
    picture: ThumbState,
    serial: u64,
    /// How far in the motion is, 0 (away) to 1 (in its place).
    progress: f32,
}

impl Current {
    /// Whether the five seconds stand still: the pointer or a drag holds the
    /// preview, the file is on its way to Fluorita, or an error waits to be
    /// read.
    fn held(&self) -> bool {
        self.over_card || self.over_close || self.dragging || self.editing || self.error.is_some()
    }

    /// The picture or poster to decode: a recording without a poster has
    /// none.
    fn source(&self) -> Option<&Path> {
        match self.published.kind {
            EntryKind::Screenshot => Some(&self.published.path),
            EntryKind::Recording => self.published.poster.as_deref(),
        }
    }
}

/// The corner preview's state.
#[derive(Debug)]
pub struct Preview {
    current: Option<Current>,
    layer: Option<LayerId>,
    output: LayerOutput,
    next_serial: u64,
    /// The theme's ladder, as the last tick's window gave it.
    motion: MotionMs,
    /// Handles to give back to the painter at the next [`Preview::images`].
    to_release: Vec<ImageHandle>,
}

impl Default for Preview {
    fn default() -> Self {
        Preview {
            current: None,
            layer: None,
            output: LayerOutput::Focused,
            next_serial: 0,
            to_release: Vec::new(),
            motion: celestina_paint::Theme::dark().motion,
        }
    }
}

impl Preview {
    /// Chooses the output the layer opens on; the compositor's focused one
    /// until then.
    pub fn set_output(&mut self, output: LayerOutput) {
        self.output = output;
    }

    /// Whether a result is on screen (or leaving it).
    pub fn is_open(&self) -> bool {
        self.current.is_some()
    }

    /// The file shown.
    pub fn path(&self) -> Option<&Path> {
        self.current.as_ref().map(|c| c.published.path.as_path())
    }

    /// What the engine published for it.
    pub fn published(&self) -> Option<&Published> {
        self.current.as_ref().map(|c| &c.published)
    }

    /// The layer's height, while something is shown.
    pub fn height(&self) -> Option<u32> {
        self.current.as_ref().map(|c| c.height)
    }

    /// The error line, while there is one.
    pub fn error(&self) -> Option<&str> {
        self.current.as_ref().and_then(|c| c.error.as_deref())
    }

    /// Whether the pointer or a drag holds the preview.
    pub fn is_held(&self) -> bool {
        self.current.as_ref().is_some_and(Current::held)
    }

    /// The share of the five seconds left, 1 to 0; `None` while the
    /// preview is held (no line is drawn then).
    pub fn hold_left(&self) -> Option<f32> {
        let current = self.current.as_ref()?;
        if current.held() {
            return None;
        }
        Some((1.0 - current.held_for.as_secs_f32() / HOLD.as_secs_f32()).clamp(0.0, 1.0))
    }

    /// How far in the motion is, 0 (away) to 1 (in its place); under
    /// reduced motion always 1.
    pub fn progress(&self) -> f32 {
        self.current.as_ref().map_or(0.0, |c| c.progress)
    }

    /// Whether the frame is on its way out.
    pub fn leaving(&self) -> bool {
        self.current
            .as_ref()
            .is_some_and(|c| matches!(c.phase, Phase::Leaving(_)))
    }

    /// How the picture is: loading, ready or unreadable. A recording
    /// without a poster is `Failed`: the film glyph stands for it.
    pub fn picture(&self) -> ThumbState {
        self.current
            .as_ref()
            .map_or(ThumbState::Loading, |c| c.picture)
    }

    /// Whether `id` is the preview's layer.
    pub fn owns(&self, id: LayerId) -> bool {
        self.layer == Some(id)
    }

    /// The layer the app opened for an [`Ask::Open`].
    pub fn opened(&mut self, id: LayerId) {
        self.layer = Some(id);
    }

    /// Whether the motion or the clock moves: the layer asks for a frame
    /// after each frame while it does.
    pub fn is_moving(&self) -> bool {
        self.current
            .as_ref()
            .is_some_and(|c| !matches!(c.phase, Phase::Shown) || (!c.held() && c.held_for < HOLD))
    }

    fn layer_spec(&self, height: u32) -> LayerSpec {
        LayerSpec {
            output: self.output.clone(),
            anchors: Anchoring::BottomRight,
            margins: Margin {
                top: 0,
                right: MARGIN as i32,
                bottom: MARGIN as i32,
                left: 0,
            },
            size: (WIDTH as u32, height),
            blur: true,
        }
    }

    /// Shows `published` from the start, replacing what is on screen: its
    /// five seconds and its entry start again, the error goes. A new height
    /// needs a new layer.
    pub fn show(&mut self, published: Published, now: Instant) -> Vec<Ask> {
        let height = height_for(published.aspect);
        let mut asks = Vec::new();
        let reopen = self.current.as_ref().is_some_and(|c| c.height != height);
        if reopen {
            asks.push(Ask::Close(self.layer.take()));
        }
        if reopen || self.current.is_none() {
            asks.push(Ask::Open(self.layer_spec(height)));
        }
        if let Some(old) = self.current.take() {
            if let ThumbState::Ready(handle) = old.picture {
                self.to_release.push(handle);
            }
        }
        self.next_serial += 1;
        let mut current = Current {
            published,
            height,
            phase: Phase::Entering(now),
            held_for: Duration::ZERO,
            last: now,
            over_card: false,
            over_close: false,
            dragging: false,
            editing: false,
            error: None,
            picture: ThumbState::Loading,
            serial: self.next_serial,
            progress: 0.0,
        };
        match current.source().map(Path::to_path_buf) {
            Some(path) => asks.push(Ask::Load {
                serial: current.serial,
                path,
                size: (
                    view::frame_size(height).0 as u32,
                    view::frame_size(height).1 as u32,
                ),
            }),
            None => current.picture = ThumbState::Failed,
        }
        self.current = Some(current);
        asks.push(Ask::Redraw);
        asks
    }

    /// Starts the exit: the ×, the five seconds or a hand-off that went
    /// through.
    fn dismiss(&mut self, now: Instant) {
        if let Some(current) = &mut self.current {
            if !matches!(current.phase, Phase::Leaving(_)) {
                current.phase = Phase::Leaving(now);
            }
        }
    }

    /// Takes the window's duration ladder.
    pub fn set_motion(&mut self, ladder: MotionMs) {
        self.motion = ladder;
    }

    /// Advances the motion and the five seconds to `now`; under `reduced`
    /// motion nothing moves: the entry is done and the exit ends at once.
    pub fn tick(&mut self, now: Instant, reduced: bool) -> Vec<Ask> {
        let ladder = self.motion;
        let Some(current) = &mut self.current else {
            return Vec::new();
        };
        let elapsed = now.saturating_duration_since(current.last);
        current.last = now;
        if matches!(current.phase, Phase::Shown | Phase::Entering(_)) && !current.held() {
            current.held_for += elapsed;
        }
        if current.held_for >= HOLD
            && !current.editing
            && !matches!(current.phase, Phase::Leaving(_))
        {
            current.phase = Phase::Leaving(now);
        }
        let fraction = |since: Instant, over: Duration| {
            if reduced {
                1.0
            } else {
                (now.saturating_duration_since(since).as_secs_f32() / over.as_secs_f32()).min(1.0)
            }
        };
        match current.phase {
            Phase::Entering(since) => {
                // The frame fades and sharpens in by the tree's own swap
                // (`View::fades_in`); this only times when it is in.
                current.progress = 1.0;
                if fraction(since, ladder.normal_time()) >= 1.0 {
                    current.phase = Phase::Shown;
                }
                vec![Ask::Redraw]
            }
            Phase::Shown => {
                current.progress = 1.0;
                if current.held() || current.held_for >= HOLD {
                    Vec::new()
                } else {
                    vec![Ask::Redraw]
                }
            }
            Phase::Leaving(since) => {
                let done = fraction(since, ladder.exit_time());
                current.progress = 1.0 - done;
                if done >= 1.0 {
                    if let Some(old) = self.current.take() {
                        if let ThumbState::Ready(handle) = old.picture {
                            self.to_release.push(handle);
                        }
                    }
                    return vec![Ask::Close(self.layer.take())];
                }
                vec![Ask::Redraw]
            }
        }
    }

    /// The reaction to one event of the layer.
    pub fn event(&mut self, ev: &UiEvent, now: Instant) -> Vec<Ask> {
        let Some(current) = &mut self.current else {
            return Vec::new();
        };
        match ev {
            UiEvent::HoverChanged(key, over) if *key == card_key() => {
                current.over_card = *over;
                self.after_hold_change()
            }
            UiEvent::HoverChanged(key, over) if *key == close_key() => {
                current.over_close = *over;
                self.after_hold_change()
            }
            UiEvent::Click(key) if *key == close_key() => {
                self.dismiss(now);
                vec![Ask::Redraw]
            }
            UiEvent::Click(key) if *key == card_key() => {
                if current.editing || matches!(current.phase, Phase::Leaving(_)) {
                    return Vec::new();
                }
                current.editing = true;
                current.error = None;
                vec![
                    Ask::Edit(pathkey::encode(&current.published.path)),
                    Ask::Redraw,
                ]
            }
            UiEvent::DragStart(key) if *key == card_key() => {
                let Some(uri) = file_uri::from_path(&current.published.path) else {
                    return Vec::new();
                };
                current.dragging = true;
                vec![Ask::Drag {
                    key: *key,
                    mime: DRAG_MIME,
                    bytes: format!("{uri}\r\n").into_bytes(),
                }]
            }
            UiEvent::DragEnded { key, .. } if *key == card_key() => {
                current.dragging = false;
                self.after_hold_change()
            }
            _ => Vec::new(),
        }
    }

    /// The pointer or a drag left: the five seconds start over.
    fn after_hold_change(&mut self) -> Vec<Ask> {
        if let Some(current) = &mut self.current {
            if !current.held() {
                current.held_for = Duration::ZERO;
            }
        }
        vec![Ask::Redraw]
    }

    /// The hand-off could not be asked of the worker.
    pub fn edit_failed(&mut self, message: String) -> Vec<Ask> {
        match &mut self.current {
            Some(current) => {
                current.editing = false;
                current.error = Some(message);
                vec![Ask::Redraw]
            }
            None => Vec::new(),
        }
    }

    /// What a report of the capture worker changes: a result to show, the
    /// answer to a hand-off. The other reports are not the preview's.
    pub fn report(&mut self, report: &Report, now: Instant) -> Vec<Ask> {
        match report {
            Report::Preview(published) => self.show(published.clone(), now),
            Report::Edited => {
                if self.current.as_ref().is_some_and(|c| c.editing) {
                    if let Some(current) = &mut self.current {
                        current.editing = false;
                    }
                    self.dismiss(now);
                    vec![Ask::Redraw]
                } else {
                    Vec::new()
                }
            }
            Report::EditFailed { key, message } => {
                let ours = self
                    .current
                    .as_ref()
                    .is_some_and(|c| pathkey::encode(&c.published.path) == *key);
                if ours {
                    self.edit_failed(message.clone())
                } else {
                    Vec::new()
                }
            }
            _ => Vec::new(),
        }
    }

    /// The picture [`Ask::Load`] asked for, loaded (or failed). One that is
    /// not the latest is given back at the next [`Preview::images`].
    pub fn picture_loaded(&mut self, serial: u64, picture: ThumbState) {
        match &mut self.current {
            Some(current) if current.serial == serial => current.picture = picture,
            _ => {
                if let ThumbState::Ready(handle) = picture {
                    self.to_release.push(handle);
                }
            }
        }
    }

    /// Before each frame ([`celestina_app::App::images`]): gives back the
    /// pictures no longer shown.
    pub fn images(&mut self, cx: &mut ImageCx<'_>) {
        for handle in self.to_release.drain(..) {
            cx.release(handle);
        }
    }
}
