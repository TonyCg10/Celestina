//! The mirror as a capability of the link: the desktop asks the paired
//! phone to capture, the phone streams an HEVC elementary stream on a
//! unidirectional QUIC stream of a fixed id, and the desktop decodes it in
//! a window it owns — `ffmpeg` remuxing into `mpv`, the pair the
//! `MAG-P0-B` spike measured, started with the session's display
//! variables the same way the `adb` mirror starts scrcpy.
//!
//! Wanting is a standing intent kept here; the session's tick turns it
//! into `MirrorStart` and `MirrorStop`. A player trait keeps the loopback
//! tests from opening a window: they record the bytes.

use std::collections::VecDeque;
use std::io::Write;
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::Mutex;

use magnetita_link::RecvStream;
use magnetita_proto::capability;
use magnetita_proto::mirror::{Codec, MirrorKeyframe, MirrorStart, MirrorStarted, MirrorStop};
use magnetita_proto::Envelope;

use crate::lock::LockOk;
use crate::runtime::log;

/// The transfer id the phone's video stream carries; audio is the next.
pub(crate) const VIDEO_STREAM: u32 = 0xFFFF_0001;
pub(crate) const AUDIO_STREAM: u32 = 0xFFFF_0002;

/// Where the decoded picture goes.
pub(crate) trait MirrorPlayer: Send + Sync {
    /// Opens the window for a stream of this shape; the returned sink takes
    /// the bytes. `None` when no window can be opened (no display, no tool).
    fn open(&self, started: &MirrorStarted) -> Option<Box<dyn VideoSink>>;
}

pub(crate) trait VideoSink: Send {
    fn write(&mut self, bytes: &[u8]);
    /// A packet its source already framed (adb): one access unit, or the
    /// parameter sets. It never goes through the delimiter splitter.
    fn write_unit(&mut self, _config: bool, _key: bool, bytes: &[u8]) {
        self.write(bytes);
    }
    fn close(&mut self);
}

/// Where the application reads the picture: a FIFO under the runtime dir,
/// raw HEVC or H.264 as the phone encodes it. The Magnetita window opens
/// it in its own libmpv; `Mirror1`'s `LinkVideo` names it while the
/// mirror streams.
/// A new name per stream: a window that watches the name learns a restart
/// (a rotation, a second start) and reopens, instead of reading a FIFO the
/// daemon has already replaced.
static VIDEO_PATH: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);
static VIDEO_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// The FIFO the current stream writes, if any.
pub(crate) fn video_fifo() -> Option<std::path::PathBuf> {
    VIDEO_PATH.lock_ok().clone()
}

/// The next FIFO name, in the daemon's private runtime directory; without
/// one there is no picture rather than a FIFO under `/tmp`. The extension
/// is the codec: the window picks its demuxer by it.
fn next_video_fifo(
    codec: Codec,
) -> Result<std::path::PathBuf, celestina_core::xdg::PrivateDirError> {
    let n = VIDEO_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let ext = match codec {
        Codec::H264 => "h264",
        Codec::Hevc => "hevc",
    };
    Ok(crate::runtime::private_runtime_base()?.join(format!("mirror-{n}.{ext}")))
}

/// How many access units wait for the window: two seconds at 60 frames.
const FEED_QUEUE: usize = 120;
/// How many chunks of the phone's sound wait for `pw-cat`: about half a
/// second of 16-bit stereo at 48 kHz (192 KB/s) in the stream's 16 KiB
/// reads. Sound later than that is dropped rather than played out of step
/// with the picture.
const SOUND_QUEUE: usize = 6;

/// The picture as a FIFO the application's window reads. Access units wait
/// in a bounded queue until a reader opens the FIFO and while it decodes.
/// When the reader falls behind, or none has opened the FIFO, the queue does
/// not grow: units are dropped up to the next key frame, and the phone is
/// asked for one at once, so the picture resumes decodable instead of the
/// daemon holding the whole stream in memory. A reader that closes and
/// reopens gets the stream again from its next key frame.
pub(crate) struct FifoPlayer;

/// A unit as the feed queues it: its bytes and whether it is a key frame.
type Unit = (Vec<u8>, bool);

/// What [`Feed::push`] did with a unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fed {
    Queued,
    /// Dropped while waiting for the next key frame to fit.
    Dropped,
    /// Dropped, and the phone should be asked for a key frame: the queue
    /// just overflowed, or a key frame found it still full.
    WantKey,
    /// The feed thread is gone.
    Closed,
}

/// The feed's bounded queue and its one policy: past the bound, drop to the
/// next key frame that fits.
struct Feed {
    tx: SyncSender<Unit>,
    dropping: bool,
}

