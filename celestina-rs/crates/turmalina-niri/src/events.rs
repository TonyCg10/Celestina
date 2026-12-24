//! niri event stream: focused app id and the open windows' app ids.
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::io::{BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;

use serde_json::Value;

use crate::request::TIMEOUT;
use crate::{
    bounded, check_reply, read_line_bounded, Line, NiriError, MAX_LINE_BYTES, MAX_TEXT_BYTES,
};

/// Windows remembered; further ones are ignored.
const MAX_WINDOWS: usize = 4096;

/// What changed, at app-id level.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Event {
    /// The focused window's app id (`None`: no focus, or a window without one).
    Focused { app_id: Option<String> },
    /// The distinct app ids of the open windows, sorted.
    Windows(Vec<String>),
}

/// The event stream; iterates until niri closes it.
#[derive(Debug)]
pub struct Events {
    reader: BufReader<UnixStream>,
    windows: HashMap<u64, Option<String>>,
    focused: Option<u64>,
    last_focus: Option<Option<String>>,
    last_windows: Option<Vec<String>>,
    pending: VecDeque<Event>,
    failed: bool,
}

impl Events {
    /// Connects to `path` and starts the stream.
    ///
    /// # Errors
    ///
    /// [`NiriError`] from the connection or the acknowledgement.
    pub fn open(path: &Path) -> Result<Self, NiriError> {
        Self::from_stream(UnixStream::connect(path)?)
    }

    /// Starts the stream on an existing connection: sends `"EventStream"` and
    /// reads the acknowledgement.
    ///
    /// # Errors
    ///
    /// [`NiriError::Refused`] when niri refuses, [`NiriError::Io`] or
    /// [`NiriError::Protocol`] for a broken or unreadable acknowledgement.
    pub fn from_stream(mut stream: UnixStream) -> Result<Self, NiriError> {
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        stream.write_all(b"\"EventStream\"\n")?;
        let mut reader = BufReader::new(stream);
        match read_line_bounded(&mut reader, MAX_LINE_BYTES)? {
            Line::Eof => return Err(NiriError::Io("niri closed the socket".to_owned())),
            Line::Oversized => return Err(NiriError::Protocol("reply too long".to_owned())),
            Line::Text(line) => check_reply(&line)?,
        }
        reader.get_ref().set_read_timeout(None)?;
        Ok(Self {
            reader,
            windows: HashMap::new(),
            focused: None,
            last_focus: None,
            last_windows: None,
            pending: VecDeque::new(),
            failed: false,
        })
    }

    fn focused_app(&self) -> Option<String> {
        self.focused
            .and_then(|id| self.windows.get(&id))
            .and_then(Clone::clone)
    }

    fn remember(&mut self, id: u64, window: &Value) {
        if !self.windows.contains_key(&id) && self.windows.len() >= MAX_WINDOWS {
            return;
        }
        let app_id = window
            .get("app_id")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(|text| bounded(text, MAX_TEXT_BYTES));
        self.windows.insert(id, app_id);
    }

    /// Applies one event line, queueing what changed.
    fn apply(&mut self, line: &[u8]) {
        let Ok(Value::Object(map)) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        let Some((name, body)) = map.iter().next() else {
            return;
        };
        match name.as_str() {
            "WindowsChanged" => {
                self.windows.clear();
                self.focused = None;
                for window in body
                    .get("windows")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let Some(id) = window.get("id").and_then(Value::as_u64) else {
                        continue;
                    };
                    self.remember(id, window);
                    if window.get("is_focused").and_then(Value::as_bool) == Some(true) {
                        self.focused = Some(id);
                    }
                }
            }
            "WindowOpenedOrChanged" => {
                let Some(window) = body.get("window") else {
                    return;
                };
                let Some(id) = window.get("id").and_then(Value::as_u64) else {
                    return;
                };
                self.remember(id, window);
                if window.get("is_focused").and_then(Value::as_bool) == Some(true) {
                    self.focused = Some(id);
                }
            }
            "WindowClosed" => {
                let Some(id) = body.get("id").and_then(Value::as_u64) else {
                    return;
                };
                self.windows.remove(&id);
                if self.focused == Some(id) {
                    self.focused = None;
                }
            }
            "WindowFocusChanged" => {
                self.focused = body.get("id").and_then(Value::as_u64);
            }
            _ => return,
        }
        self.queue_changes();
    }

    fn queue_changes(&mut self) {
        let distinct: Vec<String> = self
            .windows
            .values()
            .flatten()
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if self.last_windows.as_ref() != Some(&distinct) {
            self.last_windows = Some(distinct.clone());
            self.pending.push_back(Event::Windows(distinct));
        }
        let focus = self.focused_app();
        if self.last_focus.as_ref() != Some(&focus) {
            self.last_focus = Some(focus.clone());
            self.pending.push_back(Event::Focused { app_id: focus });
        }
    }
}

