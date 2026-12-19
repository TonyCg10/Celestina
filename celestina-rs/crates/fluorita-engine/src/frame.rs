//! Keeping one frame of a film as a picture, and the trim track's strip of
//! stills.
//!
//! The rest of cutting time — trimming between two points, dropping a track —
//! needs a muxer, and this suite has none. Extracting a frame does not: the
//! backend already renders one to produce a poster, and the only difference
//! here is *which* frame and *where it lands*. So this is the part of the arc
//! that could be built honestly today, and it is built on the path that already
//! exists rather than on a second one.
//!
//! What comes out is a picture in the library's own terms: a PNG beside the
//! film, under a name the keep-both policy chose, at the film's own resolution.
//! It is then an ordinary image — which means F7's editor can crop it, annotate
//! it and redact it, and none of that had to be written twice.

use std::path::{Path, PathBuf};
use std::time::Duration;

use celestina_core::{atomic_file, CancellationToken};
use siderita_ops::{next_available, NameShape};

use crate::error::{EngineError, EngineResult};
use crate::instance::{wait_for_load, Instance, LoadOutcome};
use crate::source::SourceHandle;

/// How long one extraction may take before it is abandoned. A seek into a large
/// file and a single decode; a backend still working after this is one that is
/// not going to answer.
pub const DEFAULT_DEADLINE: Duration = Duration::from_secs(30);

/// The largest frame this will write, in pixels. A film is bounded by what a
/// decoder will produce, but the result lands in the person's own folder and a
/// ceiling belongs where the writing happens.
pub const MAX_FRAME_BYTES: u64 = 256 * 1024 * 1024;

/// One frame to keep.
pub struct FrameRequest<'a> {
    /// The film it comes from.
    pub source: &'a Path,
    /// Where in it. Clamped to the film by the backend itself: a position past
    /// the end simply produces the last frame rather than an error nobody can
    /// act on.
    pub at: Duration,
    /// The word the new picture's name is marked with — product copy, so the
    /// host owns it and the engine only places it.
    pub marker: &'a str,
    pub deadline: Duration,
}

/// What an extraction produced.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FrameExtracted {
    pub written: PathBuf,
    pub at: Duration,
}

/// Renders the frame at `at` and lands it beside the film.
///
/// # Errors
///
/// Refuses a relative source, an item the backend cannot decode, a frame past
/// [`MAX_FRAME_BYTES`], a cancellation, a deadline and any filesystem failure.
/// Nothing is written unless a frame really arrived.
pub fn extract(
    request: &FrameRequest<'_>,
    cancellation: &CancellationToken,
) -> EngineResult<FrameExtracted> {
    if cancellation.is_cancelled() {
        return Err(EngineError::Cancelled);
    }
    if !request.source.is_absolute() {
        return Err(EngineError::UnusableSource {
            path: request.source.to_path_buf(),
            reason: "a frame is taken from an absolute path",
        });
    }

    let staging = staging_directory(request.source)?;
    let rendered = render(request, &staging, cancellation);
    let outcome = rendered.and_then(|path| {
        let bytes = std::fs::read(&path).map_err(|source| EngineError::Io {
            operation: "reading the extracted frame",
            path: path.clone(),
            source,
        })?;
        if bytes.len() as u64 > MAX_FRAME_BYTES {
            return Err(EngineError::OverBudget {
                what: "the extracted frame",
                limit: MAX_FRAME_BYTES,
                actual: bytes.len() as u64,
            });
        }
        Ok(bytes)
    });
    // The staging directory goes whatever happened: a failed extraction must
    // not leave a temporary tree behind in the cache.
    let _ = std::fs::remove_dir_all(&staging);
    let bytes = outcome?;

    let destination = destination_for(request)?;
    // A person's file beside the film: it takes the film's permission bits, and
    // a name that appeared since the free-name search is refused rather than
    // overwritten. `Published` only says whether the directory sync held too.
    let _published =
        atomic_file::land_media(&destination, &bytes, request.source).map_err(|source| {
            EngineError::Landing {
                operation: "writing the extracted frame",
                source,
            }
        })?;

    Ok(FrameExtracted {
        written: destination,
        at: request.at,
    })
}