impl Feed {
    fn new(capacity: usize) -> (Self, Receiver<Unit>) {
        let (tx, rx) = sync_channel(capacity);
        (
            Self {
                tx,
                dropping: false,
            },
            rx,
        )
    }

    fn push(&mut self, unit: Unit) -> Fed {
        let key = unit.1;
        if self.dropping && !key {
            return Fed::Dropped;
        }
        match self.tx.try_send(unit) {
            Ok(()) => {
                self.dropping = false;
                Fed::Queued
            }
            Err(TrySendError::Full(_)) => {
                let first = !self.dropping;
                self.dropping = true;
                if first || key {
                    Fed::WantKey
                } else {
                    Fed::Dropped
                }
            }
            Err(TrySendError::Disconnected(_)) => Fed::Closed,
        }
    }
}

/// The request that makes the phone's encoder send a key frame now.
fn keyframe_request() -> Envelope {
    Envelope {
        capability: capability::MIRROR,
        kind: MirrorKeyframe::KIND,
        id: 0,
        body: MirrorKeyframe.encode(),
    }
}

struct FifoSink {
    feed: Option<Feed>,
    stopping: std::sync::Arc<std::sync::atomic::AtomicBool>,
    path: std::path::PathBuf,
    /// The stream cut into access units, and what a new reader needs first.
    units: std::sync::Arc<Mutex<super::mirror_stream::AccessUnits>>,
    units_in: u64,
    keys_in: u64,
    arrived: u64,
    last_report: std::time::Instant,
}

impl MirrorPlayer for FifoPlayer {
    fn open(&self, started: &MirrorStarted) -> Option<Box<dyn VideoSink>> {
        let path = match next_video_fifo(started.codec) {
            Ok(path) => path,
            Err(e) => {
                log("mirror", &format!("video fifo: {e}"));
                return None;
            }
        };
        let sink = open_fifo(path.clone(), started.codec)?;
        *VIDEO_PATH.lock_ok() = Some(path);
        Some(Box::new(sink))
    }
}

/// Makes the FIFO at `path` and starts the thread that feeds its readers.
fn open_fifo(path: std::path::PathBuf, codec: Codec) -> Option<FifoSink> {
    let units = std::sync::Arc::new(Mutex::new(super::mirror_stream::AccessUnits::new(codec)));
    let feed_units = std::sync::Arc::clone(&units);
    let _ = std::fs::remove_file(&path);
    if let Err(e) = rustix::fs::mknodat(
        rustix::fs::CWD,
        &path,
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
        0,
    ) {
        log("mirror", &format!("video fifo: {e}"));
        return None;
    }
    let (feed, rx) = Feed::new(FEED_QUEUE);
    let stopping = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop = std::sync::Arc::clone(&stopping);
    let feed_path = path.clone();
    std::thread::Builder::new()
            .name("magnetita-mirror-feed".into())
            .spawn(move || {
                'readers: while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    // Opening for writing blocks until a reader opens the
                    // other end; the close path opens one to unblock this.
                    let Ok(mut fifo) = std::fs::OpenOptions::new().write(true).open(&feed_path)
                    else {
                        break;
                    };
                    if stop.load(std::sync::atomic::Ordering::Relaxed) {
                        break;
                    }
                    // A reader that opens mid-stream: drop what queued while
                    // nobody read, ask the phone for a key frame, and start
                    // the reader at it, so it decodes from its next frame.
                    while rx.try_recv().is_ok() {
                        QUEUED.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
                    }
                    own().queue_input(keyframe_request());
                    let mut started = false;
                    let (mut units, mut bytes, mut keys, mut skipped) = (0u64, 0u64, 0u64, 0u64);
                    let mut blocked = std::time::Duration::ZERO;
                    let mut last_report = std::time::Instant::now();
                    log("mirror", "feed: reader opened the fifo");
                    loop {
                        let Ok((chunk, key)) = rx.recv() else {
                            break 'readers;
                        };
                        QUEUED.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
                        if !started && !key {
                            skipped += 1;
                            continue;
                        }
                        if !started {
                            // The parameter sets go first: the encoder sent them
                            // once, before any key frame this reader will see.
                            let (params, param_types, unit_types) = {
                                let units = feed_units.lock_ok();
                                let params = units.params();
                                let param_types = units.nal_types(&params);
                                (params, param_types, units.nal_types(&chunk))
                            };
                            log(
                                "mirror",
                                &format!(
                                    "feed: first key unit after skipping {skipped}: parameter sets {param_types:?} ({} bytes), unit NAL types {unit_types:?} ({} bytes)",
                                    params.len(),
                                    chunk.len()
                                ),
                            );
                            if !params.is_empty() && fifo.write_all(&params).is_err() {
                                continue 'readers;
                            }
                        }
                        started = true;
                        units += 1;
                        bytes += chunk.len() as u64;
                        keys += u64::from(key);
                        let began = std::time::Instant::now();
                        let outcome = fifo.write_all(&chunk);
                        blocked += began.elapsed();
                        if last_report.elapsed() > std::time::Duration::from_secs(5) {
                            log(
                                "mirror",
                                &format!(
                                    "feed: {units} units, {bytes} bytes, {keys} keys, queued {}, {:.0} ms blocked in writes",
                                    QUEUED.load(std::sync::atomic::Ordering::Relaxed),
                                    blocked.as_secs_f64() * 1000.0
                                ),
                            );
                            (units, bytes, keys, blocked) = (0, 0, 0, std::time::Duration::ZERO);
                            last_report = std::time::Instant::now();
                        }
                        if outcome.is_err() {
                            // The reader went away: wait for the next one.
                            continue 'readers;
                        }
                    }
                }
            })
            .ok()?;
    Some(FifoSink {
        feed: Some(feed),
        stopping,
        path,
        units,
        units_in: 0,
        keys_in: 0,
        arrived: 0,
        last_report: std::time::Instant::now(),
    })
}

