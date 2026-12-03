//! A fake greetd for the greeter's rehearsal (`scripts/greeter-rehearsal.sh`,
//! greeter design section 7 and section 6 item 10). It speaks greetd's wire
//! format on a socket of its own and authenticates nobody: it compares what it
//! is sent with the content of a file and starts nothing.
//!
//! Usage: `fake_greetd SOCKET PASSWORD_FILE REPORT [START_DELAY_MS [ACCEPT_DELAY_MS]]`.
//!
//! - `SOCKET`: the path it listens on. It must not exist: nothing is ever
//!   removed to make room, so it cannot take the place of another socket.
//! - `PASSWORD_FILE`: the one password it accepts, read once at start, byte
//!   for byte (no newline is trimmed). The rehearsal writes a random one,
//!   mode 0600, and deletes it when it ends.
//! - `REPORT`: one line is appended per request, with the length of a
//!   response and never its value: `listening`, `create_session NAME`,
//!   `post_auth_message_response len=N`, `cancel_session`,
//!   `start_session ["'niri-session'"]` (the `cmd` as JSON, as the greeter quotes it for greetd's shell), `unknown_request`.
//! - `START_DELAY_MS`: how long the answer to an accepted `start_session`
//!   waits (default 0), so the rehearsal can capture the screen that says the
//!   session starts before the greeter leaves.
//! - `ACCEPT_DELAY_MS`: how long the `success` that accepts the password
//!   waits (default 0), so the rehearsal can capture the screen that says the
//!   password is being checked. A refusal never waits.
//!
//! It answers `create_session` with one secret prompt, the response to it
//! with `success` or an `auth_error`, `start_session` with `success` only
//! after an accepted password, and it runs until its standard input closes
//! (the rehearsal holds it open, so the fake cannot outlive the script).
//!
//! The password it is sent passes through a JSON value here that is not
//! wiped: it is a throwaway random string of the rehearsal, never a person's.
#![forbid(unsafe_code)]

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{json, Value};
use zeroize::Zeroizing;

const USAGE: &str =
    "usage: fake_greetd SOCKET PASSWORD_FILE REPORT [START_DELAY_MS [ACCEPT_DELAY_MS]]";
/// The largest request accepted, as greetd's own bound for a response.
const MAX_FRAME: usize = 64 * 1024;
/// The longest password file read.
const MAX_PASSWORD: u64 = 512;
/// The longest account name written to the report.
const MAX_NAME: usize = 64;

/// The report: lines appended to a file, each with one write.
#[derive(Clone)]
struct Report(Arc<Mutex<File>>);

impl Report {
    fn open(path: &Path) -> io::Result<Report> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(path)?;
        Ok(Report(Arc::new(Mutex::new(file))))
    }

    fn line(&self, what: &str) {
        if let Ok(mut file) = self.0.lock() {
            // A failing report must not change what the fake answers.
            let _ = file.write_all(format!("{what}\n").as_bytes());
        }
    }
}

/// What every conversation shares.
struct Fake {
    password: Zeroizing<Vec<u8>>,
    report: Report,
    start_delay: Duration,
    accept_delay: Duration,
}

/// Whether `given` is `wanted`, looking at every byte of both whatever the
/// first difference is.
fn same(given: &[u8], wanted: &[u8]) -> bool {
    let mut difference = given.len() ^ wanted.len();
    for index in 0..given.len().max(wanted.len()) {
        let a = given.get(index).copied().unwrap_or(0);
        let b = wanted.get(index).copied().unwrap_or(0);
        difference |= usize::from(a ^ b);
    }
    difference == 0
}

/// An account name as the report shows it: bounded, and nothing but the
/// characters a login name is made of.
fn printable(name: &str) -> String {
    name.chars()
        .take(MAX_NAME)
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '?'
            }
        })
        .collect()
}

/// The next request, or `None` when the greeter hung up or sent something
/// that is not a bounded frame of JSON.
fn read_request(stream: &mut UnixStream) -> Option<Value> {
    let mut header = [0u8; 4];
    stream.read_exact(&mut header).ok()?;
    let length = usize::try_from(u32::from_ne_bytes(header)).ok()?;
    if length > MAX_FRAME {
        return None;
    }
    let mut payload = vec![0u8; length];
    stream.read_exact(&mut payload).ok()?;
    serde_json::from_slice(&payload).ok()
}

fn write_response(stream: &mut UnixStream, response: &Value) -> io::Result<()> {
    let payload = serde_json::to_vec(response)?;
    let length = u32::try_from(payload.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "response too long"))?;
    let mut frame = length.to_ne_bytes().to_vec();
    frame.extend_from_slice(&payload);
    stream.write_all(&frame)
}

