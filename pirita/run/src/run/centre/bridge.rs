//! The watcher's side of the control centre: what of the pause state reaches
//! the strip, what Guide does, and when the console opens instead.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use melibea_client::{ActionResult, ActionStatus};
use pirita_core::ids::ProgramId;
use pirita_io::own_exe::own_exe;
use pirita_io::watch::guide;
use pirita_io::watch::melibea::{Client, MelibeaError};
use pirita_io::watch::output;
use pirita_io::watch::pause::PauseState;
use pirita_io::watch::session::Totals;
use pirita_io::watch::PROC;

use super::actions::{self, CloseCtx};
use super::{Command, Msg, HIDE_AFTER};
use crate::run::state::{self, Ask, LiveState, Marker};

/// Starts console mode; the flag is set if it ends badly.
/// How often the strip's game is looked for on screen.
const LOOK_EVERY: Duration = Duration::from_millis(200);

type Opener = Box<dyn Fn(Arc<AtomicBool>) -> std::io::Result<()>>;
/// [`Opener`] for the layer over one program's paused game.
type OverOpener = Box<dyn Fn(&ProgramId, Arc<AtomicBool>) -> std::io::Result<()>>;

/// Whether Melibea did what was asked; says why when it did not.
fn applied(reply: Result<ActionResult, MelibeaError>) -> bool {
    match reply {
        Ok(reply) if reply.status == ActionStatus::Applied => true,
        Ok(reply) => {
            let reason = reply.reason.as_deref().unwrap_or("");
            eprintln!("pirita: resume: {:?} {reason}", reply.status);
            false
        }
        Err(error) => {
            eprintln!("pirita: resume: {error}");
            false
        }
    }
}

/// Asks the watcher of the game paused last, this one or another, to resume.
pub(super) fn resume_last(runtime: &Path, proc_root: &Path) {
    let Some(id) = state::last_paused(runtime, proc_root) else {
        return;
    };
    if let Err(error) = state::request(runtime, &id, Ask::Resume) {
        eprintln!("pirita: Guide: {error}");
    }
}

/// Turns the pause state the watcher reads into the centre's messages.
#[derive(Debug, Default)]
pub struct Publisher {
    shown: bool,
    window_id: Option<u64>,
    hide_at: Option<Instant>,
    /// This pause shows no strip: the console has it.
    quiet: bool,
}

impl Publisher {
    /// The messages `state` calls for at `now`; `Hide` follows `Resumed`
    /// after [`HIDE_AFTER`].
    pub fn update(&mut self, state: PauseState, now: Instant) -> Vec<Msg> {
        match state {
            PauseState::Paused { window_id } if !self.quiet => {
                self.hide_at = None;
                if self.shown && self.window_id == window_id {
                    return Vec::new();
                }
                self.shown = true;
                self.window_id = window_id;
                vec![Msg::Paused { window_id }]
            }
            // A strip still leaving from the pause before is unmapped.
            PauseState::Paused { .. } => self.hide(now),
            PauseState::Running => {
                self.quiet = false;
                if self.shown {
                    self.shown = false;
                    self.window_id = None;
                    self.hide_at = Some(now + HIDE_AFTER);
                    return vec![Msg::Resumed];
                }
                self.hide(now)
            }
        }
    }

    fn hide(&mut self, now: Instant) -> Vec<Msg> {
        if self.hide_at.is_some_and(|at| now >= at) {
            self.hide_at = None;
            return vec![Msg::Hide];
        }
        Vec::new()
    }

    /// Whether the pause going on, or about to be published, shows the strip.
    pub fn set_quiet(&mut self, quiet: bool) {
        self.quiet = quiet;
    }

    pub fn is_shown(&self) -> bool {
        self.shown
    }
}

