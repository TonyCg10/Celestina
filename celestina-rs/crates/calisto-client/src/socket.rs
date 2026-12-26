//! Where Calisto's session socket is, the trust check before connecting, and one request/message
//! connection with bounded reads.

use std::ffi::OsString;
use std::io::{self, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use celestina_core::user_socket::{
    self, check_socket, read_line_bounded, strip, GuardError, LineRead,
};

use crate::proto::{
    decode_message, encode_request, Message, Request, MAX_MESSAGE_BYTES, MAX_REQUEST_BYTES,
};

pub const SOCKET_ENV: &str = "CALISTO_SOCKET";
pub const RUNTIME_ENV: &str = "XDG_RUNTIME_DIR";
pub const SOCKET_NAME: &str = "calisto.sock";

/// Where the socket is looked for. [`CalistoConfig::from_env`] in production; tests name a socket
/// in a directory of their own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CalistoConfig {
    pub calisto_socket: Option<OsString>,
    pub runtime_dir: Option<OsString>,
    /// The uid the socket must belong to; `None` means this process's effective uid.
    pub expect_uid: Option<u32>,
}

impl CalistoConfig {
    #[must_use]
    pub fn from_env() -> Self {
        Self {
            calisto_socket: std::env::var_os(SOCKET_ENV),
            runtime_dir: std::env::var_os(RUNTIME_ENV),
            expect_uid: None,
        }
    }

    /// The socket at exactly `path`.
    #[must_use]
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self {
            calisto_socket: Some(path.into().into_os_string()),
            runtime_dir: None,
            expect_uid: None,
        }
    }

    #[must_use]
    pub fn resolve(&self) -> Option<PathBuf> {
        user_socket::resolve(&self.calisto_socket, &self.runtime_dir, SOCKET_NAME).path
    }
}

/// Why a connection was not made. `Absent` and `Stopped` become the matching [`crate::Link`].
#[derive(Debug, thiserror::Error)]
pub enum ConnectError {
    #[error("no socket path: neither {SOCKET_ENV} nor an absolute {RUNTIME_ENV} is set")]
    Unresolved,
    #[error("{0}")]
    Untrusted(#[from] GuardError),
    #[error("cannot read this process's uid: {0}")]
    Uid(io::Error),
    #[error("the socket exists but nothing answers: {0}")]
    Refused(io::Error),
}

/// A read failure on an open connection.
#[derive(Debug, thiserror::Error)]
pub enum WireError {
    #[error("io: {0}")]
    Io(#[from] io::Error),
    #[error("a message passed {MAX_MESSAGE_BYTES} bytes without a newline")]
    TooLong,
    #[error("request over {MAX_REQUEST_BYTES} bytes")]
    RequestTooLarge,
    #[error("malformed line: {0}")]
    Malformed(serde_json::Error),
}

/// What one read produced.
#[derive(Debug)]
pub enum Read {
    Message(u32, Message),
    /// The read timed out; the partial line is kept.
    Pending,
    Closed,
}

/// One connection: a request goes out as one line, messages come back as lines.
pub struct Wire {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
    line: Vec<u8>,
}

impl Wire {
    /// Checks the socket (owner, mode, no link) and connects.
    ///
    /// # Errors
    /// [`ConnectError`] naming why the socket is not used.
    pub fn open(config: &CalistoConfig, read_timeout: Duration) -> Result<Wire, ConnectError> {
        let path = config.resolve().ok_or(ConnectError::Unresolved)?;
        let uid = match config.expect_uid {
            Some(uid) => uid,
            None => celestina_core::xdg::effective_uid().map_err(ConnectError::Uid)?,
        };
        check_socket(&path, uid)?;
        let stream = UnixStream::connect(&path).map_err(ConnectError::Refused)?;
        let configured = stream
            .set_read_timeout(Some(read_timeout))
            .and_then(|()| stream.set_write_timeout(Some(read_timeout)))
            .and_then(|()| stream.try_clone());
        let writer = configured.map_err(ConnectError::Refused)?;
        Ok(Wire {
            reader: BufReader::new(stream),
            writer,
            line: Vec::new(),
        })
    }

    /// How long the next reads and writes may take.
    ///
    /// # Errors
    /// The socket takes no timeout.
    pub fn set_timeout(&self, timeout: Duration) -> io::Result<()> {
        self.writer.set_read_timeout(Some(timeout))?;
        self.writer.set_write_timeout(Some(timeout))
    }

    /// # Errors
    /// The request is over 64 KiB, or the write failed.
    pub fn send(&mut self, version: u32, request: &Request) -> Result<(), WireError> {
        let line = encode_request(version, request).map_err(WireError::Malformed)?;
        if line.len() > MAX_REQUEST_BYTES {
            return Err(WireError::RequestTooLarge);
        }
        self.writer.write_all(&line)?;
        self.writer.flush()?;
        Ok(())
    }

    /// # Errors
    /// A failed read, a line over 1 MiB, or a line that is not a message.
    pub fn read(&mut self) -> Result<Read, WireError> {
        match read_line_bounded(&mut self.reader, &mut self.line, MAX_MESSAGE_BYTES)? {
            LineRead::Pending => Ok(Read::Pending),
            LineRead::Closed => Ok(Read::Closed),
            LineRead::TooLong => Err(WireError::TooLong),
            LineRead::Line => {
                let decoded = decode_message(strip(&self.line));
                self.line.clear();
                decoded
                    .map(|(version, message)| Read::Message(version, message))
                    .map_err(WireError::Malformed)
            }
        }
    }
}