fn success() -> Value {
    json!({"type": "success"})
}

fn error(kind: &str, description: &str) -> Value {
    json!({"type": "error", "error_type": kind, "description": description})
}

/// One connection: one attempt of the greeter, from `create_session` on.
fn converse(mut stream: UnixStream, fake: &Fake) {
    // A secret prompt is waiting for its answer.
    let mut asked = false;
    // The password was accepted on this connection.
    let mut accepted = false;
    while let Some(request) = read_request(&mut stream) {
        let kind = request.get("type").and_then(Value::as_str).unwrap_or("");
        let answer = match kind {
            "create_session" => {
                let name = request
                    .get("username")
                    .and_then(Value::as_str)
                    .map_or_else(|| "?".to_owned(), printable);
                fake.report.line(&format!("create_session {name}"));
                asked = true;
                accepted = false;
                json!({
                    "type": "auth_message",
                    "auth_message_type": "secret",
                    "auth_message": "Password:",
                })
            }
            "post_auth_message_response" => {
                let response = request.get("response").and_then(Value::as_str);
                // The length, never the value.
                match response {
                    Some(response) => fake.report.line(&format!(
                        "post_auth_message_response len={}",
                        response.len()
                    )),
                    None => fake.report.line("post_auth_message_response len=none"),
                }
                let right = asked
                    && response.is_some_and(|response| same(response.as_bytes(), &fake.password));
                asked = false;
                if right {
                    accepted = true;
                    thread::sleep(fake.accept_delay);
                    success()
                } else {
                    error("auth_error", "the fake greetd refused the password")
                }
            }
            "start_session" => {
                // `Value` prints as compact JSON on one line.
                let cmd = request.get("cmd").cloned().unwrap_or(Value::Null);
                fake.report.line(&format!("start_session {cmd}"));
                if accepted {
                    // Nothing is started: the answer only waits.
                    thread::sleep(fake.start_delay);
                    success()
                } else {
                    error("error", "the fake greetd has no accepted session to start")
                }
            }
            "cancel_session" => {
                fake.report.line("cancel_session");
                asked = false;
                accepted = false;
                success()
            }
            _ => {
                fake.report.line("unknown_request");
                error("error", "the fake greetd does not know this request")
            }
        };
        if write_response(&mut stream, &answer).is_err() {
            break;
        }
    }
}

/// Serves every connection on a thread of its own, as greetd serves a
/// greeter that opens one connection per attempt.
fn serve(listener: &UnixListener, fake: &Arc<Fake>) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else { break };
        let fake = Arc::clone(fake);
        thread::spawn(move || converse(stream, &fake));
    }
}

