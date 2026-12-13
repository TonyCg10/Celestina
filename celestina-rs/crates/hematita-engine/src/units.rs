//! The one unit action path: start, stop or restart a listed `.service` or
//! `.socket` through systemd, on the bus of its scope.
//!
//! The user's own manager authorises nothing; the system manager lets polkit
//! decide per call, and whatever polkit answers becomes one of the typed
//! outcomes a window turns into Spanish. See ADR 0010. [`act`] blocks until
//! systemd (and on the system bus polkit and the person) answered, at most
//! [`ACTION_TIMEOUT`]; a caller with a window runs it on a worker thread.

use std::sync::{Arc, Mutex};

use hematita_core::services::{self, is_actionable, UnitKind};

use crate::sampler::{Section, ServiceSnapshot};
use crate::watchdog::{self, Waited};

pub use hematita_core::services::{Outcome, Scope};

/// What a person may ask of a unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Start,
    Stop,
    Restart,
}

impl Action {
    /// The manager's method for this action.
    fn method(self) -> &'static str {
        match self {
            Self::Start => "StartUnit",
            Self::Stop => "StopUnit",
            Self::Restart => "RestartUnit",
        }
    }
}

const SYSTEMD_SERVICE: &str = "org.freedesktop.systemd1";
const SYSTEMD_OBJECT: &str = "/org/freedesktop/systemd1";
const SYSTEMD_MANAGER: &str = "org.freedesktop.systemd1.Manager";
/// systemd's job mode: whatever conflicts with this job is stopped. It is what
/// `systemctl` itself asks for.
const REPLACE: &str = "replace";

/// How long an action waits for systemd's reply, connection included. The
/// default 25 seconds is a bus timeout, not a human one: a system unit's call
/// does not return until polkit has asked the person and the person has
/// answered, which is a dialog somebody may reach for a password manager to
/// answer. Five minutes is longer than any prompt anyone should be left with.
///
/// The call cannot bound itself — `Proxy::call_with_flags` ignores the
/// connection's `method_timeout` — so [`watchdog::answer_within`] enforces
/// this: when it passes, the action reads as `failed` and its connection is
/// closed, which fails the call still waiting on it and ends its thread.
pub const ACTION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);

/// The thread one action's call runs on, under the worker's watchdog.
const CALL_THREAD: &str = "hematita-systemd-call";

/// Whether `listing` carries `name` on the manager of `scope`, and the unit
/// is one that can be started or stopped (a `.service` or a `.socket`). The
/// listing is the authority on what exists: a name it does not carry on that
/// manager is refused rather than sent to systemd to be answered with
/// `NoSuchUnit`.
#[must_use]
pub fn admits(listing: &ServiceSnapshot, name: &str, scope: Scope) -> bool {
    let section = match scope {
        Scope::System => &listing.system,
        Scope::User => &listing.user,
    };
    let listed = match section {
        Section::Available(units) => units.iter().any(|unit| unit.name == name),
        Section::Unavailable(_) => false,
    };
    listed && is_actionable(UnitKind::of_name(name))
}

/// Asks the manager of `scope` to `action` the unit `name`, blocking until it
/// answered or [`ACTION_TIMEOUT`] passed. A unit [`admits`] refuses is
/// `Refused`, without a bus.
#[must_use]
pub fn act(listing: &ServiceSnapshot, name: &str, scope: Scope, action: Action) -> Outcome {
    if !admits(listing, name, scope) {
        return Outcome::Refused;
    }
    call_unit(scope, name.to_owned(), action.method())
}

/// What one `StartUnit`/`StopUnit`/`RestartUnit` call means to the person: a
/// method error is read through its name, anything else is a failure.
fn outcome_of_call(result: Result<(), zbus::Error>) -> Outcome {
    match result {
        Ok(()) => Outcome::Done,
        Err(zbus::Error::MethodError(name, ..)) => services::outcome_of_dbus_error(name.as_str()),
        Err(_) => Outcome::Failed,
    }
}

/// What one call answered, including the reply that is not a reply: a `None`
/// body is a call that was sent but whose answer never arrived as one, which
/// is a failure like any other rather than a silent success.
fn outcome_of_reply(
    result: Result<Option<zbus::zvariant::OwnedObjectPath>, zbus::Error>,
) -> Outcome {
    match result {
        Ok(Some(_job)) => Outcome::Done,
        Ok(None) => Outcome::Failed,
        Err(error) => outcome_of_call(Err(error)),
    }
}

