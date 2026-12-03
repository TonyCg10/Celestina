//! The login state machine, pure: no socket, no clock of its own, no password.
//!
//! Time comes in as an `Instant` with every input; what the greeter must do
//! comes out as [`Action`]s the IO side carries out in order. The machine never
//! holds the password: [`Action::SendSecret`] tells the IO side to send what
//! the field holds, and [`Action::ClearField`] to wipe it.
//!
//! ```text
//! Idle -> Checking -> Entering -> (exit)
//!   ^        |
//!   +-- Waiting (2, 4, 8, 16, 30 s)
//! ```
//!
//! The rules that matter, each with its test:
//!
//! * nothing is sent to greetd before a non-empty submit; one submit is one
//!   `create_session`, and nothing is ever retried;
//! * the username is an entry of the account list, never free text;
//! * the secret is sent once, to the first secret prompt of the attempt; a
//!   second secret prompt or a visible prompt cancels the attempt;
//! * a field that was wiped while the attempt was in flight is never sent: the
//!   secret prompt that follows cancels the attempt instead;
//! * every failed attempt cancels the session, wipes the field and imposes a
//!   wait; only a refusal counts for the progressive delay;
//! * a reply nobody waits for is ignored, and a fatal start never talks to
//!   greetd at all.

use std::time::{Duration, Instant};

use celestina_lock_proto::{Backoff, Verdict};

use crate::ipc::{AuthMessageType, ErrorType, Response};
use crate::sessions::Session;
use crate::text::sanitize;
use crate::users::Account;

/// How long a first press on reboot or power off stays armed.
pub const ARM_TIMEOUT: Duration = Duration::from_secs(5);
/// How long without input before the screen goes black.
pub const DIM_AFTER: Duration = Duration::from_secs(60);
/// How long greetd may take to answer one request.
pub const REPLY_DEADLINE: Duration = Duration::from_secs(30);
/// How long the field shakes after a refusal (the motion ladder's `slow`).
pub const SHAKE: Duration = Duration::from_millis(350);
/// The counted refusals from which the lockout hint is shown.
pub const FAILLOCK_HINT_FROM: u8 = 2;
/// The most lines of greetd's own text kept on screen.
pub const MAX_INFO_LINES: usize = 4;
/// The most info or error prompts one attempt may answer.
pub const MAX_INFO_PROMPTS: u8 = 8;

/// What the greeter found at start. It never holds a secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub accounts: Vec<Account>,
    pub sessions: Vec<Session>,
    /// The name the last login left behind. It only selects an account.
    pub remembered: Option<String>,
    /// `$GREETD_SOCK` was set and could be connected to.
    pub socket_available: bool,
    pub can: PowerCan,
}

/// What logind said it can do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PowerCan {
    pub suspend: bool,
    pub reboot: bool,
    pub power_off: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Power {
    Suspend,
    Reboot,
    PowerOff,
}

/// What the machine is told by the world.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    /// Enter or the round button. `empty` says whether the field is empty.
    Submit {
        empty: bool,
    },
    /// The user changed the field. Never an echo of [`Action::ClearField`].
    FieldEdited,
    Escape,
    SelectUser(usize),
    CycleSession,
    PressPower(Power),
    /// greetd's answer to the last request, or `Err` when the socket broke.
    Greetd(Result<Response, ()>),
    /// logind refused or failed the power action.
    PowerFailed(Power),
    /// An instant asked for with [`Action::WakeAt`] has passed.
    Tick,
    /// A key or pointer motion that is nothing else.
    Activity,
    /// The keyboard moved the focus ring to another control (Tab). Activity
    /// that also leaves an armed power button; nothing else changes.
    Navigate,
    /// The surface lost keyboard focus, or the primary output went away.
    FocusLost,
    CapsLock(bool),
}

/// What the greeter must do, in the order given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    CreateSession {
        username: String,
    },
    /// Send what the field holds as the answer to the secret prompt.
    SendSecret,
    /// Answer an info or error prompt: a response without a `response`.
    SendEmptyResponse,
    /// Send `cancel_session` (a dead socket is tolerated) and drop the
    /// connection: nothing of this attempt is read afterwards.
    CancelSession,
    StartSession {
        cmd: Vec<String>,
        env: Vec<String>,
    },
    RememberUser(String),
    /// Wipe the password field.
    ClearField,
    Power(Power),
    Exit,
    /// Send [`Input::Tick`] at this instant. It is the earliest instant the
    /// machine cares about and replaces the one asked for before.
    WakeAt(Instant),
}

