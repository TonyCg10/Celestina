//! Pirita's Melibea client: a v3 subscription for the suspended list and
//! one-shot actions with a deadline, on the socket the shell trusts.

use std::io::{self, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use melibea_client::socket::{
    check_socket, read_line_bounded, resolve, strip, GuardError, LineRead, MelibeaConfig,
};
use melibea_client::{
    decode_message, encode, ActionResult, ContractError, Message, Request, PROTOCOL_VERSION_V3,
};

/// The longest Melibea may take to answer one action.
pub const ACTION_TIMEOUT: Duration = Duration::from_secs(2);
/// How long one subscription read waits before handing back control.
pub const POLL: Duration = Duration::from_millis(100);
/// The wait between two connection attempts.
pub const RECONNECT: Duration = Duration::from_secs(1);

#[derive(Debug, thiserror::Error)]
pub enum MelibeaError {
    #[error("no Melibea socket is configured")]
    NoPath,
    #[error(transparent)]
    Guard(#[from] GuardError),
    #[error("Melibea: {0}")]
    Io(#[from] io::Error),
    #[error("Melibea's line is too long")]
    LineTooLong,
    #[error("Melibea closed the connection")]
    Closed,
    #[error("Melibea's answer breaks its protocol: {0}")]
    Contract(#[from] ContractError),
    #[error("the request could not be encoded: {0}")]
    Encode(String),
    #[error("Melibea did not answer in time")]
    TimedOut,
    #[error("Melibea answered with something else")]
    Unexpected,
}

#[derive(Clone, Debug)]
pub struct Client {
    path: PathBuf,
    uid: u32,
}

impl Client {
    /// The socket of this session (`$MELIBEA_SOCKET` or
    /// `$XDG_RUNTIME_DIR/melibea.sock`), checked as the shell checks it.
    pub fn from_env() -> Result<Self, MelibeaError> {
        let path = resolve(&MelibeaConfig::from_env())
            .path
            .ok_or(MelibeaError::NoPath)?;
        let uid = celestina_core::xdg::effective_uid()?;
        Ok(Self { path, uid })
    }

    fn connect(&self) -> Result<UnixStream, MelibeaError> {
        check_socket(&self.path, self.uid)?;
        let stream = UnixStream::connect(&self.path)?;
        stream.set_write_timeout(Some(ACTION_TIMEOUT))?;
        Ok(stream)
    }

    /// Opens a v3 subscription.
    pub fn subscribe(&self) -> Result<Subscription, MelibeaError> {
        let mut stream = self.connect()?;
        stream.set_read_timeout(Some(POLL))?;
        write_line(&mut stream, Request::Subscribe)?;
        Ok(Subscription {
            reader: BufReader::new(stream),
            line: Vec::new(),
        })
    }

    /// Sends one action and waits for its result.
    pub fn send(&self, request: Request) -> Result<ActionResult, MelibeaError> {
        let mut stream = self.connect()?;
        stream.set_read_timeout(Some(POLL))?;
        write_line(&mut stream, request)?;
        let mut reader = BufReader::new(stream);
        let mut line = Vec::new();
        let deadline = Instant::now() + ACTION_TIMEOUT;
        loop {
            match read_line_bounded(&mut reader, &mut line)? {
                LineRead::Line => {
                    return match decode_message(strip(&line))? {
                        Message::ActionResult(result) => Ok(result),
                        _ => Err(MelibeaError::Unexpected),
                    }
                }
                LineRead::Pending if Instant::now() < deadline => {}
                LineRead::Pending => return Err(MelibeaError::TimedOut),
                LineRead::Closed => return Err(MelibeaError::Closed),
                LineRead::TooLong => return Err(MelibeaError::LineTooLong),
            }
        }
    }
}

fn write_line(stream: &mut UnixStream, request: Request) -> Result<(), MelibeaError> {
    let mut text = encode(request, PROTOCOL_VERSION_V3)
        .map_err(|error| MelibeaError::Encode(error.to_string()))?;
    text.push('\n');
    stream.write_all(text.as_bytes())?;
    Ok(())
}

pub struct Subscription {
    reader: BufReader<UnixStream>,
    line: Vec<u8>,
}

impl Subscription {
    /// The next message, or `None` when nothing arrived within [`POLL`].
    pub fn next_message(&mut self) -> Result<Option<Message>, MelibeaError> {
        match read_line_bounded(&mut self.reader, &mut self.line)? {
            LineRead::Line => {
                let message = decode_message(strip(&self.line));
                self.line.clear();
                Ok(Some(message?))
            }
            LineRead::Pending => Ok(None),
            LineRead::Closed => Err(MelibeaError::Closed),
            LineRead::TooLong => Err(MelibeaError::LineTooLong),
        }
    }
}
