//! Where the mirror's stream and input go: `Mirror1` on the session bus, or
//! the fake of `MAGNETITA_FAKE=1`, which loops a raw H.264 sample into a FIFO
//! and logs the input it gets.

use std::{
    fs::OpenOptions,
    io::{self, ErrorKind, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    thread::JoinHandle,
    time::Duration,
};

use magnetita_client::{
    devices::{self, MirrorBus},
    lifecycle::Guard,
    mirror_input::{self, InputQueue, MirrorSink, Outbound},
    mirror_view::watch_link,
};

use crate::fake;

/// The variable that names the fake's raw H.264 sample (an Annex B stream).
pub const SAMPLE_VARIABLE: &str = "MAGNETITA_FAKE_MIRROR";

/// The picture size the fake reports; the sample is expected at it.
pub const FAKE_PICTURE: (i32, i32) = (720, 1560);

/// The fake's frame pace: one coded picture each 1/30 s.
const FAKE_FRAME: Duration = Duration::from_millis(33);
/// How long the fake waits between tries to open the FIFO for a reader.
const FAKE_RETRY: Duration = Duration::from_millis(50);
/// `O_NONBLOCK` on Linux: opening a FIFO's write end must not wait for a
/// reader that may never come, or the watcher could not end.
const O_NONBLOCK: i32 = 0o4000;

/// The daemon's mirror as the window needs it. Every method may block: call
/// it on a worker thread.
pub trait MirrorLink: Send + Sync + 'static {
    /// Calls `on_change` with each new link line (`state|video|width
    /// height`) until `guard` closes.
    fn watch(&self, guard: &Guard, on_change: &mut dyn FnMut(String));

    /// The input worker and its queue.
    ///
    /// # Errors
    ///
    /// The operating system refused the thread.
    fn input(&self) -> io::Result<(InputQueue, JoinHandle<()>)>;

    /// The name of the phone being mirrored, if one is known.
    fn phone_name(&self) -> Option<String>;

    /// The file a process locks while it shows this link's mirror.
    fn lock_path(&self) -> Option<PathBuf> {
        None
    }
}

/// The lock's name, in the session's runtime directory.
const LOCK_NAME: &str = "magnetita-mirror.lock";

/// `Mirror1` and `Devices1` on the session bus.
#[derive(Clone, Copy, Debug)]
pub struct BusLink;

impl MirrorLink for BusLink {
    fn watch(&self, guard: &Guard, on_change: &mut dyn FnMut(String)) {
        watch_link(guard, on_change);
    }

    fn input(&self) -> io::Result<(InputQueue, JoinHandle<()>)> {
        mirror_input::spawn(MirrorBus::open)
    }

    fn phone_name(&self) -> Option<String> {
        let devices = devices::list_devices().ok()?;
        devices
            .into_iter()
            .find(|device| device.connected && device.paired)
            .map(|device| device.name)
    }

    fn lock_path(&self) -> Option<PathBuf> {
        std::env::var_os("XDG_RUNTIME_DIR").map(|dir| PathBuf::from(dir).join(LOCK_NAME))
    }
}

/// The scripted mirror: the sample looped into `dir/mirror.h264`.
#[derive(Clone, Debug)]
pub struct FakeLink {
    dir: PathBuf,
    sample: Option<PathBuf>,
}

impl FakeLink {
    /// A fake whose FIFO lives in `dir`, fed from `sample`; with no sample
    /// the mirror reports a failure.
    pub fn new(dir: PathBuf, sample: Option<PathBuf>) -> FakeLink {
        FakeLink { dir, sample }
    }

    /// The fake for this process: the FIFO in `$SMOKE_DIR` (else the
    /// runtime dir), the sample from [`SAMPLE_VARIABLE`].
    pub fn from_env() -> FakeLink {
        let dir = ["SMOKE_DIR", "XDG_RUNTIME_DIR"]
            .into_iter()
            .find_map(std::env::var_os)
            .map_or_else(std::env::temp_dir, PathBuf::from);
        FakeLink::new(dir, std::env::var_os(SAMPLE_VARIABLE).map(PathBuf::from))
    }

    /// The FIFO the fake writes and the link line names.
    pub fn fifo(&self) -> PathBuf {
        self.dir.join("mirror.h264")
    }
}

impl MirrorLink for FakeLink {
    fn lock_path(&self) -> Option<PathBuf> {
        Some(self.dir.join(LOCK_NAME))
    }

