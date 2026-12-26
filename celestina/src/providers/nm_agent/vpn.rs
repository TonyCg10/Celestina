//! The VPN plugin's auth dialog in external-UI mode (CEL-I-072, spec §4.5):
//! finding a trusted one, running it bounded, and reading its key file.

use std::fs;
use std::io::{self, Read as _, Write as _};
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use celestina_shell::access::{read_checked, trusted_file};
use celestina_shell::nm_secrets::{FieldLabel, FieldSpec, VpnDialogInput, MAX_SECRET_CHARS};
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::fs::{fcntl_getfl, fcntl_setfl, OFlags};
use rustix::io::Errno;
use zeroize::Zeroizing;

use super::reply::Kept;

/// Where NetworkManager's VPN plugins are declared.
const PLUGIN_DIR: &str = "/usr/lib/NetworkManager/VPN";
/// The longest a dialog may take, from its start to its exit.
const DEADLINE: Duration = Duration::from_secs(5);
/// The most a dialog may print.
pub(super) const MAX_OUTPUT: usize = 64 * 1024;
/// How often a running dialog looks at its cancel flag.
const POLL: Duration = Duration::from_millis(50);
/// The most entries looked at in the plugin directory.
const MAX_PLUGINS: usize = 64;
/// The most groups in a dialog's key file.
const MAX_GROUPS: usize = 32;
/// The longest secret key a dialog may name, in bytes.
const MAX_KEY_BYTES: usize = 128;
const UI_GROUP: &str = "VPN Plugin UI";
/// The external-UI format this reads; GNOME Shell takes no other.
const UI_VERSION: &str = "2";

/// Which files are trusted and how long a dialog may run. Tests pass their own
/// tree, uid and deadline.
#[derive(Clone)]
pub(super) struct Dialogs {
    pub(super) dir: PathBuf,
    pub(super) owner: u32,
    pub(super) top: PathBuf,
    pub(super) deadline: Duration,
}

impl Dialogs {
    pub(super) fn system() -> Self {
        Self {
            dir: PathBuf::from(PLUGIN_DIR),
            owner: 0,
            top: PathBuf::from("/"),
            deadline: DEADLINE,
        }
    }
}

/// What a dialog says is needed.
pub(super) struct Wanted {
    /// The secrets to ask the person for.
    pub(super) fields: Vec<FieldSpec>,
    /// The secrets the dialog already had.
    pub(super) kept: Kept,
}

/// Why a dialog gave no answer. Fixed words: safe for the journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    Start,
    Canceled,
    TimedOut,
    Oversized,
    Unreadable,
    ExitStatus,
    Malformed,
    /// The thread that ran it ended without a word.
    Lost,
}

impl Failure {
    pub(super) const fn token(self) -> &'static str {
        match self {
            Self::Start => "not started",
            Self::Canceled => "canceled",
            Self::TimedOut => "timed out",
            Self::Oversized => "too much output",
            Self::Unreadable => "unreadable output",
            Self::ExitStatus => "failed exit",
            Self::Malformed => "malformed output",
            Self::Lost => "lost",
        }
    }
}

pub(super) enum Outcome {
    Wanted(Wanted),
    /// No trusted dialog with an external UI serves this VPN.
    Unsupported,
    Failed(Failure),
}

/// Asks the plugin's dialog what `input` needs. Blocks for up to the deadline;
/// `cancel` ends it sooner. The dialog is dead and reaped on return.
pub(super) fn ask(dialogs: &Dialogs, input: &VpnDialogInput, cancel: &AtomicBool) -> Outcome {
    let Some(plugin) = find(dialogs, &input.service) else {
        return Outcome::Unsupported;
    };
    match run(&plugin, input, dialogs.deadline, cancel).and_then(|output| parse(&output)) {
        Ok(wanted) => Outcome::Wanted(wanted),
        Err(failure) => Outcome::Failed(failure),
    }
}

struct Plugin {
    dialog: PathBuf,
    hints: bool,
}

/// The external-UI dialog of the plugin that serves `service`.
fn find(dialogs: &Dialogs, service: &str) -> Option<Plugin> {
    let mut names: Vec<PathBuf> = fs::read_dir(&dialogs.dir)
        .ok()?
        .take(MAX_PLUGINS)
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|end| end == "name"))
        .collect();
    names.sort();
    names.iter().find_map(|path| {
        let text = read_checked(path, dialogs.owner, &dialogs.top)?;
        let groups = groups(&text)?;
        let group = |name: &str| groups.iter().find(|group| group.name == name);
        if group("VPN Connection")?.get("service") != Some(service) {
            return None;
        }
        let gnome = group("GNOME")?;
        if gnome.flag("supports-external-ui-mode") != Some(true) {
            return None;
        }
        let dialog = Path::new(gnome.get("auth-dialog")?);
        if !dialog.is_absolute() {
            return None;
        }
        Some(Plugin {
            dialog: trusted_file(dialog, dialogs.owner, &dialogs.top)?,
            hints: gnome.flag("supports-hints") == Some(true),
        })
    })
}

