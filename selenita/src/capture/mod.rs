//! The capture line: what to capture, after how long, where the picture goes,
//! and the camera that takes it (spec §5.2, lines 1 and 2).
//!
//! [`Capture`] holds the card's choices and the state of the capture under
//! way; it decides nothing the engine decides. A key press or a click is a
//! [`Reaction`]; the app turns a request into the engine's
//! [`Request`](selenita_engine::capture::Request) and the worker's reports
//! come back through [`Capture::report`]. The view is [`view`].

use std::{
    cell::{Cell, OnceCell},
    rc::Rc,
    time::Duration,
};

use celestina_app::{controls::segment_key, Key, Shortcut, UiEvent};
use celestina_paint::{Color, Theme};
use selenita_core::{target::DELAYS, Entry, TargetKind};
use selenita_engine::capture::{Action, CaptureError, Report, Request, ScreenOutput, Worker};
use selenita_engine::record::What;

use crate::copy;

pub mod view;

#[cfg(test)]
mod tests;

/// The shortcut ids: the digits 1, 2 and 3 choose the target, Enter and the
/// keypad's Enter capture.
pub const KEY_SCREEN: u16 = 1;
pub const KEY_WINDOW: u16 = 2;
pub const KEY_REGION: u16 = 3;
pub const KEY_CAPTURE: u16 = 4;
pub const KEY_CAPTURE_KEYPAD: u16 = 5;

/// The xkb keysyms of the keys: `1`, Return and the keypad's Enter.
const XKB_KEY_1: u32 = 0x31;
const XKB_KEY_RETURN: u32 = 0xff0d;
const XKB_KEY_KP_ENTER: u32 = 0xff8d;

/// The quarter-black veil slurp lays outside the region, `#RRGGBBAA`.
const SLURP_BACKGROUND: &str = "#00000040"; // style: allow colour in slurp's text form

/// `colour` as slurp reads it, `#RRGGBBAA`.
fn slurp_colour(colour: Color) -> String {
    let Color(r, g, b, a) = colour;
    let a = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
}

/// The keys of the line's controls.
pub fn target_key() -> Key {
    Key::named("selenita-target")
}

pub fn delay_key() -> Key {
    Key::named("selenita-delay")
}

pub fn output_key() -> Key {
    Key::named("selenita-output")
}

pub fn copy_key() -> Key {
    Key::named("selenita-copy")
}

pub fn save_key() -> Key {
    Key::named("selenita-save")
}

pub fn camera_key() -> Key {
    Key::named("selenita-camera")
}

/// The keys that work in the window: the digits and both Enters.
pub fn shortcuts() -> Vec<Shortcut> {
    let plain = |id, keysym| Shortcut {
        id,
        keysym,
        ctrl: false,
        shift: false,
        alt: false,
    };
    vec![
        plain(KEY_SCREEN, XKB_KEY_1),
        plain(KEY_WINDOW, XKB_KEY_1 + 1),
        plain(KEY_REGION, XKB_KEY_1 + 2),
        plain(KEY_CAPTURE, XKB_KEY_RETURN),
        plain(KEY_CAPTURE_KEYPAD, XKB_KEY_KP_ENTER),
    ]
}

/// What an event or a key did to the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reaction {
    /// Nothing the line owns.
    None,
    /// A choice changed: the window draws again.
    Changed,
    /// The camera was pressed: take the capture.
    Capture,
}

/// The queue to the engine's capture worker, which only exists once the loop
/// runs: the binary's setup connects it.
#[derive(Clone, Default)]
pub struct Queue {
    worker: Rc<OnceCell<Worker>>,
}

impl Queue {
    /// Called once by the setup of `run`.
    pub fn connect(&self, worker: Worker) {
        // Set once, here: it cannot be set already.
        let _ = self.worker.set(worker);
    }

    /// Queues `request`.
    ///
    /// # Errors
    ///
    /// [`CaptureError::WorkerGone`] before the worker runs or after it ended.
    pub fn send(&self, request: Request) -> Result<(), CaptureError> {
        self.worker
            .get()
            .ok_or(CaptureError::WorkerGone)
            .and_then(|worker| worker.capture(request))
    }

    fn worker(&self) -> Result<&Worker, CaptureError> {
        self.worker.get().ok_or(CaptureError::WorkerGone)
    }

