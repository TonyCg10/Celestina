//! The single-instance hand-off: a second launch asks the running window to
//! raise itself, or to open its files, and exits
//! (`celestina_app::activation`, over `celestina_core::activation`).

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use celestina_app::activation::{self, Handoff};
use celestina_core::activation::{
    self as core_activation, Activatable, ActivationError, ActivationName, Claim, Owner,
};

use crate::app::Message;

/// The Rust build's bus name and app id; the Qt build keeps
/// `org.celestina.Fluorita` until the switch, so the two can run side by side.
pub const NAME: ActivationName = ActivationName("org.celestina.FluoritaRust");

/// Fluorita's own interface, served at the activation object path beside the
/// shared one: `Edit(s key)` opens one file in an editor window of its own.
pub const EDIT_INTERFACE: &str = "org.celestina.Fluorita1";

/// Claims [`NAME`] before any window exists. A running instance takes this
/// launch, with `argv_paths` if any, and the process exits 0 here; `None`
/// means the bus could not settle it (said on stderr) and the launch goes on
/// alone. `edits` carries the `Edit` requests, connected like `raise`.
pub fn claim(raise: &Handoff<Message>, edits: &EditInbox, argv_paths: &[PathBuf]) -> Option<Owner> {
    let owner = activation::serve(NAME, raise, argv_paths, || Message::Activate, Message::Open)?;
    serve_edits(&owner, edits);
    Some(owner)
}

/// `fluorita-rust --edit PATH`: a running instance opens the editor and this
/// launch ends (status 0); otherwise this launch claims the name, serves it
/// and starts with that editor only. A running instance that refuses or does
/// not answer ends this launch with status 1: a second instance beside it is
/// what the claim exists to prevent. One that has only just claimed the name
/// and does not serve `Fluorita1` yet is asked again, a few times.
pub fn claim_for_edit(raise: &Handoff<Message>, edits: &EditInbox, path: &Path) -> Option<Owner> {
    let first = send_edit(path);
    match first_answer(&first) {
        FirstAnswer::Taken => std::process::exit(0),
        FirstAnswer::Claim => {}
        FirstAnswer::Retry => {
            finish_with(retry_edit(path, EDIT_ATTEMPTS, EDIT_RETRY_PAUSE, send_edit))
        }
        FirstAnswer::Fail => finish_with(first.map(|_| ())),
    }
    let served = activation::served(raise, || Message::Activate, Message::Open);
    match core_activation::claim(NAME, served, &[]) {
        Claim::Owner(owner) => {
            serve_edits(&owner, edits);
            Some(owner)
        }
        // Another launch claimed the name between the question and the claim.
        Claim::HandedOff => {
            finish_with(retry_edit(path, EDIT_ATTEMPTS, EDIT_RETRY_PAUSE, send_edit))
        }
        Claim::Unsettled(_) => None,
    }
}

/// Ends the process: 0 when the edit was taken, 1 with the reason said.
fn finish_with(result: Result<(), ActivationError>) -> ! {
    match result {
        Ok(()) => std::process::exit(0),
        Err(error) => {
            eprintln!("fluorita-rust: the running instance did not take the edit: {error}");
            std::process::exit(1)
        }
    }
}

/// How many early edits wait for the loop: a peer flooding the method must
/// not grow memory without bound; past it the oldest goes.
const EARLY_EDITS: usize = 32;

#[derive(Default)]
struct Waiting {
    post: Option<Box<dyn Fn(Message) + Send>>,
    held: std::collections::VecDeque<PathBuf>,
}

/// Where `Edit` requests go: held until the loop runs ([`EditInbox::connect`]),
/// posted straight after. The shared hand-off drops what comes before the
/// loop; an edit asked in that gap is kept here.
#[derive(Clone, Default)]
pub struct EditInbox(std::sync::Arc<std::sync::Mutex<Waiting>>);

impl EditInbox {
    pub fn new() -> EditInbox {
        EditInbox::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Waiting> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The loop runs: the held requests go out in arrival order, and every
    /// later one goes out as it comes.
    pub fn connect(&self, post: impl Fn(Message) + Send + 'static) {
        let mut state = self.lock();
        while let Some(path) = state.held.pop_front() {
            post(Message::Edit(vec![path]));
        }
        state.post = Some(Box::new(post));
    }

    pub fn connect_sender(&self, sender: celestina_app::Sender<Message>) {
        self.connect(move |message| {
            let _ = sender.send(message);
        });
    }
}

impl Activatable for EditInbox {
    fn activate(&self) {}