/// Why the greeter cannot log anybody in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FatalKind {
    NotStartedByGreetd,
    NoAccounts,
    NoSessions,
}

/// What the screen is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    /// An attempt is in flight; the field refuses input.
    Checking,
    /// A wait runs; `seconds` is what is left of it, rounded up.
    Waiting {
        seconds: u32,
    },
    Entering,
    Fatal(FatalKind),
    /// Every output is black.
    Dimmed,
}

/// One status line under the field. `Caps` is always the last one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Refused,
    Unavailable,
    MoreThanPassword,
    FaillockHint,
    Caps,
    /// greetd's own text, already made safe to show.
    Info(String),
    PowerFailed(Power),
    NotStartedByGreetd,
    NoAccounts,
    NoSessions,
}

/// Everything a view may know. No secret is in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scene {
    pub phase: Phase,
    /// Index of the selected account.
    pub user: usize,
    /// Index of the selected session.
    pub session: usize,
    pub lines: Vec<Line>,
    /// The power action a second press would carry out.
    pub armed: Option<Power>,
    pub caps: bool,
    /// When the refusal that shakes the field arrived, while it shakes.
    pub shake_started: Option<Instant>,
}

/// Which answer of greetd the machine waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// None: nothing is in flight.
    Idle,
    /// The answer to `create_session` or to a response.
    Auth {
        secret_sent: bool,
        /// The field was wiped before the secret prompt came.
        field_wiped: bool,
        /// Info and error prompts answered so far.
        prompts: u8,
    },
    /// The answer to `start_session`.
    Starting,
    /// `Exit` was emitted; nothing more is handled.
    Done,
}

/// How an attempt failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failure {
    Refused,
    Unavailable,
    MoreThanPassword,
    /// The field was wiped in flight: no line, the user did it.
    Abandoned,
}

/// The state machine.
#[derive(Debug)]
pub struct Machine {
    accounts: Vec<Account>,
    sessions: Vec<Session>,
    can: PowerCan,
    fatal: Option<FatalKind>,
    user: usize,
    session: usize,
    stage: Stage,
    /// When the request in flight is given up.
    deadline: Option<Instant>,
    backoff: Backoff,
    wait_until: Option<Instant>,
    result: Option<Failure>,
    infos: Vec<String>,
    power_failed: Option<Power>,
    armed: Option<(Power, Instant)>,
    caps: bool,
    dimmed: bool,
    last_activity: Instant,
    shake: Option<Instant>,
    /// The instant last asked for with `WakeAt` and not yet reached.
    woken: Option<Instant>,
}

impl Input {
    /// Whether the user did this: it keeps the screen lit and wakes it.
    const fn is_activity(&self) -> bool {
        matches!(
            self,
            Self::Activity
                | Self::Navigate
                | Self::FieldEdited
                | Self::Submit { .. }
                | Self::Escape
                | Self::SelectUser(_)
                | Self::CycleSession
                | Self::PressPower(_)
        )
    }

    /// Whether this leaves an armed power button armed. Pointer motion
    /// arrives as `Activity`: a hand that moves between the two presses must
    /// still reach the second one.
    const fn keeps_armed(&self) -> bool {
        matches!(
            self,
            Self::Tick | Self::CapsLock(_) | Self::Greetd(_) | Self::Activity
        )
    }
}

impl Machine {
    #[must_use]
    pub fn new(cfg: Config, now: Instant) -> Self {
        let fatal = if !cfg.socket_available {
            Some(FatalKind::NotStartedByGreetd)
        } else if cfg.accounts.is_empty() {
            Some(FatalKind::NoAccounts)
        } else if cfg.sessions.is_empty() {
            Some(FatalKind::NoSessions)
        } else {
            None
        };
        // The remembered name only selects an entry of the list.
        let user = cfg
            .remembered
            .as_deref()
            .and_then(|name| cfg.accounts.iter().position(|a| a.name == name))
            .unwrap_or(0);
        Self {
            accounts: cfg.accounts,
            sessions: cfg.sessions,
            can: cfg.can,
            fatal,
            user,
            session: 0,
            stage: Stage::Idle,
            deadline: None,
            backoff: Backoff::new(),
            wait_until: None,
            result: None,
            infos: Vec::new(),
            power_failed: None,
            armed: None,
            caps: false,
            dimmed: false,
            last_activity: now,
            shake: None,
            woken: None,
        }
    }

