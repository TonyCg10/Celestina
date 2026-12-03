//! The greeter's core against an in-process fake greetd: the real login
//! machine, the real mapping of its actions and the real socket worker, over
//! a `UnixListener` in a temporary directory. Nothing here reaches the real
//! greetd socket, `/etc`, the state directory or PAM.
//!
//! The fake records each request with the value of `response` replaced by its
//! length in bytes, and no assertion prints a password.

use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use celestina_greetd::ipc::{AuthMessageType, ErrorType, Response, SECRET_FRAME_CAPACITY};
use celestina_greetd::machine::{Action, Config, Input, Line, Machine, Phase, PowerCan};
use celestina_greetd::sessions::Session;
use celestina_greetd::users::Account;
use celestina_greeter::greetd::{self, command_for, secret_command, Command, SecretError};
use celestina_greeter::harden::{self, HardenError};
use celestina_greeter::system::{self, Paths};
use celestina_ui::{Secret, MAX_SECRET_BYTES};
use serde_json::{json, Value};

/// A plain test password, with a space and a two-byte letter.
const PASSWORD: &str = "hunter2 \u{e9}";
/// The brief's awkward one: p, a-umlaut, a quote, s, a backslash, the euro.
const AWKWARD: &str = "p\u{e4}\"s\\\u{20ac}";
/// Long enough for a worker that would connect or answer to have done so.
const QUIET: Duration = Duration::from_millis(200);
/// Longer than any step of a healthy test takes.
const PATIENCE: Duration = Duration::from_secs(5);

