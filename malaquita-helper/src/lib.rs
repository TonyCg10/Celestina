//! Malaquita's root helper: one privileged package operation per pkexec
//! call. The argv is the whole request and is refused before libalpm opens;
//! events go out as JSON lines, answers come back on stdin.

#![forbid(unsafe_code)]

pub mod backend;
pub mod cleanup;
pub mod config;
pub mod console;
pub mod copy;
pub mod files;
pub mod protected;
pub mod session;
pub mod trans;

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use malaquita_proto::{Event, Outcome, Request, SESSION_IDLE_SECS};

use crate::cleanup::Runner;
use crate::config::Settings;
use crate::console::Console;
use crate::session::Session;
use crate::trans::{Context, Transactions};

/// The helper's exit status for each outcome. 126 and 127 are pkexec's own
/// (not authorised, no agent), so the helper never uses them.
#[must_use]
pub fn exit_code(outcome: &Outcome) -> u8 {
    match outcome {
        Outcome::Done => 0,
        Outcome::Failed { .. } => 1,
        Outcome::Refused => 2,
        Outcome::Cancelled => 3,
        Outcome::Locked => 4,
        Outcome::NeedsUpgrade => 5,
        Outcome::Conflict { .. } => 6,
        Outcome::Protected { .. } => 7,
        Outcome::NoAgent => 8,
        Outcome::Denied => 9,
    }
}

/// What the process was started with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    /// The words after the program name; `None` for one that is not UTF-8.
    pub argv: Option<Vec<String>>,
    pub pkexec_uid: Option<String>,
    pub euid_is_root: bool,
    /// Where package files are staged (`files::STAGING_BASE`).
    pub staging: PathBuf,
    /// The running kernel's release.
    pub release: String,
}

/// `PKEXEC_UID` as pkexec sets it: decimal digits only.
#[must_use]
pub fn parse_caller(text: Option<&str>) -> Option<u32> {
    let text = text?;
    if text.is_empty() || text.len() > 10 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// Everything after the pipes exist. `open` loads the configuration and
/// libalpm; it runs only once the request, the caller and root are checked.
/// The final `Result` event is written here, except for `aur-session`,
/// whose operations each end with their own.
pub fn run<T, O>(
    invocation: &Invocation,
    console: &Rc<Console>,
    open: O,
    journal: &mut Runner<'_>,
) -> Outcome
where
    T: Transactions,
    O: FnOnce(&Rc<Console>) -> Result<(T, Settings), String>,
{
    let outcome = dispatch(invocation, console, open, journal);
    if let Some(outcome) = &outcome {
        console.emit(&Event::Result {
            outcome: outcome.clone(),
        });
    }
    outcome.unwrap_or(Outcome::Done)
}

fn refuse(console: &Console, why: &str) -> Option<Outcome> {
    console.log(why);
    Some(Outcome::Refused)
}

fn dispatch<T, O>(
    invocation: &Invocation,
    console: &Rc<Console>,
    open: O,
    journal: &mut Runner<'_>,
) -> Option<Outcome>
where
    T: Transactions,
    O: FnOnce(&Rc<Console>) -> Result<(T, Settings), String>,
{
    let Some(argv) = &invocation.argv else {
        return refuse(console, copy::NOT_UTF8_ARGUMENT);
    };
    let request = match Request::from_argv(argv) {
        Ok(request) => request,
        Err(refused) => return refuse(console, &refused.to_string()),
    };
    let Some(caller) = parse_caller(invocation.pkexec_uid.as_deref()) else {
        return refuse(console, copy::NO_CALLER);
    };
    if !invocation.euid_is_root {
        return Some(Outcome::Failed {
            message: copy::NOT_ROOT.to_owned(),
        });
    }
    if request == Request::VacuumJournal {
        return Some(cleanup::vacuum_journal(console, journal));
    }
    let (mut trans, settings) = match open(console) {
        Ok(opened) => opened,
        Err(message) => return Some(Outcome::Failed { message }),
    };
    if settings.xfer_ignored {
        console.log(copy::XFER_COMMAND_IGNORED);
    }
    let ctx = Context::new(&trans, console, &settings.hold_pkgs, &invocation.release);
    let trans: &mut dyn Transactions = &mut trans;
    Some(match &request {
        Request::Upgrade { install } => trans::upgrade(trans, console, &ctx, install),
        Request::Install(names) => trans::install(trans, console, &ctx, names),
        Request::Remove(names) => trans::remove(trans, console, &ctx, names, false),
        Request::RemoveDeps(names) => trans::remove(trans, console, &ctx, names, true),
        Request::RemoveOrphans => trans::remove_orphans(trans, console, &ctx),
        Request::CleanCache => cleanup::clean_cache(trans, console, &settings.cache_dirs),
        Request::VacuumJournal => cleanup::vacuum_journal(console, journal),
        Request::AurSession { .. } => {
            serve_session(trans, console, &ctx, caller, &invocation.staging);
            return None;
        }
    })
}

fn serve_session(
    trans: &mut dyn Transactions,
    console: &Console,
    ctx: &Context,
    caller: u32,
    staging: &Path,
) {
    Session::new(ctx, caller, staging).serve(
        trans,
        console,
        Duration::from_secs(SESSION_IDLE_SECS),
    );
}
