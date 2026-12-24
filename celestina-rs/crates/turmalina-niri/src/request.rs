//! niri request exchange: one JSON action line out, one reply line in.
use std::io::{BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use crate::{check_reply, read_line_bounded, Line, NiriError, MAX_LINE_BYTES};

/// How long one exchange may take; a compositor that stalls must not hold the daemon.
pub const TIMEOUT: Duration = Duration::from_secs(2);

/// The niri actions a control can run; mirrors turmalina-core's `NiriAction`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    ToggleOverview,
    FocusWorkspaceUp,
    FocusWorkspaceDown,
    FocusColumnLeft,
    FocusColumnRight,
    MoveColumnLeft,
    MoveColumnRight,
    CloseWindow,
    MaximizeColumn,
    FullscreenWindow,
}

impl Action {
    /// The request line, without its newline. Fact: niri-ipc `Action`
    /// variants are externally tagged; `id` is an optional field.
    #[must_use]
    pub fn json(self) -> &'static str {
        match self {
            Self::ToggleOverview => r#"{"Action":{"ToggleOverview":{}}}"#,
            Self::FocusWorkspaceUp => r#"{"Action":{"FocusWorkspaceUp":{}}}"#,
            Self::FocusWorkspaceDown => r#"{"Action":{"FocusWorkspaceDown":{}}}"#,
            Self::FocusColumnLeft => r#"{"Action":{"FocusColumnLeft":{}}}"#,
            Self::FocusColumnRight => r#"{"Action":{"FocusColumnRight":{}}}"#,
            Self::MoveColumnLeft => r#"{"Action":{"MoveColumnLeft":{}}}"#,
            Self::MoveColumnRight => r#"{"Action":{"MoveColumnRight":{}}}"#,
            Self::CloseWindow => r#"{"Action":{"CloseWindow":{"id":null}}}"#,
            Self::MaximizeColumn => r#"{"Action":{"MaximizeColumn":{}}}"#,
            Self::FullscreenWindow => r#"{"Action":{"FullscreenWindow":{"id":null}}}"#,
        }
    }
}

/// A connection that runs actions.
#[derive(Debug)]
pub struct Client {
    reader: BufReader<UnixStream>,
}

impl Client {
    /// Connects to niri's socket (the path in `$NIRI_SOCKET`).
    ///
    /// # Errors
    ///
    /// [`NiriError::Io`] when the socket cannot be reached.
    pub fn connect(path: &Path) -> Result<Self, NiriError> {
        Self::from_stream(UnixStream::connect(path)?)
    }

    /// A client over an existing stream; tests pass one end of a pair.
    ///
    /// # Errors
    ///
    /// [`NiriError::Io`] when the timeouts cannot be set.
    pub fn from_stream(stream: UnixStream) -> Result<Self, NiriError> {
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        Ok(Self {
            reader: BufReader::new(stream),
        })
    }

    /// Runs `action`: one line out, one reply line in.
    ///
    /// # Errors
    ///
    /// [`NiriError::Io`] on a broken or stalled socket, [`NiriError::Refused`]
    /// for `{"Err":..}`, [`NiriError::Protocol`] for an unreadable or over-long reply.
    pub fn action(&mut self, action: Action) -> Result<(), NiriError> {
        let mut request = action.json().as_bytes().to_vec();
        request.push(b'\n');
        self.reader.get_mut().write_all(&request)?;
        match read_line_bounded(&mut self.reader, MAX_LINE_BYTES)? {
            Line::Eof => Err(NiriError::Io("niri closed the socket".to_owned())),
            Line::Oversized => Err(NiriError::Protocol("reply too long".to_owned())),
            Line::Text(line) => check_reply(&line),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, Write};

    #[test]
    fn action_sends_one_json_line() {
        let (ours, theirs) = UnixStream::pair().expect("pair");
        let server = std::thread::spawn(move || {
            let mut reader = BufReader::new(theirs);
            let mut line = String::new();
            reader.read_line(&mut line).expect("read");
            reader
                .get_mut()
                .write_all(b"{\"Ok\":\"Handled\"}\n")
                .expect("write");
            line
        });
        let mut client = Client::from_stream(ours).expect("client");
        client.action(Action::ToggleOverview).expect("ok");
        assert_eq!(
            server.join().expect("join"),
            "{\"Action\":{\"ToggleOverview\":{}}}\n"
        );
    }

    #[test]
    fn error_reply_is_an_error() {
        let (ours, theirs) = UnixStream::pair().expect("pair");
        let server = std::thread::spawn(move || {
            let mut reader = BufReader::new(theirs);
            let mut line = String::new();
            reader.read_line(&mut line).expect("read");
            reader
                .get_mut()
                .write_all(b"{\"Err\":\"no such window\"}\n")
                .expect("write");
        });
        let mut client = Client::from_stream(ours).expect("client");
        let result = client.action(Action::CloseWindow);
        server.join().expect("join");
        assert_eq!(result, Err(NiriError::Refused("no such window".to_owned())));
    }

    #[test]
    fn every_action_line_is_valid_json() {
        for action in [
            Action::ToggleOverview,
            Action::FocusWorkspaceUp,
            Action::FocusWorkspaceDown,
            Action::FocusColumnLeft,
            Action::FocusColumnRight,
            Action::MoveColumnLeft,
            Action::MoveColumnRight,
            Action::CloseWindow,
            Action::MaximizeColumn,
            Action::FullscreenWindow,
        ] {
            assert!(serde_json::from_str::<serde_json::Value>(action.json()).is_ok());
        }
    }
}