fn read_password(path: &Path) -> io::Result<Zeroizing<Vec<u8>>> {
    let mut password = Zeroizing::new(Vec::new());
    File::open(path)?
        .take(MAX_PASSWORD + 1)
        .read_to_end(&mut password)?;
    let length = u64::try_from(password.len()).unwrap_or(u64::MAX);
    if password.is_empty() || length > MAX_PASSWORD {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the password file is empty or too long",
        ));
    }
    Ok(password)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (socket, password_file, report_path, delays) = match args.as_slice() {
        [socket, password, report, delays @ ..] if delays.len() <= 2 => {
            (socket, password, report, delays)
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let mut millis = [0u64; 2];
    for (slot, text) in millis.iter_mut().zip(delays) {
        let Ok(value) = text.parse::<u64>() else {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        };
        *slot = value;
    }
    let [start_delay, accept_delay] = millis;
    let socket = Path::new(socket);
    if socket.symlink_metadata().is_ok() {
        eprintln!(
            "fake_greetd: {} exists; nothing is removed to make room",
            socket.display()
        );
        return ExitCode::FAILURE;
    }
    let password = match read_password(Path::new(password_file)) {
        Ok(password) => password,
        Err(error) => {
            eprintln!("fake_greetd: cannot read the password file: {error}");
            return ExitCode::FAILURE;
        }
    };
    let report = match Report::open(Path::new(report_path)) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("fake_greetd: cannot open {report_path}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let listener = match UnixListener::bind(socket) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!(
                "fake_greetd: cannot listen on {}: {error}",
                socket.display()
            );
            return ExitCode::FAILURE;
        }
    };
    if let Err(error) = std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600)) {
        eprintln!("fake_greetd: cannot restrict the socket: {error}");
        return ExitCode::FAILURE;
    }
    let fake = Arc::new(Fake {
        password,
        report: report.clone(),
        start_delay: Duration::from_millis(start_delay),
        accept_delay: Duration::from_millis(accept_delay),
    });
    thread::spawn(move || serve(&listener, &fake));
    report.line("listening");
    // The end of the input ends the run: whoever started the fake holds it.
    let mut sink = Vec::new();
    let _ = io::stdin().read_to_end(&mut sink);
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use celestina_greetd::ipc::{
        encode, encode_secret_response, read_response, AuthMessageType, ErrorType, Request,
        Response,
    };
    use std::path::PathBuf;

    const RIGHT: &str = "right-Password-0123";
    const WRONG: &str = "wrong-one";

    /// A private directory with the fake listening in it.
    fn start(test: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("cgreeter-fake-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("s");
        let report = dir.join("report");
        let listener = UnixListener::bind(&socket).unwrap();
        let fake = Arc::new(Fake {
            password: Zeroizing::new(RIGHT.as_bytes().to_vec()),
            report: Report::open(&report).unwrap(),
            start_delay: Duration::ZERO,
            accept_delay: Duration::ZERO,
        });
        thread::spawn(move || serve(&listener, &fake));
        (dir, report)
    }

    /// One request written with the greeter's own codec, and the answer read
    /// with it.
    fn ask(stream: &mut UnixStream, request: &Request) -> Response {
        let mut frame = Vec::new();
        encode(request, &mut frame);
        stream.write_all(&frame).unwrap();
        read_response(stream).unwrap()
    }

    fn answer_secret(stream: &mut UnixStream, secret: &str) -> Response {
        let mut frame = Vec::new();
        encode_secret_response(secret.as_bytes(), &mut frame).unwrap();
        stream.write_all(&frame).unwrap();
        read_response(stream).unwrap()
    }

    fn create(stream: &mut UnixStream) {
        let asked = ask(
            stream,
            &Request::CreateSession {
                username: "tester".to_owned(),
            },
        );
        assert!(matches!(
            asked,
            Response::AuthMessage {
                kind: AuthMessageType::Secret,
                ..
            }
        ));
    }

    #[test]
    fn the_fake_greetd_answers_as_the_rehearsal_expects() {
        let (dir, report) = start("flow");
        let socket = dir.join("s");

        // A wrong password: refused, then the greeter cancels and hangs up.
        let mut first = UnixStream::connect(&socket).unwrap();
        create(&mut first);
        assert!(matches!(
            answer_secret(&mut first, WRONG),
            Response::Error {
                error_type: ErrorType::AuthError,
                ..
            }
        ));
        assert_eq!(ask(&mut first, &Request::CancelSession), Response::Success);
        drop(first);

        // The right one: accepted, and the session "starts".
        let mut second = UnixStream::connect(&socket).unwrap();
        create(&mut second);
        assert_eq!(answer_secret(&mut second, RIGHT), Response::Success);
        let start = Request::StartSession {
            cmd: vec!["niri-session".to_owned()],
            env: Vec::new(),
        };
        assert_eq!(ask(&mut second, &start), Response::Success);
        drop(second);

        let text = std::fs::read_to_string(&report).unwrap();
        assert_eq!(
            text.lines().collect::<Vec<_>>(),
            [
                "create_session tester",
                format!("post_auth_message_response len={}", WRONG.len()).as_str(),
                "cancel_session",
                "create_session tester",
                format!("post_auth_message_response len={}", RIGHT.len()).as_str(),
                "start_session [\"niri-session\"]",
            ]
        );
        assert!(!text.contains(RIGHT) && !text.contains(WRONG));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nothing_starts_without_an_accepted_password() {
        let (dir, report) = start("unaccepted");
        let mut stream = UnixStream::connect(dir.join("s")).unwrap();
        let start = Request::StartSession {
            cmd: vec!["niri-session".to_owned()],
            env: Vec::new(),
        };
        // Before any password, and after a refused one.
        assert!(matches!(ask(&mut stream, &start), Response::Error { .. }));
        create(&mut stream);
        assert!(matches!(
            answer_secret(&mut stream, WRONG),
            Response::Error { .. }
        ));
        assert!(matches!(ask(&mut stream, &start), Response::Error { .. }));
        // A response nobody asked for is refused even when it is the password.
        assert!(matches!(
            answer_secret(&mut stream, RIGHT),
            Response::Error { .. }
        ));
        assert!(!std::fs::read_to_string(&report).unwrap().contains(RIGHT));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_comparison_and_the_name_are_strict() {
        assert!(same(b"abc", b"abc"));
        assert!(!same(b"abc", b"abd"));
        assert!(!same(b"abc", b"abcd"));
        assert!(!same(b"", b"a"));
        assert_eq!(printable("toni"), "toni");
        assert_eq!(printable("a b\nc"), "a?b?c");
        assert_eq!(printable(&"x".repeat(200)).len(), MAX_NAME);
    }
}
