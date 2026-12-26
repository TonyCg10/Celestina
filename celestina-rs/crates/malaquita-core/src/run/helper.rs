//! Running the root helper through `pkexec`: its JSON-line events out, the
//! person's answers in, and pkexec's own failures mapped to an outcome.

use std::io::{self, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread::{self, JoinHandle};

use celestina_core::user_socket::{read_line_bounded, strip, LineRead};
use malaquita_proto::{Answer, Event, Outcome, Request, HELPER_PATH};

/// A helper line longer than this is a protocol error.
const MAX_EVENT_LINE: usize = 256 * 1024;

/// How much of pkexec's stderr is kept.
const MAX_STDERR: usize = 8 * 1024;

/// The two programs a privileged call runs; tests point them at scripts.
#[derive(Debug, Clone)]
pub struct HelperPaths {
    pub pkexec: PathBuf,
    pub helper: PathBuf,
}

impl Default for HelperPaths {
    fn default() -> Self {
        Self {
            pkexec: PathBuf::from("/usr/bin/pkexec"),
            helper: PathBuf::from(HELPER_PATH),
        }
    }
}

/// `pkexec <helper> <argv…>` with its pipes taken.
pub(crate) fn spawn(paths: &HelperPaths, argv: &[String]) -> io::Result<Child> {
    Command::new(&paths.pkexec)
        .arg(&paths.helper)
        .args(argv)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
}

/// What a finished child says, when it printed no result of its own.
pub(crate) fn exit_outcome(status: Option<i32>, stderr: &str) -> Outcome {
    Outcome::from_pkexec(status, stderr).unwrap_or_else(|| Outcome::Failed {
        message: if stderr.trim().is_empty() {
            format!("the helper ended without a result (status {status:?})")
        } else {
            stderr.trim().chars().take(512).collect()
        },
    })
}

pub(crate) fn collect_stderr(child: &mut Child) -> Option<JoinHandle<String>> {
    let stderr = child.stderr.take()?;
    Some(thread::spawn(move || {
        let mut text = String::new();
        super::read_lines(stderr, |line| {
            if text.len() < MAX_STDERR {
                text.push_str(&line);
                text.push('\n');
            }
        });
        text
    }))
}

/// Reads the next event line; `None` at end of stream. A line that is not an
/// event is skipped (a helper that prints noise must not strand the reader
/// while the child still runs), up to a bound.
pub(crate) fn next_event(reader: &mut BufReader<std::process::ChildStdout>) -> Option<Event> {
    for _ in 0..64 {
        let mut line = Vec::new();
        match read_line_bounded(reader, &mut line, MAX_EVENT_LINE) {
            Ok(LineRead::Line) => {
                if let Ok(event) = serde_json::from_slice(strip(&line)) {
                    return Some(event);
                }
            }
            _ => return None,
        }
    }
    None
}

pub(crate) fn write_line<T: serde::Serialize>(stdin: &mut ChildStdin, value: &T) -> io::Result<()> {
    let mut text = serde_json::to_string(value).map_err(io::Error::other)?;
    text.push('\n');
    stdin.write_all(text.as_bytes())?;
    stdin.flush()
}

/// The events of one helper call. Dropping the `Sender` of the answers
/// closes the helper's stdin, which cancels the operation before its commit.
pub struct HelperEvents {
    events: Receiver<Event>,
    child: Child,
    stderr: Option<JoinHandle<String>>,
    _readers: Vec<JoinHandle<()>>,
    saw_result: bool,
    finished: bool,
}

/// Starts `request` and returns its events; the last one is always a
/// `Result`, synthesised from pkexec's status when the helper printed none.
///
/// # Errors
/// pkexec could not be spawned.
pub fn run_helper(
    paths: &HelperPaths,
    request: &Request,
    answers: Receiver<Answer>,
) -> io::Result<HelperEvents> {
    let mut child = spawn(paths, &request.to_argv())?;
    let stderr = collect_stderr(&mut child);
    let (tx, events) = mpsc::channel();
    let mut readers = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        readers.push(thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            while let Some(event) = next_event(&mut reader) {
                if tx.send(event).is_err() {
                    break;
                }
            }
        }));
    }
    if let Some(mut stdin) = child.stdin.take() {
        readers.push(thread::spawn(move || {
            // Ends, and drops stdin, when the answers' sender goes away.
            while let Ok(answer) = answers.recv() {
                if write_line(&mut stdin, &answer).is_err() {
                    break;
                }
            }
        }));
    }
    Ok(HelperEvents {
        events,
        child,
        stderr,
        _readers: readers,
        saw_result: false,
        finished: false,
    })
}