impl Iterator for Events {
    type Item = Result<Event, NiriError>;

    /// Yields the next change; a line over 64 KiB or an unknown event is
    /// skipped. An error ends the stream, as does niri closing it.
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(event) = self.pending.pop_front() {
                return Some(Ok(event));
            }
            if self.failed {
                return None;
            }
            match read_line_bounded(&mut self.reader, MAX_LINE_BYTES) {
                Ok(Line::Eof) => return None,
                Ok(Line::Oversized) => {}
                Ok(Line::Text(line)) => self.apply(&line),
                Err(error) => {
                    self.failed = true;
                    return Some(Err(error.into()));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, Write};

    const ACK: &[u8] = b"{\"Ok\":\"Handled\"}\n";

    fn serve(lines: Vec<Vec<u8>>) -> (UnixStream, std::thread::JoinHandle<String>) {
        let (ours, theirs) = UnixStream::pair().expect("pair");
        let server = std::thread::spawn(move || {
            let mut reader = BufReader::new(theirs);
            let mut request = String::new();
            reader.read_line(&mut request).expect("read");
            let stream = reader.get_mut();
            stream.write_all(ACK).expect("ack");
            for line in lines {
                stream.write_all(&line).expect("line");
            }
            request
        });
        (ours, server)
    }

    #[test]
    fn focus_change_yields_app_id() {
        let (ours, server) = serve(vec![
            b"{\"WindowsChanged\":{\"windows\":[{\"id\":1,\"app_id\":\"firefox\",\"is_focused\":false},{\"id\":2,\"app_id\":\"kitty\",\"is_focused\":false}]}}\n".to_vec(),
            b"{\"WindowFocusChanged\":{\"id\":2}}\n".to_vec(),
        ]);
        let mut events = Events::from_stream(ours).expect("events");
        let seen: Vec<Event> = events.by_ref().map(|event| event.expect("event")).collect();
        assert_eq!(server.join().expect("join"), "\"EventStream\"\n");
        assert_eq!(
            seen,
            vec![
                Event::Windows(vec!["firefox".to_owned(), "kitty".to_owned()]),
                Event::Focused { app_id: None },
                Event::Focused {
                    app_id: Some("kitty".to_owned())
                },
            ]
        );
    }

    #[test]
    fn oversized_line_is_dropped() {
        let mut huge = vec![b'x'; MAX_LINE_BYTES * 2];
        huge.push(b'\n');
        let (ours, server) = serve(vec![
            huge,
            b"{\"WindowFocusChanged\":{\"id\":null}}\n".to_vec(),
        ]);
        let events = Events::from_stream(ours).expect("events");
        let seen: Vec<Event> = events.map(|event| event.expect("event")).collect();
        server.join().expect("join");
        assert_eq!(
            seen,
            vec![Event::Windows(vec![]), Event::Focused { app_id: None }]
        );
    }

    #[test]
    fn text_is_bounded_on_a_char_boundary() {
        let name = "\u{e9}".repeat(100);
        let line = format!(
            "{{\"WindowOpenedOrChanged\":{{\"window\":{{\"id\":1,\"app_id\":\"{name}\",\"is_focused\":true}}}}}}\n"
        );
        let (ours, server) = serve(vec![line.into_bytes()]);
        let seen: Vec<Event> = Events::from_stream(ours)
            .expect("events")
            .map(|event| event.expect("event"))
            .collect();
        server.join().expect("join");
        let Event::Focused { app_id: Some(app) } = &seen[1] else {
            panic!("no focus: {seen:?}");
        };
        assert_eq!(app.len(), 128);
    }
}
