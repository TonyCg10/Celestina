//! The clipboard through `wl_data_device`: paste and copy of text.
//!
//! Paste: the current selection's `text/plain;charset=utf-8` is read on a
//! worker thread (never on the loop), bounded to [`MAX_PASTE_BYTES`] and a
//! deadline, checked as UTF-8, and delivered as `InputEvent::Paste` to the
//! surface that asked.
//!
//! Copy: text within the same bound is offered as the selection through a
//! `wl_data_source` naming [`OFFER_MIME_TYPES`]. Each `send` the compositor
//! forwards is written by its own worker thread with the paste's deadline,
//! so the loop never writes to a pipe; a reader that never reads is
//! abandoned at the deadline. A new offer replaces the previous source, and
//! `cancelled` drops it.
//!
//! Without `wl_data_device_manager` both are off, and so are drags. Drag and
//! drop offers go to `drop_target.rs`; a drag source is made by `dnd.rs` on
//! the same device, and this module's source handler hands it the events of
//! its source.
#![forbid(unsafe_code)]

use std::{
    fs::File,
    io::{self, Read, Write},
    os::fd::{AsFd, OwnedFd},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use calloop::channel::Sender as ChannelSender;
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use smithay_client_toolkit::{
    data_device_manager::{
        data_device::{DataDevice, DataDeviceHandler},
        data_offer::{DataOfferHandler, DragOffer},
        data_source::{CopyPasteSource, DataSourceData, DataSourceHandler},
        DataDeviceManagerState, WritePipe,
    },
    globals::GlobalData,
};
use wayland_client::{
    globals::GlobalList,
    protocol::{
        wl_data_device::WlDataDevice, wl_data_device_manager::DndAction,
        wl_data_source::WlDataSource, wl_seat::WlSeat, wl_surface::WlSurface,
    },
    Connection, Dispatch, QueueHandle,
};

use crate::{
    input::InputEvent,
    runtime::{Runtime, Shell, SurfaceId},
};

/// The only clipboard type read.
pub(crate) const TEXT_MIME: &str = "text/plain;charset=utf-8";
/// The types a copied text is offered as.
pub(crate) const OFFER_MIME_TYPES: [&str; 2] = [TEXT_MIME, "text/plain"];
/// The most clipboard bytes read; the rest is left unread. Also the most
/// bytes a copy offers.
pub(crate) const MAX_PASTE_BYTES: usize = 64 * 1024;
/// How long a clipboard owner gets to write its text, and how long a reader
/// of our own text gets to take it.
pub(crate) const PASTE_DEADLINE: Duration = Duration::from_secs(2);
/// The most `send`s written at once; a further one has its pipe closed
/// unwritten, so a client asking in a burst holds a bounded number of
/// threads and descriptors.
pub(crate) const MAX_WRITERS: usize = 4;
const POLL_SLICE: Duration = Duration::from_millis(50);

/// What the paste worker hands back to the loop.
#[derive(Debug)]
pub(crate) struct PasteDone {
    surface: SurfaceId,
    text: Option<String>,
}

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
    let mut bytes = Vec::new();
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
        if bytes.len() > max {
            bytes.truncate(max);
            return Ok((bytes, true));
        }
    }
}

/// Whether `text` may be offered as the clipboard's content: within the
/// paste bound, and only when the compositor has `wl_data_device_manager`.
pub(crate) fn may_offer(text: &str, has_manager: bool) -> bool {
    has_manager && text.len() <= MAX_PASTE_BYTES
}

/// Writes all of `bytes` to `pipe` until `deadline`, looking at `stop` at
/// least every [`POLL_SLICE`]. The pipe is made non-blocking first, so a
/// write never waits on a reader that does not read: the writer waits in
/// `poll` and gives up at the deadline.
pub(crate) fn write_bounded<W: Write + AsFd>(
    pipe: &mut W,
    bytes: &[u8],
    deadline: Instant,
    stop: &AtomicBool,
) -> Result<(), PasteError> {
    rustix::io::ioctl_fionbio(&*pipe, true).map_err(|err| PasteError::Io(err.into()))?;
    let mut written = 0;
    while written < bytes.len() {
        if stop.load(Ordering::Relaxed) {
            return Err(PasteError::Cancelled);
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(PasteError::TimedOut);
        }
        let wait = Timespec::try_from(left.min(POLL_SLICE))
            .map_err(|_| PasteError::Io(io::Error::from(io::ErrorKind::InvalidInput)))?;
        let mut fds = [PollFd::new(&*pipe, PollFlags::OUT)];
        match poll(&mut fds, Some(&wait)) {
            Ok(0) => continue,
            Ok(_) => {}
            Err(rustix::io::Errno::INTR) => continue,
            Err(err) => return Err(PasteError::Io(err.into())),
        }
        match pipe.write(&bytes[written..]) {
            Ok(0) => return Err(PasteError::Io(io::ErrorKind::WriteZero.into())),
            Ok(n) => written += n,
            Err(err)
                if matches!(
                    err.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                continue
            }
            Err(err) => return Err(PasteError::Io(err)),
        }
    }
    Ok(())
}

