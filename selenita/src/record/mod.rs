//! The recording line: the round record button (R), the clock or the note
//! beside it, the sound switch and the last recording (spec §5.2, lines 3
//! and 4).
//!
//! [`Recording`] holds what the engine's recording worker reported and the
//! sound choice; the worker decides every transition. A key press or a click
//! is a [`Reaction`]; the app turns a toggle into the worker's [`Job`] and
//! the worker's reports come back through [`Recording::report`]. The view is
//! [`view`].

use std::{cell::OnceCell, rc::Rc};

use celestina_app::{Key, Shortcut, UiEvent};
use selenita_core::{record::State, Entry};
use selenita_engine::record::{RecordError, Report, Request, Worker};

use crate::{bus::Snapshot, copy};

pub mod view;

#[cfg(test)]
mod tests;

/// The shortcut id of R, after the capture line's.
pub const KEY_RECORD: u16 = 6;

/// The xkb keysym of `r`.
const XKB_KEY_R: u32 = 0x72;

/// The keys of the line's controls.
pub fn record_key() -> Key {
    Key::named("selenita-record")
}

pub fn sound_key() -> Key {
    Key::named("selenita-sound")
}

pub fn open_last_key() -> Key {
    Key::named("selenita-last-recording-open")
}

/// R, which starts and stops a recording.
pub fn shortcut() -> Shortcut {
    Shortcut {
        id: KEY_RECORD,
        keysym: XKB_KEY_R,
        ctrl: false,
        shift: false,
        alt: false,
    }
}

/// What the app asks of the recording worker.
#[derive(Clone, Debug)]
pub enum Job {
    /// Start with this request, or stop the recording under way.
    Toggle(Request),
    Stop,
    Pause,
    Resume,
    /// Stop and delete the segments without joining them.
    Discard,
}

/// What an event or a key did to the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reaction {
    /// Nothing the line owns.
    None,
    /// A choice changed: the window draws again.
    Changed,
    /// The record button was pressed: start, or stop.
    Toggle,
    /// Open the last recording in Fluorita.
    OpenLast,
}

/// What the line says beside the record button.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    /// The seconds recorded.
    Clock(u32),
    /// The seconds recorded, paused.
    Paused(u32),
    /// The portal's dialog waits for the person.
    Portal,
    /// The file is being finished.
    Finishing,
    /// The host lacks this element: recording is off.
    Missing(String),
}

/// The queue to the recording worker, which only exists once the loop runs:
/// the binary's setup connects it.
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

    /// Hands `job` to the worker.
    ///
    /// # Errors
    ///
    /// [`RecordError::WorkerGone`] before the worker runs or after it ended.
    pub fn send(&self, job: Job) -> Result<(), RecordError> {
        let worker = self.worker.get().ok_or(RecordError::WorkerGone)?;
        match job {
            Job::Toggle(request) => worker.toggle(request),
            Job::Stop => worker.stop(),
            Job::Pause => worker.pause(),
            Job::Resume => worker.resume(),
            Job::Discard => worker.discard(),
        }
    }
}

/// The recording line's state, as the worker reported it.
#[derive(Clone, Debug)]
pub struct Recording {
    state: State,
    /// Whole seconds recorded, pauses excluded.
    elapsed: u32,
    /// What the host lacks to record, if anything.
    missing: Option<String>,
    /// The system's sound too.
    audio: bool,
    /// The last recording published by this window.
    last: Option<Entry>,
}

impl Default for Recording {
    fn default() -> Self {
        Recording {
            state: State::Idle,
            elapsed: 0,
            missing: None,
            audio: false,
            last: None,
        }
    }
}

impl Recording {
    /// The state the worker reported last, `failed` included.
    pub fn state(&self) -> State {
        self.state
    }

    pub fn elapsed(&self) -> u32 {
        self.elapsed
    }

    pub fn audio(&self) -> bool {
        self.audio
    }

    pub fn last(&self) -> Option<&Entry> {
        self.last.as_ref()
    }

    /// What the bus publishes.
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            state: self.state,
            elapsed: self.elapsed,
        }
    }

    /// Whether a recording is under way, from the portal's dialog to the
    /// finished file.
    pub fn is_under_way(&self) -> bool {
        matches!(
            self.state,
            State::Preparing | State::Recording | State::Paused | State::Stopping
        )
    }

    /// Whether the record button stops (a red square) rather than starts.
    pub fn stops(&self) -> bool {
        matches!(self.state, State::Recording | State::Paused)
    }

    /// Whether the sound switch is fixed: a recording's sound is chosen at
    /// its start.
    pub fn sound_is_fixed(&self) -> bool {
        self.is_under_way()
    }

    /// Whether the record button works: the host has what recording needs,
    /// and no portal wait or finish is under way.
    pub fn can_toggle(&self) -> bool {
        if self.stops() {
            return true;
        }
        self.missing.is_none() && !self.is_under_way()
    }

    /// What the line says beside the button, if anything.
    pub fn note(&self) -> Option<Note> {
        match self.state {
            State::Recording => Some(Note::Clock(self.elapsed)),
            State::Paused => Some(Note::Paused(self.elapsed)),
            State::Preparing => Some(Note::Portal),
            State::Stopping => Some(Note::Finishing),
            State::Idle | State::Failed => self.missing.clone().map(Note::Missing),
        }
    }

    /// The worker's request for a start with the line's choices; `focused`
    /// records the monitor niri has focused, without the portal's dialog.
    pub fn request(&self, focused: bool) -> Request {
        Request {
            audio: self.audio,
            stem: copy::RECORDING_STEM.to_owned(),
            focused,
        }
    }

    /// The reaction to one event of the window.
    pub fn event(&mut self, ev: &UiEvent) -> Reaction {
        let (UiEvent::Click(key) | UiEvent::Activate(key)) = ev else {
            return Reaction::None;
        };
        let key = *key;
        if key == record_key() {
            return self.toggle();
        }
        if key == sound_key() && !self.sound_is_fixed() {
            self.audio = !self.audio;
            return Reaction::Changed;
        }
        if key == open_last_key() && self.last.is_some() {
            return Reaction::OpenLast;
        }
        Reaction::None
    }

    /// The reaction to a shortcut: R toggles.
    pub fn shortcut(&mut self, id: u16) -> Reaction {
        if id == KEY_RECORD {
            self.toggle()
        } else {
            Reaction::None
        }
    }

    fn toggle(&self) -> Reaction {
        if self.can_toggle() {
            Reaction::Toggle
        } else {
            Reaction::None
        }
    }

    /// What a report of the worker changes; true when the line looks
    /// different. A failure is said by the app's notice.
    pub fn report(&mut self, report: &Report) -> bool {
        match report {
            Report::Missing(element) => {
                self.missing = element.map(str::to_owned);
                true
            }
            Report::State(state) => {
                let changed = *state != self.state;
                self.state = *state;
                changed
            }
            Report::Elapsed(seconds) => {
                let changed = *seconds != self.elapsed;
                self.elapsed = *seconds;
                changed
            }
            Report::Finished(entry) => {
                self.last = Some(entry.clone());
                true
            }
            Report::Started(_)
            | Report::Paused(_)
            | Report::Discarded
            | Report::Cancelled
            | Report::Failed(_) => false,
        }
    }
}

/// Whole seconds as the clock shows them: `m:ss`, then `h:mm:ss`, as the
/// preview reads a recording's length.
pub fn clock(seconds: u32) -> String {
    selenita_core::poster::clock_text(std::time::Duration::from_secs(u64::from(seconds)))
}
