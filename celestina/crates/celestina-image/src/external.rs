//! HEIC, HEIF, AVIF and JXL stills through one bounded `ffmpeg` child (ADR
//! 0009): no C decoder enters the process. Hostile input: the child is
//! killed at its time, output and memory budget and on cancellation.

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Mutex, TryLockError};
use std::time::{Duration, Instant};

use crate::{
    open_regular, DecodeError, Decoded, BAR_RGB, MAX_DECODED_BYTES, MAX_IMAGE_DIMENSION,
    MAX_TARGET_DIMENSION, MAX_TARGET_PIXELS,
};

/// The file extensions decoded through the child, compared without case.
pub const EXTENSIONS: [&str; 4] = ["heic", "heif", "avif", "jxl"];

/// The host decoder (ADR 0009); the child gets no environment, so no `PATH`.
const FFMPEG: &str = "/usr/bin/ffmpeg";
/// How often the wait loop looks at the child, the budget and the cancel flag.
const POLL: Duration = Duration::from_millis(10);
/// The most of the child's standard error kept for an error's detail.
const MAX_ERROR_BYTES: u64 = 512;
/// The longest PAM header accepted before the pixels.
const MAX_HEADER_BYTES: usize = 256;
/// The most resident memory the child may hold; `ffmpeg` has no limit of its
/// own, and a 50 MP tile grid needs well under this.
const MAX_CHILD_RSS_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// One child at a time per process: a decode of a whole folder cannot start
/// a hundred `ffmpeg`s.
static ONE_CHILD: Mutex<()> = Mutex::new(());

/// What one child may spend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    /// Wall time from the start of the child; past it the child is killed.
    pub time: Duration,
    /// The most pixel bytes (RGBA) the child may write; one byte more and it
    /// is killed.
    pub bytes: u64,
}

impl Budget {
    /// A still: 10 s, at most an 8K output.
    pub const STILL: Self = Self {
        time: Duration::from_secs(10),
        bytes: MAX_TARGET_PIXELS * 4,
    };
    /// A still at its own size for an editor: 20 s, at most the decoded
    /// bound of a still.
    pub const WHOLE: Self = Self {
        time: Duration::from_secs(20),
        bytes: MAX_DECODED_BYTES,
    };
}

/// What the output must look like.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Request {
    /// At most this size, aspect kept, never enlarged.
    Fit(u32, u32),
    /// Exactly this size: the source covers it, centred and cropped.
    Cover(u32, u32),
    /// The source's own size, unless a side passes [`MAX_IMAGE_DIMENSION`]:
    /// then the output is one pixel past it and the caller refuses it.
    Whole,
}

/// The side [`Request::Whole`] never scales below: one past the largest a
/// still may have, so a delivered side over the bound is a refusal, not a
/// silently smaller picture.
const WHOLE_SIDE: u32 = MAX_IMAGE_DIMENSION + 1;

impl Request {
    fn bound(self) -> (u32, u32) {
        match self {
            Self::Fit(w, h) | Self::Cover(w, h) => (w, h),
            Self::Whole => (WHOLE_SIDE, WHOLE_SIDE),
        }
    }

    fn filter(self) -> String {
        match self {
            Self::Fit(w, h) => format!(
                "scale=w=min({w}\\,iw):h=min({h}\\,ih):force_original_aspect_ratio=decrease"
            ),
            Self::Whole => Self::Fit(WHOLE_SIDE, WHOLE_SIDE).filter(),
            Self::Cover(w, h) => {
                format!("scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h}")
            }
        }
    }
}

/// Whether `path` names a file this module decodes.
pub(crate) fn is_external(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| EXTENSIONS.iter().any(|ok| ok.eq_ignore_ascii_case(ext)))
}