/// The pasted text: valid UTF-8 (a character cut by the size bound is
/// dropped), not empty. Anything else is refused.
pub(crate) fn decode_paste(mut bytes: Vec<u8>, truncated: bool) -> Option<String> {
    if let Err(err) = std::str::from_utf8(&bytes) {
        // Only a character the bound cut in half may be dropped.
        if !(truncated && err.error_len().is_none()) {
            return None;
        }
        bytes.truncate(err.valid_up_to());
    }
    String::from_utf8(bytes).ok().filter(|s| !s.is_empty())
}

/// The one paste read in flight.
struct PasteWorker {
    stop: Arc<AtomicBool>,
    handle: JoinHandle<()>,
}

impl PasteWorker {
    fn join(self) {
        self.stop.store(true, Ordering::Relaxed);
        if self.handle.join().is_err() {
            tracing::error!("the paste worker panicked");
        }
    }
}

/// One `send` of our text, or of a drag's payload, being written.
pub(crate) struct CopyWorker {
    pub(crate) stop: Arc<AtomicBool>,
    pub(crate) handle: JoinHandle<()>,
}

impl CopyWorker {
    pub(crate) fn join(self) {
        self.stop.store(true, Ordering::Relaxed);
        if self.handle.join().is_err() {
            tracing::error!("a copy worker panicked");
        }
    }
}

/// The text we offer as the selection, and the source that offers it
/// (dropping the source destroys it).
struct Offer {
    source: CopyPasteSource,
    text: Arc<str>,
}

/// The seat's clipboard: the manager (if the compositor has one), the data
/// device of the seat, the paste in flight, our own offer and the writers
/// of its `send`s.
pub(crate) struct Clipboard {
    pub(crate) manager: Option<DataDeviceManagerState>,
    pub(crate) device: Option<DataDevice>,
    worker: Option<PasteWorker>,
    done: ChannelSender<PasteDone>,
    offer: Option<Offer>,
    writers: Vec<CopyWorker>,
}

impl Clipboard {
    /// Binds the manager; without it paste is off. Results come back
    /// through `done`.
    pub(crate) fn bind<D>(
        globals: &GlobalList,
        qh: &QueueHandle<D>,
        done: ChannelSender<PasteDone>,
    ) -> Self
    where
        D: Dispatch<
                wayland_client::protocol::wl_data_device_manager::WlDataDeviceManager,
                GlobalData,
            > + 'static,
    {
        let manager = DataDeviceManagerState::bind(globals, qh)
            .inspect_err(
                |err| tracing::info!(%err, "no wl_data_device_manager: paste and copy are off"),
            )
            .ok();
        Self {
            manager,
            device: None,
            worker: None,
            done,
            offer: None,
            writers: Vec::new(),
        }
    }

    /// Whether text can be offered (the compositor has the manager).
    pub(crate) fn can_offer(&self) -> bool {
        self.manager.is_some()
    }

    /// Offers `text` as the selection with `serial`, the last key or button
    /// press while the client holds the keyboard, replacing (and destroying)
    /// our previous source. Without a data device or a serial nothing is
    /// offered and the previous source stays.
    pub(crate) fn offer<D>(&mut self, text: String, serial: Option<u32>, qh: &QueueHandle<D>)
    where
        D: Dispatch<WlDataSource, DataSourceData<()>> + 'static,
    {
        let (Some(manager), Some(device)) = (&self.manager, &self.device) else {
            tracing::info!("copy: no data device, nothing offered");
            return;
        };
        let Some(serial) = serial else {
            tracing::info!("copy: no keyboard focus or press, nothing offered");
            return;
        };
        let source = manager.create_copy_paste_source(qh, OFFER_MIME_TYPES);
        source.set_selection(device, serial);
        tracing::info!(bytes = text.len(), "copy: text offered");
        self.offer = Some(Offer {
            source,
            text: Arc::from(text),
        });
    }

