//! The outputs niri has enabled, by name: what the per-output wallpaper is
//! chosen for.
//!
//! niri's IPC is one JSON request line and one JSON reply line on
//! `$NIRI_SOCKET`. The shell never asks for the outputs this way (it learns
//! them from the compositor's protocol), and the one reader of the exchange,
//! `selenita-core::niri`, belongs to another application, so this is the
//! narrowest reader Cuprita needs: names only, a bounded reply, a timeout.
//! Moving both to one shared crate is a unit of its own (CUP-4-R5 evidence).

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    path::Path,
    sync::mpsc::channel,
    thread,
    time::Duration,
};

use celestina_settings::shell_file::{plain_name, MAX_OUTPUTS};
use serde_json::Value;

use super::Failure;

/// How long the whole exchange may take (connect, request and reply): niri
/// answers in microseconds, and a compositor that does not answer must not
/// hold the section's reads.
pub const TIMEOUT: Duration = Duration::from_secs(2);

/// The longest reply read, in bytes (a dozen outputs with their modes are a
/// few KiB).
pub const MAX_REPLY_BYTES: u64 = 256 * 1024;

/// The names of the enabled outputs, left to right, from the socket in
/// `$NIRI_SOCKET`, within [`TIMEOUT`].
///
/// # Errors
///
/// [`Failure::OutputsUnavailable`] outside a niri session, when the exchange
/// breaks or takes too long, or when the reply is not niri's answer to
/// `Outputs`.
pub fn read() -> Result<Vec<String>, Failure> {
    let socket = std::env::var_os("NIRI_SOCKET")
        .filter(|path| !path.is_empty())
        .ok_or(Failure::OutputsUnavailable)?;
    read_from(Path::new(&socket), TIMEOUT)
}

/// [`read`] over a given socket and total time. The exchange runs on a thread
/// of its own, because connecting to a socket has no timeout; a niri that
/// never answers leaves that thread behind until its own timeouts end it
/// (reads and writes carry one), and the caller is not held.
///
/// # Errors
///
/// As [`read`].
pub fn read_from(socket: &Path, total: Duration) -> Result<Vec<String>, Failure> {
    let (done, answer) = channel();
    let socket = socket.to_owned();
    let started = thread::Builder::new()
        .name("cuprita-niri-outputs".to_owned())
        .spawn(move || {
            let _ = done.send(exchange(&socket, total));
        });
    if started.is_err() {
        return Err(Failure::OutputsUnavailable);
    }
    match answer.recv_timeout(total) {
        Ok(Ok(line)) => parse(&line).ok_or(Failure::OutputsUnavailable),
        Ok(Err(error)) => {
            eprintln!("cuprita-rust: niri outputs: {error}");
            Err(Failure::OutputsUnavailable)
        }
        Err(_) => {
            eprintln!("cuprita-rust: niri outputs: no answer within {total:?}");
            Err(Failure::OutputsUnavailable)
        }
    }
}

fn exchange(socket: &Path, timeout: Duration) -> io::Result<String> {
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    stream.write_all(b"\"Outputs\"\n")?;
    stream.flush()?;
    let mut line = Vec::new();
    BufReader::new(stream.take(MAX_REPLY_BYTES)).read_until(b'\n', &mut line)?;
    if line.last() != Some(&b'\n') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the reply has no end of line within its bound",
        ));
    }
    String::from_utf8(line).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// The enabled outputs of niri's reply line, left to right: those with a
/// logical rectangle, named by themselves or by their key, with a name the
/// shell's file accepts, at most [`MAX_OUTPUTS`]. `None` when the line is not
/// `{"Ok":{"Outputs":{..}}}`.
pub fn parse(line: &str) -> Option<Vec<String>> {
    let reply: Value = serde_json::from_str(line).ok()?;
    let outputs = reply.get("Ok")?.get("Outputs")?.as_object()?;
    let mut found: Vec<((i64, i64), String)> = outputs
        .iter()
        .filter_map(|(key, output)| {
            let logical = output.get("logical").filter(|logical| !logical.is_null())?;
            let at = (
                logical.get("x").and_then(Value::as_i64)?,
                logical.get("y").and_then(Value::as_i64)?,
            );
            let name = output.get("name").and_then(Value::as_str).unwrap_or(key);
            plain_name(name).then(|| (at, name.to_owned()))
        })
        .collect();
    found.sort();
    let mut names: Vec<String> = Vec::new();
    for (_, name) in found {
        if !names.contains(&name) && names.len() < MAX_OUTPUTS {
            names.push(name);
        }
    }
    Some(names)
}