/// The watcher loop's side of the centre: it publishes the pause state and
/// carries out the centre's commands.
pub struct Bridge {
    post: Box<dyn Fn(Msg) -> bool>,
    commands: Receiver<Command>,
    close: CloseCtx,
    base: Totals,
    started: u64,
    publisher: Publisher,
    /// When to look again whether the paused game's window is in front.
    look_at: Option<Instant>,
    away: bool,
    closing: bool,
    /// What the window reads to badge the program; removed with the bridge.
    marker: Marker,
    /// Where Guide leaves its mark and the watchers their state.
    pub(super) runtime: Option<PathBuf>,
    presses: guide::Presses,
    was_paused: bool,
    /// The game has no window yet.
    starting: bool,
    pub(super) open_console: Opener,
    /// What a pause asked by Guide shows instead of the strip.
    pub(super) open_over: OverOpener,
    /// Set when the console that was opened ended badly.
    console_failed: Arc<AtomicBool>,
}

impl Bridge {
    pub(super) fn new(
        post: Box<dyn Fn(Msg) -> bool>,
        commands: Receiver<Command>,
        close: CloseCtx,
        base: Totals,
        started: u64,
        marker: Marker,
    ) -> Self {
        Self {
            post,
            commands,
            close,
            base,
            started,
            publisher: Publisher::default(),
            look_at: None,
            away: false,
            closing: false,
            marker,
            runtime: celestina_core::xdg::runtime_dir().ok(),
            presses: guide::Presses::default(),
            was_paused: false,
            starting: false,
            open_console: Box::new(|failed| actions::open_console(&own_exe()?, failed)),
            open_over: Box::new(|id, failed| actions::open_over(&own_exe()?, id, failed)),
            console_failed: Arc::default(),
        }
    }

    /// Whether the game still waits for its first window.
    pub fn set_starting(&mut self, starting: bool) {
        self.starting = starting;
    }

    /// The game's first window, for who has to focus it.
    pub fn set_window(&mut self, window: Option<u64>) {
        self.marker.set_window(window);
    }

    /// Says why the game did not open, in place of its live state.
    pub fn fail(&mut self, failure: state::Failure) {
        self.marker.fail(failure);
    }

    /// Whether someone asked for the game to be closed.
    pub fn is_closing(&self) -> bool {
        self.closing
    }

    /// A press of Guide, which this watcher answers.
    pub fn guide(&mut self, client: &Client) {
        let runtime = self.runtime.as_deref();
        let answer = self.presses.press(runtime, Instant::now, |request| {
            client
                .send(request)
                .map_err(|error| eprintln!("pirita: Guide: {error}"))
                .ok()
        });
        if answer == guide::Answer::ResumeLast {
            if let Some(runtime) = runtime {
                resume_last(runtime, Path::new(PROC));
            }
        }
    }

    /// Console mode over the game opens instead of the strip for a pause Guide asked for,
    /// by this watcher's press or another's; a console that does not open
    /// leaves the strip.
    fn pause_ui(&mut self, state: PauseState) {
        let paused = matches!(state, PauseState::Paused { .. });
        if paused && !self.was_paused {
            let guided = self
                .runtime
                .as_deref()
                .is_some_and(|runtime| guide::claim_console(runtime, SystemTime::now()));
            if guided {
                self.console_failed.store(false, Ordering::SeqCst);
                let failed = Arc::clone(&self.console_failed);
                match (self.open_over)(&self.close.program, failed) {
                    Ok(()) => self.publisher.set_quiet(true),
                    Err(error) => eprintln!("pirita: console mode: {error}"),
                }
            }
        }
        self.was_paused = paused;
        if self.console_failed.swap(false, Ordering::SeqCst) {
            eprintln!("pirita: console mode did not open");
            self.publisher.set_quiet(false);
        }
    }