    /// A reader asked for our text as `mime`: a worker writes it to `pipe`
    /// with the paste deadline, then closes it. A stale source or a type we
    /// did not offer gets the pipe closed at once.
    fn send(&mut self, source: &WlDataSource, mime: &str, pipe: WritePipe) {
        self.reap_writers();
        let Some(offer) = self.offer.as_ref().filter(|o| o.source.inner() == source) else {
            tracing::debug!("copy: send for a source we no longer offer");
            return;
        };
        if !OFFER_MIME_TYPES.contains(&mime) {
            tracing::debug!(mime, "copy: send for a type we did not offer");
            return;
        }
        if self.writers.len() >= MAX_WRITERS {
            tracing::info!("copy: too many sends at once, this one is refused");
            return;
        }
        let mut file = File::from(OwnedFd::from(pipe));
        let text = Arc::clone(&offer.text);
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let spawned = thread::Builder::new()
            .name("celestina-copy".into())
            .spawn(move || {
                let deadline = Instant::now() + PASTE_DEADLINE;
                match write_bounded(&mut file, text.as_bytes(), deadline, &flag) {
                    Ok(()) => tracing::info!(bytes = text.len(), "copy: text sent"),
                    Err(err) => tracing::info!(%err, "copy: text not sent"),
                }
            });
        match spawned {
            Ok(handle) => self.writers.push(CopyWorker { stop, handle }),
            Err(err) => tracing::warn!(%err, "copy: cannot start the writer"),
        }
    }

    /// The compositor cancelled `source` (another client took the
    /// selection): ours is dropped, which destroys it.
    fn cancelled(&mut self, source: &WlDataSource) {
        if self
            .offer
            .as_ref()
            .is_some_and(|o| o.source.inner() == source)
        {
            tracing::info!("copy: our selection was replaced");
            self.offer = None;
        }
    }

    /// Joins the writers that have finished.
    fn reap_writers(&mut self) {
        let (done, running) = std::mem::take(&mut self.writers)
            .into_iter()
            .partition(|w| w.handle.is_finished());
        self.writers = running;
        for writer in done {
            writer.join();
        }
    }

    /// The seat gained a keyboard (the selection follows keyboard focus).
    pub(crate) fn seat_added<S: Shell>(&mut self, seat: &WlSeat, qh: &QueueHandle<Runtime<S>>) {
        if let (Some(manager), None) = (&self.manager, &self.device) {
            self.device = Some(manager.get_data_device(qh, seat));
        }
    }

    /// The keyboard went away; the device is released.
    pub(crate) fn seat_removed(&mut self) {
        self.device = None;
    }

    /// Starts reading the selection's text for `surface`. Nothing happens
    /// without a device, a text selection, or while a read is in flight.
    pub(crate) fn request(&mut self, surface: SurfaceId, conn: &Connection) {
        if self.worker.is_some() {
            tracing::debug!(
                surface = surface.0,
                "paste: a read is in flight, request dropped"
            );
            return;
        }
        let Some(offer) = self
            .device
            .as_ref()
            .and_then(|d| d.data().selection_offer())
        else {
            tracing::debug!(surface = surface.0, "paste: the clipboard is empty");
            return;
        };
        if !offer.with_mime_types(|types| types.iter().any(|t| t == TEXT_MIME)) {
            tracing::debug!(surface = surface.0, "paste: no UTF-8 text on the clipboard");
            return;
        }
        let pipe = match offer.receive(TEXT_MIME.to_owned()) {
            Ok(pipe) => pipe,
            Err(err) => {
                tracing::warn!(%err, "paste: cannot receive the selection");
                return;
            }
        };
        // The owner only starts writing once the compositor forwards the
        // receive request.
        if let Err(err) = conn.flush() {
            tracing::warn!(%err, "paste: cannot flush the receive request");
        }
        let mut file = File::from(OwnedFd::from(pipe));
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let done = self.done.clone();
        let spawned = thread::Builder::new()
            .name("celestina-paste".into())
            .spawn(move || {
                let deadline = Instant::now() + PASTE_DEADLINE;
                let text = match read_bounded(&mut file, MAX_PASTE_BYTES, deadline, &flag) {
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
                };
                if done.send(PasteDone { surface, text }).is_err() {
                    tracing::debug!("paste: the loop is gone, text dropped");
                }
            });
        match spawned {
            Ok(handle) => self.worker = Some(PasteWorker { stop, handle }),
            Err(err) => tracing::warn!(%err, "paste: cannot start the reader"),
        }
    }

