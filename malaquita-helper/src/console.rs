//! The helper's two pipes: JSON-line events out, answers and session
//! operations in, questions with a deadline, and the commit point after
//! which a closed window no longer cancels or interrupts anything.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use malaquita_proto::paru::SessionOp;
use malaquita_proto::{Answer, Event, QuestionKind, Stage};

use crate::copy;

/// The longest stdin line read: 500 paths of 4096 bytes in JSON fit.
pub const MAX_LINE_BYTES: u64 = 4 * 1024 * 1024;

/// The longest log line sent to the window, in characters.
pub const MAX_LOG_CHARS: usize = 1024;

/// The most conflicting files reported in one outcome.
pub const MAX_CONFLICT_FILES: usize = 500;

/// One line the window sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    Answer(Answer),
    Op(SessionOp),
    /// Not JSON, too long, or neither an answer nor an operation.
    Bad,
    /// stdin closed: the window went away or ended the session.
    Eof,
}

impl Incoming {
    fn parse(line: &[u8]) -> Self {
        if let Ok(answer) = serde_json::from_slice::<Answer>(line) {
            return Self::Answer(answer);
        }
        serde_json::from_slice::<SessionOp>(line).map_or(Self::Bad, Self::Op)
    }
}

/// Reads `input` line by line on its own thread. The thread stays blocked on
/// a read the process never finishes; exit reaps it.
pub fn spawn_reader<R: Read + Send + 'static>(input: R) -> Receiver<Incoming> {
    let (send, receive) = mpsc::channel();
    // A failed spawn drops `send`, which the console reads as a closed stdin.
    let _ = thread::Builder::new().name("stdin".into()).spawn(move || {
        let mut reader = BufReader::new(input);
        let mut line = Vec::new();
        loop {
            let incoming = match read_line(&mut reader, &mut line) {
                Ok(Some(true)) => Incoming::parse(trim_newline(&line)),
                Ok(Some(false)) => Incoming::Bad,
                Ok(None) | Err(_) => Incoming::Eof,
            };
            let eof = incoming == Incoming::Eof;
            if send.send(incoming).is_err() || eof {
                return;
            }
        }
    });
    receive
}

/// `Some(true)` for a whole line, `Some(false)` for one over the bound (its
/// rest is skipped), `None` at end of input.
fn read_line(reader: &mut impl BufRead, line: &mut Vec<u8>) -> std::io::Result<Option<bool>> {
    line.clear();
    let read = reader
        .by_ref()
        .take(MAX_LINE_BYTES + 1)
        .read_until(b'\n', line)?;
    if read == 0 {
        return Ok(None);
    }
    if line.len() as u64 <= MAX_LINE_BYTES || line.ends_with(b"\n") {
        return Ok(Some(true));
    }
    let mut rest = Vec::new();
    loop {
        rest.clear();
        let read = reader
            .by_ref()
            .take(MAX_LINE_BYTES)
            .read_until(b'\n', &mut rest)?;
        if read == 0 || rest.ends_with(b"\n") {
            return Ok(Some(false));
        }
    }
}

fn trim_newline(line: &[u8]) -> &[u8] {
    line.strip_suffix(b"\n").unwrap_or(line)
}

/// What the session loop gets next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NextOp {
    Op(SessionOp),
    Bad,
    Closed,
    Idle,
}

/// The helper's side of the pipes. Single-threaded: libalpm's callbacks run
/// on the thread that drives the transaction, so they share it through `Rc`.
pub struct Console {
    out: RefCell<Box<dyn Write>>,
    input: Receiver<Incoming>,
    deadline: Duration,
    committing: Cell<bool>,
    cancelled: Cell<bool>,
    closed: Cell<bool>,
    next_id: Cell<u32>,
    /// Session lines that arrived while an operation ran, in order.
    stashed: RefCell<VecDeque<NextOp>>,
    conflicts: RefCell<Vec<String>>,
}

impl Console {
    /// `deadline` bounds each question; production passes
    /// [`malaquita_proto::QUESTION_DEADLINE_SECS`].
    pub fn new(out: Box<dyn Write>, input: Receiver<Incoming>, deadline: Duration) -> Self {
        Self {
            out: RefCell::new(out),
            input,
            deadline,
            committing: Cell::new(false),
            cancelled: Cell::new(false),
            closed: Cell::new(false),
            next_id: Cell::new(1),
            stashed: RefCell::new(VecDeque::new()),
            conflicts: RefCell::new(Vec::new()),
        }
    }

    /// Writes one event line. A failed write before the commit means the
    /// window is gone, which cancels; after it, the failure is ignored so a
    /// closed window never interrupts libalpm mid-commit.
    pub fn emit(&self, event: &Event) {
        let Ok(mut line) = serde_json::to_string(event) else {
            return;
        };
        line.push('\n');
        let written = match self.out.try_borrow_mut() {
            Ok(mut out) => out
                .write_all(line.as_bytes())
                .and_then(|()| out.flush())
                .is_ok(),
            Err(_) => false,
        };
        if !written && !self.committing.get() {
            self.cancelled.set(true);
        }
    }

    pub fn log(&self, line: &str) {
        let line: String = line.trim_end().chars().take(MAX_LOG_CHARS).collect();
        if !line.is_empty() {
            self.emit(&Event::Log { line });
        }
    }

    pub fn progress(&self, stage: Stage, package: &str, done: u32, total: u32, bytes: u64) {
        let package = package.chars().take(256).collect();
        self.emit(&Event::Progress {
            stage,
            package,
            done,
            total,
            bytes,
        });
    }

