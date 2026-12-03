//! The worker thread that owns the socket to greetd, and the one place where
//! the password becomes bytes for it (design §5.2 "IO", §5.3, §6 items 1, 2
//! and 4).
//!
//! The rules, each with a test in `tests/flow.rs`:
//!
//! * Nothing connects before the first [`Command::Create`], and a create is
//!   only ever the machine's answer to a submitted, non-empty password.
//! * One connection serves one attempt. A failure of any kind drops the
//!   stream, and so does [`Command::Cancel`], whose answer is never read: what
//!   greetd still says about an old attempt has no way into a later one.
//! * After each request that expects an answer exactly one response is read
//!   and forwarded; an IO, framing or timeout error is forwarded as `Err(())`.
//! * The password crosses two buffers on its way out, the line and the frame.
//!   Both are `Zeroizing`, both are reserved once and neither grows. The frame
//!   is written with one `write_all` and wiped when the command is dropped.
//!   Neither a frame, nor its length, nor a request's body is ever logged.
//!
//! This is the only `UnixStream` of the crate.
#![forbid(unsafe_code)]

use std::collections::VecDeque;
use std::fmt;
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use celestina_greetd::ipc::{
    encode, encode_secret_response, read_response, IpcError, Request, Response,
    SECRET_FRAME_CAPACITY,
};
use celestina_greetd::machine::Action;
use celestina_ui::{Secret, MAX_SECRET_BYTES};
use zeroize::Zeroizing;

/// The environment variable greetd names its socket in. The greeter's own code
/// reads this and `CELESTINA_REDUCED_MOTION`; the toolkit (font and icon
/// search paths) and the D-Bus library (`DBUS_SYSTEM_BUS_ADDRESS`) read others.
pub const SOCKET_VARIABLE: &str = "GREETD_SOCK";

/// How long the worker waits for one answer before it gives the attempt up.
/// A backstop: the machine's own deadline (`machine::REPLY_DEADLINE`, 30 s)
/// comes first and cancels.
pub const REPLY_BACKSTOP: Duration = Duration::from_secs(35);
/// How long one write to greetd may block.
pub const WRITE_TIMEOUT: Duration = Duration::from_secs(5);
/// How often a read that waits for greetd looks at the command queue, so a
/// cancel is written when the machine asks for it and not when greetd wakes.
const CANCEL_POLL: Duration = Duration::from_millis(100);

/// What the UI thread asks of the worker. No derive prints it: see the
/// `Debug` below.
pub enum Command {
    /// Open the connection and send `create_session` for this account.
    Create(String),
    /// Send this already encoded `post_auth_message_response` frame
    /// ([`secret_command`]).
    Secret(Zeroizing<Vec<u8>>),
    /// Answer an `info` or `error` message: a response with no `response`.
    Empty,
    /// Send `cancel_session`, read nothing, drop the connection.
    Cancel,
    /// Send `start_session`.
    Start { cmd: Vec<String>, env: Vec<String> },
}

impl Command {
    /// The name of the variant, and nothing of what it carries.
    fn name(&self) -> &'static str {
        match self {
            Self::Create(_) => "Create",
            Self::Secret(_) => "Secret",
            Self::Empty => "Empty",
            Self::Cancel => "Cancel",
            Self::Start { .. } => "Start",
        }
    }
}

impl fmt::Debug for Command {
    /// Only the variant: not the frame, not its length, not the account.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Why the field's content did not become a frame. It says nothing about the
/// content, its length included, and so keeps no source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecretError {
    /// The field is empty: an empty answer is never sent as a password.
    Empty,
    /// The field's content could not be written out as one line.
    Line,
    /// The codec refused the content (too long, or not UTF-8).
    Refused,
}

impl fmt::Display for SecretError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "the password field is empty",
            Self::Line => "the password could not be written out as one line",
            Self::Refused => "the password cannot be encoded for greetd",
        })
    }
}

impl std::error::Error for SecretError {}