/// The name the frame takes: the film's own, marked, as a PNG.
///
/// The extension is put on the candidate *before* the free-name search, for the
/// reason the edit path had to learn: searching under one extension and writing
/// another is how a keep-both policy overwrites the file it exists to protect.
fn destination_for(request: &FrameRequest<'_>) -> EngineResult<PathBuf> {
    let directory = request
        .source
        .parent()
        .ok_or_else(|| EngineError::UnusableSource {
            path: request.source.to_path_buf(),
            reason: "a film has a parent directory",
        })?;
    let name = request
        .source
        .file_name()
        .ok_or_else(|| EngineError::UnusableSource {
            path: request.source.to_path_buf(),
            reason: "a film has a name",
        })?;
    let target = Path::new(name).with_extension("png");
    Ok(next_available(
        directory,
        target.as_os_str(),
        request.marker,
        NameShape::File,
    ))
}

fn staging_directory(source: &Path) -> EngineResult<PathBuf> {
    let root = celestina_core::xdg::cache_home()
        .ok_or_else(|| EngineError::UnusableSource {
            path: source.to_path_buf(),
            reason: "no cache directory to render into",
        })?
        .join("fluorita")
        .join("frames");
    let unique = root.join(format!("{}", std::process::id()));
    std::fs::create_dir_all(&unique).map_err(|source| EngineError::Io {
        operation: "preparing the frame staging directory",
        path: unique.clone(),
        source,
    })?;
    Ok(unique)
}

fn render(
    request: &FrameRequest<'_>,
    staging: &Path,
    cancellation: &CancellationToken,
) -> EngineResult<PathBuf> {
    let handle = SourceHandle::open(request.source)?;
    let outdir = staging
        .to_str()
        .ok_or_else(|| EngineError::UnusableSource {
            path: staging.to_path_buf(),
            reason: "the cache path is not valid UTF-8",
        })?;
    let start = format!("{:.3}", request.at.as_secs_f64());

    let instance = Instance::new(&[
        ("vo", "image"),
        ("vo-image-format", "png"),
        ("vo-image-outdir", outdir),
        ("ao", "null"),
        ("audio", "no"),
        ("frames", "1"),
        ("start", &start),
        // No scale filter, unlike a poster: this is the picture a person keeps,
        // so it comes out at the size the film really is.
        ("hwdec", "no"),
    ])?;
    let client = instance.client()?;
    instance.load(&handle)?;

    match wait_for_load(&client, request.deadline, cancellation, request.source)? {
        LoadOutcome::Loaded => {}
        LoadOutcome::Ended(reason) => {
            return Err(EngineError::Undecodable {
                path: request.source.to_path_buf(),
                detail: format!("nothing to extract ({reason:?})"),
            })
        }
    }
    wait_for_frame(&instance, &client, request, cancellation)?;

    first_png(staging).ok_or_else(|| EngineError::Undecodable {
        path: request.source.to_path_buf(),
        detail: "the backend produced no frame".to_owned(),
    })
}

/// Waits for the single frame to be written. The backend reports end-of-file
/// once it has rendered it, and goes idle when it has nothing queued — with
/// `frames=1` either of those means the picture is on disk.
fn wait_for_frame(
    instance: &Instance,
    client: &libmpv2::Mpv,
    request: &FrameRequest<'_>,
    cancellation: &CancellationToken,
) -> EngineResult<()> {
    let started = std::time::Instant::now();
    while started.elapsed() < request.deadline {
        if cancellation.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        match client.wait_event(0.1) {
            Some(Ok(libmpv2::events::Event::EndFile(_) | libmpv2::events::Event::Shutdown)) => {
                return Ok(())
            }
            Some(Err(source)) => {
                return Err(EngineError::Backend {
                    operation: "wait for the extracted frame",
                    source,
                })
            }
            _ => {}
        }
        if instance.optional_bool("idle-active").unwrap_or(false) {
            return Ok(());
        }
    }
    Err(EngineError::TimedOut {
        operation: "extracting a frame",
        after: request.deadline,
    })
}

fn first_png(directory: &Path) -> Option<PathBuf> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(directory)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "png"))
        .collect();
    entries.sort();
    entries.into_iter().next()
}

/// The most bytes a strip of stills may take, all stills together.
pub const MAX_STILLS_BYTES: u64 = 64 * 1024 * 1024;

/// How long the `ffmpeg` child making a strip may run before it is killed.
pub const STILLS_DEADLINE: Duration = Duration::from_secs(30);

/// How often the stills worker looks at the child and the cancellation.
const STILLS_POLL: Duration = Duration::from_millis(25);

/// The most of the child's standard error kept for a failure's detail.
const MAX_ERROR_BYTES: u64 = 4096;