    pub fn publish(&mut self, state: PauseState, paused: Duration, now: Instant) {
        // A launcher's first window goes; the frozen one is the game's.
        if let PauseState::Paused {
            window_id: Some(id),
        } = state
        {
            self.marker.set_window(Some(id));
        }
        self.marker.set(match state {
            PauseState::Running if self.starting => LiveState::Starting,
            PauseState::Running => LiveState::Running,
            PauseState::Paused { window_id } => LiveState::Paused { window_id },
        });
        self.pause_ui(state);
        let was_shown = self.publisher.is_shown();
        let messages = self.publisher.update(state, now);
        if !was_shown && self.publisher.is_shown() {
            let played = pirita_io::watch::session::unix_now()
                .saturating_sub(self.started)
                .saturating_sub(paused.as_secs());
            (self.post)(Msg::Totals {
                today: self.base.today.saturating_add(played),
                total: self.base.total.saturating_add(played),
            });
        }
        for msg in messages {
            // Asked here, on the watcher's thread, never on the strip's.
            if let Msg::Paused { window_id } = msg {
                let name = window_id.and_then(output::output_of);
                // Without the focus on its output the strip gets no keyboard.
                if let Some(name) = &name {
                    output::focus_output(name);
                }
                (self.post)(Msg::Output(name));
            }
            (self.post)(msg);
        }
        self.look(state, now);
    }

    /// The strip is a layer of the output, so it is put away while the
    /// paused game's window is not what the output shows.
    fn look(&mut self, state: PauseState, now: Instant) {
        let PauseState::Paused {
            window_id: Some(id),
        } = state
        else {
            self.look_at = None;
            self.away = false;
            return;
        };
        if !self.publisher.is_shown() || self.look_at.is_some_and(|at| now < at) {
            return;
        }
        self.look_at = Some(now + LOOK_EVERY);
        // Unknown leaves things as they are.
        let Some(shown) = output::window_in_front(id) else {
            return;
        };
        if self.away == shown {
            self.away = !shown;
            (self.post)(Msg::Away(self.away));
        }
    }

    pub fn ended(&self) {
        (self.post)(Msg::Ended);
    }

    /// Carries out what the centre asked since the last call. Returns
    /// whether the pause state may have changed.
    pub fn commands(&mut self, client: Option<&Client>, token: &str) -> bool {
        let mut resumed = false;
        // The window's console mode asks through files, as the buttons here do.
        if self.marker.take(Ask::Resume) {
            // A game that already runs has nothing to resume.
            if let PauseState::Paused { window_id } = self.marker.pause_state() {
                // Without an id Melibea takes the focused window, which is
                // the console asking.
                match (client, window_id) {
                    (_, None) => eprintln!("pirita: resume: the paused window is not known"),
                    (Some(client), Some(id)) => {
                        let request = melibea_client::Request::Resume { window_id };
                        // The window that asked is in front of the game.
                        if applied(client.send(request)) {
                            output::focus(id);
                        }
                    }
                    (None, Some(_)) => {}
                }
                resumed = true;
            }
        }
        if self.marker.take(Ask::Close) {
            let state = self.marker.pause_state();
            self.close_game(client, token, state);
        }
        while let Ok(command) = self.commands.try_recv() {
            match command {
                Command::Resume { window_id } => {
                    if let Some(client) = client {
                        applied(client.send(guide::on_press(window_id)));
                    }
                    resumed = true;
                }
                Command::Close { window_id } => {
                    self.close_game(client, token, PauseState::Paused { window_id });
                }
                Command::Console => {
                    // The strip stays: a failure changes nothing.
                    if let Err(error) = (self.open_console)(Arc::default()) {
                        eprintln!("pirita: console mode: {error}");
                    }
                }
            }
        }
        resumed
    }

    fn close_game(&mut self, client: Option<&Client>, token: &str, state: PauseState) {
        if self.closing {
            return;
        }
        self.closing = true;
        let (ctx, client, token) = (self.close.clone(), client.cloned(), token.to_owned());
        let spawned = std::thread::Builder::new()
            .name("pirita-close".into())
            .spawn(move || actions::close_game(&ctx, &token, client.as_ref(), state));
        if let Err(error) = spawned {
            eprintln!("pirita: cannot close the game: {error}");
            self.closing = false;
        }
    }
}