/// Kills and reaps the dialog on every path. Both calls do nothing to a child
/// that was already waited for.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn run(
    plugin: &Plugin,
    input: &VpnDialogInput,
    deadline: Duration,
    cancel: &AtomicBool,
) -> Result<Zeroizing<Vec<u8>>, Failure> {
    let until = Instant::now() + deadline;
    let mut command = Command::new(&plugin.dialog);
    command
        .args(["-u", &input.uuid, "-n", &input.name, "-s", &input.service])
        .args(["--external-ui-mode", "-i"])
        .env_clear()
        .env("PATH", "/usr/bin")
        .current_dir("/")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if input.request_new {
        command.arg("-r");
    }
    // A dialog that does not know `-t` would refuse to start.
    if plugin.hints {
        for hint in &input.hints {
            command.args(["-t", hint]);
        }
    }
    for name in ["LANG", "LC_ALL"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    if cancel.load(Ordering::Acquire) {
        return Err(Failure::Canceled);
    }
    let mut child = Running(command.spawn().map_err(|_| Failure::Start)?);
    let (Some(stdin), Some(stdout)) = (child.0.stdin.take(), child.0.stdout.take()) else {
        return Err(Failure::Start);
    };
    let output = converse(stdin, stdout, &request(input), until, cancel)?;
    loop {
        match child.0.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(output),
            Ok(Some(_)) | Err(_) => return Err(Failure::ExitStatus),
            Ok(None) => {}
        }
        let left = left(until, cancel)?;
        thread::sleep(left.min(Duration::from_millis(5)));
    }
}

/// What the dialog reads: `vpn.data`, never a secret.
fn request(input: &VpnDialogInput) -> String {
    let mut text = String::new();
    for (key, value) in &input.data {
        for part in ["DATA_KEY=", key, "\nDATA_VAL=", value, "\n\n"] {
            text.push_str(part);
        }
    }
    text.push_str("DONE\n\n");
    text
}

fn left(until: Instant, cancel: &AtomicBool) -> Result<Duration, Failure> {
    if cancel.load(Ordering::Acquire) {
        return Err(Failure::Canceled);
    }
    let left = until.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(Failure::TimedOut);
    }
    Ok(left)
}

/// Only this end of the pipe: the dialog's end is another open description.
fn nonblocking(fd: impl AsFd) -> Result<(), Failure> {
    let flags = fcntl_getfl(&fd).map_err(|_| Failure::Start)?;
    fcntl_setfl(&fd, flags | OFlags::NONBLOCK).map_err(|_| Failure::Start)
}

fn try_again(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
    )
}

/// Writes `request` and reads the output to its end on this one thread, so
/// neither a dialog that does not read nor a grandchild that keeps the pipe
/// open can hold it past `until`.
fn converse(
    stdin: ChildStdin,
    mut stdout: ChildStdout,
    request: &str,
    until: Instant,
    cancel: &AtomicBool,
) -> Result<Zeroizing<Vec<u8>>, Failure> {
    nonblocking(&stdin)?;
    nonblocking(&stdout)?;
    let mut stdin = Some(stdin);
    let mut unsent = request.as_bytes();
    // At its final size from the start: growing would leave copies behind.
    let mut output = Zeroizing::new(vec![0; MAX_OUTPUT + 1]);
    let mut len = 0;
    loop {
        let wait = left(until, cancel)?.min(POLL);
        let timeout = Timespec::try_from(wait).unwrap_or(Timespec {
            tv_sec: 0,
            tv_nsec: 10_000_000,
        });
        let (readable, writable) = {
            let mut fds = vec![PollFd::new(&stdout, PollFlags::IN)];
            if let Some(stdin) = &stdin {
                fds.push(PollFd::new(stdin, PollFlags::OUT));
            }
            match poll(&mut fds, Some(&timeout)) {
                Ok(_) | Err(Errno::INTR) => {}
                Err(_) => return Err(Failure::Unreadable),
            }
            let ready = |at: usize| fds.get(at).is_some_and(|fd| !fd.revents().is_empty());
            (ready(0), ready(1))
        };
        if writable {
            if let Some(pipe) = &mut stdin {
                match pipe.write(unsent) {
                    Ok(sent) => unsent = unsent.get(sent..).unwrap_or_default(),
                    Err(error) if try_again(&error) => {}
                    // It stopped reading; what it prints still counts.
                    Err(_) => unsent = &[],
                }
            }
            if unsent.is_empty() {
                stdin = None;
            }
        }
        if readable {
            match stdout.read(output.get_mut(len..).unwrap_or_default()) {
                Ok(0) => {
                    output.truncate(len);
                    return Ok(output);
                }
                Ok(read) => len += read,
                Err(error) if try_again(&error) => {}
                Err(_) => return Err(Failure::Unreadable),
            }
            if len > MAX_OUTPUT {
                return Err(Failure::Oversized);
            }
        }
    }
}