    /// The worker reported: it is joined (it returns right after sending).
    fn finished(&mut self) {
        if let Some(worker) = self.worker.take() {
            worker.join();
        }
    }

    /// Stops and joins a read in flight and every writer (each bounded by
    /// the poll slice), destroys our source and releases the device at exit.
    pub(crate) fn shutdown(&mut self) {
        if let Some(worker) = self.worker.take() {
            worker.join();
        }
        let writers = std::mem::take(&mut self.writers);
        // Every writer is told first, so they wind down together.
        for writer in &writers {
            writer.stop.store(true, Ordering::Relaxed);
        }
        for writer in writers {
            writer.join();
        }
        self.offer = None;
        self.device = None;
    }
}

impl<S: Shell> Runtime<S> {
    /// A paste read finished: its text goes to the surface that asked (if
    /// it is still there).
    pub(crate) fn paste_done(&mut self, done: PasteDone) {
        self.core.clipboard.finished();
        if let Some(text) = done.text {
            self.core
                .pending_events
                .push((done.surface, InputEvent::Paste(text)));
        }
        self.flush();
    }
}

/// The selection is read on request; drags go to the drop target
/// (`drop_target.rs`).
impl<S: Shell> DataDeviceHandler for Runtime<S> {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlDataDevice,
        x: f64,
        y: f64,
        surface: &WlSurface,
    ) {
        self.drop_enter(surface, x, y);
    }

    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {
        self.drop_leave();
    }

    fn motion(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice, x: f64, y: f64) {
        self.drop_motion(x, y);
    }

    /// The offer is kept by the device's data and read on request.
    fn selection(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}

    fn drop_performed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {
        self.drop_received();
    }
}

/// Our copy source and our drag source: `send` and `cancelled` go to the
/// drag when the source is the drag's, else to the clipboard; the drop and
/// finish events are the drag's alone.
impl<S: Shell> DataSourceHandler for Runtime<S> {
    fn accept_mime(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlDataSource,
        _: Option<String>,
    ) {
    }

    fn send_request(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        source: &WlDataSource,
        mime: String,
        fd: WritePipe,
    ) {
        if self.core.drag.owns(source) {
            self.core.drag.send(source, &mime, fd);
        } else {
            self.core.clipboard.send(source, &mime, fd);
        }
    }

    fn cancelled(&mut self, _: &Connection, _: &QueueHandle<Self>, source: &WlDataSource) {
        if self.core.drag.owns(source) {
            self.drag_ended(source);
        } else {
            self.core.clipboard.cancelled(source);
        }
    }

    fn dnd_dropped(&mut self, _: &Connection, _: &QueueHandle<Self>, source: &WlDataSource) {
        self.core.drag.dropped(source);
    }

    fn dnd_finished(&mut self, _: &Connection, _: &QueueHandle<Self>, source: &WlDataSource) {
        self.drag_ended(source);
    }

    fn action(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, _: DndAction) {}
}

impl<S: Shell> DataOfferHandler for Runtime<S> {
    fn source_actions(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &mut DragOffer,
        _: DndAction,
    ) {
    }