/// Decodes the HEIC, HEIF, AVIF or JXL still at `path`, oriented, into an
/// opaque RGBA buffer that fits `max_px`, keeping the aspect ratio and never
/// enlarging. `source_px` of the result is the size delivered: the child does
/// not report the source's.
///
/// # Errors
///
/// [`DecodeError::Unsupported`] when `ffmpeg` is missing,
/// [`DecodeError::TimedOut`] and [`DecodeError::OverBudget`] past the
/// budget, [`DecodeError::Child`] when the child fails or writes something
/// that is not the picture asked for, and the file checks of
/// [`DecodeError::NotRegularFile`], [`DecodeError::Empty`],
/// [`DecodeError::TooLarge`] and [`DecodeError::UnsupportedFormat`].
pub fn decode(path: &Path, max_px: (u32, u32), budget: Budget) -> Result<Decoded, DecodeError> {
    decode_cancellable(path, max_px, budget, &AtomicBool::new(false))
}

/// [`decode`] at the source's own size, up to one pixel past
/// [`MAX_IMAGE_DIMENSION`] a side (the caller refuses what passes it); the
/// result's size is the true size of the source.
///
/// # Errors
///
/// As [`decode`].
pub fn decode_whole(path: &Path, budget: Budget) -> Result<Decoded, DecodeError> {
    run(path, Request::Whole, budget, &AtomicBool::new(false))
}

/// [`decode`] that stops, killing the child, once `cancel` is set
/// ([`DecodeError::Cancelled`]).
///
/// # Errors
///
/// As [`decode`].
pub fn decode_cancellable(
    path: &Path,
    max_px: (u32, u32),
    budget: Budget,
    cancel: &AtomicBool,
) -> Result<Decoded, DecodeError> {
    run(path, Request::Fit(max_px.0, max_px.1), budget, cancel)
}

/// [`decode`] into exactly `target_px`: the picture covers it, centred and
/// cropped, as a grid tile.
///
/// # Errors
///
/// As [`decode`].
pub fn decode_cover(
    path: &Path,
    target_px: (u32, u32),
    budget: Budget,
) -> Result<Decoded, DecodeError> {
    run(
        path,
        Request::Cover(target_px.0, target_px.1),
        budget,
        &AtomicBool::new(false),
    )
}

fn run(
    path: &Path,
    request: Request,
    budget: Budget,
    cancel: &AtomicBool,
) -> Result<Decoded, DecodeError> {
    let (bound_w, bound_h) = request.bound();
    if request != Request::Whole
        && (bound_w == 0
            || bound_h == 0
            || bound_w > MAX_TARGET_DIMENSION
            || bound_h > MAX_TARGET_DIMENSION
            || u64::from(bound_w) * u64::from(bound_h) > MAX_TARGET_PIXELS)
    {
        return Err(DecodeError::InvalidTarget {
            width: bound_w,
            height: bound_h,
        });
    }
    if !is_external(path) {
        return Err(DecodeError::UnsupportedExtension {
            path: path.to_owned(),
        });
    }
    let cancelled = || DecodeError::Cancelled {
        path: path.to_owned(),
    };
    if cancel.load(Ordering::Relaxed) {
        return Err(cancelled());
    }
    let (mut file, before) = open_regular(path)?;
    let mut head = [0u8; 12];
    let mut filled = 0;
    while filled < head.len() {
        match file.read(&mut head[filled..]) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(source) => {
                return Err(DecodeError::Read {
                    path: path.to_owned(),
                    source,
                })
            }
        }
    }
    drop(file);
    if !is_still_signature(&head[..filled]) {
        return Err(DecodeError::UnsupportedFormat {
            path: path.to_owned(),
            format: None,
        });
    }
    let absolute = std::path::absolute(path).map_err(|source| DecodeError::Open {
        path: path.to_owned(),
        source,
    })?;

    let max_bytes = budget
        .bytes
        .min(u64::from(bound_w) * u64::from(bound_h) * 4);
    let pixels = {
        let _one = loop {
            match ONE_CHILD.try_lock() {
                Ok(guard) => break guard,
                Err(TryLockError::Poisoned(poisoned)) => break poisoned.into_inner(),
                Err(TryLockError::WouldBlock) => {
                    if cancel.load(Ordering::Relaxed) {
                        return Err(cancelled());
                    }
                    std::thread::sleep(POLL);
                }
            }
        };
        run_child(path, &absolute, request, budget.time, max_bytes, cancel)?
    };
    let (_, after) = open_regular(path)?;
    if after != before {
        return Err(DecodeError::Changed {
            path: path.to_owned(),
        });
    }
    picture(path, request, pixels, max_bytes)
}

