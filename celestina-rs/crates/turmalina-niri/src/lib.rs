//! A small niri IPC client for daemons: typed actions on `$NIRI_SOCKET` and
//! the focus and window event stream, every line bounded.
#![forbid(unsafe_code)]

mod events;
mod request;

use std::fmt;
use std::io::{self, BufRead};

pub use events::{Event, Events};
pub use request::{Action, Client};

/// The longest line read from niri: replies and stream events alike.
pub const MAX_LINE_BYTES: usize = 64 * 1024;
/// The longest text taken from niri (app ids, error messages).
pub const MAX_TEXT_BYTES: usize = 128;

/// Why niri could not be reached or understood.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NiriError {
    /// The socket could not be reached or the exchange broke (a timeout is one).
    Io(String),
    /// niri answered `{"Err":..}`.
    Refused(String),
    /// A line is not what the request expects, or too long.
    Protocol(String),
}

impl fmt::Display for NiriError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(detail) => write!(formatter, "niri socket: {detail}"),
            Self::Refused(detail) => write!(formatter, "niri refused: {detail}"),
            Self::Protocol(detail) => write!(formatter, "unexpected niri reply: {detail}"),
        }
    }
}

impl std::error::Error for NiriError {}

impl From<io::Error> for NiriError {
    fn from(error: io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

/// What one bounded read produced.
#[derive(Debug, Eq, PartialEq)]
pub(crate) enum Line {
    /// The stream ended.
    Eof,
    /// A whole line, without its newline.
    Text(Vec<u8>),
    /// A line past the bound; it was skipped up to its newline.
    Oversized,
}

/// Reads one line of at most `max` bytes. A longer line is consumed to its
/// newline and reported as [`Line::Oversized`], so the reader stays in step.
pub(crate) fn read_line_bounded(reader: &mut impl BufRead, max: usize) -> io::Result<Line> {
    let mut line = Vec::new();
    let mut over = false;
    let mut any = false;
    loop {
        let chunk = reader.fill_buf()?;
        if chunk.is_empty() {
            // A final line without newline still counts.
            return Ok(match (any, over) {
                (false, _) => Line::Eof,
                (true, true) => Line::Oversized,
                (true, false) => Line::Text(line),
            });
        }
        any = true;
        let (take, done) = match chunk.iter().position(|byte| *byte == b'\n') {
            Some(at) => (at, true),
            None => (chunk.len(), false),
        };
        if !over {
            if line.len() + take > max {
                over = true;
                line = Vec::new();
            } else {
                line.extend_from_slice(&chunk[..take]);
            }
        }
        reader.consume(take + usize::from(done));
        if done {
            return Ok(if over {
                Line::Oversized
            } else {
                Line::Text(line)
            });
        }
    }
}

/// `text` cut to at most `max` bytes on a character boundary.
pub(crate) fn bounded(text: &str, max: usize) -> String {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

/// The `{"Ok":..}` / `{"Err":..}` envelope: `Ok(())` for an Ok reply.
pub(crate) fn check_reply(line: &[u8]) -> Result<(), NiriError> {
    let value: serde_json::Value = serde_json::from_slice(line)
        .map_err(|error| NiriError::Protocol(bounded(&error.to_string(), MAX_TEXT_BYTES)))?;
    if value.get("Ok").is_some() {
        return Ok(());
    }
    match value.get("Err") {
        Some(message) => Err(NiriError::Refused(bounded(
            message.as_str().unwrap_or("error"),
            MAX_TEXT_BYTES,
        ))),
        None => Err(NiriError::Protocol("neither Ok nor Err".to_owned())),
    }
}