/// One group of a key file, lent from the text it was read from.
struct Group<'a> {
    name: &'a str,
    entries: Vec<(&'a str, &'a str)>,
}

impl<'a> Group<'a> {
    /// The raw value of `key`, the last one winning as in `GKeyFile`.
    fn get(&self, key: &str) -> Option<&'a str> {
        self.entries
            .iter()
            .rfind(|(name, _)| *name == key)
            .map(|(_, value)| *value)
    }

    fn flag(&self, key: &str) -> Option<bool> {
        match self.get(key)?.trim_end() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }
}

/// The groups of a key file, or `None` when it is malformed, repeats a group
/// or has more than [`MAX_GROUPS`].
fn groups(text: &str) -> Option<Vec<Group<'_>>> {
    let mut groups: Vec<Group<'_>> = Vec::new();
    for line in text.split('\n') {
        let line = line.trim_start();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            let name = rest.trim_end().strip_suffix(']')?;
            if groups.len() == MAX_GROUPS || groups.iter().any(|group| group.name == name) {
                return None;
            }
            groups.push(Group {
                name,
                entries: Vec::new(),
            });
        } else {
            let (key, value) = line.split_once('=')?;
            groups
                .last_mut()?
                .entries
                .push((key.trim_end(), value.trim_start()));
        }
    }
    Some(groups)
}

/// `raw` without `GKeyFile`'s escapes. The buffer may hold a secret, so it is
/// allocated once: the result is never longer than `raw`.
fn unescape(raw: &str) -> Option<Zeroizing<Vec<u8>>> {
    let mut out = Zeroizing::new(Vec::with_capacity(raw.len()));
    let mut bytes = raw.bytes();
    while let Some(byte) = bytes.next() {
        out.push(match byte {
            b'\\' => match bytes.next()? {
                b's' => b' ',
                b'n' => b'\n',
                b't' => b'\t',
                b'r' => b'\r',
                b'\\' => b'\\',
                _ => return None,
            },
            other => other,
        });
    }
    Some(out)
}

/// Reads a dialog's output (spec §4.5).
pub(super) fn parse(output: &[u8]) -> Result<Wanted, Failure> {
    wanted(output).ok_or(Failure::Malformed)
}

fn wanted(output: &[u8]) -> Option<Wanted> {
    let groups = groups(std::str::from_utf8(output).ok()?)?;
    let header = groups.iter().find(|group| group.name == UI_GROUP)?;
    if header.get("Version")?.trim_end() != UI_VERSION {
        return None;
    }
    let mut wanted = Wanted {
        fields: Vec::new(),
        kept: Vec::new(),
    };
    for group in groups.iter().filter(|group| group.name != UI_GROUP) {
        let key = group.name;
        if key.is_empty()
            || key.len() > MAX_KEY_BYTES
            // vpnc's keys have spaces: `Xauth password`.
            || !key.bytes().all(|byte| byte == b' ' || byte.is_ascii_graphic())
        {
            return None;
        }
        let secret = group.flag("IsSecret")?;
        if group.flag("ShouldAsk")? {
            // A question that is not a secret has no field on the card.
            if secret {
                let label = unescape(group.get("Label").unwrap_or_default())?;
                wanted.fields.push(FieldSpec {
                    key: key.to_owned(),
                    label: FieldLabel::Plugin(std::str::from_utf8(&label).ok()?.to_owned()),
                    digits_only: false,
                    max_chars: MAX_SECRET_CHARS,
                });
            }
        } else {
            let value = unescape(group.get("Value").unwrap_or_default())?;
            if !value.is_empty() {
                wanted.kept.push((key.to_owned(), value));
            }
        }
    }
    Some(wanted)
}