// --- A temporary directory ---

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> TempDir {
        // Short: a socket path has 108 bytes.
        let dir = std::env::temp_dir().join(format!(
            "cgreeter-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        TempDir(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// --- The fake greetd ---

/// One accepted connection, as a script sees it.
struct Peer {
    stream: UnixStream,
    record: Arc<Mutex<Vec<Value>>>,
}

impl Peer {
    /// The next request, recorded with its `response` replaced by its length;
    /// `None` when the greeter closed the connection or sent something that
    /// is not a frame of JSON.
    fn request(&mut self) -> Option<Value> {
        let mut header = [0u8; 4];
        self.stream.read_exact(&mut header).ok()?;
        let mut payload = vec![0u8; u32::from_ne_bytes(header) as usize];
        self.stream.read_exact(&mut payload).ok()?;
        let value: Value = serde_json::from_slice(&payload).ok()?;
        let mut recorded = value.clone();
        if let Some(response) = recorded.get_mut("response") {
            let length = response.as_str().map(str::len);
            *response = json!(length);
        }
        self.record.lock().unwrap().push(recorded);
        Some(value)
    }

    /// The next request if it is of `kind`.
    fn expect(&mut self, kind: &str) -> Option<Value> {
        self.request()
            .filter(|value| value.get("type").and_then(Value::as_str) == Some(kind))
    }

    /// Answers; a greeter that already hung up is not an error of the fake.
    fn reply(&mut self, value: Value) {
        let payload = serde_json::to_vec(&value).unwrap();
        let mut frame = (payload.len() as u32).to_ne_bytes().to_vec();
        frame.extend_from_slice(&payload);
        let _ = self.stream.write_all(&frame);
    }
}

struct Fake {
    dir: TempDir,
    accepted: Arc<AtomicUsize>,
    record: Arc<Mutex<Vec<Value>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Fake {
    /// Listens and runs `script(n, peer)` for the n-th connection, each on a
    /// thread of its own, so a slow old connection and a new one overlap.
    fn start(script: impl Fn(usize, &mut Peer) + Send + Sync + 'static) -> Fake {
        let dir = TempDir::new();
        let listener = UnixListener::bind(dir.path().join("s")).unwrap();
        listener.set_nonblocking(true).unwrap();
        let accepted = Arc::new(AtomicUsize::new(0));
        let record = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let script = Arc::new(script);
        let thread = {
            let (accepted, record, stop) = (
                Arc::clone(&accepted),
                Arc::clone(&record),
                Arc::clone(&stop),
            );
            thread::spawn(move || {
                let mut peers = Vec::new();
                while !stop.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let n = accepted.fetch_add(1, Ordering::AcqRel);
                            stream.set_nonblocking(false).unwrap();
                            // A broken test must end, not hang.
                            stream.set_read_timeout(Some(PATIENCE)).unwrap();
                            let mut peer = Peer {
                                stream,
                                record: Arc::clone(&record),
                            };
                            let script = Arc::clone(&script);
                            peers.push(thread::spawn(move || script(n, &mut peer)));
                        }
                        Err(_) => thread::sleep(Duration::from_millis(5)),
                    }
                }
                for peer in peers {
                    let _ = peer.join();
                }
            })
        };
        Fake {
            dir,
            accepted,
            record,
            stop,
            thread: Some(thread),
        }
    }

    fn socket(&self) -> PathBuf {
        self.dir.path().join("s")
    }

    fn accepted(&self) -> usize {
        self.accepted.load(Ordering::Acquire)
    }

    fn recorded(&self) -> Vec<Value> {
        self.record.lock().unwrap().clone()
    }

    /// What was recorded once `count` requests arrived (or patience ran out:
    /// the caller's assertion then shows what did).
    fn recorded_after(&self, count: usize) -> Vec<Value> {
        let give_up = Instant::now() + PATIENCE;
        while self.recorded().len() < count && Instant::now() < give_up {
            thread::sleep(Duration::from_millis(5));
        }
        self.recorded()
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn secret_prompt() -> Value {
    json!({"type": "auth_message", "auth_message_type": "secret", "auth_message": "Password: "})
}

fn success() -> Value {
    json!({"type": "success"})
}

fn error(error_type: &str) -> Value {
    json!({"type": "error", "error_type": error_type, "description": "pam said no"})
}

/// A greetd that lets `password` in and refuses anything else. The comparison
/// happens here, against the fake's own constant, and prints nothing.
fn letting_in(password: &'static str) -> impl Fn(usize, &mut Peer) + Send + Sync + 'static {
    move |_, peer| {
        if peer.expect("create_session").is_none() {
            return;
        }
        peer.reply(secret_prompt());
        let Some(answer) = peer.expect("post_auth_message_response") else {
            return;
        };
        if answer.get("response").and_then(Value::as_str) != Some(password) {
            peer.reply(error("auth_error"));
            // The cancel that follows a refusal; its answer is an error.
            if peer.expect("cancel_session").is_some() {
                peer.reply(error("error"));
            }
            return;
        }
        peer.reply(success());
        if peer.expect("start_session").is_some() {
            peer.reply(success());
        }
    }
}

// --- What each request looks like in the record ---

fn create_session() -> Value {
    json!({"type": "create_session", "username": "toni"})
}

fn secret_response(password: &str) -> Value {
    json!({"type": "post_auth_message_response", "response": password.len()})
}

fn start_session() -> Value {
    json!({
        "type": "start_session",
        "cmd": ["'/usr/bin/niri'", "'--session'"],
        "env": ["XDG_SESSION_TYPE=wayland", "XDG_SESSION_DESKTOP=niri"],
    })
}

fn cancel_session() -> Value {
    json!({"type": "cancel_session"})
}

// --- The IO side of the machine, as Task 6's app will be ---

fn typed(text: &str) -> Secret {
    let mut secret = Secret::new();
    for c in text.chars() {
        assert!(secret.push(c).is_ok());
    }
    secret
}

fn config() -> Config {
    Config {
        accounts: vec![Account {
            name: "toni".to_owned(),
            display: "Toni".to_owned(),
            uid: 1000,
        }],
        sessions: vec![Session {
            id: "niri".to_owned(),
            name: "Niri".to_owned(),
            argv: vec!["/usr/bin/niri".to_owned(), "--session".to_owned()],
            env: vec![
                "XDG_SESSION_TYPE=wayland".to_owned(),
                "XDG_SESSION_DESKTOP=niri".to_owned(),
            ],
        }],
        remembered: None,
        socket_available: true,
        can: PowerCan::default(),
    }
}

type Reply = Result<Response, ()>;

/// The machine, the field's secret and the worker, wired the way the app
/// wires them: actions in order, `command_for` for the ones that reach
/// greetd, every reply fed back as `Input::Greetd`.
struct Rig {
    machine: Machine,
    secret: Secret,
    now: Instant,
    commands: Sender<Command>,
    replies: Receiver<Reply>,
    /// Every reply the worker forwarded, in order.
    heard: Vec<Reply>,
    remembered: Vec<String>,
    exited: bool,
}

impl Rig {
    fn new(socket: &Path) -> Rig {
        let (tx, replies) = channel();
        let commands = greetd::spawn(Some(socket.to_path_buf()), move |reply| {
            let _ = tx.send(reply);
        });
        let now = Instant::now();
        Rig {
            machine: Machine::new(config(), now),
            secret: Secret::new(),
            now,
            commands,
            replies,
            heard: Vec::new(),
            remembered: Vec::new(),
            exited: false,
        }
    }

    fn input(&mut self, input: Input) {
        let actions = self.machine.handle(input, self.now);
        let mut failed_here = false;
        for action in &actions {
            match action {
                Action::ClearField => self.secret.clear(),
                Action::RememberUser(name) => self.remembered.push(name.clone()),
                Action::Exit => self.exited = true,
                _ => {}
            }
            match command_for(action, &self.secret) {
                Some(Ok(command)) => {
                    let _ = self.commands.send(command);
                }
                Some(Err(_)) => failed_here = true,
                None => {}
            }
        }
        if failed_here {
            self.input(Input::Greetd(Err(())));
        }
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            assert!(self.secret.push(c).is_ok());
        }
        self.input(Input::FieldEdited);
    }

    fn submit(&mut self, password: &str) {
        self.type_text(password);
        self.input(Input::Submit { empty: false });
    }

    /// Feeds the next reply to the machine; `false` when none came.
    fn hear(&mut self) -> bool {
        match self.replies.recv_timeout(PATIENCE) {
            Ok(reply) => {
                self.heard.push(reply.clone());
                self.input(Input::Greetd(reply));
                true
            }
            Err(_) => false,
        }
    }

    /// Hears replies until the attempt is over.
    fn settle(&mut self) {
        while !self.exited && matches!(self.phase(), Phase::Checking | Phase::Entering) {
            assert!(self.hear(), "the answer of greetd never arrived");
        }
    }

    fn phase(&self) -> Phase {
        self.machine.scene(self.now).phase
    }

    fn lines(&self) -> Vec<Line> {
        self.machine.scene(self.now).lines
    }

    /// Lets the wait after a failure pass.
    fn wait_out(&mut self) {
        self.now += Duration::from_secs(31);
        self.input(Input::Tick);
        assert_eq!(self.phase(), Phase::Idle);
    }

    fn nothing_more_is_heard(&self) -> bool {
        matches!(
            self.replies.recv_timeout(QUIET),
            Err(RecvTimeoutError::Timeout)
        )
    }
}

fn prompt_reply() -> Reply {
    Ok(Response::AuthMessage {
        kind: AuthMessageType::Secret,
        text: "Password: ".to_owned(),
    })
}

// --- The flow ---

#[test]
fn a_correct_password_reaches_start_session() {
    let fake = Fake::start(letting_in(PASSWORD));
    let mut rig = Rig::new(&fake.socket());
    rig.submit(PASSWORD);
    rig.settle();

    assert!(rig.exited);
    assert_eq!(rig.remembered, ["toni"]);
    assert!(
        rig.secret.is_empty(),
        "the field is wiped once greetd said yes"
    );
    assert_eq!(
        fake.recorded_after(3),
        [create_session(), secret_response(PASSWORD), start_session()]
    );
    assert_eq!(fake.accepted(), 1);
}

#[test]
fn the_secret_arrives_byte_exact() {
    // The fake says yes only if what it decoded equals its own constant.
    let fake = Fake::start(letting_in(AWKWARD));
    let mut rig = Rig::new(&fake.socket());
    rig.submit(AWKWARD);
    rig.settle();

    assert!(
        rig.exited,
        "the fake refused: the bytes were not the password"
    );
    assert_eq!(
        fake.recorded_after(3),
        [create_session(), secret_response(AWKWARD), start_session()]
    );
}

#[test]
fn a_refused_password_is_followed_by_cancel_session() {
    let fake = Fake::start(letting_in(PASSWORD));
    let mut rig = Rig::new(&fake.socket());
    rig.submit("not the password");
    rig.settle();

    assert!(!rig.exited);
    assert!(matches!(rig.phase(), Phase::Waiting { .. }));
    assert!(rig.lines().contains(&Line::Refused));
    assert!(rig.secret.is_empty());
    assert_eq!(
        fake.recorded_after(3),
        [
            create_session(),
            secret_response("not the password"),
            cancel_session()
        ]
    );
    // The answer to the cancel is nobody's: it is not read, let alone fed.
    assert!(rig.nothing_more_is_heard());
    assert_eq!(rig.heard.len(), 2);
    // One submit, one conversation: nothing retries by itself.
    assert_eq!(fake.accepted(), 1);
    assert_eq!(fake.recorded().len(), 3);
}

#[test]
fn a_closed_socket_reports_failure_and_the_next_create_reconnects() {
    let fake = Fake::start(|n, peer| {
        if n == 0 {
            // Hangs up in the middle of the first attempt.
            let _ = peer.expect("create_session");
            return;
        }
        letting_in(PASSWORD)(n, peer);
    });
    let mut rig = Rig::new(&fake.socket());
    rig.submit(PASSWORD);
    rig.settle();

    assert_eq!(rig.heard, [Err(())]);
    assert!(rig.lines().contains(&Line::Unavailable));
    assert!(
        rig.secret.is_empty(),
        "the field never keeps the secret of a failed attempt"
    );
    assert!(!rig.exited);
    // The machine asked for a cancel; there was no stream left to write it to.
    assert!(rig.nothing_more_is_heard());
    assert_eq!(fake.recorded(), [create_session()]);

    rig.wait_out();
    rig.submit(PASSWORD);
    rig.settle();

    assert!(rig.exited);
    assert_eq!(fake.accepted(), 2);
    assert_eq!(
        fake.recorded_after(4),
        [
            create_session(),
            create_session(),
            secret_response(PASSWORD),
            start_session()
        ]
    );
}

#[test]
fn nothing_is_connected_before_the_first_create() {
    let fake = Fake::start(|_, peer| while peer.request().is_some() {});
    let (tx, replies) = channel();
    let commands = greetd::spawn(Some(fake.socket()), move |reply| {
        let _ = tx.send(reply);
    });
    thread::sleep(QUIET);
    assert_eq!(fake.accepted(), 0);

    // What needs a conversation fails without opening one.
    let frame = secret_command(&typed(PASSWORD)).unwrap();
    commands.send(Command::Secret(frame)).unwrap();
    assert_eq!(replies.recv_timeout(PATIENCE), Ok(Err(())));
    commands.send(Command::Empty).unwrap();
    assert_eq!(replies.recv_timeout(PATIENCE), Ok(Err(())));
    commands
        .send(Command::Start {
            cmd: vec!["/usr/bin/niri".to_owned()],
            env: Vec::new(),
        })
        .unwrap();
    assert_eq!(replies.recv_timeout(PATIENCE), Ok(Err(())));
    // A cancel with nothing to cancel says and sends nothing.
    commands.send(Command::Cancel).unwrap();
    assert_eq!(replies.recv_timeout(QUIET), Err(RecvTimeoutError::Timeout));
    assert_eq!(fake.accepted(), 0);
    assert!(fake.recorded().is_empty());
}

#[test]
fn a_missing_socket_fails_the_create_and_sends_nothing() {
    let (tx, replies) = channel();
    let commands = greetd::spawn(None, move |reply| {
        let _ = tx.send(reply);
    });
    commands.send(Command::Create("toni".to_owned())).unwrap();
    assert_eq!(replies.recv_timeout(PATIENCE), Ok(Err(())));

    // A path nobody listens on is the same failure.
    let dir = TempDir::new();
    let (tx, replies) = channel();
    let commands = greetd::spawn(Some(dir.path().join("absent")), move |reply| {
        let _ = tx.send(reply);
    });
    commands.send(Command::Create("toni".to_owned())).unwrap();
    assert_eq!(replies.recv_timeout(PATIENCE), Ok(Err(())));
}

#[test]
fn a_cancel_reads_no_reply_and_the_next_attempt_gets_only_its_own() {
    let fake = Fake::start(|n, peer| {
        if n == 0 {
            let _ = peer.expect("create_session");
            peer.reply(secret_prompt());
            let _ = peer.expect("post_auth_message_response");
            peer.reply(error("auth_error"));
            let _ = peer.expect("cancel_session");
            // The answer to the cancel comes late, while the next attempt
            // is already waiting for its own first answer.
            thread::sleep(QUIET);
            peer.reply(json!({
                "type": "error", "error_type": "error", "description": "late",
            }));
            return;
        }
        let _ = peer.expect("create_session");
        thread::sleep(QUIET * 2);
        peer.reply(secret_prompt());
        let _ = peer.expect("post_auth_message_response");
        peer.reply(success());
        let _ = peer.expect("start_session");
        peer.reply(success());
    });
    let mut rig = Rig::new(&fake.socket());
    rig.submit("not the password");
    rig.settle();
    assert!(rig.lines().contains(&Line::Refused));

    rig.wait_out();
    rig.submit(PASSWORD);
    rig.settle();

    assert!(rig.exited);
    let refusal = Ok(Response::Error {
        error_type: ErrorType::AuthError,
        description: "pam said no".to_owned(),
    });
    assert_eq!(
        rig.heard,
        [
            prompt_reply(),
            refusal,
            prompt_reply(),
            Ok(Response::Success),
            Ok(Response::Success)
        ],
        "the late answer of the cancelled attempt reached the next one"
    );
    assert_eq!(fake.accepted(), 2);
    assert_eq!(
        fake.recorded_after(6),
        [
            create_session(),
            secret_response("not the password"),
            cancel_session(),
            create_session(),
            secret_response(PASSWORD),
            start_session()
        ]
    );
}

#[test]
fn a_cancel_while_greetd_is_silent_is_written_at_once_and_forwards_nothing() {
    let fake = Fake::start(|n, peer| {
        if n == 0 {
            // Never answers the create; sees the cancel arrive instead.
            let _ = peer.expect("create_session");
            let _ = peer.expect("cancel_session");
            return;
        }
        let _ = peer.expect("create_session");
        peer.reply(success());
    });
    let (tx, replies) = channel();
    let commands = greetd::spawn(Some(fake.socket()), move |reply| {
        let _ = tx.send(reply);
    });
    commands.send(Command::Create("toni".to_owned())).unwrap();
    assert_eq!(fake.recorded_after(1), [create_session()]);
    commands.send(Command::Cancel).unwrap();
    assert_eq!(fake.recorded_after(2), [create_session(), cancel_session()]);
    assert_eq!(
        replies.recv_timeout(QUIET),
        Err(RecvTimeoutError::Timeout),
        "a cancelled read is nobody's answer"
    );

    commands.send(Command::Create("toni".to_owned())).unwrap();
    assert_eq!(replies.recv_timeout(PATIENCE), Ok(Ok(Response::Success)));
    assert_eq!(fake.accepted(), 2);
}

#[test]
fn an_escape_before_the_secret_prompt_sends_no_secret() {
    let fake = Fake::start(|_, peer| {
        let _ = peer.expect("create_session");
        peer.reply(secret_prompt());
        // Whatever comes next is recorded; a cancel is answered.
        if peer.expect("cancel_session").is_some() {
            peer.reply(success());
        }
    });
    let mut rig = Rig::new(&fake.socket());
    rig.submit(PASSWORD);
    // Escape lands before the prompt is heard: the field is wiped in flight.
    rig.input(Input::Escape);
    assert!(rig.secret.is_empty());
    rig.settle();

    assert_eq!(rig.heard, [prompt_reply()]);
    assert_eq!(fake.recorded_after(2), [create_session(), cancel_session()]);
    assert!(rig.nothing_more_is_heard());
    assert_eq!(
        fake.recorded().len(),
        2,
        "no secret, empty or not, was sent"
    );
    assert!(!rig.exited);
}

#[test]
fn an_empty_field_is_never_encoded_even_if_asked_to() {
    // The machine's ruling makes this unreachable; the IO side refuses anyway.
    assert_eq!(
        secret_command(&Secret::new()).err(),
        Some(SecretError::Empty)
    );
    assert!(matches!(
        command_for(&Action::SendSecret, &Secret::new()),
        Some(Err(SecretError::Empty))
    ));
}

#[test]
fn idle_cleared_and_escaped_screens_send_zero_requests() {
    let fake = Fake::start(|_, peer| while peer.request().is_some() {});
    let mut rig = Rig::new(&fake.socket());

    // Left alone.
    rig.input(Input::Tick);
    rig.input(Input::Activity);
    rig.input(Input::CapsLock(true));
    // Typed, then cleared key by key.
    rig.type_text(PASSWORD);
    while !rig.secret.is_empty() {
        rig.secret.pop();
    }
    rig.input(Input::FieldEdited);
    rig.input(Input::Submit { empty: true });
    // Typed, then escaped.
    rig.type_text(PASSWORD);
    rig.input(Input::Escape);
    assert!(rig.secret.is_empty());
    // Typed, then the keyboard goes away.
    rig.type_text(PASSWORD);
    rig.input(Input::FocusLost);
    assert!(rig.secret.is_empty());
    // Looking around.
    rig.input(Input::SelectUser(0));
    rig.input(Input::CycleSession);
    rig.now += Duration::from_secs(90);
    rig.input(Input::Tick);

    assert!(rig.nothing_more_is_heard());
    assert_eq!(fake.accepted(), 0);
    assert!(fake.recorded().is_empty());
}

#[test]
fn only_the_five_greetd_actions_become_commands() {
    let secret = typed(PASSWORD);
    let command = |action: Action| command_for(&action, &secret);
    assert!(matches!(
        command(Action::CreateSession { username: "toni".to_owned() }),
        Some(Ok(Command::Create(name))) if name == "toni"
    ));
    assert!(matches!(
        command(Action::SendSecret),
        Some(Ok(Command::Secret(_)))
    ));
    assert!(matches!(
        command(Action::SendEmptyResponse),
        Some(Ok(Command::Empty))
    ));
    assert!(matches!(
        command(Action::CancelSession),
        Some(Ok(Command::Cancel))
    ));
    assert!(matches!(
        command(Action::StartSession { cmd: vec!["a".to_owned()], env: vec!["B=c".to_owned()] }),
        Some(Ok(Command::Start { cmd, env })) if cmd == ["a"] && env == ["B=c"]
    ));
    for other in [
        Action::ClearField,
        Action::RememberUser("toni".to_owned()),
        Action::Exit,
        Action::WakeAt(Instant::now()),
    ] {
        assert!(command(other).is_none());
    }
}

// --- The password frame ---

/// The JSON of a frame, after checking its length header.
fn payload(frame: &[u8]) -> Value {
    let (header, body) = frame.split_at(4);
    assert_eq!(
        u32::from_ne_bytes(header.try_into().unwrap()) as usize,
        body.len()
    );
    serde_json::from_slice(body).unwrap()
}

#[test]
fn secret_command_strips_the_newline_and_keeps_its_capacity() {
    let frame = secret_command(&typed(AWKWARD)).unwrap();
    assert_eq!(frame.capacity(), SECRET_FRAME_CAPACITY);
    // `assert!`, not `assert_eq!`: a failure must not print the frame.
    assert!(
        payload(&frame) == json!({"type": "post_auth_message_response", "response": AWKWARD}),
        "the frame does not carry the password and nothing else"
    );
    assert!(!frame.contains(&b'\n'), "the line's newline was sent");

    // The largest frame there is: every byte escaped six-fold.
    let worst = "\u{1}".repeat(MAX_SECRET_BYTES);
    let frame = secret_command(&typed(&worst)).unwrap();
    assert_eq!(frame.capacity(), SECRET_FRAME_CAPACITY, "the buffer grew");
    assert!(frame.len() <= SECRET_FRAME_CAPACITY);
    assert!(payload(&frame).get("response").and_then(Value::as_str) == Some(worst.as_str()));

    // The longest password of multi-byte letters.
    let long = "\u{20ac}".repeat(MAX_SECRET_BYTES / 3);
    let frame = secret_command(&typed(&long)).unwrap();
    assert_eq!(frame.capacity(), SECRET_FRAME_CAPACITY);
    assert!(payload(&frame).get("response").and_then(Value::as_str) == Some(long.as_str()));
}

#[test]
fn a_command_does_not_print_what_it_carries() {
    let secret = Command::Secret(secret_command(&typed(PASSWORD)).unwrap());
    assert_eq!(format!("{secret:?}"), "Secret");
    let create = Command::Create("toni".to_owned());
    assert_eq!(format!("{create:?}"), "Create");
    assert_eq!(format!("{:?}", Command::Cancel), "Cancel");
}

// --- System reads ---

const PASSWD: &str = "root:x:0:0::/root:/usr/bin/bash\n\
toni:x:1000:1000:Toni:/home/toni:/usr/bin/zsh\n\
nobody:x:65534:65534:Nobody:/:/usr/bin/nologin\n";
const NIRI_DESKTOP: &str = "[Desktop Entry]\nName=Niri\nExec=/usr/bin/niri --session\n\
DesktopNames=niri\nType=Application\n";

/// A directory laid out like the files the greeter reads, and its `Paths`.
fn fixture() -> (TempDir, Paths) {
    let dir = TempDir::new();
    let root = dir.path();
    fs::write(root.join("passwd"), PASSWD).unwrap();
    fs::write(root.join("login.defs"), "UID_MIN 1000\nUID_MAX 60000\n").unwrap();
    fs::write(root.join("shells"), "/usr/bin/bash\n/usr/bin/zsh\n").unwrap();
    fs::create_dir(root.join("sessions")).unwrap();
    fs::create_dir(root.join("state")).unwrap();
    let paths = Paths {
        passwd: root.join("passwd"),
        login_defs: root.join("login.defs"),
        shells: root.join("shells"),
        sessions_dir: root.join("sessions"),
        state_dir: root.join("state"),
    };
    (dir, paths)
}

fn ids(sessions: &[Session]) -> Vec<&str> {
    sessions.iter().map(|s| s.id.as_str()).collect()
}

#[test]
fn load_reads_the_accounts_and_the_real_paths_are_the_default() {
    let (_dir, paths) = fixture();
    let loaded = system::load(&paths);
    let names: Vec<&str> = loaded.accounts.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["toni"]);
    assert_eq!(loaded.remembered, None);
    assert_eq!(loaded.backdrop, None);

    let real = Paths::default();
    assert_eq!(real.passwd, Path::new("/etc/passwd"));
    assert_eq!(real.login_defs, Path::new("/etc/login.defs"));
    assert_eq!(real.shells, Path::new("/etc/shells"));
    assert_eq!(real.sessions_dir, Path::new("/usr/share/wayland-sessions"));
    assert_eq!(real.state_dir, Path::new(system::STATE_DIR));
    assert_eq!(system::STATE_DIR, "/var/lib/celestina-greeter");
}

#[test]
fn load_of_a_place_with_no_files_is_empty_and_does_not_fail() {
    let dir = TempDir::new();
    let missing = |name: &str| dir.path().join(name);
    let loaded = system::load(&Paths {
        passwd: missing("passwd"),
        login_defs: missing("login.defs"),
        shells: missing("shells"),
        sessions_dir: missing("sessions"),
        state_dir: missing("state"),
    });
    assert!(loaded.accounts.is_empty());
    assert!(loaded.sessions.is_empty());
    assert_eq!(loaded.remembered, None);
    assert_eq!(loaded.backdrop, None);
}

#[test]
fn load_skips_session_files_not_owned_by_root_or_world_writable() {
    let (_dir, paths) = fixture();
    let sessions = &paths.sessions_dir;
    fs::write(sessions.join("niri.desktop"), NIRI_DESKTOP).unwrap();
    fs::set_permissions(
        sessions.join("niri.desktop"),
        fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    // Writable by the group and by everybody.
    for (name, mode) in [("group.desktop", 0o664), ("world.desktop", 0o646)] {
        fs::write(sessions.join(name), NIRI_DESKTOP).unwrap();
        fs::set_permissions(sessions.join(name), fs::Permissions::from_mode(mode)).unwrap();
    }
    // Never used, whoever owns them: a symlink, a name that is not an id, a
    // file that is not a desktop entry, a directory.
    std::os::unix::fs::symlink(sessions.join("niri.desktop"), sessions.join("link.desktop"))
        .unwrap();
    fs::write(sessions.join("bad name.desktop"), NIRI_DESKTOP).unwrap();
    fs::write(sessions.join("notes.txt"), NIRI_DESKTOP).unwrap();
    fs::create_dir(sessions.join("dir.desktop")).unwrap();

    // The fixture belongs to whoever runs the tests: the shipped rule refuses
    // every file of it (unless the tests themselves run as root).
    if fs::metadata(sessions.join("niri.desktop")).unwrap().uid() != 0 {
        assert!(system::load(&paths).sessions.is_empty());
    }
    assert!(system::load_with(&paths, &|_| false).sessions.is_empty());
    // An owner check that lets everything through shows what else is refused.
    assert_eq!(
        ids(&system::load_with(&paths, &|_| true).sessions),
        ["group", "niri", "world"]
    );
    // The shipped rule, as if root owned the fixture: the mode decides.
    let as_root = system::load_with(&paths, &|meta| system::trusted_owner(0, meta.mode()));
    assert_eq!(ids(&as_root.sessions), ["niri"]);
    assert_eq!(as_root.sessions[0].argv, ["/usr/bin/niri", "--session"]);

    assert!(system::trusted_owner(0, 0o100644));
    assert!(system::trusted_owner(0, 0o100755));
    assert!(!system::trusted_owner(0, 0o100664));
    assert!(!system::trusted_owner(0, 0o100646));
    assert!(!system::trusted_owner(0, 0o100666));
    assert!(!system::trusted_owner(1000, 0o100644));
    assert!(!system::trusted_owner(u32::MAX, 0o100600));
}

#[test]
fn load_takes_at_most_64_session_files_in_name_order() {
    let (_dir, paths) = fixture();
    for n in 0..70 {
        fs::write(
            paths.sessions_dir.join(format!("s{n:02}.desktop")),
            NIRI_DESKTOP,
        )
        .unwrap();
    }
    // Over the bound of one session file: skipped, and it still counts.
    fs::write(
        paths.sessions_dir.join("s00.desktop"),
        format!("{NIRI_DESKTOP}#{}\n", "x".repeat(64 * 1024)),
    )
    .unwrap();
    let loaded = system::load_with(&paths, &|_| true);
    let got = ids(&loaded.sessions);
    assert_eq!(got.len(), 63);
    assert_eq!(got.first(), Some(&"s01"));
    assert_eq!(got.last(), Some(&"s63"));
}

#[test]
fn load_ignores_a_remembered_user_longer_than_64_bytes_or_with_a_newline() {
    let (_dir, paths) = fixture();
    let file = paths.state_dir.join("last-user");
    let remembered = |content: &[u8]| {
        fs::write(&file, content).unwrap();
        system::load(&paths).remembered
    };
    assert_eq!(remembered(b"toni"), Some("toni".to_owned()));
    assert_eq!(remembered(&[b'a'; 64]), Some("a".repeat(64)));
    assert_eq!(remembered(&[b'a'; 65]), None);
    assert_eq!(remembered(b"toni\n"), None);
    assert_eq!(remembered(b"to\nni"), None);
    assert_eq!(remembered(b"to\rni"), None);
    assert_eq!(remembered(b"to\x1bni"), None);
    assert_eq!(remembered(b"to\0ni"), None);
    assert_eq!(remembered(b""), None);
    assert_eq!(remembered(&[0xff, 0xfe]), None);
    // Over the bound of the read itself.
    assert_eq!(remembered(&[b'a'; 300]), None);
    fs::remove_file(&file).unwrap();
    assert_eq!(system::load(&paths).remembered, None);
}

#[test]
fn remember_writes_what_load_reads_back_and_never_fails_loudly() {
    let (dir, paths) = fixture();
    system::remember(&paths, "toni");
    assert_eq!(system::load(&paths).remembered, Some("toni".to_owned()));
    assert_eq!(
        fs::read(paths.state_dir.join("last-user")).unwrap(),
        b"toni"
    );
    // A name `load` would refuse is not written over a good one.
    system::remember(&paths, "to\nni");
    system::remember(&paths, "");
    system::remember(&paths, &"a".repeat(65));
    assert_eq!(system::load(&paths).remembered, Some("toni".to_owned()));
    // Only the one file is left behind: no temporary.
    assert_eq!(fs::read_dir(&paths.state_dir).unwrap().count(), 1);

    // A state directory that cannot exist: logged, nothing else.
    let blocked = Paths {
        state_dir: dir.path().join("passwd").join("state"),
        ..paths
    };
    system::remember(&blocked, "toni");
    assert_eq!(system::load(&blocked).remembered, None);
}

#[test]
fn load_returns_the_backdrop_bytes_untouched() {
    let (_dir, paths) = fixture();
    fs::create_dir(paths.state_dir.join("backdrop")).unwrap();
    let bytes = b"CLKB not really a bundle".to_vec();
    fs::write(paths.state_dir.join("backdrop/backdrop.clkb"), &bytes).unwrap();
    assert_eq!(system::load(&paths).backdrop, Some(bytes));
}

// --- Hardening ---

#[test]
fn harden_refuses_euid_zero() {
    let before = rustix::process::dumpable_behavior();
    assert_eq!(harden::apply_as(0), Err(HardenError::RunningAsRoot));
    // Refused before any step: the process is as it was.
    assert_eq!(rustix::process::dumpable_behavior(), before);
}