/// ISO base media `ftyp` of a HEIF or AVIF image, or the JPEG XL signature:
/// the child is not asked to open anything else (a playlist, a script).
fn is_still_signature(head: &[u8]) -> bool {
    const BRANDS: [&[u8; 4]; 12] = [
        b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"hevm", b"hevs", b"mif1", b"msf1",
        b"avif", b"avis",
    ];
    if head.len() >= 12 && &head[4..8] == b"ftyp" {
        return BRANDS.iter().any(|brand| &head[8..12] == *brand);
    }
    head.starts_with(&[0xFF, 0x0A]) || head.starts_with(&[0, 0, 0, 0x0C, b'J', b'X', b'L', b' '])
}

#[cfg(test)]
thread_local! {
    /// A test's stand-in: a program and the arguments before `ffmpeg`'s own.
    static TEST_TOOL: std::cell::RefCell<Option<(PathBuf, Vec<OsString>)>> =
        const { std::cell::RefCell::new(None) };
}

fn tool() -> (PathBuf, Vec<OsString>) {
    #[cfg(test)]
    if let Some(tool) = TEST_TOOL.with(|tool| tool.borrow().clone()) {
        return tool;
    }
    (PathBuf::from(FFMPEG), Vec::new())
}

fn arguments(absolute: &Path, request: Request) -> Vec<OsString> {
    // `file:` and the whitelist keep a name like `concat:...` or `http://...`
    // from being read as a protocol or a playlist.
    let mut input = OsString::from("file:");
    input.push(absolute);
    let mut arguments: Vec<OsString> = [
        "-nostdin",
        "-v",
        "error",
        "-protocol_whitelist",
        "file",
        "-i",
    ]
    .map(OsString::from)
    .into();
    arguments.push(input);
    arguments.extend(
        [
            "-frames:v",
            "1",
            "-vf",
            &request.filter(),
            "-f",
            "image2pipe",
            "-c:v",
            "pam",
            "-pix_fmt",
            "rgba",
            "-",
        ]
        .map(OsString::from),
    );
    arguments
}