/// Units queued for the feed and not yet written, for the log.
static QUEUED: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

impl VideoSink for FifoSink {
    fn write(&mut self, bytes: &[u8]) {
        let complete = self.units.lock_ok().push(bytes);
        self.feed_units(complete, bytes.len());
    }

    fn write_unit(&mut self, config: bool, key: bool, bytes: &[u8]) {
        if config {
            self.units.lock_ok().set_params(bytes);
            return;
        }
        // Every key unit carries its parameter sets: the one that follows a
        // change of them may be the one the queue drops.
        let unit = if key {
            let mut unit = self.units.lock_ok().params();
            unit.extend_from_slice(bytes);
            unit
        } else {
            bytes.to_vec()
        };
        self.feed_units(vec![(unit, key)], bytes.len());
    }

    fn close(&mut self) {
        self.shut();
    }
}

impl FifoSink {
    /// Queues whole access units for the reader; `arrived` is for the log.
    fn feed_units(&mut self, complete: Vec<Unit>, arrived: usize) {
        self.arrived += arrived as u64;
        for unit in &complete {
            self.units_in += 1;
            self.keys_in += u64::from(unit.1);
        }
        if self.last_report.elapsed() > std::time::Duration::from_secs(5) {
            log(
                "mirror",
                &format!(
                    "link: {} units in, {} keys, {} bytes",
                    self.units_in, self.keys_in, self.arrived
                ),
            );
            (self.units_in, self.keys_in, self.arrived) = (0, 0, 0);
            self.last_report = std::time::Instant::now();
        }
        if let Some(feed) = &mut self.feed {
            for unit in complete {
                match feed.push(unit) {
                    Fed::Queued => {
                        QUEUED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                    Fed::WantKey => {
                        log(
                            "mirror",
                            "feed: the window fell behind; dropping to a key frame",
                        );
                        own().queue_input(keyframe_request());
                    }
                    Fed::Dropped | Fed::Closed => {}
                }
            }
        }
    }

    fn shut(&mut self) {
        self.stopping
            .store(true, std::sync::atomic::Ordering::Relaxed);
        self.feed.take();
        // A feed thread blocked in its open needs a reader to appear once.
        let _ = rustix::fs::open(
            &self.path,
            rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::NONBLOCK,
            rustix::fs::Mode::empty(),
        );
        let _ = std::fs::remove_file(&self.path);
        let mut current = VIDEO_PATH.lock_ok();
        if current.as_deref() == Some(self.path.as_path()) {
            *current = None;
        }
    }
}

impl Drop for FifoSink {
    fn drop(&mut self) {
        self.shut();
    }
}

/// `pw-cat` playing raw PCM from its stdin: the phone's sound on this
/// desktop, with no codec and no buffer beyond PipeWire's own.
struct Speaker {
    child: std::process::Child,
    tx: Option<SyncSender<Vec<u8>>>,
}

impl Speaker {
    fn open() -> Option<Self> {
        let mut child = std::process::Command::new("pw-cat")
            .args([
                "--playback",
                "--raw",
                "--format",
                "s16",
                "--rate",
                "48000",
                "--channels",
                "2",
                "--latency",
                "20ms",
                "-",
            ])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| log("mirror", &format!("sound: pw-cat: {e}")))
            .ok()?;
        let mut stdin = child.stdin.take()?;
        let (tx, rx) = sync_channel::<Vec<u8>>(SOUND_QUEUE);
        std::thread::Builder::new()
            .name("magnetita-mirror-sound".into())
            .spawn(move || {
                while let Ok(chunk) = rx.recv() {
                    if stdin.write_all(&chunk).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        log("mirror", "sound: playing the phone through pw-cat");
        Some(Self {
            child,
            tx: Some(tx),
        })
    }

    fn write(&mut self, bytes: &[u8]) {
        // Sound that cannot be played now is worth nothing later.
        if let Some(tx) = &self.tx {
            let _ = tx.try_send(bytes.to_vec());
        }
    }

    fn close(&mut self) {
        self.tx.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.close();
    }
}

/// What the desktop wants and what it has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LinkState {
    Idle,
    Starting,
    Streaming { width: u16, height: u16 },
    Failed(String),
}

pub(crate) fn state_word(state: &LinkState) -> &'static str {
    match state {
        LinkState::Idle => "idle",
        LinkState::Starting => "starting",
        LinkState::Streaming { .. } => "streaming",
        LinkState::Failed(_) => "failed",
    }
}

/// The daemon's one own mirror: the standing intent, the options, the state
/// and the open window.
#[derive(Default)]
pub(crate) struct OwnMirror {
    wanted: Mutex<Option<MirrorStart>>,
    /// The session the mirror runs on: the one named by the request, else
    /// the first session to tick after it. Other sessions leave it alone.
    owner: Mutex<Option<String>>,
    /// The phone's address as the owning session sees it, for adb.
    host: Mutex<Option<std::net::IpAddr>>,
    /// The owning session's outbox: input goes straight to the link, not
    /// through the tick.
    outbox: Mutex<Option<super::writer::Outbox>>,
    state: Mutex<Option<LinkState>>,
    sink: Mutex<Option<Box<dyn VideoSink>>>,
    /// The phone's sound, played here while the phone streams it: a
    /// `pw-cat` child fed raw PCM (16-bit, 48 kHz, stereo) on its stdin.
    speaker: Mutex<Option<Speaker>>,
    /// Input for the phone, queued by `Mirror1` and drained by the session.
    input: Mutex<VecDeque<Envelope>>,
    /// Set while the adb source mirrors: input goes to scrcpy's control
    /// socket, and the own link's sessions leave the window alone.
    adb: Mutex<Option<crate::mirror::adb::AdbInput>>,
    /// The phone said it cannot play touches (its accessibility service is
    /// off) since this stream began.
    input_off: std::sync::atomic::AtomicBool,
}

static OWN: std::sync::LazyLock<OwnMirror> = std::sync::LazyLock::new(OwnMirror::default);

pub(crate) fn own() -> &'static OwnMirror {
    &OWN
}