    /// From here on nothing cancels and write errors are ignored.
    pub fn begin_commit(&self) {
        self.committing.set(true);
    }

    pub fn committing(&self) -> bool {
        self.committing.get()
    }

    /// Starts a new session operation: the previous one's commit, cancel and
    /// conflicts are over.
    pub fn reset(&self) {
        self.committing.set(false);
        self.cancelled.set(self.closed.get());
        self.conflicts.borrow_mut().clear();
    }

    /// Whether the operation was cancelled before its commit: an unanswered
    /// question, a closed stdin or a vanished window. Drains pending input.
    pub fn cancelled(&self) -> bool {
        loop {
            match self.input.try_recv() {
                Ok(Incoming::Op(op)) => self.stashed.borrow_mut().push_back(NextOp::Op(op)),
                Ok(Incoming::Bad) => self.stashed.borrow_mut().push_back(NextOp::Bad),
                Ok(Incoming::Answer(_)) => {}
                Ok(Incoming::Eof) | Err(TryRecvError::Disconnected) => {
                    self.close();
                    break;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        self.cancelled.get()
    }

    fn close(&self) {
        self.closed.set(true);
        if !self.committing.get() {
            self.cancelled.set(true);
        }
    }

    fn give_up(&self) -> Option<u32> {
        if !self.committing.get() {
            self.cancelled.set(true);
        }
        None
    }

    /// Asks the window and waits up to the deadline. `None` when there is no
    /// valid answer; before the commit that also cancels the operation.
    pub fn ask(
        &self,
        kind: QuestionKind,
        subjects: Vec<String>,
        choices: Vec<String>,
    ) -> Option<u32> {
        if self.closed.get() || (self.cancelled.get() && !self.committing.get()) {
            return self.give_up();
        }
        let id = self.next_id.get();
        self.next_id.set(id.wrapping_add(1).max(1));
        let options = choices.len();
        self.emit(&Event::Question {
            id,
            kind,
            subjects,
            choices,
        });
        let until = Instant::now() + self.deadline;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.input.recv_timeout(left) {
                Ok(Incoming::Answer(answer)) if answer.id == id => {
                    let valid = if kind == QuestionKind::Provider {
                        usize::try_from(answer.choice).is_ok_and(|choice| choice < options)
                    } else {
                        answer.choice <= 1
                    };
                    return if valid {
                        Some(answer.choice)
                    } else {
                        self.give_up()
                    };
                }
                Ok(Incoming::Answer(_)) => {}
                Ok(Incoming::Op(op)) => self.stashed.borrow_mut().push_back(NextOp::Op(op)),
                Ok(Incoming::Bad) => self.stashed.borrow_mut().push_back(NextOp::Bad),
                Ok(Incoming::Eof) | Err(RecvTimeoutError::Disconnected) => {
                    self.close();
                    return self.give_up();
                }
                Err(RecvTimeoutError::Timeout) => {
                    self.log(copy::QUESTION_TIMED_OUT);
                    return self.give_up();
                }
            }
        }
    }

    /// The next session operation, waiting at most `idle`.
    pub fn next_op(&self, idle: Duration) -> NextOp {
        if let Some(next) = self.stashed.borrow_mut().pop_front() {
            return next;
        }
        if self.closed.get() {
            return NextOp::Closed;
        }
        let until = Instant::now() + idle;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.input.recv_timeout(left) {
                Ok(Incoming::Op(op)) => return NextOp::Op(op),
                Ok(Incoming::Bad) => return NextOp::Bad,
                Ok(Incoming::Answer(_)) => {}
                Ok(Incoming::Eof) | Err(RecvTimeoutError::Disconnected) => {
                    self.close();
                    return NextOp::Closed;
                }
                Err(RecvTimeoutError::Timeout) => return NextOp::Idle,
            }
        }
    }

    /// Records a file libalpm reported in conflict, bounded.
    pub fn note_conflict(&self, file: &str) {
        let mut conflicts = self.conflicts.borrow_mut();
        if conflicts.len() < MAX_CONFLICT_FILES && !conflicts.iter().any(|known| known == file) {
            conflicts.push(file.chars().take(4096).collect());
        }
    }

    pub fn take_conflicts(&self) -> Vec<String> {
        std::mem::take(&mut *self.conflicts.borrow_mut())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn a_line_over_the_bound_is_bad_and_skipped() {
        let mut text = vec![b'x'; usize::try_from(MAX_LINE_BYTES).unwrap_or(0) + 10];
        text.extend_from_slice(b"\n{\"id\":1,\"choice\":0}\n");
        let mut reader = BufReader::new(Cursor::new(text));
        let mut line = Vec::new();
        assert_eq!(read_line(&mut reader, &mut line).ok(), Some(Some(false)));
        assert_eq!(read_line(&mut reader, &mut line).ok(), Some(Some(true)));
        assert_eq!(
            Incoming::parse(trim_newline(&line)),
            Incoming::Answer(Answer { id: 1, choice: 0 })
        );
        assert_eq!(read_line(&mut reader, &mut line).ok(), Some(None));
    }

    #[test]
    fn lines_parse_as_answers_operations_or_bad() {
        assert_eq!(
            Incoming::parse(br#"{"op":"probe"}"#),
            Incoming::Op(SessionOp::Probe)
        );
        assert_eq!(Incoming::parse(b"rm -rf /"), Incoming::Bad);
        assert_eq!(
            Incoming::parse(br#"{"op":"mark","names":["--root"],"asdeps":true}"#),
            Incoming::Bad
        );
    }
}
