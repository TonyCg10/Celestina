//! Suspend, restart and power off through logind (greeter design §5.2,
//! "Power"): `org.freedesktop.login1.Manager` on the system bus, blocking, on
//! a worker thread.
//!
//! The recipe is the shell's (`celestina/src/energy/logind.rs`), written again:
//! the shell's carries the lock's proof for a suspend, and the greeter has no
//! session to lock, so the two differ and nothing is shared (the design
//! records the comparison). What is the same: ask `Can*` first, act only on
//! the answer `yes`, and never ask logind to authenticate interactively.
//!
//! The answer at start decides which capsules are drawn. The worker asks
//! again right before it acts: what was true at start may not be a minute
//! later, and a capsule that is drawn must not do what logind now refuses.
#![forbid(unsafe_code)]

use std::fmt;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::Duration;

use celestina_greetd::machine::{Power, PowerCan};
use zbus::blocking::connection::Builder;
use zbus::blocking::Connection;

const LOGIND_NAME: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
const MANAGER_INTERFACE: &str = "org.freedesktop.login1.Manager";
/// The only answer of a `Can*` probe that allows the action. `challenge`
/// would need an authentication the greeter cannot give.
const ALLOWED: &str = "yes";

/// How long one call to logind may take.
pub const METHOD_TIMEOUT: Duration = Duration::from_secs(10);

/// What stops a power request.
#[derive(Debug)]
pub enum PowerError {
    /// The system bus was not reached.
    Bus(Box<zbus::Error>),
    /// No connection was made at start, so nothing can be asked.
    NoBus,
    /// logind did not take the call.
    Call {
        method: &'static str,
        source: Box<zbus::Error>,
    },
    /// logind's answer was not the text a probe answers with.
    Reply {
        method: &'static str,
        source: Box<zbus::Error>,
    },
    /// The probe answered something other than `yes`.
    NotAllowed { probe: &'static str },
}

impl fmt::Display for PowerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PowerError::Bus(_) => f.write_str("cannot reach the system bus"),
            PowerError::NoBus => f.write_str("the system bus was not reached at start"),
            PowerError::Call { method, .. } => write!(f, "logind did not take {method}"),
            PowerError::Reply { method, .. } => {
                write!(f, "logind's answer to {method} is not a text")
            }
            PowerError::NotAllowed { probe } => {
                write!(f, "logind did not answer {probe} with yes")
            }
        }
    }
}

impl std::error::Error for PowerError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            PowerError::Bus(source)
            | PowerError::Call { source, .. }
            | PowerError::Reply { source, .. } => Some(source.as_ref()),
            PowerError::NoBus | PowerError::NotAllowed { .. } => None,
        }
    }
}

/// A connection to the system bus whose calls are bounded by
/// [`METHOD_TIMEOUT`]. zbus finds the bus as every client does, so
/// `DBUS_SYSTEM_BUS_ADDRESS` names another one.
///
/// # Errors
///
/// [`PowerError::Bus`] when the bus is not there or refuses the connection.
pub fn connect() -> Result<Connection, PowerError> {
    Builder::system()
        .and_then(|builder| builder.method_timeout(METHOD_TIMEOUT).build())
        .map_err(|source| PowerError::Bus(Box::new(source)))
}

/// The probe and the method of `power`.
const fn names(power: Power) -> (&'static str, &'static str) {
    match power {
        Power::Suspend => ("CanSuspend", "Suspend"),
        Power::Reboot => ("CanReboot", "Reboot"),
        Power::PowerOff => ("CanPowerOff", "PowerOff"),
    }
}

/// Whether logind answers `probe` with `yes`.
fn allowed(connection: &Connection, probe: &'static str) -> Result<bool, PowerError> {
    let reply = connection
        .call_method(
            Some(LOGIND_NAME),
            LOGIND_PATH,
            Some(MANAGER_INTERFACE),
            probe,
            &(),
        )
        .map_err(|source| PowerError::Call {
            method: probe,
            source: Box::new(source),
        })?;
    let answer = reply
        .body()
        .deserialize::<String>()
        .map_err(|source| PowerError::Reply {
            method: probe,
            source: Box::new(source),
        })?;
    Ok(answer == ALLOWED)
}

/// What logind allows now. A probe that fails counts as "no" and is logged.
#[must_use]
pub fn can(connection: &Connection) -> PowerCan {
    let ask = |power: Power| {
        allowed(connection, names(power).0).unwrap_or_else(|error| {
            tracing::warn!(%error, "logind did not say what it can do");
            false
        })
    };
    PowerCan {
        suspend: ask(Power::Suspend),
        reboot: ask(Power::Reboot),
        power_off: ask(Power::PowerOff),
    }
}

/// Asks logind whether it can do `power` and, only if it answers `yes`, asks
/// it to, without interactive authentication.
///
/// # Errors
///
/// [`PowerError::NotAllowed`] when the probe says anything but `yes` (nothing
/// else is then sent), or the failure of either call.
pub fn act(connection: &Connection, power: Power) -> Result<(), PowerError> {
    let (probe, method) = names(power);
    if !allowed(connection, probe)? {
        return Err(PowerError::NotAllowed { probe });
    }
    // `false`: logind must not start an authentication dialogue.
    connection
        .call_method(
            Some(LOGIND_NAME),
            LOGIND_PATH,
            Some(MANAGER_INTERFACE),
            method,
            &(false,),
        )
        .map(drop)
        .map_err(|source| PowerError::Call {
            method,
            source: Box::new(source),
        })
}

/// Starts the worker. It connects with `connect`, sends what logind allows
/// through `can` once (all `false` without a bus) and then carries out every
/// [`Power`] sent to it, calling `failed` on its own thread for one that did
/// not go through; `failed` must only post to the loop. The connection is
/// made once: a bus that was not there at start is not looked for again. The
/// thread ends when the returned sender is dropped.
pub fn spawn(
    connect: impl FnOnce() -> Result<Connection, PowerError> + Send + 'static,
    can: Sender<PowerCan>,
    failed: impl Fn(Power) + Send + 'static,
) -> Sender<Power> {
    let (requests, queue) = mpsc::channel::<Power>();
    let spawned = thread::Builder::new()
        .name("logind".to_owned())
        .spawn(move || {
            let connection = match connect() {
                Ok(connection) => Some(connection),
                Err(error) => {
                    tracing::warn!(%error, "no power buttons: logind cannot be asked");
                    None
                }
            };
            let answer = connection.as_ref().map(self::can).unwrap_or_default();
            // Nobody waits any more when the start gave up: not an error.
            let _ = can.send(answer);
            drop(can);
            for power in queue {
                let done = match &connection {
                    Some(connection) => act(connection, power),
                    None => Err(PowerError::NoBus),
                };
                match done {
                    Ok(()) => tracing::info!(?power, "logind took the power request"),
                    Err(error) => {
                        tracing::warn!(?power, %error, "the power request did not go through");
                        failed(power);
                    }
                }
            }
        });
    if let Err(error) = spawned {
        tracing::error!(%error, "cannot start the logind worker");
    }
    requests
}