impl Iterator for HelperEvents {
    type Item = Event;

    fn next(&mut self) -> Option<Event> {
        if self.finished {
            return None;
        }
        if let Ok(event) = self.events.recv() {
            if matches!(event, Event::Result { .. }) {
                self.saw_result = true;
            }
            return Some(event);
        }
        self.finished = true;
        let status = self.child.wait().ok().and_then(|s| s.code());
        let stderr = self
            .stderr
            .take()
            .and_then(|h| h.join().ok())
            .unwrap_or_default();
        if self.saw_result {
            return None;
        }
        Some(Event::Result {
            outcome: exit_outcome(status, &stderr),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::testing::{dir, script};
    use malaquita_proto::Name;

    fn paths(d: &std::path::Path, pkexec_body: &str) -> HelperPaths {
        HelperPaths {
            pkexec: script(d, "pkexec", pkexec_body),
            helper: PathBuf::from("/helper"),
        }
    }

    fn run(p: &HelperPaths, req: &Request) -> Vec<Event> {
        let (_tx, rx) = mpsc::channel();
        run_helper(p, req, rx).expect("spawn").collect()
    }

    #[test]
    fn pkexec_127_no_agent() {
        let _guard = crate::run::testing::lock();
        let d = dir("helper");
        let p = paths(&d, "echo 'Error executing command as another user: No authentication agent found.' >&2; exit 127");
        assert_eq!(
            run(&p, &Request::CleanCache),
            [Event::Result {
                outcome: Outcome::NoAgent
            }]
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn pkexec_126_is_denied() {
        let _guard = crate::run::testing::lock();
        let d = dir("helper");
        let p = paths(&d, "exit 126");
        assert_eq!(
            run(&p, &Request::CleanCache),
            [Event::Result {
                outcome: Outcome::Denied
            }]
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn the_helper_receives_the_argv_and_its_events_come_back() {
        let _guard = crate::run::testing::lock();
        let d = dir("helper");
        let p = paths(
            &d,
            "echo \"{\\\"event\\\":\\\"log\\\",\\\"line\\\":\\\"$*\\\"}\"\necho '{\"event\":\"result\",\"outcome\":{\"kind\":\"done\"}}'",
        );
        let req = Request::Install(vec![Name::parse("firefox").expect("name")]);
        assert_eq!(
            run(&p, &req),
            [
                Event::Log {
                    line: "/helper install firefox".into()
                },
                Event::Result {
                    outcome: Outcome::Done
                }
            ]
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_helper_that_dies_without_a_result_is_a_failure() {
        let _guard = crate::run::testing::lock();
        let d = dir("helper");
        let p = paths(&d, "echo oops >&2; exit 1");
        let events = run(&p, &Request::VacuumJournal);
        assert!(
            matches!(&events[..], [Event::Result { outcome: Outcome::Failed { message } }] if message == "oops")
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn answers_reach_the_helper_and_dropping_them_closes_its_stdin() {
        let _guard = crate::run::testing::lock();
        let d = dir("helper");
        let p = paths(
            &d,
            "echo '{\"event\":\"question\",\"id\":1,\"kind\":\"replace_package\",\"subjects\":[],\"choices\":[]}'\nread a\ncase \"$a\" in *choice*1*) echo '{\"event\":\"log\",\"line\":\"got one\"}';; esac\nread b || echo '{\"event\":\"result\",\"outcome\":{\"kind\":\"cancelled\"}}'",
        );
        let (tx, rx) = mpsc::channel();
        let mut events = run_helper(&p, &Request::RemoveOrphans, rx).expect("spawn");
        assert!(matches!(events.next(), Some(Event::Question { id: 1, .. })));
        tx.send(Answer { id: 1, choice: 1 }).expect("send");
        assert_eq!(
            events.next(),
            Some(Event::Log {
                line: "got one".into()
            })
        );
        drop(tx);
        assert_eq!(
            events.next(),
            Some(Event::Result {
                outcome: Outcome::Cancelled
            })
        );
        assert_eq!(events.next(), None);
        let _ = std::fs::remove_dir_all(d);
    }
}
