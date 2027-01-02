//! The application: one window with a top bar, the tool card and the
//! history, a single instance on the session bus and the launch a key binding
//! asks for.
//!
//! The loop's work goes through [`Selenita::react`], which answers the
//! [`Effect`]s a message asks of the window; [`App::message`] only applies
//! them, so the window's decisions are tested without a window.
//!
//! The bus interface `Selenita1` ([`bus`](crate::bus)) is served in
//! [`claim`] beside the shared hand-off, and a key binding's request reaches
//! a running instance through [`forward`].

use std::{
    io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use celestina_app::ScrollState;
use celestina_app::{
    activation::{self, Handoff},
    controls,
    mode::Mode,
    pictures::Loader,
    scroll_area, topbar, App, AppCx, ImageCx, Key, LayerId, Notice, NoticeKind, TickCx, UiEvent,
    View, ViewCx, WindowOptions,
};
use celestina_app_pieces::{self as pieces, Confirm};
use celestina_core::{
    activation::{Activatable, ActivationError, ActivationName, Owner},
    pathkey,
    xdg::{self, PrivateDirError},
};
use celestina_paint::{Color, IconThemes, Theme};
use celestina_tokens::generated::control;
use celestina_ui::view;
use selenita_core::{record, Entry, TargetKind};
use selenita_engine::record::What;
use selenita_engine::{
    capture::{Action, Report, Request},
    flags::Launch,
    record::Report as RecordReport,
};
use taffy::LengthPercentage;
use thiserror::Error;

use crate::{
    bus::{self, Inbox, Publisher},
    capture::{self, view as capture_view, Capture, Queue, Reaction},
    copy,
    history::{self, view as history_view, History},
    preview::{self, Ask, Preview},
    record::{self as recording, view as record_view, Job, Recording},
};

/// Selenita's bus name and app id, the suite's shared constant.
pub const NAME: ActivationName = celestina_core::activation::SELENITA;

/// [`NAME`] as a string, for the window's app id and the bus calls.
pub const BUS_NAME: &str = NAME.0;

/// The environment variable that selects the engine's fakes (no tool runs,
/// no portal is asked, no file is written outside the run's own folders).
pub const FAKE_VARIABLE: &str = "SELENITA_FAKE";

/// The prefix of the keys the window's nodes carry.
pub const PREFIX: &str = "selenita";

/// The size the window opens at and the smallest it takes. Token candidates:
/// no token names a window size.
const OPEN_SIZE: (u32, u32) = (560, 620);
const MIN_SIZE: (u32, u32) = (420, 420);

/// The tool card's dividers; each line's content is its tallest control, the
/// round buttons or the theme's capsule (see [`Selenita::history_room`]).
const DIVIDER: f32 = 1.0;
/// The history's label over its card.
const LABEL_HEIGHT: f32 = 14.0;

/// The page under the title bar, which scrolls in a short window.
pub fn page_key() -> Key {
    Key::named("selenita-page")
}

/// What the sources of the loop send to it: the hand-off, and this launch's
/// own request.
#[derive(Debug)]
pub enum Message {
    /// A second launch asked this window to come forward.
    Activate,
    /// The hand-off carried files: Selenita opens none, so nothing happens.
    Ignored,
    /// This launch's request, once the loop runs: a capture or a recording a
    /// key binding asked for.
    Launch(Launch),
    /// A report of the engine's capture worker: the countdown, the outputs,
    /// the end of a capture, the history. The preview's reports come
    /// through here too, for its chunk.
    Capture(Report),
    /// A thumbnail was decoded: the window draws a frame that uploads it.
    Pictures,
    /// A report of the engine's recording worker: its state, the seconds
    /// recorded, the published file.
    Record(RecordReport),
    /// A request of `org.celestina.Selenita1`.
    Bus(bus::Request),
}

/// What the window is asked to do after a message, in order.
#[derive(Debug)]
pub enum Effect {
    /// Create the window if it has none.
    ShowWindow,
    /// Ask the compositor to focus the window.
    Raise,
    /// Build and paint the view again.
    Redraw,
    /// Queue this capture on the engine's worker.
    Capture(Request),
    /// Say this, in Spanish, in the window's error notice.
    Notice(String),
    /// Hand this to the engine's recording worker.
    Record(Job),
    /// A recording was published: it joins the history.
    PushEntry(Entry),
    /// A file handed back by its key: it joins the history if it is one of
    /// Selenita's.
    Adopt(String),
    /// Show the corner preview of the capture this key names.
    OpenCapture(String),
    /// Do this to the history's entry with this id.
    Act(Action, String),
    /// What the corner preview asks.
    Preview(Ask),
    /// Move the keyboard focus to this node.
    Focus(Key),
    /// Open the history's context menu at the pointer, or under this node.
    Menu(Key),
}

/// How the window opens for `launch`: a key binding's capture or recording
/// opens none, the corner preview and the capsule are its only signs, and
/// the window comes only when something asks ([`Message::Activate`]).
pub fn window_options(
    launch: Launch,
    exit_after: Option<Duration>,
    metrics: bool,
) -> WindowOptions {
    WindowOptions {
        app_id: BUS_NAME,
        title: copy::APP_NAME.to_owned(),
        size: OPEN_SIZE,
        min_size: Some(MIN_SIZE),
        max_size: None,
        shortcuts: shortcuts(),
        exit_after,
        metrics,
        icon_themes: IconThemes::SuiteOnly,
        start_hidden: asks_for_nothing_to_see(&launch),
        drop_mime: None,
    }
}

/// The keys that work in the window: the digits, both Enters, R and Delete.
fn shortcuts() -> Vec<celestina_app::Shortcut> {
    let mut keys = capture::shortcuts();
    keys.push(recording::shortcut());
    keys.push(history::shortcut());
    keys.extend(history::menu_shortcuts());
    keys
}

/// Whether `launch` is a key binding's or another application's request,
/// which shows no window.
fn asks_for_nothing_to_see(launch: &Launch) -> bool {
    matches!(
        launch,
        Launch::OpenCapture(_)
            | Launch::Screenshot(_)
            | Launch::Record
            | Launch::RecordFocused
            | Launch::RecordWindow
            | Launch::RecordRegion
    )
}

/// The one `App` value of the window.
pub struct Selenita {
    mode: Mode,
    log_sections: bool,
    /// This launch came from a key binding: its window starts hidden, and
    /// comes only for a failure its notice must say.
    hidden_launch: bool,
    /// The hidden launch's request reached the window and its end is
    /// awaited: then the process ends ([`Selenita::launch_over`]).
    launch_pending: bool,
    /// The window was asked to show at least once.
    shown: bool,
    /// Previews that have not come yet: of files that were saved (the engine
    /// says `Captured`, or the recording `Finished`, before `Preview`) and of
    /// captures another application asked to show.
    previews_due: u32,
    /// The hidden launch is `--open-capture` and its answer has not come. The
    /// worker answers in order, so the first one is its own.
    own_show: bool,
    /// The launch is a capture and its end has not come: a capture asked over
    /// the bus ends nothing. The worker answers in order.
    own_capture: bool,
    /// The launch's capture or recording said its end (`Captured`,
    /// `Cancelled`, `CaptureFailed`; `Finished`, `Discarded`, `Failed`). Until then its state alone says nothing: a recording is
    /// idle before it starts and between its stop and its file.
    launch_ended: bool,
    /// A file went to Fluorita and the engine has not answered yet.
    edit_due: bool,
    capture: Capture,
    queue: Queue,
    recording: Recording,
    record_queue: recording::Queue,
    /// The latest captures and recordings, with their thumbnails.
    history: History,
    /// The page's scroll.
    scroll: ScrollState,
    /// The corner preview after a capture or a recording, and its picture's
    /// decoder.
    preview: Preview,
    preview_pictures: Loader,
    /// The bus's `State` and `Elapsed`.
    publisher: Publisher,
}

/// The preview's picture is decoded at twice its frame, as the history's
/// thumbnails are, so it stays sharp on a scaled output.
const PREVIEW_DECODE_SCALE: u32 = 2;

impl Selenita {
    /// A window over `mode`'s engine: the real tools or the fakes.
    pub fn new(mode: Mode) -> Selenita {
        Selenita {
            mode,
            log_sections: false,
            hidden_launch: false,
            launch_pending: false,
            shown: false,
            previews_due: 0,
            own_show: false,
            own_capture: false,
            launch_ended: false,
            edit_due: false,
            capture: Capture::default(),
            queue: Queue::default(),
            recording: Recording::default(),
            record_queue: recording::Queue::default(),
            history: History::default(),
            scroll: ScrollState::new(),
            preview: Preview::default(),
            preview_pictures: crate::pictures::loader(1),
            publisher: Publisher::detached(),
        }
        .waking_the_preview()
    }

    /// The preview's decoder rings the history's wake: one message draws a
    /// frame for either picture.
    fn waking_the_preview(mut self) -> Selenita {
        let wake = self.history.wake();
        self.preview_pictures.set_wake(move || wake.call());
        self
    }

    /// The corner preview's state.
    pub fn preview(&self) -> &Preview {
        &self.preview
    }

    /// The corner preview's state, which the tests run as the frames do.
    #[cfg(test)]
    pub(crate) fn preview_mut(&mut self) -> &mut Preview {
        &mut self.preview
    }

    /// The same window with `loader` decoding the history's thumbnails (the
    /// tests' stand-in).
    #[must_use]
    pub fn with_pictures(mut self, loader: Loader) -> Selenita {
        self.history = History::with_loader(loader);
        self.waking_the_preview()
    }

    /// What the binary's setup connects to the loop, so a decoded thumbnail
    /// draws a frame.
    pub fn picture_wake(&self) -> history::Wake {
        self.history.wake()
    }

    /// The history's state.
    pub fn history(&self) -> &History {
        &self.history
    }

    /// The history's state, which the tests drive as the window's frames do.
    pub fn history_mut(&mut self) -> &mut History {
        &mut self.history
    }

    /// Publishes the recording's state through `publisher` (the bus's
    /// properties).
    #[must_use]
    pub fn publishing(mut self, publisher: Publisher) -> Selenita {
        self.publisher = publisher;
        self.publisher.publish(self.recording.snapshot());
        self
    }

    /// What the bus's properties say now.
    pub fn published(&self) -> bus::Snapshot {
        self.publisher.snapshot()
    }

    /// The queue to the recording worker, which the binary's setup connects.
    pub fn record_queue(&self) -> recording::Queue {
        self.record_queue.clone()
    }

    /// The recording line's state.
    pub fn recording(&self) -> &Recording {
        &self.recording
    }

    /// Records what this launch asked for: a key binding's request keeps the
    /// window hidden.
    #[must_use]
    pub fn launched(mut self, launch: Launch) -> Selenita {
        self.hidden_launch = asks_for_nothing_to_see(&launch);
        self
    }

    /// The queue to the capture worker, which the binary's setup connects
    /// once the loop runs.
    pub fn capture_queue(&self) -> Queue {
        self.queue.clone()
    }

    /// The capture line's state.
    pub fn capture(&self) -> &Capture {
        &self.capture
    }

    /// Says on stderr what the window shows or chose, so a smoke can see a
    /// key work (`--log-sections`).
    #[must_use]
    pub fn logging_sections(mut self, on: bool) -> Selenita {
        self.log_sections = on;
        self
    }

    /// Which engine the window drives.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Whether the engine's fakes run (`SELENITA_FAKE=1`).
    pub fn is_fake(&self) -> bool {
        self.mode == Mode::Fake
    }

    /// The window that starts from the stored look's `accent`.
    #[must_use]
    pub fn accented(self, accent: Color) -> Selenita {
        self.capture.set_accent(accent);
        self
    }

    /// What the window does for `msg`.
    pub fn react(&mut self, msg: Message) -> Vec<Effect> {
        let effects = self.react_to(msg);
        self.shown |= effects
            .iter()
            .any(|effect| matches!(effect, Effect::ShowWindow));
        effects
    }

    fn react_to(&mut self, msg: Message) -> Vec<Effect> {
        match msg {
            Message::Activate => vec![Effect::ShowWindow, Effect::Raise, Effect::Redraw],
            Message::Ignored => Vec::new(),
            Message::Launch(launch) => {
                self.launch_pending = self.hidden_launch;
                self.own_capture = matches!(launch, Launch::Screenshot(_));
                self.launch(launch)
            }
            Message::Capture(report) => self.report(report),
            Message::Pictures => vec![Effect::Redraw],
            Message::Record(report) => self.recorded(report),
            Message::Bus(request) => self.asked(request),
        }
    }

    /// This launch's own request. A capture takes the target it names and
    /// the focused output; a recording starts, or stops the one under way.
    /// None of them shows the window.
    fn launch(&mut self, launch: Launch) -> Vec<Effect> {
        match launch {
            Launch::Screenshot(kind) => {
                self.choose(kind);
                self.start(true)
            }
            Launch::Record => self.toggle(What::Chosen),
            Launch::RecordFocused => self.toggle(What::Focused),
            Launch::RecordWindow => self.toggle(What::Window),
            Launch::RecordRegion => self.toggle(self.capture.record_region()),
            Launch::OpenCapture(path) => {
                // The preview is the launch's whole work.
                self.launch_ended = true;
                self.own_show = true;
                self.show_capture(pathkey::encode(&path))
            }
            Launch::Window | Launch::Stop | Launch::PickOutput => Vec::new(),
        }
    }

    /// Shows a capture another application wrote, by its key.
    fn show_capture(&mut self, key: String) -> Vec<Effect> {
        self.previews_due += 1;
        vec![Effect::OpenCapture(key)]
    }

    /// The preview of a [`Self::show_capture`] will not come. One asked over
    /// the bus says so only in a window that shows: what this process was
    /// launched for, a recording perhaps, stays hidden and ends as it would.
    fn show_failed(&mut self, text: String) -> Vec<Effect> {
        self.previews_due = self.previews_due.saturating_sub(1);
        let own = std::mem::take(&mut self.own_show);
        if own || self.shown || !self.hidden_launch {
            self.failed(text)
        } else {
            Vec::new()
        }
    }

    /// What the window does for a request of the bus: the key bindings'
    /// launches, the shell capsule's buttons and a file handed back.
    fn asked(&mut self, request: bus::Request) -> Vec<Effect> {
        match request {
            bus::Request::Capture(kind) => self.launch(Launch::Screenshot(kind)),
            bus::Request::ToggleRecording => self.toggle(What::Chosen),
            bus::Request::RecordFocused => self.toggle(What::Focused),
            bus::Request::RecordWindow => self.toggle(What::Window),
            bus::Request::RecordRegion => self.toggle(self.capture.record_region()),
            bus::Request::StopRecording => vec![Effect::Record(Job::Stop)],
            bus::Request::Pause => vec![Effect::Record(Job::Pause)],
            bus::Request::Resume => vec![Effect::Record(Job::Resume)],
            bus::Request::Discard => vec![Effect::Record(Job::Discard)],
            bus::Request::Adopt(key) => vec![Effect::Adopt(key)],
            // Not this process's launch: whatever that was ends by itself.
            bus::Request::OpenCapture(key) => match pathkey::decode(&key) {
                Ok(_) => self.show_capture(key),
                Err(_) => Vec::new(),
            },
        }
    }

    /// Starts a recording with the line's choices, or stops the one under
    /// way; `what` says what to record. The worker decides, and says why
    /// when it cannot.
    fn toggle(&self, what: What) -> Vec<Effect> {
        vec![Effect::Record(Job::Toggle(self.recording.request(what)))]
    }

    /// What the window does for a report of the recording worker: the line,
    /// the bus's properties, the history and the notice.
    fn recorded(&mut self, report: RecordReport) -> Vec<Effect> {
        let before = self.recording.state();
        let mut effects = Vec::new();
        if self.recording.report(&report) {
            effects.push(Effect::Redraw);
        }
        let state = self.recording.state();
        if self.log_sections && state != before {
            eprintln!("selenita: recording {}", state.as_str());
        }
        self.publisher.publish(self.recording.snapshot());
        // A recording under way has its end still to say, whatever ended before.
        if matches!(state, record::State::Recording | record::State::Paused) {
            self.launch_ended = false;
        }
        match report {
            RecordReport::Finished(entry) => {
                self.previews_due += 1;
                self.launch_ended = true;
                effects.push(Effect::PushEntry(entry));
            }
            RecordReport::Failed(text) => {
                self.launch_ended = true;
                effects.extend(self.failed(text));
            }
            RecordReport::Discarded | RecordReport::Cancelled => self.launch_ended = true,
            _ => {}
        }
        effects
    }

    /// What the recording line's `reaction` asks of the window.
    fn after_record(&self, reaction: recording::Reaction) -> Vec<Effect> {
        match reaction {
            recording::Reaction::None => Vec::new(),
            recording::Reaction::Changed => vec![Effect::Redraw],
            recording::Reaction::Toggle => self.toggle(What::Chosen),
            recording::Reaction::OpenLast => self
                .recording
                .last()
                .map(|entry| vec![Effect::Act(Action::OpenInFluorita, entry.id())])
                .unwrap_or_default(),
        }
    }

    /// What a click or a key on the window's nodes does.
    pub fn react_event(&mut self, ev: &UiEvent) -> Vec<Effect> {
        let mut effects = previewing(self.preview.event(ev, Instant::now()));
        let before = self.capture.kind();
        let reaction = self.capture.event(ev);
        effects.extend(self.after(reaction, before));
        let reaction = self.recording.event(ev);
        effects.extend(self.after_record(reaction));
        let reaction = self.history.event(ev);
        // A wheel the list did not take is the page's.
        if let (history::Reaction::None, UiEvent::Scroll(_, _, dy)) = (&reaction, ev) {
            if self.scroll.wheel(*dy) {
                effects.push(Effect::Redraw);
            }
        }
        effects.extend(Self::after_history(reaction));
        effects
    }

    /// What the history's `reaction` asks of the window.
    fn after_history(reaction: history::Reaction) -> Vec<Effect> {
        match reaction {
            history::Reaction::None => Vec::new(),
            history::Reaction::Changed => vec![Effect::Redraw],
            history::Reaction::Select => vec![Effect::Focus(history::list_key()), Effect::Redraw],
            history::Reaction::Menu(anchor) => vec![Effect::Menu(anchor), Effect::Redraw],
            history::Reaction::Act(action, id) => vec![Effect::Act(action, id), Effect::Redraw],
        }
    }

    /// What a shortcut does with `focused` holding the keyboard focus: Enter
    /// on a focused control other than the camera activates that control
    /// (a history row opens, the record button records), as the tree would
    /// have; anywhere else it is the camera's key.
    pub fn react_key(&mut self, id: u16, focused: Option<Key>) -> Vec<Effect> {
        if id == history::KEY_TRASH {
            return Self::after_history(self.history.trash(focused));
        }
        if matches!(id, history::KEY_MENU | history::KEY_MENU_F10) {
            return Self::after_history(self.history.menu(focused));
        }
        let enter = matches!(id, capture::KEY_CAPTURE | capture::KEY_CAPTURE_KEYPAD);
        match focused {
            Some(key) if enter && key != capture::camera_key() => {
                self.react_event(&UiEvent::Activate(key))
            }
            _ => self.react_shortcut(id),
        }
    }

    /// What a shortcut (the digits, Enter and R) does.
    pub fn react_shortcut(&mut self, id: u16) -> Vec<Effect> {
        let before = self.capture.kind();
        let reaction = self.capture.shortcut(id);
        let mut effects = self.after(reaction, before);
        let reaction = self.recording.shortcut(id);
        effects.extend(self.after_record(reaction));
        effects
    }

    fn after(&mut self, reaction: Reaction, before: TargetKind) -> Vec<Effect> {
        self.say_target(before);
        match reaction {
            Reaction::None => Vec::new(),
            Reaction::Changed => vec![Effect::Redraw],
            Reaction::Capture => {
                let mut effects = self.start(false);
                effects.push(Effect::Redraw);
                effects
            }
        }
    }

    /// Chooses `kind`, saying so on stderr when asked to.
    fn choose(&mut self, kind: TargetKind) {
        let before = self.capture.kind();
        self.capture.choose(kind);
        self.say_target(before);
    }

    /// Says the target on stderr when it is not `before` (`--log-sections`),
    /// so a smoke can see a key work.
    fn say_target(&self, before: TargetKind) {
        if self.log_sections && self.capture.kind() != before {
            eprintln!("selenita: target {}", self.capture.kind());
        }
    }

    /// Item `index` of the history's context menu was chosen.
    pub fn react_menu(&mut self, index: usize) -> Vec<Effect> {
        Self::after_history(self.history.picked(index))
    }

    /// Escape with the delete dialog open.
    pub fn react_dismissed(&mut self) -> Vec<Effect> {
        if self.history.dismiss() {
            vec![Effect::Redraw]
        } else {
            Vec::new()
        }
    }

    /// Takes a capture with the line's choices (`binding`: a key binding
    /// asked, so the focused output is taken). The camera being off says why.
    fn start(&mut self, binding: bool) -> Vec<Effect> {
        match self.capture.request(binding) {
            Ok(request) => {
                self.capture.begin();
                vec![Effect::Capture(request)]
            }
            Err(why) => self.failed(why.message_es()),
        }
    }

    /// The launch's own capture said its end. A recording under way keeps the
    /// launch open: its own end says so, and this may be its last word before
    /// an idle that comes ahead of the file.
    fn own_capture_over(&mut self) {
        if std::mem::take(&mut self.own_capture) {
            self.launch_ended |= !matches!(
                self.recording.state(),
                record::State::Preparing
                    | record::State::Recording
                    | record::State::Paused
                    | record::State::Stopping
            );
        }
    }

    /// What the window does for a report of the capture worker.
    fn report(&mut self, report: Report) -> Vec<Effect> {
        if let Report::ShowFailed(text) = report {
            return self.show_failed(text);
        }
        if let Report::History(entries) = report {
            self.history.set_entries(entries);
            return vec![Effect::Redraw];
        }
        let said = match &report {
            Report::CaptureFailed(text) | Report::Failed(text) => Some(text.clone()),
            _ => None,
        };
        match &report {
            Report::Captured(entry) => {
                self.previews_due += u32::from(entry.is_some());
                self.own_capture_over();
            }
            Report::Cancelled | Report::CaptureFailed(_) => {
                self.own_capture_over();
            }
            Report::Preview(_) => {
                self.previews_due = self.previews_due.saturating_sub(1);
                self.own_show = false;
            }
            Report::Edited | Report::EditFailed { .. } => self.edit_due = false,
            _ => {}
        }
        let mut effects = previewing(self.preview.report(&report, Instant::now()));
        if self.capture.report(&report) {
            effects.push(Effect::Redraw);
        }
        if let Some(text) = said {
            effects.extend(self.failed(text));
        }
        effects
    }

    /// An error to say: the notice, and the window when a key binding's
    /// launch had it hidden, so the notice can be read.
    fn failed(&self, text: String) -> Vec<Effect> {
        let mut effects = vec![Effect::Notice(text)];
        if self.hidden_launch {
            effects.push(Effect::ShowWindow);
        }
        effects.push(Effect::Redraw);
        effects
    }

    /// Applies `effects` to the window.
    fn apply(&mut self, effects: &[Effect], cx: &mut AppCx<'_>) {
        for effect in effects {
            match effect {
                Effect::ShowWindow => cx.show_window(),
                Effect::Raise => cx.activate(),
                Effect::Redraw => cx.redraw(),
                Effect::Notice(text) => cx.show_notice(error_notice(text)),
                Effect::Capture(request) => {
                    if let Err(error) = self.queue.send(request.clone()) {
                        self.capture.end();
                        cx.show_notice(error_notice(&error.message_es()));
                        cx.redraw();
                    }
                }
                Effect::Record(job) => {
                    if let Err(error) = self.record_queue.send(job.clone()) {
                        cx.show_notice(error_notice(&error.message_es()));
                    }
                }
                Effect::PushEntry(entry) => {
                    if let Err(error) = self.queue.push(entry.clone()) {
                        cx.show_notice(error_notice(&error.message_es()));
                    }
                }
                Effect::Adopt(key) => {
                    if let Err(error) = self.queue.adopt(key.clone()) {
                        eprintln!("selenita: adopt: {error}");
                    }
                }
                Effect::OpenCapture(key) => {
                    if let Err(error) = self.queue.show(key.clone()) {
                        let effects = self.show_failed(error.message_es());
                        self.shown |= effects.iter().any(|e| matches!(e, Effect::ShowWindow));
                        self.apply(&effects, cx);
                    }
                }
                Effect::Act(action, id) => {
                    if let Err(error) = self.queue.act(*action, id.clone()) {
                        cx.show_notice(error_notice(&error.message_es()));
                    }
                }
                Effect::Focus(key) => cx.focus(*key),
                Effect::Menu(anchor) => {
                    cx.open_menu_at_pointer(*anchor, self.history.menu_items());
                }
                Effect::Preview(ask) => self.apply_preview(ask.clone(), cx),
            }
        }
    }

    /// Whether a key binding's launch is done and the process may end: its
    /// request reached the window, which never showed, its capture or
    /// recording said its end, no capture runs, the preview came and went, no
    /// edit waits for its answer and no recording is under way.
    pub fn launch_over(&self) -> bool {
        self.launch_pending
            && self.launch_ended
            && !self.edit_due
            && !self.shown
            && !self.capture.is_busy()
            && self.previews_due == 0
            && !self.preview.is_open()
            && self.recording.state() == record::State::Idle
    }

    /// Does what the corner preview asked.
    fn apply_preview(&mut self, ask: Ask, cx: &mut AppCx<'_>) {
        match ask {
            Ask::Open(spec) => {
                let id = cx.open_layer(spec);
                self.preview.opened(id);
            }
            Ask::Close(Some(id)) => cx.close_layer(id),
            Ask::Close(None) => {}
            Ask::Edit(key) => {
                self.edit_due = true;
                if self.queue.edit(key).is_err() {
                    self.edit_due = false;
                    let asks = self.preview.edit_failed(copy::EDIT_FAILED.to_owned());
                    for ask in asks {
                        self.apply_preview(ask, cx);
                    }
                }
            }
            Ask::Drag { key, mime, bytes } => {
                // A drag that does not start ends at once: the preview's hold
                // runs again.
                if !cx.start_drag(key, mime, bytes) {
                    let ended = UiEvent::DragEnded {
                        key,
                        dropped: false,
                    };
                    for ask in self.preview.event(&ended, Instant::now()) {
                        self.apply_preview(ask, cx);
                    }
                }
            }
            Ask::Load { serial, path, size } => self.preview_pictures.request(
                serial,
                path,
                (size.0 * PREVIEW_DECODE_SCALE, size.1 * PREVIEW_DECODE_SCALE),
            ),
            Ask::Redraw => cx.redraw(),
        }
    }

    /// How tall the history's list may be in a window `height` tall: what the
    /// body leaves under the tool card and the history's label. The tool
    /// card's height is estimated from the lines it shows, since a view has
    /// no measure; an estimate too small only gives the list a little less
    /// than it could scroll.
    fn history_room(&self, theme: &Theme, height: f32) -> f32 {
        let gaps = &theme.spacing;
        let line = |content: f32| content + 2.0 * gaps.sm;
        let capsule = theme.control.capsule_height;
        let round = capsule.max(crate::round::ROUND_SIZE);
        let plate = 2.0 * theme.metrics.plate_padding;
        let mut tools = plate + line(round);
        if self.capture.kind() == TargetKind::Screen {
            tools += DIVIDER + line(capsule);
        }
        tools += DIVIDER + line(round);
        if self.recording.last().is_some() {
            tools += DIVIDER + capsule + 2.0 * gaps.xs;
        }
        let label = LABEL_HEIGHT + gaps.md;
        (height
            - theme.metrics.title_band
            - theme.metrics.window_margin
            - tools
            - control::SECTION_GAP
            - label
            - plate)
            .max(0.0)
    }

    /// The whole window: the title bar with `status` after the name, then
    /// `cards` (the tool card, the history's label and card), from the
    /// title's x, in a page that scrolls when the window is too short.
    pub fn frame(&self, status: Option<View>, cards: Vec<View>, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let (width, height) = cx.size;
        let margin = theme.metrics.window_margin;
        let end = celestina_app::page::content_end(theme);
        let inset = theme.metrics.window_margin + theme.metrics.plate_padding;
        let room = (height - theme.metrics.title_band - margin).max(0.0);
        let cards = view::col(Key::named("selenita-cards"))
            .width((width - inset - end).max(0.0))
            .gap(control::SECTION_GAP)
            .children(cards);
        let mut body = view::col(Key::named("selenita-body"))
            .size(width, height - theme.metrics.title_band)
            .child(scroll_area(page_key(), &self.scroll, room, cards));
        body.style.padding.left = LengthPercentage::length(inset);
        body.style.padding.right = LengthPercentage::length(end);
        view::col(Key::named("selenita-root"))
            .size(width, height)
            .child(topbar::title_bar(theme, PREFIX, copy::APP_NAME, status))
            .child(body)
    }
}

/// The corner preview's asks, as the window's effects.
fn previewing(asks: Vec<Ask>) -> Vec<Effect> {
    asks.into_iter().map(Effect::Preview).collect()
}

/// The error notice that says `text`.
fn error_notice(text: &str) -> Notice {
    Notice {
        icon: "circle-alert",
        text: text.to_owned(),
        kind: NoticeKind::Error,
    }
}

/// The status line the bar shows after the name, in its secondary type.
pub fn status_text(theme: &Theme, text: &str) -> View {
    topbar::status_line(theme, PREFIX, text)
}

impl App for Selenita {
    type Message = Message;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        self.capture.set_accent(cx.theme.accent);
        let mut lines = capture_view::lines(&self.capture, cx);
        lines.extend(record_view::lines(&self.recording, cx));
        let tools = controls::card(Key::named("selenita-tools"), lines, cx);
        let history = {
            let room = self.history_room(cx.theme, cx.size.1);
            controls::first_section(
                Key::named("selenita-history-section"),
                copy::HISTORY,
                history_view::card_of(&self.history, cx, room),
                cx,
            )
        };
        let status = capture_view::status(&self.capture, cx.theme)
            .or_else(|| record_view::status(&self.recording, cx.theme));
        self.frame(status, vec![tools, history], cx)
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        let effects = self.react_event(&ev);
        self.apply(&effects, cx);
    }

    fn message(&mut self, msg: Message, cx: &mut AppCx<'_>) {
        let starts = matches!(msg, Message::Launch(_));
        let effects = self.react(msg);
        self.apply(&effects, cx);
        // The launch's own message only starts the work; its end comes with
        // a later report, or with the wake below once the preview went.
        if !starts && self.launch_over() {
            cx.quit();
        }
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.history.tick(cx);
        self.scroll.follow(page_key(), cx);
        // The hold and the motion run out here: only a redraw or the close
        // come from a tick.
        self.preview.set_motion(cx.ladder());
        for ask in self.preview.tick(cx.now(), cx.reduced_motion()) {
            match ask {
                Ask::Close(Some(id)) => cx.close_layer(id),
                Ask::Redraw => cx.redraw(),
                _ => {}
            }
        }
        if self.launch_over() {
            // A tick cannot end the loop: a message can, and the pictures'
            // wake sends one.
            self.history.wake().call();
        }
    }

    fn images(&mut self, cx: &mut ImageCx<'_>) {
        self.history.images(cx);
        self.preview.images(cx);
        for (serial, picture) in self.preview_pictures.poll(cx) {
            self.preview.picture_loaded(serial, picture);
        }
    }

    fn layer_view(&self, id: LayerId, cx: &ViewCx<'_>) -> Option<View> {
        if self.preview.owns(id) {
            preview::view::layer(&self.preview, cx)
        } else {
            None
        }
    }

    fn menu_picked(&mut self, _anchor: Key, index: usize, cx: &mut AppCx<'_>) {
        let effects = self.react_menu(index);
        self.apply(&effects, cx);
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        let name = self.history.asking()?;
        let spec = Confirm {
            title: &copy::delete_title(name),
            body: Some(copy::DELETE_BODY),
            verb: copy::DELETE,
            busy: false,
        };
        Some(pieces::confirm(history::DIALOG, spec, cx))
    }

    fn modal_dismissed(&mut self, cx: &mut AppCx<'_>) {
        let effects = self.react_dismissed();
        self.apply(&effects, cx);
    }

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        let effects = self.react_key(id, cx.focused());
        self.apply(&effects, cx);
    }
}