impl OwnMirror {
    pub(crate) fn request_start(&self, options: MirrorStart) {
        *self.wanted.lock_ok() = Some(options);
    }

    /// Wants the mirror from one phone in particular.
    #[cfg(test)]
    pub(crate) fn request_start_from(&self, device_id: &str, options: MirrorStart) {
        *self.owner.lock_ok() = Some(device_id.to_owned());
        self.request_start(options);
    }

    pub(crate) fn request_stop(&self) {
        *self.wanted.lock_ok() = None;
    }

    /// The phone's address, from the session that holds the link.
    pub(crate) fn set_host(&self, host: std::net::IpAddr) {
        *self.host.lock_ok() = Some(host);
    }

    /// The phone's address as the link last saw it.
    pub(crate) fn host(&self) -> Option<std::net::IpAddr> {
        *self.host.lock_ok()
    }

    /// Why the mirror failed, empty unless it did.
    pub(crate) fn reason(&self) -> String {
        match self.state() {
            LinkState::Failed(reason) => reason,
            _ => String::new(),
        }
    }

    /// The phone cannot play touches; cleared when a stream starts.
    pub(crate) fn input_unavailable(&self) {
        if !self
            .input_off
            .swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            log(
                "mirror",
                "the phone's accessibility service is off: touches are dropped",
            );
        }
    }

    pub(crate) fn input_off(&self) -> bool {
        self.input_off.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Whether the adb source holds the mirror.
    pub(crate) fn adb_active(&self) -> bool {
        self.adb.lock_ok().is_some()
    }

    /// The adb source is starting: a mirror the phone streams over the
    /// link stops, and input goes to the adb source from now on.
    pub(crate) fn adb_begin(&self, input: crate::mirror::adb::AdbInput) {
        *self.wanted.lock_ok() = None;
        self.input_off
            .store(false, std::sync::atomic::Ordering::Relaxed);
        self.close_window();
        if matches!(
            self.state(),
            LinkState::Starting | LinkState::Streaming { .. }
        ) && !self.adb_active()
        {
            crate::mirror::request_screen_off(false, None);
            if let Some(outbox) = self.outbox.lock_ok().as_ref() {
                let _ = outbox.send(Envelope {
                    capability: capability::MIRROR,
                    kind: MirrorStop::KIND,
                    id: 0,
                    body: MirrorStop.encode(),
                });
            }
        }
        if let Some(old) = self.adb.lock_ok().replace(input) {
            old.cancel();
        }
        *self.state.lock_ok() = Some(LinkState::Starting);
    }

    /// A stop while the adb source may still be starting: the worker's
    /// dial gives up, and the window goes idle now.
    pub(crate) fn adb_cancel(&self) {
        let held = self.adb.lock_ok().clone();
        if let Some(input) = held {
            input.cancel();
            self.adb_end(&input, None);
        }
    }

    /// Whether `input` is the adb mirror that holds the window now.
    pub(crate) fn adb_is(&self, input: &crate::mirror::adb::AdbInput) -> bool {
        self.adb
            .lock_ok()
            .as_ref()
            .is_some_and(|held| held.same(input))
    }

    /// The adb source could not start, or ended: `reason` is `None` for a
    /// stop. A source that was already replaced changes nothing.
    pub(crate) fn adb_end(&self, input: &crate::mirror::adb::AdbInput, reason: Option<&str>) {
        {
            let mut held = self.adb.lock_ok();
            if !held.as_ref().is_some_and(|held| held.same(input)) {
                return;
            }
            *held = None;
        }
        self.close_window();
        *self.state.lock_ok() = Some(match reason {
            Some(reason) => LinkState::Failed(reason.to_owned()),
            None => LinkState::Idle,
        });
    }

    /// Whether this session is the one the mirror runs on.
    pub(crate) fn owned_by(&self, device_id: &str) -> bool {
        self.owner.lock_ok().as_deref() == Some(device_id)
    }

    pub(crate) fn state(&self) -> LinkState {
        self.state.lock_ok().clone().unwrap_or(LinkState::Idle)
    }

    /// Input for the phone: down the owning session's link at once, or
    /// queued for the tick to hand over while no session owns the mirror.
    pub(crate) fn queue_input(&self, env: Envelope) {
        if let Some(adb) = self.adb.lock_ok().as_ref() {
            adb.queue(&env);
            return;
        }
        if let Some(outbox) = self.outbox.lock_ok().as_ref() {
            // A full queue means the phone stopped reading; input that late
            // is worth nothing, and the session ends at its send deadline.
            let _ = outbox.send(env);
            return;
        }
        let mut input = self.input.lock_ok();
        if input.len() < 1024 {
            input.push_back(env);
        }
    }

    /// The session's tick: what to send, if anything, given the intent.
    /// The owning session leaves its outbox so input skips the tick.
    pub(crate) fn tick(&self, device_id: &str, outbox: &super::writer::Outbox) -> Vec<Envelope> {
        let mut out = Vec::new();
        if self.adb_active() {
            return out;
        }
        let wanted = *self.wanted.lock_ok();
        {
            let mut owner = self.owner.lock_ok();
            match owner.as_deref() {
                None if wanted.is_some() => *owner = Some(device_id.to_owned()),
                Some(id) if id == device_id => {}
                _ => return out,
            }
        }
        {
            let mut slot = self.outbox.lock_ok();
            if slot.is_none() {
                *slot = Some(outbox.clone());
            }
        }
        let state = self.state();
        match (wanted, &state) {
            (Some(options), LinkState::Idle) | (Some(options), LinkState::Failed(_)) => {
                // adb_begin clears `wanted` before it takes the slot, so a
                // source that began after the check above is seen here.
                if self.adb_active() {
                    return out;
                }
                *self.state.lock_ok() = Some(LinkState::Starting);
                out.push(Envelope {
                    capability: capability::MIRROR,
                    kind: MirrorStart::KIND,
                    id: 0,
                    body: options.encode(),
                });
            }
            (None, LinkState::Starting) | (None, LinkState::Streaming { .. }) => {
                self.close_window();
                crate::mirror::request_screen_off(false, None);
                *self.state.lock_ok() = Some(LinkState::Idle);
                out.push(Envelope {
                    capability: capability::MIRROR,
                    kind: MirrorStop::KIND,
                    id: 0,
                    body: MirrorStop.encode(),
                });
            }
            _ => {}
        }
        out.extend(self.input.lock_ok().drain(..));
        out
    }

    /// The phone answered: open the window.
    pub(crate) fn started(&self, player: &dyn MirrorPlayer, started: &MirrorStarted) {
        if self.adb_active() {
            // A start the phone answered after the adb source took over.
            if let Some(outbox) = self.outbox.lock_ok().as_ref() {
                let _ = outbox.send(Envelope {
                    capability: capability::MIRROR,
                    kind: MirrorStop::KIND,
                    id: 0,
                    body: MirrorStop.encode(),
                });
            }
            return;
        }
        self.close_window();
        self.input_off
            .store(false, std::sync::atomic::Ordering::Relaxed);
        // The screen off is the adb worker's: the one path that can power
        // the panel down while the phone stays unlocked.
        let dark = self.wanted.lock_ok().is_some_and(|w| w.screen_off);
        crate::mirror::request_screen_off(dark, *self.host.lock_ok());
        match player.open(started) {
            Some(sink) => {
                *self.sink.lock_ok() = Some(sink);
                *self.state.lock_ok() = Some(LinkState::Streaming {
                    width: started.width,
                    height: started.height,
                });
            }
            None => {
                *self.state.lock_ok() = Some(LinkState::Failed("no window".into()));
                *self.wanted.lock_ok() = None;
            }
        }
    }

    /// The phone stopped, or the session ended.
    pub(crate) fn stopped(&self) {
        *self.outbox.lock_ok() = None;
        *self.owner.lock_ok() = None;
        if self.adb_active() {
            // The picture is the adb source's, not this phone session's.
            return;
        }
        self.close_window();
        crate::mirror::request_screen_off(false, None);
        *self.state.lock_ok() = Some(LinkState::Idle);
        *self.wanted.lock_ok() = None;
    }

    fn close_window(&self) {
        if let Some(mut sink) = self.sink.lock_ok().take() {
            sink.close();
        }
        if let Some(mut speaker) = self.speaker.lock_ok().take() {
            speaker.close();
        }
    }

    /// The audio stream arrived: play it until it ends.
    pub(crate) fn audio_stream(&'static self, mut stream: RecvStream) {
        tokio::spawn(async move {
            {
                let mut slot = self.speaker.lock_ok();
                if slot.is_none() {
                    *slot = Speaker::open();
                }
                if slot.is_none() {
                    return;
                }
            }
            loop {
                let chunk = match stream.read_chunk(16 * 1024, true).await {
                    Ok(Some(chunk)) => chunk,
                    Ok(None) | Err(_) => break,
                };
                if self.adb_active() {
                    break;
                }
                let mut speaker = self.speaker.lock_ok();
                match speaker.as_mut() {
                    Some(speaker) => speaker.write(&chunk.bytes),
                    None => break,
                }
            }
        });
    }

    /// The video stream arrived: pump it into the window until it ends.
    pub(crate) fn video_stream(&'static self, mut stream: RecvStream) {
        tokio::spawn(async move {
            loop {
                let chunk = match stream.read_chunk(64 * 1024, true).await {
                    Ok(Some(chunk)) => chunk,
                    Ok(None) | Err(_) => break,
                };
                // The sink is the adb source's now, not this stream's.
                if self.adb_active() {
                    break;
                }
                let mut sink = self.sink.lock_ok();
                match sink.as_mut() {
                    Some(sink) => sink.write(&chunk.bytes),
                    None => break,
                }
            }
        });
    }
}

