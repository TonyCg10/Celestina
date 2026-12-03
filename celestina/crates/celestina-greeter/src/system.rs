//! What the greeter reads at start, and the one file it writes (design §5.3
//! item 1, §5.4, §6 items 6 and 7).
//!
//! Every read is bounded (`atomic_file::read_bounded`) and nothing read is
//! trusted: a missing, oversized or unreadable file is an empty list or
//! `None`, logged, never a failure of the start. [`Paths`] exists so the tests
//! and the rehearsal point at fixtures; the binary takes the real paths, and
//! this module reads no override from the environment. (The binary reads
//! `GREETD_SOCK` and `CELESTINA_REDUCED_MOTION` elsewhere; the toolkit and the
//! D-Bus library read their own.)
#![forbid(unsafe_code)]

use std::fs::{self, Metadata};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use celestina_core::atomic_file::{self, read_bounded};
use celestina_greetd::sessions::{self, Session};
use celestina_greetd::users::{self, Account};
use celestina_lock_proto::MAX_FILE_BYTES;

/// Where the greeter keeps the remembered user and finds its backdrop.
pub const STATE_DIR: &str = "/var/lib/celestina-greeter";

/// The bound of `passwd`, `login.defs` and `shells`, each.
const TEXT_MAX: u64 = 1024 * 1024;
/// The bound of one session file.
const SESSION_FILE_MAX: u64 = 64 * 1024;
/// The most session files looked at, in name order.
const SESSION_FILES_MAX: usize = 64;
/// The most directory entries listed to find them: a directory larger than
/// this is not a sessions directory.
const SESSION_ENTRIES_MAX: usize = 4096;
/// The bound of the read of `last-user`.
const LAST_USER_FILE_MAX: u64 = 256;
/// The longest remembered name that is believed.
const REMEMBERED_MAX: usize = 64;
/// The suffix of a session file.
const DESKTOP_SUFFIX: &str = ".desktop";

/// The files and directories the greeter reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    pub passwd: PathBuf,
    pub login_defs: PathBuf,
    pub shells: PathBuf,
    pub sessions_dir: PathBuf,
    pub state_dir: PathBuf,
}

impl Default for Paths {
    /// The real ones.
    fn default() -> Self {
        Paths {
            passwd: PathBuf::from("/etc/passwd"),
            login_defs: PathBuf::from("/etc/login.defs"),
            shells: PathBuf::from("/etc/shells"),
            sessions_dir: PathBuf::from("/usr/share/wayland-sessions"),
            state_dir: PathBuf::from(STATE_DIR),
        }
    }
}

impl Paths {
    fn last_user(&self) -> PathBuf {
        self.state_dir.join("last-user")
    }

    fn backdrop(&self) -> PathBuf {
        self.state_dir.join("backdrop").join("backdrop.clkb")
    }
}

/// What the start found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loaded {
    /// The people who may log in; empty when the files could not be read.
    pub accounts: Vec<Account>,
    /// The sessions of root-owned files, in the order of their file names.
    pub sessions: Vec<Session>,
    /// The name `last-user` holds, if it looks like a name. It only selects
    /// an entry of `accounts`: the machine checks it is one.
    pub remembered: Option<String>,
    /// The bytes of the backdrop bundle, undecoded and untrusted.
    pub backdrop: Option<Vec<u8>>,
}

/// Whether a session file with this owner and mode may name what a login
/// runs: root owns it, and neither its group nor everybody else can write it.
#[must_use]
pub fn trusted_owner(uid: u32, mode: u32) -> bool {
    uid == 0 && mode & 0o022 == 0
}

/// Reads everything, with the shipped rule for session files
/// ([`trusted_owner`]).
#[must_use]
pub fn load(paths: &Paths) -> Loaded {
    load_with(paths, &|meta| trusted_owner(meta.uid(), meta.mode()))
}