    /// Takes one input in and says what to do about it.
    pub fn handle(&mut self, input: Input, now: Instant) -> Vec<Action> {
        let mut out = Vec::new();
        if self.stage == Stage::Done {
            return out;
        }
        self.expire(now, &mut out);
        if input.is_activity() {
            self.last_activity = now;
            if self.dimmed {
                // The input that wakes the screen does nothing else, and
                // what it may have typed is wiped.
                self.dimmed = false;
                let typed = matches!(input, Input::FieldEdited | Input::Submit { .. });
                if typed && self.fatal.is_none() && !out.contains(&Action::ClearField) {
                    out.push(Action::ClearField);
                }
                self.settle(now, &mut out);
                return out;
            }
        }
        let was_armed = self.armed.map(|(power, _)| power);
        if !input.keeps_armed() {
            self.armed = None;
        }
        match input {
            Input::Submit { empty } => self.submit(empty, now, &mut out),
            Input::FieldEdited => {
                // The field refuses input while an attempt or a wait runs.
                if self.stage == Stage::Idle && self.wait_until.is_none() {
                    self.clear_lines();
                }
            }
            Input::Escape | Input::FocusLost => self.wipe_field(&mut out),
            Input::SelectUser(index) => self.select_user(index, &mut out),
            Input::CycleSession => {
                if self.stage == Stage::Idle && self.fatal.is_none() && self.sessions.len() > 1 {
                    self.session = (self.session + 1) % self.sessions.len();
                }
            }
            Input::PressPower(power) => self.press_power(power, was_armed, now, &mut out),
            Input::Greetd(reply) => self.reply(reply, now, &mut out),
            Input::PowerFailed(power) => self.power_failed = Some(power),
            Input::Tick => {
                let waits = matches!(self.stage, Stage::Auth { .. } | Stage::Starting);
                if waits && self.deadline.is_some_and(|deadline| now >= deadline) {
                    self.fail(Failure::Unavailable, now, &mut out);
                }
            }
            Input::Activity | Input::Navigate => {}
            Input::CapsLock(on) => self.caps = on,
        }
        self.settle(now, &mut out);
        out
    }

    /// What to draw at `now`. Pure: it changes nothing.
    #[must_use]
    pub fn scene(&self, now: Instant) -> Scene {
        let phase = if self.dimmed || self.dim_due(now) {
            Phase::Dimmed
        } else if let Some(kind) = self.fatal {
            Phase::Fatal(kind)
        } else {
            match self.stage {
                Stage::Auth { .. } => Phase::Checking,
                Stage::Starting | Stage::Done => Phase::Entering,
                Stage::Idle => match self.wait_left(now) {
                    Some(left) => Phase::Waiting {
                        seconds: whole_seconds(left),
                    },
                    None => Phase::Idle,
                },
            }
        };
        let mut lines = Vec::new();
        match self.fatal {
            Some(FatalKind::NotStartedByGreetd) => lines.push(Line::NotStartedByGreetd),
            Some(FatalKind::NoAccounts) => lines.push(Line::NoAccounts),
            Some(FatalKind::NoSessions) => lines.push(Line::NoSessions),
            None => {}
        }
        lines.extend(self.infos.iter().cloned().map(Line::Info));
        match self.result {
            Some(Failure::Refused) => {
                lines.push(Line::Refused);
                if self.backoff.failures() >= FAILLOCK_HINT_FROM {
                    lines.push(Line::FaillockHint);
                }
            }
            Some(Failure::Unavailable) => lines.push(Line::Unavailable),
            Some(Failure::MoreThanPassword) => lines.push(Line::MoreThanPassword),
            Some(Failure::Abandoned) | None => {}
        }
        if let Some(power) = self.power_failed {
            lines.push(Line::PowerFailed(power));
        }
        if self.caps {
            lines.push(Line::Caps);
        }
        Scene {
            phase,
            user: self.user,
            session: self.session,
            lines,
            armed: self
                .armed
                .filter(|(_, at)| now < *at + ARM_TIMEOUT)
                .map(|(power, _)| power),
            caps: self.caps,
            shake_started: self
                .shake
                .filter(|started| now.saturating_duration_since(*started) < SHAKE),
        }
    }

    /// What is left of the wait at `now`, while one runs.
    fn wait_left(&self, now: Instant) -> Option<Duration> {
        self.wait_until
            .map(|until| until.saturating_duration_since(now))
            .filter(|left| !left.is_zero())
    }