/// Starts the child and waits for it under the budget; returns its standard
/// output, never more than the header and `max_bytes` of pixels.
fn run_child(
    path: &Path,
    absolute: &Path,
    request: Request,
    time: Duration,
    max_bytes: u64,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, DecodeError> {
    let (program, leading) = tool();
    let child_error = |detail: String| DecodeError::Child {
        path: path.to_owned(),
        detail,
    };
    let mut child = match Command::new(&program)
        .args(leading)
        .args(arguments(absolute, request))
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(DecodeError::Unsupported {
                path: path.to_owned(),
                feature: "HEIC, AVIF and JXL stills (ffmpeg is not installed)",
            })
        }
        Err(error) => return Err(child_error(format!("cannot start ffmpeg: {error}"))),
    };
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let read_limit = (MAX_HEADER_BYTES as u64)
        .saturating_add(max_bytes)
        .saturating_add(1);
    let (sender, received) = mpsc::channel();
    let reader = std::thread::Builder::new()
        .name("image-external-read".to_owned())
        .spawn(move || {
            let mut bytes = Vec::new();
            if let Some(stdout) = stdout {
                let _ = stdout.take(read_limit).read_to_end(&mut bytes);
            }
            let _ = sender.send(bytes);
        });
    let errors = std::thread::Builder::new()
        .name("image-external-errors".to_owned())
        .spawn(move || {
            let mut text = Vec::new();
            if let Some(mut stderr) = stderr {
                text = last_bytes(&mut stderr, MAX_ERROR_BYTES as usize);
            }
            let text = String::from_utf8_lossy(&text).into_owned();
            text.lines().last().unwrap_or_default().trim().to_owned()
        });
    let (Ok(reader), Ok(errors)) = (reader, errors) else {
        stop(&mut child);
        return Err(child_error("no thread to read the child".to_owned()));
    };

    let started = Instant::now();
    let mut bytes: Option<Vec<u8>> = None;
    let outcome = loop {
        if cancel.load(Ordering::Relaxed) {
            stop(&mut child);
            break Err(DecodeError::Cancelled {
                path: path.to_owned(),
            });
        }
        if started.elapsed() > time {
            stop(&mut child);
            break Err(DecodeError::TimedOut {
                path: path.to_owned(),
                after: time,
            });
        }
        if let Some(rss) = resident_bytes(child.id()) {
            if rss > MAX_CHILD_RSS_BYTES {
                stop(&mut child);
                break Err(DecodeError::OverBudget {
                    path: path.to_owned(),
                    needed: rss,
                    budget: MAX_CHILD_RSS_BYTES,
                });
            }
        }
        if bytes.is_none() {
            bytes = received.try_recv().ok();
        }
        if bytes
            .as_ref()
            .is_some_and(|read| read.len() as u64 >= read_limit)
        {
            stop(&mut child);
            break Err(DecodeError::OverBudget {
                path: path.to_owned(),
                needed: read_limit,
                budget: max_bytes,
            });
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => std::thread::sleep(POLL),
            Err(error) => {
                stop(&mut child);
                break Err(child_error(format!("cannot wait for ffmpeg: {error}")));
            }
        }
    };
    // The child is gone either way, so both pipes are closed and the readers
    // end.
    let _ = reader.join();
    let detail = errors.join().unwrap_or_default();
    let status = outcome?;
    let bytes = match bytes {
        Some(bytes) => bytes,
        None => received.recv().unwrap_or_default(),
    };
    if bytes.len() as u64 >= read_limit {
        return Err(DecodeError::OverBudget {
            path: path.to_owned(),
            needed: read_limit,
            budget: max_bytes,
        });
    }
    if !status.success() {
        return Err(child_error(format!("ffmpeg failed ({status}): {detail}")));
    }
    Ok(bytes)
}

/// The last `keep` bytes `source` yields, the rest drained: the child's last
/// line is the error, whatever it printed before.
fn last_bytes(source: &mut impl Read, keep: usize) -> Vec<u8> {
    let mut tail: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match source.read(&mut chunk) {
            Ok(0) | Err(_) => return tail,
            Ok(read) => {
                tail.extend_from_slice(&chunk[..read]);
                if tail.len() > keep {
                    tail.drain(..tail.len() - keep);
                }
            }
        }
    }
}

fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// The child's resident set, from `/proc`; `None` once it is gone.
fn resident_bytes(pid: u32) -> Option<u64> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let kib = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))?
        .trim()
        .trim_end_matches("kB")
        .trim()
        .parse::<u64>()
        .ok()?;
    Some(kib.saturating_mul(1024))
}

/// Cuts the PAM (`P7`, RGBA, 8 bit) the child wrote into an opaque
/// [`Decoded`]; the size must be one the request allows, the length exact.
fn picture(
    path: &Path,
    request: Request,
    mut bytes: Vec<u8>,
    max_bytes: u64,
) -> Result<Decoded, DecodeError> {
    let bad = |what: &str| DecodeError::Child {
        path: path.to_owned(),
        detail: format!("unexpected output: {what}"),
    };
    let (width, height, offset) = parse_pam(&bytes).ok_or_else(|| bad("not an RGBA PAM"))?;
    let (bound_w, bound_h) = request.bound();
    let fits = match request {
        Request::Fit(..) | Request::Whole => width <= bound_w && height <= bound_h,
        Request::Cover(..) => width == bound_w && height == bound_h,
    };
    if width == 0 || height == 0 || !fits {
        return Err(bad("size"));
    }
    let needed = u64::from(width) * u64::from(height) * 4;
    if needed > max_bytes {
        return Err(DecodeError::OverBudget {
            path: path.to_owned(),
            needed,
            budget: max_bytes,
        });
    }
    if (bytes.len() - offset) as u64 != needed {
        return Err(bad("length"));
    }
    bytes.drain(..offset);
    for pixel in bytes.chunks_exact_mut(4) {
        let alpha = u32::from(pixel[3]);
        for (channel, bar) in pixel.iter_mut().zip(BAR_RGB) {
            let blended =
                (u32::from(*channel) * alpha + u32::from(bar) * (255 - alpha) + 127) / 255;
            *channel = u8::try_from(blended).unwrap_or(u8::MAX);
        }
        pixel[3] = u8::MAX;
    }
    Ok(Decoded {
        rgba: bytes,
        width,
        height,
        source_px: (width, height),
    })
}