/// The path greetd named in `GREETD_SOCK`, if it named one.
#[must_use]
pub fn socket_from_environment() -> Option<PathBuf> {
    std::env::var_os(SOCKET_VARIABLE)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The field's content as one line without its newline, in a buffer reserved
/// once for the longest line there is.
fn secret_line(secret: &Secret) -> Result<Zeroizing<Vec<u8>>, SecretError> {
    if secret.is_empty() {
        return Err(SecretError::Empty);
    }
    let mut line = Zeroizing::new(Vec::with_capacity(MAX_SECRET_BYTES + 1));
    secret
        .write_line_to(&mut *line)
        .map_err(|_| SecretError::Line)?;
    // The newline ends the line for a pipe; greetd's JSON has no use for it.
    match line.pop() {
        Some(b'\n') => Ok(line),
        _ => Err(SecretError::Line),
    }
}

/// The `post_auth_message_response` frame for what the field holds: the
/// content leaves the [`Secret`] through `write_line_to`, loses the newline
/// and is encoded by `encode_secret_response`. Both buffers wipe themselves
/// and neither reallocates.
///
/// # Errors
///
/// [`SecretError`], and then nothing may be sent: the caller treats the
/// attempt as failed (`Input::Greetd(Err(()))`), which makes the machine
/// cancel.
pub fn secret_command(secret: &Secret) -> Result<Zeroizing<Vec<u8>>, SecretError> {
    let line = secret_line(secret)?;
    let mut frame = Zeroizing::new(Vec::with_capacity(SECRET_FRAME_CAPACITY));
    encode_secret_response(&line, &mut frame).map_err(|_| SecretError::Refused)?;
    Ok(frame)
}

/// The command that carries out one of the machine's actions, for the five
/// that reach greetd; `None` for the others (the field, the timer, the power
/// buttons, the exit), which are the app's.
///
/// # Errors
///
/// `Some(Err(_))` only for [`Action::SendSecret`]: see [`secret_command`].
#[must_use]
pub fn command_for(action: &Action, secret: &Secret) -> Option<Result<Command, SecretError>> {
    match action {
        Action::CreateSession { username } => Some(Ok(Command::Create(username.clone()))),
        Action::SendSecret => Some(secret_command(secret).map(Command::Secret)),
        Action::SendEmptyResponse => Some(Ok(Command::Empty)),
        Action::CancelSession => Some(Ok(Command::Cancel)),
        Action::StartSession { cmd, env } => Some(Ok(Command::Start {
            cmd: cmd.clone(),
            env: env.clone(),
        })),
        _ => None,
    }
}

/// Starts the worker. `socket` is what `GREETD_SOCK` named; `replies` is
/// called on the worker's thread with each answer. The thread ends when the
/// returned sender is dropped.
pub fn spawn(
    socket: Option<PathBuf>,
    replies: impl Fn(Result<Response, ()>) + Send + 'static,
) -> Sender<Command> {
    spawn_with(socket, replies, REPLY_BACKSTOP)
}

fn spawn_with(
    socket: Option<PathBuf>,
    replies: impl Fn(Result<Response, ()>) + Send + 'static,
    backstop: Duration,
) -> Sender<Command> {
    let (sender, commands) = channel();
    let worker = Worker {
        socket,
        replies,
        backstop,
        queue: Queue {
            commands,
            pending: VecDeque::new(),
            closed: false,
        },
        stream: None,
    };
    let started = thread::Builder::new()
        .name("greetd".to_owned())
        .spawn(move || worker.run());
    if let Err(error) = started {
        // The receiver died with the closure: every send fails, no answer
        // ever comes, and the machine's deadline reports the attempt.
        tracing::error!(%error, "cannot start the greetd worker");
    }
    sender
}

/// The commands not yet carried out: the channel, and what was already taken
/// out of it while a read was waiting.
struct Queue {
    commands: Receiver<Command>,
    pending: VecDeque<Command>,
    /// The sender is gone: the thread ends once `pending` is empty.
    closed: bool,
}

impl Queue {
    /// Moves what the channel holds right now into `pending`.
    fn drain(&mut self) {
        loop {
            match self.commands.try_recv() {
                Ok(command) => self.pending.push_back(command),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.closed = true;
                    return;
                }
            }
        }
    }

    fn cancel_is_waiting(&self) -> bool {
        self.pending
            .iter()
            .any(|command| matches!(command, Command::Cancel))
    }

    /// The next command to carry out, or `None` when the sender is gone.
    /// Whatever was queued before a cancel belonged to the attempt it ends
    /// and is dropped unsent (a secret frame wipes itself).
    fn next(&mut self) -> Option<Command> {
        self.drain();
        if let Some(at) = self
            .pending
            .iter()
            .position(|command| matches!(command, Command::Cancel))
        {
            self.pending.drain(..at);
        }
        if let Some(command) = self.pending.pop_front() {
            return Some(command);
        }
        if self.closed {
            return None;
        }
        self.commands.recv().ok()
    }
}