/// The adb source's picture into the same FIFO the link's mirror feeds.
pub(crate) struct OwnPicture(pub(crate) crate::mirror::adb::AdbInput);

impl crate::mirror::adb::Picture for OwnPicture {
    fn session(&self, width: u32, height: u32) {
        let own = own();
        if !own.adb_is(&self.0) {
            return;
        }
        let clamp = |v: u32| u16::try_from(v).unwrap_or(u16::MAX);
        // A key-frame request re-sends the session: same size, same FIFO.
        if own.state()
            == (LinkState::Streaming {
                width: clamp(width),
                height: clamp(height),
            })
            && own.sink.lock_ok().is_some()
        {
            return;
        }
        own.close_window();
        let started = MirrorStarted {
            width: clamp(width),
            height: clamp(height),
            codec: Codec::H264,
            audio: false,
        };
        let state = match FifoPlayer.open(&started) {
            Some(sink) => {
                *own.sink.lock_ok() = Some(sink);
                LinkState::Streaming {
                    width: started.width,
                    height: started.height,
                }
            }
            None => LinkState::Failed("no window".into()),
        };
        *own.state.lock_ok() = Some(state);
    }

    fn packet(&self, config: bool, key: bool, bytes: &[u8]) {
        let own = own();
        if !own.adb_is(&self.0) {
            return;
        }
        if let Some(sink) = own.sink.lock_ok().as_mut() {
            sink.write_unit(config, key, bytes);
        }
    }