/// One unit action, start to finish, from this worker thread, waiting at
/// most [`ACTION_TIMEOUT`] for it.
///
/// The connection and the call run on their own thread under the watchdog;
/// the connection is left where the watchdog can reach it, so an expired
/// wait closes it rather than leaving a call parked on it until the process
/// exits.
fn call_unit(scope: Scope, name: String, method: &'static str) -> Outcome {
    let line: Arc<Mutex<CallLine<zbus::blocking::Connection>>> =
        Arc::new(Mutex::new(CallLine::Opening));
    let shared = Arc::clone(&line);
    let waited = watchdog::answer_within(CALL_THREAD, ACTION_TIMEOUT, move || {
        ask_manager(scope, &name, method, &shared)
    });
    outcome_of_wait(waited, || {
        let connection = line.lock().ok().and_then(|mut line| line.expire());
        if let Some(connection) = connection {
            // Shutting the socket fails the call still waiting on it.
            let _ = connection.close();
        }
    })
}

/// Where one action's connection stands, shared by its call and the
/// watchdog that may give up on it.
#[derive(Debug, PartialEq, Eq)]
enum CallLine<C> {
    /// The connection is being opened.
    Opening,
    /// The call is being made over it.
    Open(C),
    /// The watchdog gave up; a connection opened now must not be used.
    Expired,
}

impl<C: Clone> CallLine<C> {
    /// Records the opened connection; false when the watchdog already gave
    /// up, so the call is not made after the page was told it failed.
    fn open(&mut self, connection: &C) -> bool {
        if matches!(self, Self::Expired) {
            return false;
        }
        *self = Self::Open(connection.clone());
        true
    }

    /// Gives up on the call: the open connection, if any, to close.
    fn expire(&mut self) -> Option<C> {
        match std::mem::replace(self, Self::Expired) {
            Self::Open(connection) => Some(connection),
            Self::Opening | Self::Expired => None,
        }
    }
}

/// What a bounded wait for one action means to the person; `release` runs
/// only when the wait expired.
fn outcome_of_wait(waited: std::io::Result<Waited<Outcome>>, release: impl FnOnce()) -> Outcome {
    match waited {
        Ok(Waited::Answered(outcome)) => outcome,
        Ok(Waited::Expired) => {
            release();
            Outcome::Failed
        }
        Ok(Waited::Lost) | Err(_) => Outcome::Failed,
    }
}

