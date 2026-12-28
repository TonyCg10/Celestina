//! The mirror over adb with the scrcpy server, spoken by the daemon itself:
//! the whole phone, or one app on a virtual display, with no consent on the
//! phone and input through scrcpy's control channel instead of the phone's
//! accessibility service.
//!
//! The server jar is pushed, a forward tunnel opened, the server run with
//! `adb shell`; the video socket's packets go into the same FIFO the own
//! link's mirror feeds (`link_wire::mirror`), so the window does not know
//! which source plays. One thread reads video, one writes control; a stop
//! shuts both sockets, joins both threads, kills the server's process group
//! and removes the forward. Every call that can block runs on the mirror
//! worker's thread, never on the bus's.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use magnetita_proto::mirror::{
    GlobalAction, MirrorGlobal, MirrorKey, MirrorKeyframe, MirrorTouch, TouchAction,
};
use magnetita_proto::Envelope;
use rustix::process::Pid;

use crate::lock::LockOk;
use crate::runtime::log;
use crate::subprocess;
pub(crate) use magnetita_core::scrcpy as proto;
use proto::{Control, ServerOptions, Target, TouchPhase, VideoEvent, VideoParser};

/// Where the distribution installs the server scrcpy runs on the phone.
pub(crate) const SERVER_JAR: &str = "/usr/share/scrcpy/scrcpy-server";

/// `adb push` of the ~700 KiB jar over Wi-Fi, and `list_apps`, which the
/// server itself says "may take some time".
const SLOW_ADB_BUDGET: Duration = Duration::from_secs(30);
const ADB_BUDGET: Duration = Duration::from_secs(10);
/// From the server's spawn to its accepting the video socket.
const CONNECT_BUDGET: Duration = Duration::from_secs(10);
const CONNECT_RETRY: Duration = Duration::from_millis(100);
/// The server writes the dummy byte as it accepts; a busy phone can take
/// seconds. A timeout here is a slow server, unlike adb's instant close.
const DUMMY_WAIT: Duration = Duration::from_secs(5);
/// Key-frame requests closer than this are one: each makes the server send
/// its session and config again.
const RESET_GAP: Duration = Duration::from_millis(500);

/// Control messages waiting for the socket. Past `QUEUE_SOFT` moves are
/// dropped; presses and releases are kept up to `QUEUE_HARD`, a phone that
/// stopped reading for that long has ended anyway.
const QUEUE_SOFT: usize = 256;
const QUEUE_HARD: usize = 1024;

/// The reasons `Mirror1`'s `LinkReason` gives for an adb mirror; the window
/// owns the wording.
pub(crate) mod reason {
    pub(crate) const ADB_UNAVAILABLE: &str = "adb-unavailable";
    pub(crate) const SERVER_MISSING: &str = "server-missing";
    pub(crate) const VERSION_MISMATCH: &str = "version-mismatch";
    pub(crate) const SERVER_FAILED: &str = "server-failed";
    pub(crate) const STREAM_ENDED: &str = "stream-ended";
    /// A `ListApps` is still answering an earlier call.
    pub(crate) const BUSY: &str = "busy";
}

/// Where the adb source's picture goes: the own mirror's FIFO, or a test's
/// recorder.
pub(crate) trait Picture: Send + Sync + 'static {
    /// A capture session began with this picture size.
    fn session(&self, width: u32, height: u32);
    /// One encoded packet, in stream order: a whole access unit, or with
    /// `config` the parameter sets the key frames after it need.
    fn packet(&self, config: bool, key: bool, bytes: &[u8]);
    /// The stream ended: `None` when it was stopped, else the reason.
    fn ended(&self, reason: Option<&str>);
}

/// The bounded control queue between `Mirror1`'s calls and the writer.
#[derive(Default)]
pub(crate) struct ControlQueue {
    state: Mutex<(VecDeque<Control>, bool)>,
    ready: Condvar,
}