/// One still of a film: RGBA8, rows top to bottom, `width * height * 4`
/// bytes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// The child that makes stills: `ffmpeg` on `PATH` (ADR 0009), or a test's
/// stand-in.
pub(crate) struct Tool {
    pub(crate) program: PathBuf,
}

/// What one strip asks of the child: how many stills, their size, and the
/// film's length they spread over.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct StillsPlan {
    pub(crate) count: usize,
    pub(crate) width: u32,
    pub(crate) height: u32,
    duration: Duration,
}

impl StillsPlan {
    /// Stills `height` px tall in the film's aspect `source` (w, h).
    ///
    /// # Errors
    ///
    /// [`EngineError::OverBudget`] past [`MAX_STILLS_BYTES`].
    pub(crate) fn new(
        count: usize,
        height: u32,
        source: (u32, u32),
        duration: Duration,
    ) -> EngineResult<Self> {
        let width = (u64::from(height) * u64::from(source.0))
            .checked_div(u64::from(source.1))
            .unwrap_or(0)
            .max(1);
        let actual = u64::try_from(count)
            .unwrap_or(u64::MAX)
            .saturating_mul(width)
            .saturating_mul(u64::from(height))
            .saturating_mul(4);
        let width = u32::try_from(width).unwrap_or(u32::MAX);
        if actual > MAX_STILLS_BYTES || width == u32::MAX {
            return Err(EngineError::OverBudget {
                what: "the stills",
                limit: MAX_STILLS_BYTES,
                actual,
            });
        }
        Ok(Self {
            count,
            width,
            height,
            duration,
        })
    }

    /// Bytes of one still; within the cap, so it fits a `usize`.
    fn frame_bytes(&self) -> usize {
        self.width as usize * self.height as usize * 4
    }

    fn arguments(&self, source: &Path) -> Vec<std::ffi::OsString> {
        let mut input = std::ffi::OsString::from("file:");
        input.push(source.as_os_str());
        // A rational rate in milliseconds: `count` stills spread over the
        // whole film, without a float the filter could round.
        let millis = self.duration.as_millis().max(1);
        let filter = format!(
            "fps={}/{millis},scale={}:{}",
            self.count.saturating_mul(1000),
            self.width,
            self.height
        );
        [
            "-nostdin".into(),
            "-hide_banner".into(),
            "-loglevel".into(),
            "error".into(),
            "-i".into(),
            input,
            "-an".into(),
            "-sn".into(),
            "-vf".into(),
            filter.into(),
            "-frames:v".into(),
            self.count.to_string().into(),
            "-f".into(),
            "rawvideo".into(),
            "-pix_fmt".into(),
            "rgba".into(),
            "pipe:1".into(),
        ]
        .into()
    }
}

/// `count` stills of the film at `path`, `height` px tall, spread over its
/// length: the trim track's strip. Fewer come back from a film too short to
/// hold them.
///
/// # Errors
///
/// Refuses a relative path, a cancellation, a film without a picture or a
/// length, a strip past [`MAX_STILLS_BYTES`], a child that is missing, fails
/// or outlives [`STILLS_DEADLINE`].
pub fn stills(
    path: &Path,
    count: usize,
    height: u32,
    cancel: &CancellationToken,
) -> EngineResult<Vec<Rgba>> {
    if cancel.is_cancelled() {
        return Err(EngineError::Cancelled);
    }
    if !path.is_absolute() {
        return Err(EngineError::UnusableSource {
            path: path.to_path_buf(),
            reason: "stills are taken from an absolute path",
        });
    }
    if count == 0 || height == 0 {
        return Ok(Vec::new());
    }
    let report = crate::probe::probe(path, crate::backend::ProbeBudget::conservative(), cancel)?;
    let undecodable = |detail: &str| EngineError::Undecodable {
        path: path.to_path_buf(),
        detail: detail.to_owned(),
    };
    let source = match (report.width, report.height) {
        (Some(width), Some(height)) if report.has_moving_video() && width > 0 && height > 0 => {
            (width, height)
        }
        _ => return Err(undecodable("no moving picture to take stills from")),
    };
    let duration = report
        .metadata
        .duration
        .filter(|duration| !duration.is_zero())
        .ok_or_else(|| undecodable("no length to spread stills over"))?;
    let plan = StillsPlan::new(count, height, source, duration)?;
    let tool = Tool {
        program: PathBuf::from(fluorita_core::trim::PROGRAM),
    };
    stills_from(&tool, path, &plan, cancel)
}

