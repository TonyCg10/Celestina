//! Reading a pasted selection from its pipe: bounded, with a deadline, off the
//! loop. Shared by the shell profile's clipboard (`data_device.rs`) and the
//! lock profile's paste (`lock/paste.rs`), so it is compiled without `gl`.
#![forbid(unsafe_code)]

use std::{
    io::{self, Read},
    os::fd::AsFd,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use rustix::event::{poll, PollFd, PollFlags, Timespec};

/// The only clipboard type read.
pub(crate) const TEXT_MIME: &str = "text/plain;charset=utf-8";
/// The most clipboard bytes read; the rest is left unread. Also the most
/// bytes a copy offers.
#[cfg(feature = "gl")]
pub(crate) const MAX_PASTE_BYTES: usize = 64 * 1024;
/// How long a clipboard owner gets to write its text, and how long a reader
/// of our own text gets to take it.
pub(crate) const PASTE_DEADLINE: Duration = Duration::from_secs(2);
pub(crate) const POLL_SLICE: Duration = Duration::from_millis(50);

/// Why a clipboard transfer (a paste read or a copy write) did not finish.
#[derive(Debug, thiserror::Error)]
pub(crate) enum PasteError {
    #[error("the other end of the clipboard pipe did not finish in time")]
    TimedOut,
    #[error("the transfer was cancelled")]
    Cancelled,
    #[error("cannot read or write the clipboard pipe")]
    Io(#[source] io::Error),
}

/// Reads `pipe` to its end, at most `max` bytes, until `deadline`, looking
/// at `stop` at least every [`POLL_SLICE`]. Returns the bytes and whether
/// more remained unread.
pub(crate) fn read_bounded<R: Read + AsFd>(
    pipe: &mut R,
    max: usize,
    deadline: Instant,
    stop: &AtomicBool,
) -> Result<(Vec<u8>, bool), PasteError> {
    // Reserved whole: a buffer that grows leaves copies of a password behind.
    let mut bytes = Vec::with_capacity(max + 1);
    let mut chunk = [0u8; 8192];
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(PasteError::Cancelled);
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(PasteError::TimedOut);
        }
        let wait = Timespec::try_from(left.min(POLL_SLICE))
            .map_err(|_| PasteError::Io(io::Error::from(io::ErrorKind::InvalidInput)))?;
        let mut fds = [PollFd::new(pipe, PollFlags::IN)];
        match poll(&mut fds, Some(&wait)) {
            Ok(0) => continue,
            Ok(_) => {}
            Err(rustix::io::Errno::INTR) => continue,
            Err(err) => return Err(PasteError::Io(err.into())),
        }
        let room = (max + 1 - bytes.len()).min(chunk.len());
        let n = match pipe.read(&mut chunk[..room]) {
            Ok(n) => n,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(PasteError::Io(err)),
        };
        if n == 0 {
            return Ok((bytes, false));
        }
        bytes.extend_from_slice(&chunk[..n]);
        chunk[..n].fill(0);
        if bytes.len() > max {
            bytes.truncate(max);
            return Ok((bytes, true));
        }
    }
}

/// The pasted text: valid UTF-8 (a character cut by the size bound is
/// dropped), not empty. Anything else is refused.
pub(crate) fn decode_paste(mut bytes: Vec<u8>, truncated: bool) -> Option<String> {
    if let Err(err) = std::str::from_utf8(&bytes) {
        // Only a character the bound cut in half may be dropped.
        if !(truncated && err.error_len().is_none()) {
            bytes.fill(0);
            return None;
        }
        bytes.truncate(err.valid_up_to());
    }
    String::from_utf8(bytes).ok().filter(|s| !s.is_empty())
}

/// The text of a text read that ended with `result`.
pub(crate) fn text_of(result: Result<(Vec<u8>, bool), PasteError>) -> Option<String> {
    match result {
        Ok((bytes, truncated)) => {
            let text = decode_paste(bytes, truncated);
            if text.is_none() {
                tracing::info!("paste: the clipboard text is empty or not UTF-8");
            }
            text
        }
        Err(err) => {
            tracing::info!(%err, "paste: no text read");
            None
        }
    }
}