impl ControlQueue {
    /// Queues one message; false when the queue dropped it.
    pub(crate) fn push(&self, control: Control) -> bool {
        let mut state = self.state.lock_ok();
        let (queue, closed) = &mut *state;
        if *closed
            || queue.len() >= QUEUE_HARD
            || (queue.len() >= QUEUE_SOFT && control.droppable())
        {
            return false;
        }
        queue.push_back(control);
        self.ready.notify_one();
        true
    }

    /// The next message, or `None` once closed.
    fn pop(&self) -> Option<Control> {
        let mut state = self.state.lock_ok();
        loop {
            if state.1 {
                return None;
            }
            if let Some(control) = state.0.pop_front() {
                return Some(control);
            }
            state = self
                .ready
                .wait(state)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }

    fn close(&self) {
        self.state.lock_ok().1 = true;
        self.ready.notify_all();
    }
}

/// What `Mirror1`'s input needs while the adb source runs: the queue and
/// the current picture size, which every touch must name.
#[derive(Clone)]
pub(crate) struct AdbInput {
    queue: Arc<ControlQueue>,
    size: Arc<Mutex<(u16, u16)>>,
    last_reset: Arc<Mutex<Option<Instant>>>,
    /// Set by a stop while the worker is still starting this source.
    cancel: Arc<AtomicBool>,
}

impl std::fmt::Debug for AdbInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AdbInput")
    }
}