// ---------------------------------------------------------------------------
// The single instance and the key bindings' hand-off.
// ---------------------------------------------------------------------------

/// What a launch does when another instance already runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meeting {
    /// Ask it to raise its window, and end.
    Raise,
    /// Hand it this launch's request ([`forward`]), and end.
    Forward,
}

/// How `launch` meets a running instance: a key binding's request goes to
/// it, any other launch only raises its window.
pub fn meeting(launch: Launch) -> Meeting {
    if asks_for_nothing_to_see(&launch) {
        Meeting::Forward
    } else {
        Meeting::Raise
    }
}

/// Hands a key binding's `launch` to the instance that runs through
/// `Selenita1`, answering whether one took it. A bus that fails is said on
/// stderr, and the launch goes on to the shared hand-off.
pub fn forward(launch: Launch) -> bool {
    let Some(request) = bus::Request::of_launch(launch) else {
        return false;
    };
    // An instance that has just claimed its name serves `Selenita1` a moment
    // later: the bus's refusal in that moment is asked once more. Any other
    // error may come after the request arrived, and is not repeated.
    let sent = match bus::send(&request) {
        Err(error) if not_served_yet(&error) => {
            std::thread::sleep(SERVE_GRACE);
            bus::send(&request)
        }
        sent => sent,
    };
    match sent {
        Ok(answered) => answered,
        Err(error) => {
            eprintln!("selenita: the running instance did not answer: {error}");
            false
        }
    }
}