    fn selected_action(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &mut DragOffer,
        _: DndAction,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;
    use crate::input::{OfferedText, SeatRequest, SeatRequests};

    fn later(ms: u64) -> Instant {
        Instant::now() + Duration::from_millis(ms)
    }

    #[test]
    fn a_closed_pipe_reads_to_its_end() {
        let (mut reader, mut writer) = io::pipe().expect("pipe");
        writer.write_all("hola \u{e9}".as_bytes()).expect("write");
        drop(writer);
        let stop = AtomicBool::new(false);
        let (bytes, truncated) =
            read_bounded(&mut reader, MAX_PASTE_BYTES, later(1000), &stop).expect("read");
        assert!(!truncated);
        assert_eq!(
            decode_paste(bytes, truncated).as_deref(),
            Some("hola \u{e9}")
        );
    }

    #[test]
    fn the_read_stops_at_the_bound() {
        let (mut reader, mut writer) = io::pipe().expect("pipe");
        // More than the bound, from a writer that never closes.
        let feeder = thread::spawn(move || {
            let block = [b'a'; 4096];
            for _ in 0..20 {
                if writer.write_all(&block).is_err() {
                    return;
                }
            }
        });
        let stop = AtomicBool::new(false);
        let (bytes, truncated) =
            read_bounded(&mut reader, 10_000, later(1000), &stop).expect("read");
        assert!(truncated);
        assert_eq!(bytes.len(), 10_000);
        drop(reader);
        feeder.join().expect("feeder");
    }

    #[test]
    fn a_silent_owner_times_out_and_a_stop_cancels() {
        let (mut reader, writer) = io::pipe().expect("pipe");
        let stop = AtomicBool::new(false);
        let started = Instant::now();
        assert!(matches!(
            read_bounded(&mut reader, MAX_PASTE_BYTES, later(120), &stop),
            Err(PasteError::TimedOut)
        ));
        assert!(started.elapsed() < Duration::from_millis(1000));
        stop.store(true, Ordering::Relaxed);
        assert!(matches!(
            read_bounded(&mut reader, MAX_PASTE_BYTES, later(5000), &stop),
            Err(PasteError::Cancelled)
        ));
        drop(writer);
    }

    #[test]
    fn text_over_the_bound_is_refused() {
        let full = "a".repeat(MAX_PASTE_BYTES);
        let over = "a".repeat(MAX_PASTE_BYTES + 1);
        assert!(may_offer(&full, true));
        assert!(!may_offer(&over, true));
        // No `wl_data_device_manager`: nothing is offered, whatever the text.
        assert!(!may_offer("short", false));
        // The answer is the call's, and a refused offer records nothing.
        let mut queue = SeatRequests::new(true);
        assert!(!queue.offer_clipboard(SurfaceId(1), over));
        assert!(queue.take().is_empty());
        assert!(queue.offer_clipboard(SurfaceId(1), full.clone()));
        assert_eq!(
            queue.take(),
            vec![(SurfaceId(1), SeatRequest::Clipboard(OfferedText(full)))]
        );
        let mut without = SeatRequests::new(false);
        assert!(!without.offer_clipboard(SurfaceId(1), "short".into()));
        assert!(without.take().is_empty());
    }

    #[test]
    fn the_offer_names_the_two_text_types() {
        assert_eq!(OFFER_MIME_TYPES, ["text/plain;charset=utf-8", "text/plain"]);
        assert_eq!(OFFER_MIME_TYPES[0], TEXT_MIME);
        // The offered text is never shown in a log, only its length.
        assert_eq!(
            format!("{:?}", OfferedText("secret".into())),
            "OfferedText(6 bytes)"
        );
    }

    #[test]
    fn a_reader_that_never_reads_is_abandoned_after_the_deadline() {
        // More than a pipe holds, to a reader that never reads.
        let (reader, mut writer) = io::pipe().expect("pipe");
        let text = vec![b'a'; 4 * MAX_PASTE_BYTES];
        let stop = AtomicBool::new(false);
        let started = Instant::now();
        assert!(matches!(
            write_bounded(&mut writer, &text, later(120), &stop),
            Err(PasteError::TimedOut)
        ));
        assert!(started.elapsed() < Duration::from_millis(1000));
        // A stop ends the wait at once.
        stop.store(true, Ordering::Relaxed);
        assert!(matches!(
            write_bounded(&mut writer, &text, later(5000), &stop),
            Err(PasteError::Cancelled)
        ));
        drop(reader);
    }

    #[test]
    fn a_reader_gets_the_whole_text() {
        let (mut reader, mut writer) = io::pipe().expect("pipe");
        let text = "celestina window example";
        let stop = AtomicBool::new(false);
        write_bounded(&mut writer, text.as_bytes(), later(1000), &stop).expect("write");
        drop(writer);
        let (bytes, truncated) =
            read_bounded(&mut reader, MAX_PASTE_BYTES, later(1000), &stop).expect("read");
        assert!(!truncated);
        assert_eq!(decode_paste(bytes, truncated).as_deref(), Some(text));
    }

    #[test]
    fn invalid_utf8_is_refused_and_a_cut_character_dropped() {
        assert_eq!(decode_paste(b"ab\xffcd".to_vec(), false), None);
        assert_eq!(decode_paste(b"ab\xffcd".to_vec(), true), None);
        // "a" + the first two bytes of a three-byte character.
        let cut = vec![b'a', 0xe4, 0xbd];
        assert_eq!(decode_paste(cut.clone(), true).as_deref(), Some("a"));
        // Without the bound, a dangling half is a malformed text.
        assert_eq!(decode_paste(cut, false), None);
        assert_eq!(decode_paste(Vec::new(), false), None);
    }
}