impl AdbInput {
    pub(crate) fn new() -> Self {
        Self {
            queue: Arc::new(ControlQueue::default()),
            size: Arc::new(Mutex::new((0, 0))),
            last_reset: Arc::new(Mutex::new(None)),
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Aborts a start still dialling; the worker's own stop follows.
    pub(crate) fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }

    pub(crate) fn cancelled(&self) -> &AtomicBool {
        &self.cancel
    }

    /// Messages waiting for the control socket.
    #[cfg(test)]
    pub(crate) fn pending(&self) -> usize {
        self.queue.state.lock_ok().0.len()
    }

    /// Whether both name the same mirror: a stopped source's late events
    /// must not touch its successor.
    pub(crate) fn same(&self, other: &AdbInput) -> bool {
        Arc::ptr_eq(&self.queue, &other.queue)
    }

    /// Turns one of the own wire's mirror messages into scrcpy's and queues
    /// it. Returns false for an envelope that is not mirror input.
    pub(crate) fn queue(&self, env: &Envelope) -> bool {
        if env.kind == MirrorKeyframe::KIND {
            let mut last = self.last_reset.lock_ok();
            let now = Instant::now();
            if last.is_some_and(|at| now.duration_since(at) < RESET_GAP) {
                return true;
            }
            *last = Some(now);
        }
        let controls = translate(env, *self.size.lock_ok());
        let known = !controls.is_empty() || env.kind == MirrorKeyframe::KIND;
        for control in controls {
            self.queue.push(control);
        }
        known
    }
}

/// The scrcpy messages for one of the own wire's mirror messages.
pub(crate) fn translate(env: &Envelope, size: (u16, u16)) -> Vec<Control> {
    let pair = |make: &dyn Fn(bool) -> Control| vec![make(true), make(false)];
    match env.kind {
        MirrorTouch::KIND => match MirrorTouch::decode(&env.body) {
            Ok(touch) if size.0 > 0 && size.1 > 0 => vec![Control::Touch {
                phase: match touch.action {
                    TouchAction::Down => TouchPhase::Down,
                    TouchAction::Move => TouchPhase::Move,
                    TouchAction::Up => TouchPhase::Up,
                },
                pointer: u64::from(touch.pointer),
                x: u32::from(touch.x),
                y: u32::from(touch.y),
                size,
            }],
            _ => Vec::new(),
        },
        MirrorKey::KIND => match MirrorKey::decode(&env.body) {
            Ok(key) => vec![Control::Key {
                keycode: u32::from(key.keycode),
                pressed: key.pressed,
            }],
            Err(_) => Vec::new(),
        },
        MirrorGlobal::KIND => match MirrorGlobal::decode(&env.body) {
            Ok(MirrorGlobal {
                action: GlobalAction::Back,
            }) => pair(&|pressed| Control::BackOrScreenOn { pressed }),
            // KEYCODE_HOME and KEYCODE_APP_SWITCH.
            Ok(MirrorGlobal {
                action: GlobalAction::Home,
            }) => pair(&|pressed| Control::Key {
                keycode: 3,
                pressed,
            }),
            Ok(MirrorGlobal {
                action: GlobalAction::Recents,
            }) => pair(&|pressed| Control::Key {
                keycode: 187,
                pressed,
            }),
            Err(_) => Vec::new(),
        },
        MirrorKeyframe::KIND => vec![Control::ResetVideo],
        _ => Vec::new(),
    }
}

/// One running adb mirror.
pub(crate) struct AdbSource {
    stopping: Arc<AtomicBool>,
    input: AdbInput,
    sockets: Vec<TcpStream>,
    threads: Vec<JoinHandle<()>>,
    finished: Arc<AtomicBool>,
    server: Option<(Child, Pid)>,
    forward: Option<(String, u16)>,
    logger: Option<JoinHandle<()>>,
}

impl AdbSource {
    /// Starts the server on `serial` and connects to it. Blocking, for the
    /// mirror worker's thread.
    pub(crate) fn start(
        serial: &str,
        version: &str,
        options: &ServerOptions,
        screen_off: bool,
        input: AdbInput,
        picture: Arc<dyn Picture>,
        stopping: &AtomicBool,
    ) -> Result<Self, String> {
        push_server(serial, stopping)?;
        let socket = proto::socket_name(options.scid);
        let port = adb_text(
            &[
                "-s",
                serial,
                "forward",
                "tcp:0",
                &format!("localabstract:{socket}"),
            ],
            ADB_BUDGET,
            stopping,
        )
        .and_then(|out| out.trim().parse::<u16>().ok())
        .ok_or_else(|| reason::ADB_UNAVAILABLE.to_owned())?;
        let forward = Some((serial.to_owned(), port));

        let mut words = vec!["-s".to_owned(), serial.to_owned(), "shell".to_owned()];
        words.extend(proto::server_command(version, options));
        // The server's errors go to its stderr; the shell joins them to the
        // one pipe this end reads.
        words.push("2>&1".into());
        let args: Vec<&str> = words.iter().map(String::as_str).collect();
        let spawned = subprocess::output_pipe().and_then(|(reader, writer)| {
            subprocess::spawn_grouped("adb", &args, writer).map(|server| (server, reader))
        });
        let (server, mut output) = match spawned {
            Ok(spawned) => spawned,
            Err(error) => {
                log("mirror", &format!("adb: server: {error}"));
                remove_forward(forward);
                return Err(reason::SERVER_FAILED.to_owned());
            }
        };
        let mut server = Some(server);
        let mut said = Vec::new();
        let fail = |server: &mut Option<(Child, Pid)>, why: String| {
            if let Some((mut child, group)) = server.take() {
                subprocess::terminate_group_and_reap(&mut child, group);
            }
            remove_forward(forward.clone());
            Err(why)
        };
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let connected = connect(addr, Instant::now() + CONNECT_BUDGET, || {
            let _ = subprocess::drain_available(&mut output, &mut said);
            let exited = server
                .as_mut()
                .is_some_and(|(child, _)| !matches!(child.try_wait(), Ok(None)));
            (exited || stopping.load(Ordering::Acquire))
                .then(|| String::from_utf8_lossy(&said).into_owned())
        });
        let (video, control) = match connected {
            Ok(sockets) => sockets,
            Err(why) => return fail(&mut server, why),
        };
        // The server keeps logging; a closed pipe would end `adb shell`
        // with SIGPIPE. Drained until the server's death closes it.
        let logger = thread::Builder::new()
            .name("magnetita-adb-log".into())
            .spawn(move || drain_log(output));
        let logger = match logger {
            Ok(logger) => logger,
            Err(e) => {
                log("mirror", &format!("adb: {e}"));
                return fail(&mut server, reason::SERVER_FAILED.to_owned());
            }
        };
        let mut source =
            match Self::run(video, control, &options.target, screen_off, input, picture) {
                Ok(source) => source,
                Err(why) => {
                    let result = fail(&mut server, why);
                    let _ = logger.join();
                    return result;
                }
            };
        source.server = server;
        source.forward = forward;
        source.logger = Some(logger);
        log("mirror", &format!("adb: mirroring {serial} on {socket}"));
        Ok(source)
    }