/// How long [`forward`] waits before asking a refusing instance again: the
/// time between its name's claim and its interface's serving.
const SERVE_GRACE: Duration = Duration::from_millis(250);

/// Whether the bus refused because the instance does not serve
/// `Selenita1` yet: its object, interface or method is unknown.
pub fn not_served_yet(error: &ActivationError) -> bool {
    match error {
        ActivationError::Refused(detail) => [
            "org.freedesktop.DBus.Error.UnknownObject",
            "org.freedesktop.DBus.Error.UnknownInterface",
            "org.freedesktop.DBus.Error.UnknownMethod",
        ]
        .iter()
        .any(|name| detail.contains(name)),
        _ => false,
    }
}

/// Claims [`NAME`] before any window exists and serves `Selenita1` over
/// `inbox` beside the shared hand-off. A running instance takes this launch
/// (the shared hand-off asks it to raise itself, after [`forward`] had its
/// chance) and the process ends here with status 0; no owner means the bus
/// could not settle it (said on stderr) and the launch goes on alone, its
/// publisher telling nobody.
pub fn claim(raise: &Handoff<Message>, inbox: Inbox) -> (Option<Owner>, Publisher) {
    let owner = activation::serve(
        NAME,
        raise,
        &[],
        || Message::Activate,
        |_paths| Message::Ignored,
    );
    let publisher = owner
        .as_ref()
        .map_or_else(Publisher::detached, |owner| bus::serve(owner, inbox));
    (owner, publisher)
}