    /// Whether the screen has been left alone long enough to go black. An
    /// attempt in flight never dims.
    fn dim_due(&self, now: Instant) -> bool {
        self.stage == Stage::Idle && now.saturating_duration_since(self.last_activity) >= DIM_AFTER
    }

    /// Lets what `now` has overtaken end: the wait, the armed button, the
    /// lit screen.
    fn expire(&mut self, now: Instant, out: &mut Vec<Action>) {
        if self.wait_until.is_some_and(|until| now >= until) {
            self.wait_until = None;
        }
        if self.armed.is_some_and(|(_, at)| now >= at + ARM_TIMEOUT) {
            self.armed = None;
        }
        if !self.dimmed && self.dim_due(now) {
            self.dimmed = true;
            self.armed = None;
            out.push(Action::ClearField);
        }
    }

    fn submit(&mut self, empty: bool, now: Instant, out: &mut Vec<Action>) {
        if empty || self.fatal.is_some() || self.stage != Stage::Idle || self.wait_until.is_some() {
            return;
        }
        // The name is the selected entry of the account list, never free text.
        let Some(username) = self.accounts.get(self.user).map(|a| a.name.clone()) else {
            return;
        };
        self.clear_lines();
        self.stage = Stage::Auth {
            secret_sent: false,
            field_wiped: false,
            prompts: 0,
        };
        self.request(Action::CreateSession { username }, now, out);
    }

    /// Sends one request and gives greetd the whole deadline to answer it.
    fn request(&mut self, request: Action, now: Instant, out: &mut Vec<Action>) {
        self.deadline = Some(now + REPLY_DEADLINE);
        out.push(request);
    }

    fn reply(&mut self, reply: Result<Response, ()>, now: Instant, out: &mut Vec<Action>) {
        match self.stage {
            // Nobody waits for this.
            Stage::Idle | Stage::Done => {}
            Stage::Auth {
                secret_sent,
                field_wiped,
                prompts,
            } => match reply {
                Ok(Response::AuthMessage { kind, text }) => match kind {
                    AuthMessageType::Secret if secret_sent => {
                        self.fail(Failure::MoreThanPassword, now, out);
                    }
                    // The field no longer holds what was submitted: an
                    // empty answer would be a refusal PAM counts.
                    AuthMessageType::Secret if field_wiped => {
                        self.fail(Failure::Abandoned, now, out);
                    }
                    AuthMessageType::Secret => {
                        self.stage = Stage::Auth {
                            secret_sent: true,
                            field_wiped,
                            prompts,
                        };
                        self.request(Action::SendSecret, now, out);
                    }
                    AuthMessageType::Visible => self.fail(Failure::MoreThanPassword, now, out),
                    AuthMessageType::Info | AuthMessageType::Error => {
                        if prompts >= MAX_INFO_PROMPTS {
                            self.fail(Failure::MoreThanPassword, now, out);
                        } else {
                            self.stage = Stage::Auth {
                                secret_sent,
                                field_wiped,
                                prompts: prompts + 1,
                            };
                            self.show_info(&text);
                            self.request(Action::SendEmptyResponse, now, out);
                        }
                    }
                },
                Ok(Response::Success) => self.start_session(now, out),
                Ok(Response::Error {
                    error_type: ErrorType::AuthError,
                    ..
                }) => self.fail(Failure::Refused, now, out),
                Ok(Response::Error {
                    error_type: ErrorType::Error,
                    ..
                })
                | Err(()) => self.fail(Failure::Unavailable, now, out),
            },
            Stage::Starting => {
                let name = self.accounts.get(self.user).map(|a| a.name.clone());
                match (reply, name) {
                    (Ok(Response::Success), Some(name)) => {
                        self.stage = Stage::Done;
                        self.deadline = None;
                        out.push(Action::RememberUser(name));
                        out.push(Action::Exit);
                    }
                    _ => self.fail(Failure::Unavailable, now, out),
                }
            }
        }
    }

    /// greetd authenticated the user: start the selected session.
    fn start_session(&mut self, now: Instant, out: &mut Vec<Action>) {
        let Some(session) = self.sessions.get(self.session) else {
            self.fail(Failure::Unavailable, now, out);
            return;
        };
        let start = Action::StartSession {
            cmd: crate::sessions::shell_command(&session.argv),
            env: session.env.clone(),
        };
        self.stage = Stage::Starting;
        // The password has done its work.
        out.push(Action::ClearField);
        self.request(start, now, out);
    }