    /// The reader and writer threads over two connected sockets.
    fn run(
        video: TcpStream,
        control: TcpStream,
        target: &Target,
        screen_off: bool,
        input: AdbInput,
        picture: Arc<dyn Picture>,
    ) -> Result<Self, String> {
        let failed = |e: std::io::Error| {
            log("mirror", &format!("adb: {e}"));
            reason::SERVER_FAILED.to_owned()
        };
        let stopping = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        if let Target::App(package) = target {
            input.queue.push(Control::StartApp(package.clone()));
        }
        if screen_off {
            input.queue.push(Control::SetDisplayPower { on: false });
        }
        let sockets = vec![
            video.try_clone().map_err(failed)?,
            control.try_clone().map_err(failed)?,
        ];

        let reader = {
            let (stopping, finished, size) = (
                Arc::clone(&stopping),
                Arc::clone(&finished),
                Arc::clone(&input.size),
            );
            let queue = Arc::clone(&input.queue);
            thread::Builder::new()
                .name("magnetita-adb-video".into())
                .spawn(move || {
                    let why = read_video(video, &*picture, &size);
                    let stopped = stopping.load(Ordering::Acquire);
                    picture.ended(if stopped { None } else { Some(why) });
                    queue.close();
                    finished.store(true, Ordering::Release);
                })
                .map_err(failed)?
        };
        let writer = {
            let queue = Arc::clone(&input.queue);
            let mut control = control;
            thread::Builder::new()
                .name("magnetita-adb-control".into())
                .spawn(move || {
                    // The server writes clipboard messages back; reading
                    // nothing from it is fine with autosync off.
                    while let Some(message) = queue.pop() {
                        if control.write_all(&message.encode()).is_err() {
                            break;
                        }
                    }
                    let _ = control.shutdown(Shutdown::Both);
                })
                .map_err(failed)?
        };
        Ok(Self {
            stopping,
            input,
            sockets,
            threads: vec![reader, writer],
            finished,
            server: None,
            forward: None,
            logger: None,
        })
    }

    /// Turns the phone's panel off or back on while the mirror runs. The
    /// server restores it by itself when the mirror stops.
    pub(crate) fn set_screen_off(&self, off: bool) {
        self.input.queue.push(Control::SetDisplayPower { on: !off });
    }

    /// Whether the stream ended by itself; the worker then stops it.
    pub(crate) fn finished(&self) -> bool {
        self.finished.load(Ordering::Acquire)
    }

    pub(crate) fn stop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        self.input.queue.close();
        for socket in self.sockets.drain(..) {
            let _ = socket.shutdown(Shutdown::Both);
        }
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
        if let Some((mut child, group)) = self.server.take() {
            subprocess::terminate_group_and_reap(&mut child, group);
        }
        if let Some(logger) = self.logger.take() {
            let _ = logger.join();
        }
        remove_forward(self.forward.take());
    }
}