    fn open(&self, paths: Vec<PathBuf>) {
        let mut state = self.lock();
        for path in paths {
            match &state.post {
                Some(post) => post(Message::Edit(vec![path])),
                None => {
                    if state.held.len() >= EARLY_EDITS {
                        state.held.pop_front();
                    }
                    state.held.push_back(path);
                }
            }
        }
    }
}

/// Puts [`EDIT_INTERFACE`] on the connection that owns the name.
fn serve_edits(owner: &Owner, edits: &EditInbox) {
    let path = core_activation::object_path(&NAME);
    let target: Box<dyn Activatable> = Box::new(edits.clone());
    if let Err(error) = owner
        .connection()
        .object_server()
        .at(path.as_str(), Editing(std::sync::Mutex::new(target)))
    {
        eprintln!("fluorita-rust: edit requests from other programs are unavailable: {error}");
    }
}

/// The file an `Edit` names: its key decoded, absolute, and a regular file
/// once symlinks are followed. Anything else is the caller's mistake, said as
/// `InvalidArgs`.
pub fn edit_target(key: &str) -> zbus::fdo::Result<PathBuf> {
    let path = celestina_core::pathkey::decode(key)
        .map_err(|error| zbus::fdo::Error::InvalidArgs(format!("not a path key: {error}")))?;
    if !path.is_absolute() {
        return Err(zbus::fdo::Error::InvalidArgs(
            "the path is not absolute".to_owned(),
        ));
    }
    match std::fs::metadata(&path) {
        Ok(metadata) if metadata.is_file() => Ok(path),
        Ok(_) => Err(zbus::fdo::Error::InvalidArgs(
            "the path is not a regular file".to_owned(),
        )),
        Err(error) => Err(zbus::fdo::Error::InvalidArgs(format!(
            "the path cannot be read: {error}"
        ))),
    }
}

/// The served `org.celestina.Fluorita1`: it checks the key and hands it on.
struct Editing(std::sync::Mutex<Box<dyn Activatable>>);

#[zbus::interface(name = "org.celestina.Fluorita1")]
impl Editing {
    fn edit(&self, key: &str) -> zbus::fdo::Result<()> {
        let path = edit_target(key)?;
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .open(vec![path]);
        Ok(())
    }
}

/// What the first `Edit` sent to a running instance comes to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FirstAnswer {
    /// It took the edit: this launch is done.
    Taken,
    /// Nobody owns the name, its owner left, or there is no bus: this launch
    /// claims the name itself.
    Claim,
    /// The owner exists but does not serve `Fluorita1` yet: offer it again.
    Retry,
    /// The owner refused the edit, or did not answer in time.
    Fail,
}

pub fn first_answer(sent: &Result<bool, ActivationError>) -> FirstAnswer {
    match sent {
        Ok(true) => FirstAnswer::Taken,
        Ok(false) | Err(ActivationError::Bus(_)) => FirstAnswer::Claim,
        Err(error) if owner_left(error) => FirstAnswer::Claim,
        Err(error) if not_serving_yet(error) => FirstAnswer::Retry,
        Err(_) => FirstAnswer::Fail,
    }
}

fn refusal_has(error: &ActivationError, errors: &[&str]) -> bool {
    matches!(error, ActivationError::Refused(detail)
        if errors.iter().any(|name| detail.contains(name)))
}

/// The owner has not put `Fluorita1` on its connection yet.
fn not_serving_yet(error: &ActivationError) -> bool {
    refusal_has(
        error,
        &[
            "org.freedesktop.DBus.Error.UnknownMethod",
            "org.freedesktop.DBus.Error.UnknownInterface",
            "org.freedesktop.DBus.Error.UnknownObject",
        ],
    )
}

/// Nobody owns the name any more.
fn owner_left(error: &ActivationError) -> bool {
    refusal_has(
        error,
        &[
            "org.freedesktop.DBus.Error.ServiceUnknown",
            "org.freedesktop.DBus.Error.NameHasNoOwner",
        ],
    )
}

/// How many times an edit is offered to a launch that won the name while this
/// one was asking, and how long apart.
pub const EDIT_ATTEMPTS: u32 = 5;
pub const EDIT_RETRY_PAUSE: Duration = Duration::from_millis(200);

/// Offers the edit up to `attempts` times, `pause` apart, until the owner
/// takes it; the last failure is the answer, except a timeout: an owner that
/// did not answer in time is hung, and asking again would hold this launch
/// for one more timeout each time.
pub fn retry_edit(
    path: &Path,
    attempts: u32,
    pause: Duration,
    send: impl Fn(&Path) -> Result<bool, ActivationError>,
) -> Result<(), ActivationError> {
    let mut last = ActivationError::Refused("no attempt was made".to_owned());
    for attempt in 0..attempts {
        if attempt > 0 {
            std::thread::sleep(pause);
        }
        match send(path) {
            Ok(true) => return Ok(()),
            Ok(false) => {
                last = ActivationError::Refused("the name has no owner any more".to_owned());
            }
            Err(ActivationError::Timeout) => return Err(ActivationError::Timeout),
            Err(error) => last = error,
        }
    }
    Err(last)
}

/// Asks a running instance to edit `path`: `Ok(true)` when it took it,
/// `Ok(false)` when nobody owns the name.
///
/// # Errors
///
/// The bus failed, or the running instance refused.
fn send_edit(path: &Path) -> Result<bool, ActivationError> {
    let connection = zbus::blocking::connection::Builder::session()
        .map(|builder| builder.method_timeout(core_activation::HAND_OFF_TIMEOUT))
        .and_then(zbus::blocking::connection::Builder::build)?;
    let bus = zbus::blocking::fdo::DBusProxy::new(&connection)?;
    let name = zbus::names::BusName::try_from(NAME.0)
        .map_err(|error| ActivationError::Bus(error.to_string()))?;
    if !bus.name_has_owner(name).map_err(zbus::Error::from)? {
        return Ok(false);
    }
    let object = core_activation::object_path(&NAME);
    let proxy = zbus::blocking::Proxy::new(&connection, NAME.0, object.as_str(), EDIT_INTERFACE)?;
    proxy.call::<_, _, ()>("Edit", &(celestina_core::pathkey::encode(path),))?;
    Ok(true)
}

/// The object [`claim`] serves, without the bus: the tests' way to reach the
/// window's own requests.
#[cfg(test)]
pub fn served(raise: &Handoff<Message>) -> Box<dyn celestina_core::activation::Activatable> {
    activation::served(raise, || Message::Activate, Message::Open)
}