    /// Adds a published recording to the history.
    ///
    /// # Errors
    ///
    /// [`CaptureError::WorkerGone`] before the worker runs or after it ended.
    pub fn push(&self, entry: Entry) -> Result<(), CaptureError> {
        self.worker()?.push(entry)
    }

    /// Hands the worker a file another application handed back, by its key.
    ///
    /// # Errors
    ///
    /// [`CaptureError::WorkerGone`] before the worker runs or after it ended.
    pub fn adopt(&self, key: String) -> Result<(), CaptureError> {
        self.worker()?.adopt(key)
    }

    /// Shows the corner preview of the capture `key` names.
    ///
    /// # Errors
    ///
    /// [`CaptureError::WorkerGone`] before the worker runs or after it ended.
    pub fn show(&self, key: String) -> Result<(), CaptureError> {
        self.worker()?.show(key)
    }

    /// Hands the file `key` names to Fluorita's editor.
    ///
    /// # Errors
    ///
    /// [`CaptureError::WorkerGone`] before the worker runs or after it ended.
    pub fn edit(&self, key: String) -> Result<(), CaptureError> {
        self.worker()?.edit(key)
    }

    /// Does `action` to the history's entry `id`.
    ///
    /// # Errors
    ///
    /// [`CaptureError::WorkerGone`] before the worker runs or after it ended.
    pub fn act(&self, action: Action, id: String) -> Result<(), CaptureError> {
        self.worker()?.act(action, id)
    }
}

/// The capture card's choices and the state of the capture under way.
#[derive(Clone, Debug)]
pub struct Capture {
    kind: TargetKind,
    /// The delay in seconds, one of [`DELAYS`].
    delay: u32,
    to_clipboard: bool,
    to_file: bool,
    /// The output a screen capture takes; empty for every output.
    output: String,
    /// The enabled outputs' names, left to right.
    outputs: Vec<String>,
    /// A capture is under way: the camera is off.
    busy: bool,
    /// Seconds left before the picture, while a delay runs.
    left: Option<u32>,
    /// The region selector's border: the theme's accent. A key binding's
    /// launch has no frame, so it starts from the stored look.
    accent: Cell<Color>,
}

impl Default for Capture {
    fn default() -> Self {
        Capture {
            kind: TargetKind::Screen,
            delay: 0,
            to_clipboard: true,
            to_file: true,
            output: String::new(),
            outputs: Vec::new(),
            busy: false,
            left: None,
            accent: Cell::new(Theme::dark().accent),
        }
    }
}

impl Capture {
    pub fn kind(&self) -> TargetKind {
        self.kind
    }

    /// The delay in seconds.
    pub fn delay(&self) -> u32 {
        self.delay
    }

    /// The accent the next region selector is drawn in.
    pub fn set_accent(&self, accent: Color) {
        self.accent.set(accent);
    }

    /// Whether the picture goes to the clipboard: the person's choice, and
    /// always for a window, which niri copies itself.
    pub fn copies(&self) -> bool {
        self.to_clipboard || self.kind == TargetKind::Window
    }

    /// Whether the copy switch is fixed: a window's copy is niri's.
    pub fn copy_is_fixed(&self) -> bool {
        self.kind == TargetKind::Window
    }

    pub fn saves(&self) -> bool {
        self.to_file
    }

    /// The enabled outputs' names.
    pub fn outputs(&self) -> &[String] {
        &self.outputs
    }

    /// The chosen output's place in the outputs line, whose first segment is
    /// every output.
    pub fn selected_output(&self) -> usize {
        self.outputs
            .iter()
            .position(|name| *name == self.output)
            .map_or(0, |at| at + 1)
    }

    /// The seconds left, while a delay runs.
    pub fn seconds_left(&self) -> Option<u32> {
        self.left
    }

    /// Whether a capture is under way.
    pub fn is_busy(&self) -> bool {
        self.busy
    }

    /// Why the camera is off, if it is: a capture is under way, or the
    /// picture would go nowhere. A window always has a destination.
    pub fn why_off(&self) -> Option<CaptureError> {
        if self.busy {
            Some(CaptureError::Busy)
        } else if !self.copies() && !self.to_file {
            Some(CaptureError::NoDestination)
        } else {
            None
        }
    }

    /// Chooses what to capture; whether it was another target.
    pub fn choose(&mut self, kind: TargetKind) -> bool {
        let changed = kind != self.kind;
        self.kind = kind;
        changed
    }

    fn choose_delay(&mut self, index: usize) -> bool {
        let Some(seconds) = DELAYS.get(index).copied() else {
            return false;
        };
        let changed = seconds != self.delay;
        self.delay = seconds;
        changed
    }