/// [`load`] with the owner check of session files given by the caller: the
/// tests cannot create a file root owns. The other refusals (a symlink, a
/// file that is not regular, a name that is not an id) are not the caller's
/// to lift.
#[must_use]
pub fn load_with(paths: &Paths, trusted: &dyn Fn(&Metadata) -> bool) -> Loaded {
    let passwd = text(&paths.passwd);
    let login_defs = text(&paths.login_defs);
    let shells = text(&paths.shells);
    Loaded {
        accounts: users::accounts(&passwd, &login_defs, &shells),
        sessions: load_sessions(&paths.sessions_dir, trusted),
        remembered: bytes(&paths.last_user(), LAST_USER_FILE_MAX).and_then(remembered_name),
        backdrop: bytes(&paths.backdrop(), MAX_FILE_BYTES),
    }
}

/// Remembers `user` for the next start: `<state_dir>/last-user`, replaced
/// atomically, `0644` under the umask `harden::apply` set. A failure is
/// logged and is nobody's problem: the next start selects the first account.
pub fn remember(paths: &Paths, user: &str) {
    if !is_name(user) {
        tracing::warn!("the user to remember is not a name; nothing written");
        return;
    }
    let path = paths.last_user();
    if let Err(error) = atomic_file::replace(&path, user.as_bytes()) {
        tracing::warn!(path = %path.display(), %error, "cannot remember the user");
    }
}

/// A bounded read; a file that is missing is silent, any other refusal is
/// logged, and both are `None`.
fn bytes(path: &Path, limit: u64) -> Option<Vec<u8>> {
    match read_bounded(path, limit) {
        Ok(found) => found,
        Err(error) => {
            tracing::warn!(%error, "a file of the start was not read");
            None
        }
    }
}

/// The text of one of the three account files, empty when it is not there.
fn text(path: &Path) -> String {
    match bytes(path, TEXT_MAX) {
        Some(found) => String::from_utf8_lossy(&found).into_owned(),
        None => {
            tracing::warn!(path = %path.display(), "read as empty");
            String::new()
        }
    }
}

/// Whether `name` could be an account's: 1 to 64 bytes, one line, no control
/// character.
fn is_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= REMEMBERED_MAX && !name.chars().any(char::is_control)
}

/// The content of `last-user` as a name, if it is exactly one.
fn remembered_name(content: Vec<u8>) -> Option<String> {
    String::from_utf8(content).ok().filter(|name| is_name(name))
}

/// The id a file name gives its session: the stem of `<id>.desktop`, made of
/// `[A-Za-z0-9._-]` only.
fn session_id(file_name: &str) -> Option<&str> {
    file_name.strip_suffix(DESKTOP_SUFFIX).filter(|id| {
        !id.is_empty()
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    })
}

fn load_sessions(dir: &Path, trusted: &dyn Fn(&Metadata) -> bool) -> Vec<Session> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            tracing::warn!(path = %dir.display(), %error, "cannot list the sessions");
            return Vec::new();
        }
    };
    let mut names: Vec<String> = entries
        .take(SESSION_ENTRIES_MAX)
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| session_id(name).is_some())
        .collect();
    names.sort_unstable();
    names.truncate(SESSION_FILES_MAX);
    names
        .iter()
        .filter_map(|name| load_session(dir, name, trusted))
        .collect()
}

/// One session file, if it is a regular file reached without a symlink, its
/// owner is trusted, it fits its bound and it parses.
fn load_session(dir: &Path, name: &str, trusted: &dyn Fn(&Metadata) -> bool) -> Option<Session> {
    let id = session_id(name)?;
    let path = dir.join(name);
    // `symlink_metadata` describes the entry itself: a symlink is not a file.
    let usable = fs::symlink_metadata(&path)
        .map(|meta| meta.file_type().is_file() && trusted(&meta))
        .unwrap_or(false);
    if !usable {
        tracing::warn!(path = %path.display(), "session file skipped: not a root-owned regular file closed to others");
        return None;
    }
    let content = bytes(&path, SESSION_FILE_MAX)?;
    let session = sessions::parse(id, &String::from_utf8_lossy(&content));
    if session.is_none() {
        tracing::info!(path = %path.display(), "session file skipped: not a usable entry");
    }
    session
}