/// Why a read for an answer ended without one that counts.
enum Unanswered {
    /// A cancel arrived (or the app went away) while waiting: the stream is
    /// left as it is for the cancel to use, and nothing is forwarded.
    Interrupted,
    /// greetd failed: the stream is dropped and `Err(())` forwarded.
    Failed(IpcError),
}

/// The stream read in slices of [`CANCEL_POLL`], looking at the queue between
/// them, until `deadline`.
struct Waiting<'a> {
    stream: &'a UnixStream,
    queue: &'a mut Queue,
    deadline: Instant,
    interrupted: bool,
}

impl Read for Waiting<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            match self.stream.read(buf) {
                Err(error)
                    if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    self.queue.drain();
                    if self.queue.closed || self.queue.cancel_is_waiting() {
                        self.interrupted = true;
                        return Err(error);
                    }
                    if Instant::now() >= self.deadline {
                        return Err(error);
                    }
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                other => return other,
            }
        }
    }
}

struct Worker<F> {
    socket: Option<PathBuf>,
    replies: F,
    backstop: Duration,
    queue: Queue,
    /// The connection of the attempt in flight, if there is one.
    stream: Option<UnixStream>,
}

impl<F: Fn(Result<Response, ()>)> Worker<F> {
    fn run(mut self) {
        while let Some(command) = self.queue.next() {
            self.carry_out(command);
        }
    }

    fn carry_out(&mut self, command: Command) {
        let name = command.name();
        match command {
            Command::Create(username) => {
                // One connection, one attempt: an old one is not reused.
                self.stream = None;
                match self.socket.as_deref().map(connect) {
                    Some(Ok(stream)) => self.stream = Some(stream),
                    Some(Err(error)) => {
                        tracing::warn!(%error, "cannot connect to greetd");
                        (self.replies)(Err(()));
                        return;
                    }
                    None => {
                        tracing::warn!("greetd named no socket");
                        (self.replies)(Err(()));
                        return;
                    }
                }
                self.exchange(name, &frame_of(&Request::CreateSession { username }));
            }
            Command::Secret(frame) => self.exchange(name, &frame),
            Command::Empty => self.exchange(name, &frame_of(&Request::PostAuthMessageResponse)),
            Command::Start { cmd, env } => {
                self.exchange(name, &frame_of(&Request::StartSession { cmd, env }));
            }
            Command::Cancel => {
                if let Some(mut stream) = self.stream.take() {
                    // Best effort, and its answer is nobody's: the stream is
                    // dropped unread.
                    let _ = stream.write_all(&frame_of(&Request::CancelSession));
                }
            }
        }
    }