    /// Ends the attempt in flight: the session is cancelled, the field wiped
    /// and a wait imposed. Nothing of the attempt is awaited afterwards.
    fn fail(&mut self, failure: Failure, now: Instant, out: &mut Vec<Action>) {
        out.push(Action::CancelSession);
        out.push(Action::ClearField);
        self.stage = Stage::Idle;
        self.deadline = None;
        let wait = self.backoff.record(match failure {
            Failure::Refused => Verdict::Refused,
            Failure::MoreThanPassword => Verdict::Unsupported,
            Failure::Unavailable | Failure::Abandoned => Verdict::Unavailable,
        });
        self.wait_until = Some(now + wait);
        self.result = Some(failure);
        self.shake = (failure == Failure::Refused).then_some(now);
        // The result stays on screen a whole minute before the dimming.
        self.last_activity = now;
    }

    fn show_info(&mut self, text: &str) {
        let text = sanitize(text);
        if text.is_empty() {
            return;
        }
        if self.infos.len() >= MAX_INFO_LINES {
            self.infos.remove(0);
        }
        self.infos.push(text);
    }

    /// Escape, or the focus going away.
    fn wipe_field(&mut self, out: &mut Vec<Action>) {
        if self.fatal.is_some() {
            return;
        }
        if let Stage::Auth {
            secret_sent: false,
            field_wiped,
            ..
        } = &mut self.stage
        {
            *field_wiped = true;
        }
        out.push(Action::ClearField);
    }

    fn select_user(&mut self, index: usize, out: &mut Vec<Action>) {
        if self.fatal.is_some()
            || self.stage != Stage::Idle
            || index == self.user
            || index >= self.accounts.len()
        {
            return;
        }
        self.user = index;
        self.clear_lines();
        out.push(Action::ClearField);
    }

    fn press_power(
        &mut self,
        power: Power,
        was_armed: Option<Power>,
        now: Instant,
        out: &mut Vec<Action>,
    ) {
        // Refused while an attempt is in flight or the session starts.
        if self.stage != Stage::Idle {
            return;
        }
        self.power_failed = None;
        let can = match power {
            Power::Suspend => self.can.suspend,
            Power::Reboot => self.can.reboot,
            Power::PowerOff => self.can.power_off,
        };
        if !can {
            return;
        }
        if power == Power::Suspend || was_armed == Some(power) {
            out.push(Action::Power(power));
        } else {
            self.armed = Some((power, now));
        }
    }

    /// Every line except `Caps`.
    fn clear_lines(&mut self) {
        self.result = None;
        self.infos.clear();
        self.power_failed = None;
        self.shake = None;
    }

    /// The earliest instant at which something changes by itself.
    fn next_wake(&self, now: Instant) -> Option<Instant> {
        let in_flight = matches!(self.stage, Stage::Auth { .. } | Stage::Starting);
        let deadline = self.deadline.filter(|_| in_flight);
        let dim =
            (self.stage == Stage::Idle && !self.dimmed).then_some(self.last_activity + DIM_AFTER);
        // The countdown shows whole seconds: wake when it changes, the last
        // time when the wait ends. Nothing counts down on a black screen.
        let countdown = self.wait_left(now).filter(|_| !self.dimmed).map(|left| {
            let shown = Duration::from_secs(u64::from(whole_seconds(left)));
            now + left.saturating_sub(shown.saturating_sub(Duration::from_secs(1)))
        });
        let disarm = self.armed.map(|(_, at)| at + ARM_TIMEOUT);
        [deadline, dim, countdown, disarm]
            .into_iter()
            .flatten()
            .min()
    }

    /// Asks for the next wake when it is not the one already asked for.
    fn settle(&mut self, now: Instant, out: &mut Vec<Action>) {
        if self.woken.is_some_and(|at| now >= at) {
            self.woken = None;
        }
        if self.stage == Stage::Done {
            return;
        }
        if let Some(wake) = self.next_wake(now) {
            if self.woken != Some(wake) {
                self.woken = Some(wake);
                out.push(Action::WakeAt(wake));
            }
        }
    }
}

/// A duration as the countdown shows it: whole seconds, rounded up.
fn whole_seconds(left: Duration) -> u32 {
    let seconds = left.as_secs() + u64::from(left.subsec_nanos() > 0);
    u32::try_from(seconds).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests;