/// Opens this action's own connection, leaves a handle to it on `line` and
/// makes the call, unless the watchdog gave up while it was opening.
///
/// The call carries `AllowInteractiveAuth`: systemd passes that message flag
/// to polkit as `AllowUserInteraction`, and without it polkit never consults
/// an authentication agent — it refuses with
/// `InteractiveAuthorizationRequired` even on a session that has one (see
/// ADR 0010). The returned object path is the job systemd queued; the page
/// reports the call, not the job, so it is dropped.
fn ask_manager(
    scope: Scope,
    name: &str,
    method: &str,
    line: &Mutex<CallLine<zbus::blocking::Connection>>,
) -> Outcome {
    let builder = match scope {
        Scope::System => zbus::blocking::connection::Builder::system(),
        Scope::User => zbus::blocking::connection::Builder::session(),
    };
    let Ok(connection) = builder.and_then(|builder| builder.build()) else {
        return Outcome::Failed;
    };
    if !line.lock().is_ok_and(|mut line| line.open(&connection)) {
        return Outcome::Failed;
    }
    let Ok(proxy) = zbus::blocking::Proxy::new(
        &connection,
        SYSTEMD_SERVICE,
        SYSTEMD_OBJECT,
        SYSTEMD_MANAGER,
    ) else {
        return Outcome::Failed;
    };
    outcome_of_reply(
        proxy.call_with_flags::<_, _, zbus::zvariant::OwnedObjectPath>(
            method,
            zbus::proxy::MethodFlags::AllowInteractiveAuth.into(),
            &(name, REPLACE),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use hematita_core::services::Unit;

    fn unit(name: &str, scope: Scope) -> Unit {
        Unit {
            name: name.to_owned(),
            description: "a unit".to_owned(),
            scope,
            active: "active".to_owned(),
            sub: "running".to_owned(),
        }
    }

    fn listing() -> ServiceSnapshot {
        ServiceSnapshot {
            system: Section::Available(vec![
                unit("sshd.service", Scope::System),
                unit("boot.mount", Scope::System),
            ]),
            user: Section::Available(vec![unit("at-spi-dbus-bus.service", Scope::User)]),
        }
    }

    fn method_error(name: &str) -> zbus::Error {
        let message = zbus::message::Message::method_call("/org/freedesktop/systemd1", "StopUnit")
            .expect("a well-formed path and member")
            .build(&())
            .expect("a message with an empty body");
        zbus::Error::MethodError(
            zbus::names::OwnedErrorName::try_from(name).expect("a well-formed error name"),
            None,
            message,
        )
    }

    #[test]
    fn a_call_reads_as_the_outcome_its_error_name_means() {
        assert_eq!(outcome_of_call(Ok(())), Outcome::Done);
        assert_eq!(
            outcome_of_call(Err(method_error(
                "org.freedesktop.DBus.Error.InteractiveAuthorizationRequired"
            ))),
            Outcome::NoAgent
        );
        assert_eq!(
            outcome_of_call(Err(method_error("org.freedesktop.DBus.Error.AccessDenied"))),
            Outcome::Denied
        );
        assert_eq!(
            outcome_of_call(Err(method_error("org.freedesktop.systemd1.NoSuchUnit"))),
            Outcome::Failed
        );
        // Anything that is not a method error is a failure, not a refusal.
        assert_eq!(
            outcome_of_call(Err(zbus::Error::InvalidReply)),
            Outcome::Failed
        );
    }

    #[test]
    fn a_reply_without_a_job_path_is_a_failure_not_a_success() {
        let job = zbus::zvariant::OwnedObjectPath::try_from("/org/freedesktop/systemd1/job/7")
            .expect("a well-formed object path");
        assert_eq!(outcome_of_reply(Ok(Some(job))), Outcome::Done);
        assert_eq!(outcome_of_reply(Ok(None)), Outcome::Failed);
        assert_eq!(
            outcome_of_reply(Err(method_error(
                "org.freedesktop.DBus.Error.InteractiveAuthorizationRequired"
            ))),
            Outcome::NoAgent
        );
    }

    #[test]
    fn an_action_nobody_answers_in_time_fails_and_releases_its_call() {
        let mut released = false;
        assert_eq!(
            outcome_of_wait(Ok(Waited::Expired), || released = true),
            Outcome::Failed
        );
        assert!(released, "the expired call's connection is closed");
        let mut released = false;
        assert_eq!(
            outcome_of_wait(Ok(Waited::Answered(Outcome::Denied)), || released = true),
            Outcome::Denied
        );
        assert!(!released, "an answered call keeps nothing to release");
        assert_eq!(outcome_of_wait(Ok(Waited::Lost), || {}), Outcome::Failed);
        assert_eq!(
            outcome_of_wait(Err(std::io::Error::other("no thread")), || {}),
            Outcome::Failed
        );
    }

    #[test]
    fn a_call_line_the_watchdog_gave_up_on_is_never_used() {
        let mut line = CallLine::Opening;
        assert!(line.open(&7_u8));
        assert_eq!(line.expire(), Some(7), "the open connection is closed");
        assert!(!line.open(&8), "opened too late: no call is made");
        let mut early: CallLine<u8> = CallLine::Opening;
        assert_eq!(early.expire(), None, "nothing opened yet");
        assert!(!early.open(&9));
    }

    #[test]
    fn a_unit_the_latest_listing_does_not_carry_is_not_asked_for() {
        let listing = listing();
        assert!(admits(&listing, "sshd.service", Scope::System));
        assert!(admits(&listing, "at-spi-dbus-bus.service", Scope::User));
        // The right name on the wrong manager is not this unit.
        assert!(!admits(&listing, "sshd.service", Scope::User));
        assert!(!admits(&listing, "nothing.service", Scope::System));
        assert_eq!(
            act(&listing, "nothing.service", Scope::System, Action::Restart),
            Outcome::Refused
        );
        // A manager whose listing could not be read lists nothing.
        let unread = ServiceSnapshot {
            system: Section::Unavailable(crate::sampler::Reason {
                kind: crate::sampler::ReasonKind::Unreadable,
                path: String::new(),
            }),
            user: Section::Available(Vec::new()),
        };
        assert!(!admits(&unread, "sshd.service", Scope::System));
    }

    #[test]
    fn only_a_service_or_a_socket_is_ever_asked_of_the_bus() {
        // The refusal `act` applies before it spawns anything, expressed over
        // the same predicate it calls.
        for name in ["sshd.service", "cups.socket"] {
            assert!(is_actionable(UnitKind::of_name(name)));
        }
        for name in ["user.slice", "boot.mount", "x.timer", "weird"] {
            assert!(!is_actionable(UnitKind::of_name(name)));
        }
    }

    #[test]
    fn a_listed_unit_that_cannot_be_started_is_refused_without_a_bus() {
        let listing = listing();
        assert!(!admits(&listing, "boot.mount", Scope::System));
        assert_eq!(
            act(&listing, "boot.mount", Scope::System, Action::Start),
            Outcome::Refused
        );
    }

    #[test]
    fn each_action_is_the_managers_method() {
        assert_eq!(Action::Start.method(), "StartUnit");
        assert_eq!(Action::Stop.method(), "StopUnit");
        assert_eq!(Action::Restart.method(), "RestartUnit");
    }
}