    /// Writes one request and forwards the one answer to it.
    fn exchange(&mut self, name: &'static str, frame: &[u8]) {
        let Some(stream) = self.stream.as_ref() else {
            tracing::warn!(
                request = name,
                "no conversation with greetd to send this in"
            );
            (self.replies)(Err(()));
            return;
        };
        match ask(stream, frame, &mut self.queue, self.backstop) {
            Ok(response) => (self.replies)(Ok(response)),
            Err(Unanswered::Interrupted) => {}
            Err(Unanswered::Failed(error)) => {
                tracing::warn!(request = name, %error, "greetd did not answer");
                self.stream = None;
                (self.replies)(Err(()));
            }
        }
    }
}

/// One request, one response. An answer that arrives together with a cancel
/// is the cancelled attempt's and counts as interrupted.
fn ask(
    mut stream: &UnixStream,
    frame: &[u8],
    queue: &mut Queue,
    backstop: Duration,
) -> Result<Response, Unanswered> {
    stream
        .write_all(frame)
        .map_err(|error| Unanswered::Failed(IpcError::Io(error)))?;
    let mut waiting = Waiting {
        stream,
        queue,
        deadline: Instant::now() + backstop,
        interrupted: false,
    };
    let answer = read_response(&mut waiting);
    if waiting.interrupted {
        return Err(Unanswered::Interrupted);
    }
    queue.drain();
    if queue.closed || queue.cancel_is_waiting() {
        return Err(Unanswered::Interrupted);
    }
    answer.map_err(Unanswered::Failed)
}

fn connect(path: &Path) -> io::Result<UnixStream> {
    let stream = UnixStream::connect(path)?;
    stream.set_read_timeout(Some(CANCEL_POLL))?;
    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
    Ok(stream)
}

/// A request that carries no secret, as a frame.
fn frame_of(request: &Request) -> Vec<u8> {
    let mut frame = Vec::new();
    encode(request, &mut frame);
    frame
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::DirBuilderExt;
    use std::os::unix::net::UnixListener;
    use std::sync::mpsc::RecvTimeoutError;

    fn typed(text: &str) -> Secret {
        let mut secret = Secret::new();
        for c in text.chars() {
            assert!(secret.push(c).is_ok());
        }
        secret
    }

    #[test]
    fn the_line_buffer_is_reserved_once_for_the_longest_secret() {
        for text in ["x".repeat(MAX_SECRET_BYTES), "x".to_owned()] {
            let line = secret_line(&typed(&text)).unwrap();
            assert_eq!(line.capacity(), MAX_SECRET_BYTES + 1, "the buffer grew");
            assert_eq!(line.len(), text.len());
            assert!(!line.contains(&b'\n'));
        }
    }

    #[test]
    fn the_backstop_is_past_the_deadline_of_the_machine() {
        assert_eq!(REPLY_BACKSTOP, Duration::from_secs(35));
        assert!(REPLY_BACKSTOP > celestina_greetd::machine::REPLY_DEADLINE);
        assert_eq!(WRITE_TIMEOUT, Duration::from_secs(5));
    }

    #[test]
    fn a_silent_greetd_ends_in_one_failure_at_the_backstop() {
        let dir = std::env::temp_dir().join(format!("cgreeter-unit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let path = dir.join("s");
        let listener = UnixListener::bind(&path).unwrap();
        let (tx, replies) = channel();
        let backstop = Duration::from_millis(300);
        let commands = spawn_with(
            Some(path),
            move |reply| {
                let _ = tx.send(reply);
            },
            backstop,
        );
        let asked = Instant::now();
        commands.send(Command::Create("toni".to_owned())).unwrap();
        // Accepted, read from, never answered; kept open past the backstop.
        let (silent, _) = listener.accept().unwrap();
        assert_eq!(replies.recv_timeout(Duration::from_secs(5)), Ok(Err(())));
        assert!(asked.elapsed() >= backstop);
        // The stream is gone: what would need it fails at once, unsent.
        commands.send(Command::Empty).unwrap();
        assert_eq!(replies.recv_timeout(Duration::from_secs(5)), Ok(Err(())));
        assert_eq!(
            replies.recv_timeout(Duration::from_millis(100)),
            Err(RecvTimeoutError::Timeout)
        );
        drop(silent);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