    fn choose_output(&mut self, index: usize) -> bool {
        let name = match index.checked_sub(1) {
            None => String::new(),
            Some(at) => match self.outputs.get(at) {
                Some(name) => name.clone(),
                None => return false,
            },
        };
        let changed = name != self.output;
        self.output = name;
        changed
    }

    /// The reaction to one event of the window.
    pub fn event(&mut self, ev: &UiEvent) -> Reaction {
        let (UiEvent::Click(key) | UiEvent::Activate(key)) = ev else {
            return Reaction::None;
        };
        let key = *key;
        if let Some(index) = segment_of(target_key(), TargetKind::ALL.len(), key) {
            return changed(
                TargetKind::ALL
                    .get(index)
                    .is_some_and(|kind| self.choose(*kind)),
            );
        }
        if let Some(index) = segment_of(delay_key(), DELAYS.len(), key) {
            return changed(self.choose_delay(index));
        }
        if let Some(index) = segment_of(output_key(), self.outputs.len() + 1, key) {
            return changed(self.choose_output(index));
        }
        if key == copy_key() && !self.copy_is_fixed() {
            self.to_clipboard = !self.to_clipboard;
            return Reaction::Changed;
        }
        if key == save_key() {
            self.to_file = !self.to_file;
            return Reaction::Changed;
        }
        if key == camera_key() {
            return Reaction::Capture;
        }
        Reaction::None
    }

    /// The reaction to a shortcut of [`shortcuts`].
    pub fn shortcut(&mut self, id: u16) -> Reaction {
        match id {
            KEY_SCREEN => changed(self.choose(TargetKind::Screen)),
            KEY_WINDOW => changed(self.choose(TargetKind::Window)),
            KEY_REGION => changed(self.choose(TargetKind::Region)),
            KEY_CAPTURE | KEY_CAPTURE_KEYPAD => Reaction::Capture,
            _ => Reaction::None,
        }
    }

    /// The engine's request for the choices made; `binding` when a key
    /// binding asked for it, which takes the focused output instead.
    ///
    /// # Errors
    ///
    /// Why the camera is off: [`CaptureError::Busy`] or
    /// [`CaptureError::NoDestination`].
    pub fn request(&self, binding: bool) -> Result<Request, CaptureError> {
        if let Some(why) = self.why_off() {
            return Err(why);
        }
        let output = if binding {
            ScreenOutput::Focused {
                fallback: self.output.clone(),
            }
        } else {
            ScreenOutput::Chosen(self.output.clone())
        };
        Ok(Request {
            kind: self.kind,
            output,
            delay: Duration::from_secs(u64::from(self.delay)),
            to_clipboard: self.to_clipboard,
            to_file: self.to_file,
            accent: slurp_colour(self.accent.get()),
            background: SLURP_BACKGROUND.to_owned(),
            stem: copy::FILE_STEM.to_owned(),
        })
    }

    /// The area a recording drags out, with the selector's colours.
    #[must_use]
    pub fn record_region(&self) -> What {
        What::Region {
            accent: slurp_colour(self.accent.get()),
            background: SLURP_BACKGROUND.to_owned(),
        }
    }

    /// A capture was queued.
    pub fn begin(&mut self) {
        self.busy = true;
    }

    /// The capture ended, or never started.
    pub fn end(&mut self) {
        self.busy = false;
        self.left = None;
    }

    /// What a report of the capture worker changes; true when the line looks
    /// different. The other reports are the history's and the preview's.
    pub fn report(&mut self, report: &Report) -> bool {
        match report {
            Report::Countdown(left) => {
                self.left = (*left > 0).then_some(*left);
                true
            }
            Report::Outputs(names) => {
                self.outputs.clone_from(names);
                if !self.outputs.contains(&self.output) {
                    self.output.clear();
                }
                true
            }
            Report::Captured(_) | Report::Cancelled | Report::CaptureFailed(_) => {
                self.end();
                true
            }
            _ => false,
        }
    }
}

fn changed(did: bool) -> Reaction {
    if did {
        Reaction::Changed
    } else {
        Reaction::None
    }
}

/// The segment of the control keyed `base` (with `count` segments) that `key`
/// names.
fn segment_of(base: Key, count: usize, key: Key) -> Option<usize> {
    (0..count).find(|index| segment_key(&base, *index) == key)
}