/// The window is gone: gives up [`NAME`] at once, before the process waits
/// for a recording to finish, so a launch meanwhile becomes a fresh instance
/// instead of handing its request to one that is ending.
pub fn release(owner: &Owner) {
    if let Err(error) = owner.connection().release_name(BUS_NAME) {
        eprintln!("selenita: {BUS_NAME} was not released: {error}");
    }
}

/// The object [`claim`] serves, without the bus: the tests' way to reach the
/// hand-off's own messages.
pub fn served(raise: &Handoff<Message>) -> Box<dyn Activatable> {
    activation::served(raise, || Message::Activate, |_paths| Message::Ignored)
}

/// Why the stop file could not be touched.
#[derive(Debug, Error)]
pub enum StopError {
    #[error("no runtime folder for the stop file: {0}")]
    Runtime(#[from] PrivateDirError),
    #[error("cannot touch {}: {source}", file.display())]
    Touch {
        file: PathBuf,
        #[source]
        source: io::Error,
    },
}

/// `--stop` with no instance to answer: touches the stop file the recording
/// worker watches, in the runtime folder.
///
/// # Errors
///
/// [`StopError`] when there is no runtime folder or the file cannot be made.
pub fn stop_without_instance() -> Result<PathBuf, StopError> {
    request_stop_in(&xdg::runtime_dir()?)
}

/// Touches the stop file under `runtime`; the file's path.
///
/// # Errors
///
/// [`StopError::Touch`] when the folder or the file cannot be made.
pub fn request_stop_in(runtime: &Path) -> Result<PathBuf, StopError> {
    let file = record::stop_file(runtime);
    record::request_stop(&file).map_err(|source| StopError::Touch {
        file: file.clone(),
        source,
    })?;
    Ok(file)
}