    fn ended(&self, reason: Option<&str>) {
        own().adb_end(&self.0, reason);
    }
}

/// The scrcpy vocabulary of `Mirror1`'s options as the wire's start.
pub(crate) fn start_from_options(
    options: &std::collections::HashMap<String, String>,
) -> MirrorStart {
    let get = |key: &str| options.get(key).map(String::as_str).unwrap_or("");
    MirrorStart {
        max_size: match get("resolution") {
            "modest" => 1080,
            "sharp" => 1920,
            "native" => 0,
            _ => 1440,
        },
        fps: match get("rate") {
            "calm" => 30,
            "fluid" => 120,
            _ => 60,
        },
        bitrate_kbps: match get("quality") {
            "thrifty" => 4000,
            "generous" => 16000,
            _ => 6000,
        },
        codec: Codec::Hevc,
        audio: get("audio") == "desktop",
        screen_off: get("screenOff") == "true",
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use std::sync::Arc;

    #[derive(Default)]
    pub(crate) struct Recorder {
        pub(crate) bytes: Arc<Mutex<Vec<u8>>>,
        pub(crate) opened: Arc<Mutex<Vec<(u16, u16)>>>,
    }

    struct RecordingSink(Arc<Mutex<Vec<u8>>>);

    impl VideoSink for RecordingSink {
        fn write(&mut self, bytes: &[u8]) {
            self.0.lock_ok().extend_from_slice(bytes);
        }
        fn close(&mut self) {}
    }

    impl MirrorPlayer for Recorder {
        fn open(&self, started: &MirrorStarted) -> Option<Box<dyn VideoSink>> {
            self.opened.lock_ok().push((started.width, started.height));
            Some(Box::new(RecordingSink(Arc::clone(&self.bytes))))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MAG-7: the feed never holds more than its bound. Past it, units are
    /// dropped up to the next key frame, which is asked for at once, and the
    /// stream resumes at that key frame.
    #[test]
    fn a_full_feed_drops_to_the_next_key_frame() {
        let unit = |n: u8, key: bool| (vec![n], key);
        let (mut feed, rx) = Feed::new(3);
        assert_eq!(feed.push(unit(0, true)), Fed::Queued);
        assert_eq!(feed.push(unit(1, false)), Fed::Queued);
        assert_eq!(feed.push(unit(2, false)), Fed::Queued);
        // Nobody reads: the queue is full.
        assert_eq!(feed.push(unit(3, false)), Fed::WantKey);
        assert_eq!(feed.push(unit(4, false)), Fed::Dropped);
        // A key frame that finds it still full asks again.
        assert_eq!(feed.push(unit(5, true)), Fed::WantKey);
        assert_eq!(rx.try_recv().unwrap(), unit(0, true));
        // Room again, but only a key frame restarts the stream.
        assert_eq!(feed.push(unit(6, false)), Fed::Dropped);
        assert_eq!(feed.push(unit(7, true)), Fed::Queued);
        assert_eq!(feed.push(unit(8, false)), Fed::WantKey);
        let rest: Vec<_> = rx.try_iter().collect();
        assert_eq!(rest, [unit(1, false), unit(2, false), unit(7, true)]);
        drop(rx);
        assert_eq!(feed.push(unit(9, true)), Fed::Closed);
    }

    /// adb's packets carry no access unit delimiter: each one must reach the
    /// reader whole, with the config's parameter sets ahead of the key frame.
    #[test]
    fn framed_packets_without_delimiters_reach_the_reader() {
        use std::io::Read;
        let path =
            std::env::temp_dir().join(format!("magnetitad-test-{}.h264", std::process::id()));
        let mut sink = open_fifo(path.clone(), Codec::H264).expect("fifo");
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let reader = {
            let (seen, path) = (std::sync::Arc::clone(&seen), path.clone());
            std::thread::spawn(move || {
                let mut fifo = std::fs::File::open(path).expect("open");
                let mut buffer = [0u8; 256];
                while let Ok(read @ 1..) = fifo.read(&mut buffer) {
                    seen.lock_ok().extend_from_slice(&buffer[..read]);
                }
            })
        };
        let config = [0, 0, 0, 1, 0x67, 1, 0, 0, 0, 1, 0x68, 2];
        let key = [0, 0, 0, 1, 0x65, 3];
        let delta = [0, 0, 0, 1, 0x41, 4];
        sink.write_unit(true, false, &config);
        // Units queued before the reader is taken up are dropped, so the key
        // frame is offered until one arrives.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while seen.lock_ok().is_empty() {
            assert!(std::time::Instant::now() < deadline, "nothing arrived");
            sink.write_unit(false, true, &key);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        sink.write_unit(false, false, &delta);
        while !seen.lock_ok().ends_with(&delta) {
            assert!(std::time::Instant::now() < deadline, "no delta");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        sink.close();
        drop(sink);
        reader.join().expect("reader");
        let seen = seen.lock_ok().clone();
        assert!(seen.starts_with(&config), "parameter sets first");
        let tail = [&config[..], &key, &delta].concat();
        assert!(seen.ends_with(&tail));
    }

    #[test]
    fn the_options_map_onto_the_wire_and_the_intent_drives_start_and_stop() {
        let mut options = std::collections::HashMap::new();
        options.insert("resolution".to_owned(), "sharp".to_owned());
        options.insert("rate".to_owned(), "fluid".to_owned());
        options.insert("quality".to_owned(), "thrifty".to_owned());
        let start = start_from_options(&options);
        assert_eq!(
            (start.max_size, start.fps, start.bitrate_kbps),
            (1920, 120, 4000)
        );

        let mirror = OwnMirror::default();
        assert!(mirror
            .tick("phone", &super::super::writer::Outbox::detached(8).0)
            .is_empty());
        mirror.request_start(start);
        let sent = mirror.tick("phone", &super::super::writer::Outbox::detached(8).0);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].kind, MirrorStart::KIND);
        assert_eq!(mirror.state(), LinkState::Starting);
        assert!(
            mirror
                .tick("phone", &super::super::writer::Outbox::detached(8).0)
                .is_empty(),
            "starting is asked once"
        );
        let recorder = testing::Recorder::default();
        mirror.started(
            &recorder,
            &MirrorStarted {
                width: 1080,
                height: 2340,
                codec: Codec::Hevc,
                audio: false,
            },
        );
        assert_eq!(
            mirror.state(),
            LinkState::Streaming {
                width: 1080,
                height: 2340
            }
        );
        mirror.request_stop();
        let sent = mirror.tick("phone", &super::super::writer::Outbox::detached(8).0);
        assert_eq!(sent[0].kind, MirrorStop::KIND);
        assert_eq!(mirror.state(), LinkState::Idle);
    }

    #[test]
    fn the_adb_source_takes_input_and_survives_a_phone_session_ending() {
        let mirror = OwnMirror::default();
        let first = crate::mirror::adb::AdbInput::new();
        mirror.adb_begin(first.clone());
        assert_eq!(mirror.state(), LinkState::Starting);
        mirror.queue_input(keyframe_request());
        assert_eq!(first.pending(), 1, "a key frame request becomes a reset");
        assert!(mirror.input.lock_ok().is_empty(), "nothing for the phone");
        mirror.queue_input(keyframe_request());
        assert_eq!(first.pending(), 1, "requests close together are one reset");

        // A phone start answered late does not take the adb picture.
        let recorder = testing::Recorder::default();
        mirror.started(
            &recorder,
            &MirrorStarted {
                width: 1080,
                height: 2340,
                codec: Codec::Hevc,
                audio: false,
            },
        );
        assert!(recorder.opened.lock_ok().is_empty());
        assert_eq!(mirror.state(), LinkState::Starting);

        // A phone session ending leaves the adb picture alone.
        mirror.stopped();
        assert!(mirror.adb_is(&first));
        assert_eq!(mirror.state(), LinkState::Starting);

        // A second start replaces the first; the first's late end is ignored.
        let second = crate::mirror::adb::AdbInput::new();
        mirror.adb_begin(second.clone());
        mirror.adb_end(&first, None);
        assert!(mirror.adb_is(&second));
        mirror.adb_end(&second, Some(crate::mirror::adb::reason::STREAM_ENDED));
        assert!(!mirror.adb_active());
        assert_eq!(mirror.reason(), crate::mirror::adb::reason::STREAM_ENDED);

        // A stop while still dialling cancels the dial and goes idle.
        let third = crate::mirror::adb::AdbInput::new();
        mirror.adb_begin(third.clone());
        mirror.adb_cancel();
        assert!(third.cancelled().load(std::sync::atomic::Ordering::Acquire));
        assert!(!mirror.adb_active());
        assert_eq!(mirror.state(), LinkState::Idle);
    }
}