impl Drop for AdbSource {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Connects the video socket, proven by the server's dummy byte, then the
/// control socket. adb's forward accepts and closes at once while nothing
/// listens on the phone, so a closed connection is retried until the
/// deadline or until `exited` returns the server's output.
fn connect(
    addr: SocketAddr,
    deadline: Instant,
    mut exited: impl FnMut() -> Option<String>,
) -> Result<(TcpStream, TcpStream), String> {
    let mut ended = None;
    loop {
        if let Some(output) = ended.take().or_else(&mut exited) {
            log(
                "mirror",
                &format!("adb: the server ended: {}", output.trim()),
            );
            return Err(if proto::is_version_mismatch(&output) {
                reason::VERSION_MISMATCH
            } else {
                reason::SERVER_FAILED
            }
            .to_owned());
        }
        if Instant::now() >= deadline {
            return Err(reason::SERVER_FAILED.to_owned());
        }
        if let Ok(mut video) = TcpStream::connect_timeout(&addr, CONNECT_RETRY) {
            // Short reads, so a stop or the server's exit is seen while
            // the server is slow to write the byte.
            let _ = video.set_read_timeout(Some(CONNECT_RETRY * 2));
            let waited = Instant::now() + DUMMY_WAIT;
            let mut byte = [0u8; 1];
            let read = loop {
                match video.read(&mut byte) {
                    Err(e)
                        if matches!(
                            e.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                        ) && Instant::now() < waited =>
                    {
                        // The outer loop reports what ended the wait.
                        if let Some(output) = exited() {
                            ended = Some(output);
                            break None;
                        }
                    }
                    other => break Some(other),
                }
            };
            let Some(read) = read else { continue };
            if matches!(read, Ok(1)) && byte[0] == proto::DUMMY_BYTE {
                let _ = video.set_read_timeout(None);
                let control = TcpStream::connect_timeout(&addr, CONNECT_BUDGET)
                    .map_err(|_| reason::SERVER_FAILED.to_owned())?;
                let _ = control.set_nodelay(true);
                return Ok((video, control));
            }
        }
        thread::sleep(CONNECT_RETRY);
    }
}

/// Logs the server's output line by line until the pipe closes.
fn drain_log(output: std::fs::File) {
    use std::io::BufRead;
    // The pipe was opened non-blocking for the connect loop's polling.
    let fd = std::os::fd::AsFd::as_fd(&output);
    if let Ok(flags) = rustix::fs::fcntl_getfl(fd) {
        let _ = rustix::fs::fcntl_setfl(fd, flags & !rustix::fs::OFlags::NONBLOCK);
    }
    for line in std::io::BufReader::new(output).lines() {
        match line {
            Ok(line) => log("mirror", &format!("adb server: {line}")),
            Err(_) => break,
        }
    }
}

/// Reads the video socket until it ends; returns why.
fn read_video(
    mut video: TcpStream,
    picture: &dyn Picture,
    size: &Mutex<(u16, u16)>,
) -> &'static str {
    let mut parser = VideoParser::default();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let read = match video.read(&mut buffer) {
            Ok(0) | Err(_) => return reason::STREAM_ENDED,
            Ok(read) => read,
        };
        let events = match parser.push(&buffer[..read]) {
            Ok(events) => events,
            Err(error) => {
                log("mirror", &format!("adb: {error}"));
                return reason::STREAM_ENDED;
            }
        };
        for event in events {
            match event {
                VideoEvent::Codec(proto::CODEC_H264) => {}
                VideoEvent::Codec(other) => {
                    log("mirror", &format!("adb: the server sent codec {other:#x}"));
                    return reason::SERVER_FAILED;
                }
                VideoEvent::Session { width, height } => {
                    let clamp = |v: u32| u16::try_from(v).unwrap_or(u16::MAX);
                    *size.lock_ok() = (clamp(width), clamp(height));
                    picture.session(width, height);
                }
                VideoEvent::Packet { config, key, bytes } => picture.packet(config, key, &bytes),
            }
        }
    }
}

/// Copies the server jar to the phone.
fn push_server(serial: &str, stopping: &AtomicBool) -> Result<(), String> {
    if !std::path::Path::new(SERVER_JAR).is_file() {
        return Err(reason::SERVER_MISSING.to_owned());
    }
    adb_text(
        &["-s", serial, "push", SERVER_JAR, proto::DEVICE_JAR],
        SLOW_ADB_BUDGET,
        stopping,
    )
    .map(|_| ())
    .ok_or_else(|| reason::ADB_UNAVAILABLE.to_owned())
}