/// Runs `tool` for `plan` and cuts its standard output into stills. The
/// output is read only up to one byte past the plan: a child that writes
/// more is killed and refused.
pub(crate) fn stills_from(
    tool: &Tool,
    source: &Path,
    plan: &StillsPlan,
    cancel: &CancellationToken,
) -> EngineResult<Vec<Rgba>> {
    use std::io::Read;
    use std::process::{Command, Stdio};

    let spawn_error = |source: std::io::Error| EngineError::Io {
        operation: "starting ffmpeg for stills",
        path: tool.program.clone(),
        source,
    };
    let mut child = Command::new(&tool.program)
        .args(plan.arguments(source))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(spawn_error)?;
    let expected = plan.frame_bytes() * plan.count;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (sender, received) = std::sync::mpsc::channel();
    let reader = std::thread::Builder::new()
        .name("fluorita-stills-read".to_owned())
        .spawn(move || {
            let mut bytes = Vec::new();
            if let Some(stdout) = stdout {
                let limit = u64::try_from(expected)
                    .unwrap_or(u64::MAX)
                    .saturating_add(1);
                let _ = stdout.take(limit).read_to_end(&mut bytes);
            }
            let _ = sender.send(bytes);
        });
    let errors = std::thread::Builder::new()
        .name("fluorita-stills-errors".to_owned())
        .spawn(move || {
            let mut text = String::new();
            if let Some(stderr) = stderr {
                let mut bounded = stderr.take(MAX_ERROR_BYTES);
                let _ = bounded.read_to_string(&mut text);
                let _ = std::io::copy(&mut bounded.into_inner(), &mut std::io::sink());
            }
            text.lines().last().unwrap_or_default().trim().to_owned()
        });
    let (Ok(reader), Ok(errors)) = (reader, errors) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(spawn_error(std::io::Error::other(
            "no thread to read the child",
        )));
    };
    let stop = |child: &mut std::process::Child, error: EngineError| {
        let _ = child.kill();
        let _ = child.wait();
        Err(error)
    };

    let started = std::time::Instant::now();
    let mut bytes = None;
    let outcome = loop {
        if cancel.is_cancelled() {
            break stop(&mut child, EngineError::Cancelled);
        }
        if started.elapsed() > STILLS_DEADLINE {
            break stop(
                &mut child,
                EngineError::TimedOut {
                    operation: "taking stills",
                    after: STILLS_DEADLINE,
                },
            );
        }
        if bytes.is_none() {
            bytes = received.try_recv().ok();
        }
        if let Some(read) = &bytes {
            if read.len() > expected {
                let actual = read.len() as u64;
                break stop(
                    &mut child,
                    EngineError::OverBudget {
                        what: "the stills",
                        limit: expected as u64,
                        actual,
                    },
                );
            }
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => std::thread::sleep(STILLS_POLL),
            Err(error) => break stop(&mut child, spawn_error(error)),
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
    if bytes.len() > expected {
        return Err(EngineError::OverBudget {
            what: "the stills",
            limit: expected as u64,
            actual: bytes.len() as u64,
        });
    }
    let undecodable = |detail: String| EngineError::Undecodable {
        path: source.to_path_buf(),
        detail,
    };
    if !status.success() {
        return Err(undecodable(format!("ffmpeg failed ({status}): {detail}")));
    }
    let stills: Vec<Rgba> = bytes
        .chunks_exact(plan.frame_bytes())
        .map(|pixels| Rgba {
            width: plan.width,
            height: plan.height,
            pixels: pixels.to_vec(),
        })
        .collect();
    if stills.is_empty() {
        return Err(undecodable("ffmpeg wrote no still".to_owned()));
    }
    Ok(stills)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use celestina_core::CancellationToken;

    use super::{destination_for, extract, stills_from, FrameRequest, StillsPlan, Tool};
    use crate::error::EngineError;

    fn request<'a>(source: &'a Path, at: Duration) -> FrameRequest<'a> {
        FrameRequest {
            source,
            at,
            marker: "fotograma",
            deadline: Duration::from_secs(5),
        }
    }

    fn directory(label: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "fluorita-frame-{label}-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("test directory");
        path
    }

    #[test]
    fn the_frame_takes_the_films_name_as_a_png_and_never_overwrites_one() {
        let directory = directory("naming");
        let source = directory.join("clip.mkv");
        std::fs::write(&source, b"not really a film").expect("test file");

        assert_eq!(
            destination_for(&request(&source, Duration::ZERO)).expect("a destination"),
            directory.join("clip (fotograma).png")
        );

        std::fs::write(directory.join("clip (fotograma).png"), b"an earlier frame")
            .expect("test file");
        assert_eq!(
            destination_for(&request(&source, Duration::ZERO)).expect("a destination"),
            directory.join("clip (fotograma 2).png"),
            "a second frame must not overwrite the first"
        );

        std::fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn a_cancelled_or_relative_request_never_starts_the_backend() {
        let cancellation = CancellationToken::new();
        cancellation.cancel();
        let failure = extract(
            &request(Path::new("/m/clip.mkv"), Duration::ZERO),
            &cancellation,
        )
        .expect_err("cancelled");
        assert!(matches!(failure, EngineError::Cancelled));

        let relative = extract(
            &request(Path::new("clip.mkv"), Duration::ZERO),
            &CancellationToken::new(),
        )
        .expect_err("refused");
        assert!(matches!(relative, EngineError::UnusableSource { .. }));
    }

    #[test]
    fn a_file_that_is_not_a_film_leaves_nothing_behind() {
        let directory = directory("undecodable");
        let source = directory.join("clip.mkv");
        std::fs::write(&source, b"not really a film").expect("test file");

        let failure = extract(&request(&source, Duration::ZERO), &CancellationToken::new())
            .expect_err("the backend cannot decode this");
        // Which refusal it is depends on where the backend gives up — it
        // reports a rejected load as a backend error and a file it opened but
        // could not use as undecodable. What matters is that it refused rather
        // than writing something, and that nothing survived the attempt.
        assert!(
            !matches!(failure, EngineError::Cancelled),
            "unexpected: {failure:?}"
        );
        assert!(
            !directory.join("clip (fotograma).png").exists(),
            "a failed extraction must not leave a picture"
        );

        std::fs::remove_dir_all(&directory).ok();
    }

    /// A stand-in `ffmpeg`: a shell script that writes its arguments beside
    /// itself and then runs `body`.
    fn fake_tool(directory: &Path, body: &str) -> Tool {
        use std::os::unix::fs::PermissionsExt;
        let program = directory.join("ffmpeg");
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n{body}\n",
            directory.join("args").display()
        );
        std::fs::write(&program, script).expect("fake ffmpeg");
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))
            .expect("executable");
        Tool { program }
    }

    #[test]
    fn stills_are_bounded_and_cancellable() {
        let directory = directory("stills");
        let film = Path::new("/m/clip.mkv");
        // Three 4×2 stills of a 2 s film.
        let plan = StillsPlan::new(3, 2, (640, 320), Duration::from_secs(2))
            .expect("a plan within the budget");
        assert_eq!((plan.width, plan.height), (4, 2));
        let frame = 4 * 2 * 4;

        let tool = fake_tool(&directory, &format!("head -c {} /dev/zero", frame * 3));
        let stills =
            stills_from(&tool, film, &plan, &CancellationToken::new()).expect("three whole stills");
        assert_eq!(stills.len(), 3);
        assert!(stills
            .iter()
            .all(|still| (still.width, still.height, still.pixels.len()) == (4, 2, frame)));
        let args = std::fs::read_to_string(directory.join("args")).expect("arguments");
        for expected in [
            "-nostdin",
            "fps=3000/2000,scale=4:2",
            "rawvideo",
            "rgba",
            "pipe:1",
        ] {
            assert!(args.contains(expected), "missing {expected} in {args}");
        }

        let endless = fake_tool(&directory, "exec cat /dev/zero");
        let failure = stills_from(&endless, film, &plan, &CancellationToken::new())
            .expect_err("more than three stills is refused");
        assert!(
            matches!(failure, EngineError::OverBudget { .. }),
            "{failure:?}"
        );

        let stalled = fake_tool(&directory, "exec sleep 30");
        let cancellation = CancellationToken::new();
        let cancel = cancellation.clone();
        let canceller = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            cancel.cancel();
        });
        let started = std::time::Instant::now();
        let failure = stills_from(&stalled, film, &plan, &cancellation).expect_err("cancelled");
        assert!(matches!(failure, EngineError::Cancelled), "{failure:?}");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the child was killed"
        );
        canceller.join().expect("canceller");

        assert!(
            StillsPlan::new(100_000, 4096, (4096, 1), Duration::from_secs(2)).is_err(),
            "a plan past the byte cap never starts a child"
        );

        std::fs::remove_dir_all(&directory).ok();
    }
}