    fn watch(&self, guard: &Guard, on_change: &mut dyn FnMut(String)) {
        let sample = self
            .sample
            .as_deref()
            .and_then(|path| match std::fs::read(path) {
                Ok(bytes) => Some(bytes),
                Err(error) => {
                    eprintln!("magnetita: fake mirror: {}: {error}", path.display());
                    None
                }
            });
        let fifo = self.fifo();
        let Some(sample) = sample.filter(|_| make_fifo(&fifo)) else {
            on_change("failed||".to_owned());
            return;
        };
        let (width, height) = FAKE_PICTURE;
        on_change(format!("streaming|{}|{width} {height}", fifo.display()));
        feed(guard, &fifo, &sample);
        let _ = std::fs::remove_file(&fifo);
    }

    fn input(&self) -> io::Result<(InputQueue, JoinHandle<()>)> {
        mirror_input::spawn(|| Ok(LogSink))
    }

    fn phone_name(&self) -> Option<String> {
        Some(fake::phone().name)
    }
}

/// Logs each operation instead of sending it: the smoke reads the lines.
struct LogSink;

impl MirrorSink for LogSink {
    fn send(&mut self, op: &Outbound) -> Result<(), String> {
        eprintln!("magnetita: fake mirror input {op:?}");
        Ok(())
    }
}

/// A fresh FIFO at `path`; false, with a line in the log, when it cannot be
/// made.
fn make_fifo(path: &Path) -> bool {
    let _ = std::fs::remove_file(path);
    match std::process::Command::new("mkfifo").arg(path).status() {
        Ok(status) if status.success() => true,
        Ok(status) => {
            eprintln!(
                "magnetita: fake mirror: mkfifo {}: {status}",
                path.display()
            );
            false
        }
        Err(error) => {
            eprintln!("magnetita: fake mirror: mkfifo: {error}");
            false
        }
    }
}

/// Writes `sample` into the FIFO at `path` again and again, one coded
/// picture per [`FAKE_FRAME`], until `guard` closes or the reader goes.
fn feed(guard: &Guard, path: &Path, sample: &[u8]) {
    let mut out = loop {
        if !guard.open() {
            return;
        }
        match OpenOptions::new()
            .write(true)
            .custom_flags(O_NONBLOCK)
            .open(path)
        {
            Ok(out) => break out,
            // No reader yet.
            Err(error) if error.raw_os_error() == Some(ENXIO) => std::thread::sleep(FAKE_RETRY),
            Err(error) => {
                eprintln!("magnetita: fake mirror: {}: {error}", path.display());
                return;
            }
        }
    };
    let units = units(sample);
    while guard.open() {
        for unit in &units {
            if !guard.open() || !write_all(guard, &mut out, unit) {
                return;
            }
            if is_picture(unit) {
                std::thread::sleep(FAKE_FRAME);
            }
        }
    }
}

/// `ENXIO`: a FIFO opened to write without blocking has no reader.
const ENXIO: i32 = 6;

/// Writes `bytes` to the non-blocking `out`, waiting while the pipe is full;
/// false once the reader is gone or `guard` closed.
fn write_all(guard: &Guard, out: &mut std::fs::File, mut bytes: &[u8]) -> bool {
    while !bytes.is_empty() {
        match out.write(bytes) {
            Ok(0) => return false,
            Ok(n) => bytes = &bytes[n..],
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                if !guard.open() {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
    }
    true
}

/// Splits an Annex B stream before each start code; each piece is one NAL
/// unit with its start code.
pub fn units(stream: &[u8]) -> Vec<&[u8]> {
    let starts: Vec<usize> = (0..stream.len().saturating_sub(2))
        .filter(|&i| stream[i..i + 3] == [0, 0, 1])
        .map(|i| {
            if i > 0 && stream[i - 1] == 0 {
                i - 1
            } else {
                i
            }
        })
        .collect();
    let mut pieces = Vec::with_capacity(starts.len());
    for (n, &start) in starts.iter().enumerate() {
        let end = starts.get(n + 1).copied().unwrap_or(stream.len());
        pieces.push(&stream[start..end]);
    }
    if pieces.is_empty() && !stream.is_empty() {
        pieces.push(stream);
    }
    pieces
}

/// An H.264 coded slice (NAL types 1 and 5): one picture of the sample.
pub fn is_picture(unit: &[u8]) -> bool {
    let header = unit.iter().skip_while(|&&b| b == 0).nth(1);
    header.is_some_and(|byte| matches!(byte & 0x1f, 1 | 5))
}