fn remove_forward(forward: Option<(String, u16)>) {
    if let Some((serial, port)) = forward {
        let never = AtomicBool::new(false);
        let _ = adb_text(
            &["-s", &serial, "forward", "--remove", &format!("tcp:{port}")],
            ADB_BUDGET,
            &never,
        );
    }
}

fn adb_text(args: &[&str], budget: Duration, stopping: &AtomicBool) -> Option<String> {
    subprocess::command_output_from("adb", args, Instant::now() + budget, stopping)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// The version of the installed scrcpy, which the server must match.
pub(crate) fn scrcpy_version(stopping: &AtomicBool) -> Result<String, String> {
    subprocess::command_output_from(
        "scrcpy",
        &["--version"],
        Instant::now() + ADB_BUDGET,
        stopping,
    )
    .and_then(|out| proto::parse_version(&String::from_utf8_lossy(&out)))
    .ok_or_else(|| reason::SERVER_MISSING.to_owned())
}

/// The phone's launchable apps as `(label, package)`.
/// `push` is false while a server runs from the jar already on the phone:
/// overwriting it then is not needed and not safe.
pub(crate) fn list_apps(
    serial: &str,
    version: &str,
    push: bool,
    stopping: &AtomicBool,
) -> Result<Vec<(String, String)>, String> {
    if push {
        push_server(serial, stopping)?;
    }
    let mut words = vec!["-s".to_owned(), serial.to_owned(), "shell".to_owned()];
    words.extend(proto::list_apps_command(version));
    words.push("2>&1".into());
    let args: Vec<&str> = words.iter().map(String::as_str).collect();
    let output = adb_text(&args, SLOW_ADB_BUDGET, stopping)
        .ok_or_else(|| reason::ADB_UNAVAILABLE.to_owned())?;
    if proto::is_version_mismatch(&output) {
        return Err(reason::VERSION_MISMATCH.to_owned());
    }
    Ok(proto::parse_app_list(&output))
}

/// A fresh 31-bit socket id, so a second server never meets the first's
/// socket.
pub(crate) fn new_scid() -> u32 {
    let mut bytes = [0u8; 4];
    use rand_core::RngCore;
    rand_core::OsRng
        .try_fill_bytes(&mut bytes)
        .map(|()| u32::from_be_bytes(bytes) & 0x7fff_ffff)
        .unwrap_or_else(|_| std::process::id() & 0x7fff_ffff)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[derive(Default)]
    struct Recorder {
        sessions: Mutex<Vec<(u32, u32)>>,
        bytes: Mutex<Vec<u8>>,
        packets: Mutex<Vec<(bool, bool, usize)>>,
        ended: Mutex<Option<Option<String>>>,
    }

    impl Picture for Recorder {
        fn session(&self, width: u32, height: u32) {
            self.sessions.lock_ok().push((width, height));
        }
        fn packet(&self, config: bool, key: bool, bytes: &[u8]) {
            self.packets.lock_ok().push((config, key, bytes.len()));
            self.bytes.lock_ok().extend_from_slice(bytes);
        }
        fn ended(&self, reason: Option<&str>) {
            *self.ended.lock_ok() = Some(reason.map(str::to_owned));
        }
    }

    fn wait_until(what: impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if what() {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        false
    }

    /// A fake server: the dummy byte, the codec, one session, a config and
    /// a key frame on video; then whatever the control socket receives.
    fn fake_server(close_video: bool) -> (SocketAddr, JoinHandle<Vec<u8>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|e| panic!("{e}"));
        let addr = listener.local_addr().unwrap_or_else(|e| panic!("{e}"));
        let server = thread::spawn(move || {
            let (mut video, _) = listener.accept().unwrap_or_else(|e| panic!("{e}"));
            let mut stream = vec![0u8, 0x68, 0x32, 0x36, 0x34];
            stream.extend_from_slice(&[0x80, 0, 0, 0, 0, 0, 0x04, 0x38, 0, 0, 0x09, 0x60]);
            stream.extend_from_slice(&[0x40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0xaa, 0xbb]);
            stream.extend_from_slice(&[0x20, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0xcc]);
            let _ = video.write_all(&stream);
            let (mut control, _) = listener.accept().unwrap_or_else(|e| panic!("{e}"));
            if close_video {
                let _ = video.shutdown(Shutdown::Both);
            }
            let mut received = Vec::new();
            let _ = control.read_to_end(&mut received);
            drop(video);
            received
        });
        (addr, server)
    }

    #[test]
    fn adb_source_starts() {
        let (addr, server) = fake_server(false);
        let (video, control) = connect(addr, Instant::now() + Duration::from_secs(5), || None)
            .unwrap_or_else(|e| panic!("{e}"));
        let picture = Arc::new(Recorder::default());
        let input = AdbInput::new();
        let mut source = AdbSource::run(
            video,
            control,
            &Target::App("org.example".into()),
            false,
            input.clone(),
            Arc::clone(&picture) as Arc<dyn Picture>,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert!(wait_until(|| picture.bytes.lock_ok().len() == 3));
        assert_eq!(*picture.sessions.lock_ok(), vec![(1080, 2400)]);
        assert_eq!(*picture.bytes.lock_ok(), vec![0xaa, 0xbb, 0xcc]);
        assert_eq!(
            *picture.packets.lock_ok(),
            vec![(true, false, 2), (false, true, 1)]
        );

        let touch = Envelope {
            capability: magnetita_proto::capability::MIRROR,
            kind: MirrorTouch::KIND,
            id: 0,
            body: MirrorTouch {
                action: TouchAction::Down,
                x: 10,
                y: 20,
                pointer: 0,
            }
            .encode(),
        };
        assert!(input.queue(&touch));
        thread::sleep(Duration::from_millis(100));
        source.stop();
        let received = server.join().unwrap_or_default();
        let mut expected = Control::StartApp("org.example".into()).encode();
        expected.extend(
            Control::Touch {
                phase: TouchPhase::Down,
                pointer: 0,
                x: 10,
                y: 20,
                size: (1080, 2400),
            }
            .encode(),
        );
        assert_eq!(received, expected);
        // A stop is not a failure.
        assert_eq!(*picture.ended.lock_ok(), Some(None));
    }

    #[test]
    fn adb_source_reports_version_mismatch() {
        // adb's forward with nothing listening: accepts, then closes.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|e| panic!("{e}"));
        let addr = listener.local_addr().unwrap_or_else(|e| panic!("{e}"));
        let closer = thread::spawn(move || {
            for _ in 0..3 {
                if let Ok((socket, _)) = listener.accept() {
                    drop(socket);
                }
            }
        });
        let mut polls = 0;
        let result = connect(addr, Instant::now() + Duration::from_secs(5), || {
            polls += 1;
            (polls > 2).then(|| {
                "[server] ERROR: The server version (5.1) does not match the client (5.0)\n"
                    .to_owned()
            })
        });
        assert_eq!(result.err().as_deref(), Some(reason::VERSION_MISMATCH));
        drop(closer);
    }

    #[test]
    fn a_server_that_never_answers_fails_at_the_deadline() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|e| panic!("{e}"));
        let addr = listener.local_addr().unwrap_or_else(|e| panic!("{e}"));
        drop(listener);
        let began = Instant::now();
        let result = connect(addr, began + Duration::from_millis(300), || None);
        assert_eq!(result.err().as_deref(), Some(reason::SERVER_FAILED));
        assert!(began.elapsed() < Duration::from_secs(3));
    }

    /// Runs a source against the fake server, lets `act` drive it, and
    /// returns what the control socket received.
    fn control_bytes(screen_off: bool, act: impl FnOnce(&AdbSource)) -> Vec<u8> {
        let (addr, server) = fake_server(false);
        let (video, control) = connect(addr, Instant::now() + Duration::from_secs(5), || None)
            .unwrap_or_else(|e| panic!("{e}"));
        let picture = Arc::new(Recorder::default());
        let mut source = AdbSource::run(
            video,
            control,
            &Target::Full,
            screen_off,
            AdbInput::new(),
            Arc::clone(&picture) as Arc<dyn Picture>,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert!(wait_until(|| picture.bytes.lock_ok().len() == 3));
        act(&source);
        thread::sleep(Duration::from_millis(100));
        source.stop();
        server.join().unwrap_or_default()
    }

    #[test]
    fn a_start_with_screen_off_darkens_the_phone() {
        assert_eq!(control_bytes(true, |_| {}), [10, 0]);
    }

    #[test]
    fn a_start_without_screen_off_sends_nothing() {
        assert_eq!(control_bytes(false, |_| {}), Vec::<u8>::new());
    }

    #[test]
    fn the_option_changed_live_darkens_and_restores_the_phone() {
        assert_eq!(
            control_bytes(false, |source| {
                source.set_screen_off(true);
                source.set_screen_off(false);
            }),
            [10, 0, 10, 1]
        );
    }

    #[test]
    fn adb_source_ends_on_eof() {
        let (addr, server) = fake_server(true);
        let (video, control) = connect(addr, Instant::now() + Duration::from_secs(5), || None)
            .unwrap_or_else(|e| panic!("{e}"));
        let picture = Arc::new(Recorder::default());
        let mut source = AdbSource::run(
            video,
            control,
            &Target::Full,
            false,
            AdbInput::new(),
            Arc::clone(&picture) as Arc<dyn Picture>,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert!(wait_until(|| source.finished()));
        assert_eq!(
            *picture.ended.lock_ok(),
            Some(Some(reason::STREAM_ENDED.to_owned()))
        );
        source.stop();
        assert_eq!(server.join().unwrap_or_default(), Vec::<u8>::new());
    }

    #[test]
    fn a_full_queue_drops_moves_and_keeps_releases() {
        let queue = ControlQueue::default();
        let touch = |phase| Control::Touch {
            phase,
            pointer: 0,
            x: 1,
            y: 1,
            size: (10, 10),
        };
        for _ in 0..QUEUE_SOFT {
            assert!(queue.push(touch(TouchPhase::Move)));
        }
        assert!(!queue.push(touch(TouchPhase::Move)));
        assert!(queue.push(touch(TouchPhase::Up)));
        assert!(queue.push(Control::Key {
            keycode: 4,
            pressed: false
        }));
        queue.close();
        assert!(!queue.push(touch(TouchPhase::Up)));
        assert_eq!(queue.pop(), None);
    }

    #[test]
    fn global_actions_press_and_release() {
        let env = |action| Envelope {
            capability: magnetita_proto::capability::MIRROR,
            kind: MirrorGlobal::KIND,
            id: 0,
            body: MirrorGlobal { action }.encode(),
        };
        assert_eq!(
            translate(&env(GlobalAction::Back), (1, 1)),
            vec![
                Control::BackOrScreenOn { pressed: true },
                Control::BackOrScreenOn { pressed: false }
            ]
        );
        assert_eq!(
            translate(&env(GlobalAction::Recents), (1, 1))[0],
            Control::Key {
                keycode: 187,
                pressed: true
            }
        );
        let keyframe = Envelope {
            capability: magnetita_proto::capability::MIRROR,
            kind: MirrorKeyframe::KIND,
            id: 0,
            body: Vec::new(),
        };
        assert_eq!(translate(&keyframe, (1, 1)), vec![Control::ResetVideo]);
    }

    #[test]
    fn a_touch_before_the_first_session_is_not_sent() {
        let touch = Envelope {
            capability: magnetita_proto::capability::MIRROR,
            kind: MirrorTouch::KIND,
            id: 0,
            body: MirrorTouch {
                action: TouchAction::Down,
                x: 1,
                y: 1,
                pointer: 0,
            }
            .encode(),
        };
        assert!(translate(&touch, (0, 0)).is_empty());
    }
}