/// `(width, height, offset of the first pixel)` of a PAM with four 8-bit
/// channels.
fn parse_pam(bytes: &[u8]) -> Option<(u32, u32, usize)> {
    let head = &bytes[..bytes.len().min(MAX_HEADER_BYTES)];
    let end = head.windows(7).position(|w| w == b"ENDHDR\n")? + 7;
    let text = std::str::from_utf8(&head[..end]).ok()?;
    let mut lines = text.lines();
    if lines.next()? != "P7" {
        return None;
    }
    let (mut width, mut height, mut depth, mut maxval) = (None, None, None, None);
    for line in lines {
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        let number = value.trim().parse::<u32>().ok();
        match key {
            "WIDTH" => width = number,
            "HEIGHT" => height = number,
            "DEPTH" => depth = number,
            "MAXVAL" => maxval = number,
            _ => {}
        }
    }
    (depth? == 4 && maxval? == 255).then_some((width?, height?, end))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;
    use std::sync::Arc;

    /// A private directory, removed when it goes out of scope.
    struct Dir(PathBuf);

    impl Dir {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let path = std::env::temp_dir().join(format!(
                "celestina-image-ext-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&path).expect("private directory");
            Self(path)
        }

        /// A HEIC-looking file (only its signature is read).
        fn heic(&self, name: &str) -> PathBuf {
            let path = self.0.join(name);
            std::fs::write(&path, b"\0\0\0\x18ftypheic\0\0\0\0heicmif1").expect("fixture");
            path
        }

        /// A stand-in `ffmpeg`: a script `sh` runs, so nothing is executed
        /// from a file this process just wrote.
        fn tool(&self, body: &str) {
            let script = self.0.join("fake.sh");
            std::fs::write(&script, format!("{body}\n")).expect("fake ffmpeg");
            TEST_TOOL.with(|tool| {
                *tool.borrow_mut() = Some((PathBuf::from("/bin/sh"), vec![script.into()]));
            });
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            TEST_TOOL.with(|tool| *tool.borrow_mut() = None);
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A 2x1 picture: one red and one translucent-white pixel.
    const PAM_2X1: &str = "printf 'P7\\nWIDTH 2\\nHEIGHT 1\\nDEPTH 4\\nMAXVAL 255\\nTUPLTYPE RGB_ALPHA\\nENDHDR\\n\\377\\0\\0\\377\\377\\377\\377\\0'";

    const FAST: Budget = Budget {
        time: Duration::from_secs(5),
        bytes: 1 << 20,
    };

    #[test]
    fn heic_decodes_through_one_child_at_a_time() {
        let dir = Dir::new();
        let log = dir.0.join("log");
        // `mkdir` fails when another child is inside: the overlap is logged.
        let body = format!(
            "mkdir '{lock}' || echo overlap >> '{log}'\nsleep 0.2\nrmdir '{lock}'\n{PAM_2X1}",
            lock = dir.0.join("lock").display(),
            log = log.display(),
        );
        dir.tool(&body);
        let first = dir.heic("a.heic");
        let single = decode(&first, (64, 64), FAST).expect("decodes");
        assert_eq!((single.width, single.height), (2, 1));
        // Red stays red; the transparent white pixel is composited over black.
        assert_eq!(single.rgba, [255, 0, 0, 255, 0, 0, 0, 255]);

        let program = TEST_TOOL.with(|tool| tool.borrow().clone());
        let workers: Vec<_> = (0..3)
            .map(|_| {
                let (program, first) = (program.clone(), first.clone());
                std::thread::spawn(move || {
                    TEST_TOOL.with(|tool| *tool.borrow_mut() = program);
                    decode(&first, (64, 64), FAST).is_ok()
                })
            })
            .collect();
        for worker in workers {
            assert!(worker.join().expect("worker"));
        }
        assert!(!log.exists(), "two children ran at once");
    }

    #[test]
    fn the_arguments_are_the_bounded_ffmpeg_call() {
        let dir = Dir::new();
        let args = dir.0.join("args");
        dir.tool(&format!(
            "printf '%s\\n' \"$@\" > '{}'\n{PAM_2X1}",
            args.display()
        ));
        let path = dir.heic("a.heic");
        decode(&path, (64, 48), FAST).expect("decodes");
        let text = std::fs::read_to_string(&args).expect("args");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines[..6],
            [
                "-nostdin",
                "-v",
                "error",
                "-protocol_whitelist",
                "file",
                "-i"
            ]
        );
        assert!(lines[6].starts_with("file:/") && lines[6].ends_with("a.heic"));
        assert_eq!(lines[7..9], ["-frames:v", "1"]);
        assert_eq!(
            lines[10],
            "scale=w=min(64\\,iw):h=min(48\\,ih):force_original_aspect_ratio=decrease"
        );
        assert_eq!(
            lines[11..],
            ["-f", "image2pipe", "-c:v", "pam", "-pix_fmt", "rgba", "-"]
        );
    }

    #[test]
    fn a_slow_child_is_killed_at_budget() {
        let dir = Dir::new();
        dir.tool("exec sleep 30");
        let path = dir.heic("a.heic");
        let started = Instant::now();
        let error = decode(
            &path,
            (64, 64),
            Budget {
                time: Duration::from_millis(300),
                bytes: 1 << 20,
            },
        )
        .expect_err("times out");
        assert!(matches!(error, DecodeError::TimedOut { .. }), "{error:?}");
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_cancelled_decode_kills_the_child() {
        let dir = Dir::new();
        dir.tool("exec sleep 30");
        let path = dir.heic("a.heic");
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&cancel);
        let canceller = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            flag.store(true, Ordering::Relaxed);
        });
        let started = Instant::now();
        let error = decode_cancellable(&path, (64, 64), FAST, &cancel).expect_err("cancelled");
        assert!(matches!(error, DecodeError::Cancelled { .. }), "{error:?}");
        assert!(started.elapsed() < Duration::from_secs(5));
        canceller.join().expect("canceller");
    }

    #[test]
    fn oversized_output_is_refused() {
        let dir = Dir::new();
        // A child that ignores the scale and streams far past the cap.
        dir.tool("exec yes");
        let path = dir.heic("a.heic");
        let started = Instant::now();
        let error = decode(
            &path,
            (64, 64),
            Budget {
                time: Duration::from_secs(5),
                bytes: 1 << 20,
            },
        )
        .expect_err("over budget");
        assert!(matches!(error, DecodeError::OverBudget { .. }), "{error:?}");
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "killed at the cap"
        );

        // A header that claims a picture larger than the request.
        dir.tool("printf 'P7\\nWIDTH 100\\nHEIGHT 100\\nDEPTH 4\\nMAXVAL 255\\nENDHDR\\n'");
        let error = decode(&path, (64, 64), FAST).expect_err("too big");
        assert!(matches!(error, DecodeError::Child { .. }), "{error:?}");
    }

    #[test]
    fn a_failing_child_or_a_wrong_file_is_an_error() {
        let dir = Dir::new();
        dir.tool("echo 'no decoder' >&2\nexit 3");
        let path = dir.heic("a.heic");
        let error = decode(&path, (64, 64), FAST).expect_err("fails");
        assert!(
            matches!(&error, DecodeError::Child { detail, .. } if detail.contains("no decoder")),
            "{error:?}"
        );
        // Not an image container: the child is never started.
        dir.tool(&format!("touch '{}'", dir.0.join("started").display()));
        let text = dir.0.join("b.heic");
        std::fs::write(&text, b"#EXTM3U\n#EXT-X-VERSION:3\n").expect("fixture");
        let error = decode(&text, (64, 64), FAST).expect_err("refused");
        assert!(
            matches!(error, DecodeError::UnsupportedFormat { .. }),
            "{error:?}"
        );
        assert!(!dir.0.join("started").exists());
    }

    #[test]
    fn the_error_is_the_last_line_of_a_noisy_child() {
        let dir = Dir::new();
        dir.tool(
            "i=0\nwhile [ $i -lt 40 ]; do echo \"warning $i: a long enough line to push the error out of the first 512 bytes\" >&2; i=$((i+1)); done\necho 'Error while decoding stream' >&2\nexit 1",
        );
        let path = dir.heic("a.heic");
        let error = decode(&path, (64, 64), FAST).expect_err("fails");
        assert!(
            matches!(&error, DecodeError::Child { detail, .. } if detail.ends_with("Error while decoding stream")),
            "{error:?}"
        );
    }

    #[test]
    fn a_whole_decode_asks_for_the_source_size_and_reports_it() {
        let dir = Dir::new();
        let args = dir.0.join("args");
        dir.tool(&format!(
            "printf '%s\\n' \"$@\" > '{}'\n{PAM_2X1}",
            args.display()
        ));
        let path = dir.heic("a.heic");
        let picture = decode_whole(&path, FAST).expect("decodes");
        assert_eq!((picture.width, picture.height), (2, 1));
        assert_eq!(picture.source_px, (2, 1));
        let text = std::fs::read_to_string(&args).expect("args");
        assert!(
            text.contains("scale=w=min(8193\\,iw):h=min(8193\\,ih)"),
            "{text}"
        );
        // The full-size picture of the editor: neither fitted nor small.
        let full = crate::decode_full_file(&path).expect("full");
        assert_eq!(full.source_px, (2, 1));
        assert_eq!(crate::measure_still_file(&path).expect("size"), (2, 1));
    }

    #[test]
    fn a_whole_decode_past_the_side_bound_is_refused_not_shrunk() {
        let dir = Dir::new();
        dir.tool("printf 'P7\\nWIDTH 8193\\nHEIGHT 1\\nDEPTH 4\\nMAXVAL 255\\nENDHDR\\n'; head -c 32772 /dev/zero");
        let path = dir.heic("a.heic");
        let error = crate::decode_full_file(&path).expect_err("refused");
        assert!(matches!(error, DecodeError::Dimensions { .. }), "{error:?}");
    }

    #[test]
    fn missing_ffmpeg_reports_unsupported() {
        let dir = Dir::new();
        TEST_TOOL.with(|tool| {
            *tool.borrow_mut() = Some((dir.0.join("no-such-ffmpeg"), Vec::new()));
        });
        let path = dir.heic("a.heic");
        let error = decode(&path, (64, 64), FAST).expect_err("missing");
        assert!(
            matches!(error, DecodeError::Unsupported { .. }),
            "{error:?}"
        );
    }

    #[test]
    fn thumbnails_and_covers_route_heic_to_the_child() {
        let dir = Dir::new();
        dir.tool(PAM_2X1);
        let path = dir.heic("a.heic");
        let thumb = crate::decode_thumbnail_file(&path, 128).expect("thumbnail");
        assert_eq!((thumb.width, thumb.height), (2, 1));
        let fitted = crate::decode_fitted_file(&path, (400, 300)).expect("fitted");
        assert_eq!((fitted.width, fitted.height), (2, 1));
        // A cover is exactly the tile; this stand-in writes another size.
        let error = crate::decode_cover_file(&path, (16, 16)).expect_err("size mismatch");
        assert!(matches!(error, DecodeError::Child { .. }), "{error:?}");
    }

    #[test]
    fn signatures_are_heif_avif_and_jxl_only() {
        assert!(is_still_signature(b"\0\0\0\x1cftypavif\0\0\0\0"));
        assert!(is_still_signature(b"\xFF\x0A\x01\x02"));
        assert!(is_still_signature(b"\0\0\0\x0cJXL \r\n\x87\n"));
        assert!(!is_still_signature(b"\0\0\0\x18ftypisom\0\0\0\0"));
        assert!(!is_still_signature(b"RIFF....WEBP"));
    }
}
