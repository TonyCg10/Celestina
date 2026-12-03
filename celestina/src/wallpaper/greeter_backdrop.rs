//! The shell's export of the greeter's backdrop (CEL-I-021, spec §5.4): the
//! blurred thumbnails of the wallpaper, written as a lock bundle file that
//! `celestina-greeter` reads as the picture behind its card.
//!
//! The bytes come from the lock's own builder
//! ([`crate::lock::bundle::with_thumbnails`], failures 0, offset unknown: the
//! greeter has its own clock) and the codec of `celestina-lock-proto`.
//!
//! # Why not `atomic_file::replace`
//!
//! The directory's parent, `/var/lib/celestina-greeter`, belongs to the user
//! `greeter`, who can rename `backdrop` and put a symbolic link in its place.
//! `atomic_file::replace` creates missing directories and follows links, so a
//! link would send the shell's write anywhere the author can write. This
//! module never creates a directory, opens the parent and then the directory
//! without following a link, checks the directory's owner and mode on the
//! descriptor it holds (the group and others cannot write there), and does
//! every later step relative to that descriptor. The temporary file's name
//! carries the process id, a counter and the clock; `O_EXCL | O_NOFOLLOW`
//! makes a guess useless, and nobody but the author can write in the
//! directory. The directory is setgid (mode `2750`), so the file takes the
//! group `greeter` without a `fchown`, which the author could not do.
//!
//! # Threads
//!
//! [`Exporter::kick`] runs on the loop's thread and costs one atomic compare
//! while nothing changed. The encoding, the file and every wait run on the
//! exporter's own worker: kicks coalesce (only the newest state survives),
//! identical bytes are not written twice, and there is at most one write per
//! second. The worker ends when the exporter drops its sender.
#![forbid(unsafe_code)]

use std::collections::HashSet;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use celestina_lock_proto::{encode, MAX_FILE_BYTES};
use rustix::fs::{fchmod, fstat, fsync, openat, renameat, unlinkat, AtFlags, Mode, OFlags};

use crate::lock::bundle::with_thumbnails;
use crate::wallpaper::thumbnail::ThumbnailStore;

/// The directory the shell writes into (install step 5, mode `2750`, owned by
/// the author, group `greeter`).
pub const BACKDROP_DIR: &str = "/var/lib/celestina-greeter/backdrop";
/// The bundle's file name inside it; the greeter reads this name.
pub const FILE_NAME: &str = "backdrop.clkb";
/// The variable that turns the export off, read once like the brightness
/// switches: `0` or `false` (any case, blanks around) forbids it. Nests, the
/// smoke and the rehearsals set it, so no nested shell writes the real file.
pub const BACKDROP_ENABLED_VAR: &str = "CELESTINA_GREETER_BACKDROP";
/// The least time between two writes.
pub const MIN_INTERVAL: Duration = Duration::from_secs(1);

/// Why the export did nothing (or stopped).
#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    /// The directory does not exist: the install's step 5 was not run.
    #[error("the backdrop directory {dir} does not exist")]
    NotSetUp {
        /// The directory.
        dir: String,
    },
    /// The directory is a link, not a directory, or not the author's and
    /// closed to others.
    #[error("the backdrop directory {dir} is refused: {why}")]
    Refused {
        /// The directory.
        dir: String,
        /// What is wrong with it.
        why: &'static str,
    },
    /// The bundle is over the format's limit.
    #[error("the backdrop bundle is {0} bytes, over the format's limit")]
    TooLarge(usize),
    /// The file could not be written, synced or renamed.
    #[error("cannot write the backdrop in {dir} ({step})")]
    Io {
        /// The directory.
        dir: String,
        /// The step that failed.
        step: &'static str,
        /// The cause.
        #[source]
        source: io::Error,
    },
}

/// The reasons a log line is written for, once each per run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Reason {
    NotSetUp,
    Refused,
    TooLarge,
    Io,
}

impl ExportError {
    fn reason(&self) -> Reason {
        match self {
            Self::NotSetUp { .. } => Reason::NotSetUp,
            Self::Refused { .. } => Reason::Refused,
            Self::TooLarge(_) => Reason::TooLarge,
            Self::Io { .. } => Reason::Io,
        }
    }
}

/// Logs each reason once, then stays quiet.
#[derive(Debug, Default)]
pub struct Reporter {
    seen: HashSet<Reason>,
    logged: u32,
}

impl Reporter {
    /// Logs `error` unless its reason was logged before.
    pub fn report(&mut self, error: &ExportError) {
        if !self.seen.insert(error.reason()) {
            return;
        }
        self.logged += 1;
        let cause = std::error::Error::source(error).map(ToString::to_string);
        if matches!(error, ExportError::NotSetUp { .. }) {
            tracing::info!(%error, "greeter backdrop: not set up, nothing exported");
        } else {
            tracing::warn!(%error, cause = cause.as_deref().unwrap_or(""), "greeter backdrop: not exported");
        }
    }

    /// How many lines were written.
    #[must_use]
    pub fn logged(&self) -> u32 {
        self.logged
    }
}

fn io_error(dir: &Path, step: &'static str, errno: rustix::io::Errno) -> ExportError {
    ExportError::Io {
        dir: dir.display().to_string(),
        step,
        source: io::Error::from(errno),
    }
}

/// Writes `bytes` as `FILE_NAME` inside `dir` (see the module docs for the
/// steps). `expected_uid` and `expected_gid` are the shell's effective user
/// and group: the owner the directory must have, and the group a directory
/// of another group must hand to new files by being setgid (the author is not
/// a member of `greeter`, so the file cannot be given that group by `fchown`).
///
/// # Errors
///
/// [`ExportError`]: the directory is missing, refused (a link, another owner,
/// writable by group or others), the bundle is too large, or a step failed;
/// nothing is left behind except what the failing step could not remove.
pub fn export_to(
    dir: &Path,
    bytes: &[u8],
    expected_uid: u32,
    expected_gid: u32,
) -> Result<(), ExportError> {
    let shown = dir.display().to_string();
    let refuse = |why| ExportError::Refused {
        dir: shown.clone(),
        why,
    };
    if u64::try_from(bytes.len()).map_or(true, |len| len > MAX_FILE_BYTES) {
        return Err(ExportError::TooLarge(bytes.len()));
    }
    let (Some(parent), Some(leaf)) = (dir.parent(), dir.file_name()) else {
        return Err(refuse("it has no parent"));
    };
    let open_dir = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    // The parent belongs to `greeter`: open it without following a link, then
    // the directory relative to it, so a link swapped in at either step fails.
    let parent_fd = rustix::fs::open(parent, open_dir, Mode::empty())
        .map_err(|errno| open_error(dir, errno))?;
    let dirfd = openat(&parent_fd, leaf, open_dir, Mode::empty())
        .map_err(|errno| open_error(dir, errno))?;
    drop(parent_fd);
    let stat = fstat(&dirfd).map_err(|errno| io_error(dir, "stat the directory", errno))?;
    if stat.st_uid != expected_uid {
        return Err(refuse("it is not owned by the shell's user"));
    }
    if stat.st_mode & 0o022 != 0 {
        return Err(refuse("it is writable by its group or by others"));
    }
    if stat.st_gid != expected_gid && stat.st_mode & 0o2000 == 0 {
        return Err(refuse(
            "it is not setgid, so the file would not get the greeter's group",
        ));
    }
    let name = temporary_name();
    let file = openat(
        &dirfd,
        name.as_str(),
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::from_raw_mode(0o640),
    )
    .map_err(|errno| io_error(dir, "create the temporary file", errno))?;
    let outcome = fill_and_publish(dir, &dirfd, &file, &name, bytes, stat.st_gid);
    if outcome.is_err() {
        // Best effort: the file may be gone already.
        let _ = unlinkat(&dirfd, name.as_str(), AtFlags::empty());
    }
    outcome?;
    fsync(&dirfd).map_err(|errno| io_error(dir, "sync the directory", errno))
}

fn open_error(dir: &Path, errno: rustix::io::Errno) -> ExportError {
    use rustix::io::Errno;
    let shown = dir.display().to_string();
    match errno {
        Errno::NOENT => ExportError::NotSetUp { dir: shown },
        Errno::LOOP => ExportError::Refused {
            dir: shown,
            why: "it is a symbolic link",
        },
        Errno::NOTDIR => ExportError::Refused {
            dir: shown,
            why: "it is not a directory",
        },
        errno => io_error(dir, "open the directory", errno),
    }
}

fn fill_and_publish(
    dir: &Path,
    dirfd: &rustix::fd::OwnedFd,
    file: &rustix::fd::OwnedFd,
    name: &str,
    bytes: &[u8],
    dir_gid: u32,
) -> Result<(), ExportError> {
    // The mode the greeter needs whatever the umask says: group read, no
    // other access.
    fchmod(file, Mode::from_raw_mode(0o640))
        .map_err(|errno| io_error(dir, "set the file's mode", errno))?;
    let own = fstat(file).map_err(|errno| io_error(dir, "stat the file", errno))?;
    // Created in a setgid directory (or one of the caller's own group) the
    // file already has the directory's group; anything else is refused.
    if own.st_gid != dir_gid {
        return Err(ExportError::Refused {
            dir: dir.display().to_string(),
            why: "the new file did not get the directory's group",
        });
    }
    let mut written = 0usize;
    while written < bytes.len() {
        match rustix::io::write(file, &bytes[written..]) {
            Ok(0) => {
                return Err(ExportError::Io {
                    dir: dir.display().to_string(),
                    step: "write the file",
                    source: io::Error::from(io::ErrorKind::WriteZero),
                })
            }
            Ok(count) => written += count,
            Err(rustix::io::Errno::INTR) => {}
            Err(errno) => return Err(io_error(dir, "write the file", errno)),
        }
    }
    fsync(file).map_err(|errno| io_error(dir, "sync the file", errno))?;
    renameat(dirfd, name, dirfd, FILE_NAME)
        .map_err(|errno| io_error(dir, "rename the file into place", errno))
}

/// A name nobody else is likely to make; `O_EXCL` settles the rest.
fn temporary_name() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.subsec_nanos());
    format!(
        ".{FILE_NAME}.{}.{}.{nanos:08x}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

/// Whether the value of [`BACKDROP_ENABLED_VAR`] allows the export: absent,
/// empty or anything but `0`/`false` allows it.
fn export_allowed_by(value: Option<&str>) -> bool {
    crate::providers::brightness::switch_allows(value)
}

/// Whether the export is allowed in this process, read once.
#[must_use]
pub fn export_allowed() -> bool {
    static ALLOWED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ALLOWED.get_or_init(|| {
        let allowed = export_allowed_by(std::env::var(BACKDROP_ENABLED_VAR).ok().as_deref());
        if !allowed {
            tracing::info!("greeter backdrop: {BACKDROP_ENABLED_VAR} forbids the export");
        }
        allowed
    })
}

/// The bundle for the store's thumbnails as the greeter reads it: no prior
/// failures, the offset unknown (the greeter has its own clock). `None` when
/// the store gives no block: a bundle without pictures would replace a good
/// file (the previous run's) with a black screen, so nothing is exported.
#[must_use]
pub fn bundle_bytes(store: &ThumbnailStore) -> Option<Vec<u8>> {
    let bundle = with_thumbnails(0, None, store);
    (!bundle.outputs.is_empty()).then(|| encode(&bundle))
}

/// The worker's loop; `produce` makes the newest bytes, `sink` writes them.
/// A message is a request to look again: a burst is one look, nothing and
/// identical bytes are not passed on, two passes are at least `interval` apart.
fn spawn_worker<P, S>(
    mut produce: P,
    mut sink: S,
    interval: Duration,
) -> (Sender<()>, JoinHandle<()>)
where
    P: FnMut() -> Option<Vec<u8>> + Send + 'static,
    S: FnMut(&[u8]) -> bool + Send + 'static,
{
    let (tx, rx) = mpsc::channel::<()>();
    let worker = std::thread::spawn(move || {
        let mut last_pass: Option<Instant> = None;
        let mut last_bytes: Option<Vec<u8>> = None;
        while rx.recv().is_ok() {
            if let Some(at) = last_pass {
                loop {
                    let left = interval.saturating_sub(at.elapsed());
                    if left.is_zero() {
                        break;
                    }
                    match rx.recv_timeout(left) {
                        Ok(()) | Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
            }
            while rx.try_recv().is_ok() {}
            let Some(bytes) = produce() else {
                continue;
            };
            if last_bytes.as_deref() == Some(bytes.as_slice()) {
                continue;
            }
            // A failed write is not remembered: the next request, with the
            // same bytes, tries again (no timer: no retry loop).
            if sink(&bytes) {
                last_pass = Some(Instant::now());
                last_bytes = Some(bytes);
            }
        }
    });
    (tx, worker)
}

/// The export's handle on the loop's thread.
#[derive(Debug)]
pub struct Exporter {
    store: ThumbnailStore,
    /// The store's version at the last request.
    seen: AtomicU64,
    tx: Option<Sender<()>>,
    worker: Option<JoinHandle<()>>,
}

impl Exporter {
    /// Starts the worker for the real directory and asks for the first write.
    #[must_use]
    pub fn spawn(store: &ThumbnailStore) -> Self {
        let source = store.clone();
        let uid = rustix::process::geteuid().as_raw();
        let gid = rustix::process::getegid().as_raw();
        let mut reporter = Reporter::default();
        Self::with_sink(
            store,
            move || bundle_bytes(&source),
            move |bytes: &[u8]| match export_to(Path::new(BACKDROP_DIR), bytes, uid, gid) {
                Ok(()) => true,
                Err(error) => {
                    reporter.report(&error);
                    false
                }
            },
            MIN_INTERVAL,
        )
    }

    fn with_sink<P, S>(store: &ThumbnailStore, produce: P, sink: S, interval: Duration) -> Self
    where
        P: FnMut() -> Option<Vec<u8>> + Send + 'static,
        S: FnMut(&[u8]) -> bool + Send + 'static,
    {
        let (tx, worker) = spawn_worker(produce, sink, interval);
        let exporter = Self {
            store: store.clone(),
            seen: AtomicU64::new(u64::MAX),
            tx: Some(tx),
            worker: Some(worker),
        };
        exporter.kick();
        exporter
    }

    /// Asks for a write when the store changed since the last ask; one atomic
    /// read otherwise.
    pub fn kick(&self) {
        let now = self.store.version();
        if self.seen.swap(now, Ordering::AcqRel) != now {
            if let Some(tx) = &self.tx {
                // The worker only ends after the sender is gone.
                let _ = tx.send(());
            }
        }
    }
}

impl Drop for Exporter {
    fn drop(&mut self) {
        // Dropping the sender ends the worker, which may be mid-write.
        self.tx = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use celestina_lock_proto::{decode, FileMeta, Status};
    use std::ffi::OsStr;
    use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    use crate::wallpaper::thumbnail::{derive, Thumbnail};

    fn gid() -> u32 {
        rustix::process::getegid().as_raw()
    }

    fn uid() -> u32 {
        rustix::process::geteuid().as_raw()
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "cel-i-021-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        dir
    }

    fn backdrop_dir(root: &Path) -> PathBuf {
        let dir = root.join("backdrop");
        std::fs::create_dir(&dir).expect("dir");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o750)).expect("mode");
        dir
    }

    fn thumbnail() -> Thumbnail {
        use crate::wallpaper::decode::Decoded;
        let (width, height) = (64u32, 36u32);
        let mut rgba = Vec::new();
        for y in 0..height {
            for x in 0..width {
                rgba.extend_from_slice(&[(x * 3) as u8, (y * 5) as u8, 90, 255]);
            }
        }
        let image = Decoded {
            rgba,
            width,
            height,
            source_px: (width, height),
        };
        derive(&image).expect("a thumbnail")
    }

    fn store_with_two() -> ThumbnailStore {
        let store = ThumbnailStore::default();
        store.set("DP-1", thumbnail());
        store.set("HDMI-A-1", thumbnail());
        store
    }

    #[test]
    fn the_export_writes_a_bundle_the_greeter_decodes() {
        let root = scratch("decode");
        let dir = backdrop_dir(&root);
        let store = store_with_two();
        let bytes = bundle_bytes(&store).expect("blocks");
        export_to(&dir, &bytes, uid(), gid()).expect("export");
        let read = std::fs::read(dir.join(FILE_NAME)).expect("file");
        assert_eq!(read, bytes);
        let size = u64::try_from(read.len()).expect("size");
        let decoded = decode(
            &read,
            FileMeta {
                size,
                seals_ok: true,
            },
        );
        assert_eq!(decoded.status, Status::Complete);
        assert_eq!(decoded.bundle.outputs, store.blocks());
        assert_eq!(decoded.bundle.outputs.len(), 2);
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .expect("ls")
            .map(|e| e.expect("e").file_name())
            .collect();
        assert_eq!(leftovers, [OsStr::new(FILE_NAME)]);
    }

    #[test]
    fn an_empty_store_never_replaces_the_file() {
        let root = scratch("empty");
        let dir = backdrop_dir(&root);
        let store = store_with_two();
        let first = bundle_bytes(&store).expect("blocks");
        export_to(&dir, &first, uid(), gid()).expect("export");
        store.clear();
        assert_eq!(bundle_bytes(&store), None);
        // A pass over the empty store: nothing to write, the file stays.
        if let Some(bytes) = bundle_bytes(&store) {
            export_to(&dir, &bytes, uid(), gid()).expect("export");
        }
        assert_eq!(std::fs::read(dir.join(FILE_NAME)).expect("file"), first);
    }

    #[test]
    fn prior_failures_is_always_zero_in_the_export() {
        let store = store_with_two();
        let bytes = bundle_bytes(&store).expect("blocks");
        let size = u64::try_from(bytes.len()).expect("size");
        let decoded = decode(
            &bytes,
            FileMeta {
                size,
                seals_ok: true,
            },
        );
        assert_eq!(decoded.bundle.prior_failures, 0);
        assert!(!decoded.bundle.offset_known);
    }

    #[test]
    fn a_missing_or_unwritable_directory_does_nothing_and_logs_once() {
        let root = scratch("missing");
        let missing = root.join("backdrop");
        let mut reporter = Reporter::default();
        for _ in 0..3 {
            let error = export_to(&missing, b"x", uid(), gid()).expect_err("missing");
            assert!(matches!(error, ExportError::NotSetUp { .. }), "{error:?}");
            reporter.report(&error);
        }
        assert_eq!(reporter.logged(), 1);
        assert!(!missing.exists(), "no directory is created");

        let closed = root.join("closed");
        std::fs::create_dir(&closed).expect("dir");
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o500)).expect("mode");
        if std::fs::File::create(closed.join("probe")).is_ok() {
            return; // running as a user the mode does not bind (root)
        }
        for _ in 0..3 {
            let error = export_to(&closed, b"x", uid(), gid()).expect_err("unwritable");
            assert!(matches!(error, ExportError::Io { .. }), "{error:?}");
            reporter.report(&error);
        }
        assert_eq!(reporter.logged(), 2);
        assert_eq!(std::fs::read_dir(&closed).expect("ls").count(), 0);
    }

    #[test]
    fn the_file_is_group_readable() {
        let root = scratch("mode");
        let dir = backdrop_dir(&root);
        export_to(&dir, b"CLKB", uid(), gid()).expect("export");
        let file = std::fs::metadata(dir.join(FILE_NAME)).expect("meta");
        let dir_meta = std::fs::metadata(&dir).expect("meta");
        assert_eq!(file.mode() & 0o777, 0o640);
        assert_eq!(file.gid(), dir_meta.gid());
    }

    #[test]
    fn a_symlinked_directory_is_refused() {
        let root = scratch("link");
        let real = backdrop_dir(&root);
        let link = root.join("linked");
        symlink(&real, &link).expect("link");
        let error = export_to(&link, b"x", uid(), gid()).expect_err("refused");
        assert!(matches!(error, ExportError::Refused { .. }), "{error:?}");
        assert_eq!(std::fs::read_dir(&real).expect("ls").count(), 0);
    }

    #[test]
    fn a_directory_writable_by_others_is_refused() {
        for mode in [0o770, 0o757, 0o777] {
            let root = scratch(&format!("open-{mode:o}"));
            let dir = backdrop_dir(&root);
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).expect("mode");
            let error = export_to(&dir, b"x", uid(), gid()).expect_err("refused");
            assert!(
                matches!(error, ExportError::Refused { .. }),
                "{mode:o} {error:?}"
            );
            assert_eq!(std::fs::read_dir(&dir).expect("ls").count(), 0);
        }
    }

    #[test]
    fn a_directory_of_another_owner_is_refused() {
        let root = scratch("owner");
        let dir = backdrop_dir(&root);
        let error = export_to(&dir, b"x", uid() + 1, gid()).expect_err("refused");
        assert!(matches!(error, ExportError::Refused { .. }), "{error:?}");
        assert_eq!(std::fs::read_dir(&dir).expect("ls").count(), 0);
    }

    #[test]
    fn a_directory_of_another_group_without_setgid_is_refused() {
        let root = scratch("group");
        let dir = backdrop_dir(&root);
        // The directory's group is the caller's own here; the injected
        // effective group differs, as `greeter` differs from the author's.
        let error = export_to(&dir, b"x", uid(), gid() + 1).expect_err("refused");
        match error {
            ExportError::Refused { why, .. } => assert!(why.contains("setgid"), "{why}"),
            other => panic!("{other:?}"),
        }
        assert_eq!(std::fs::read_dir(&dir).expect("ls").count(), 0);
    }

    #[test]
    fn a_setgid_directory_of_another_group_is_accepted() {
        let root = scratch("setgid");
        let dir = backdrop_dir(&root);
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o2750)).expect("mode");
        export_to(&dir, b"CLKB", uid(), gid() + 1).expect("export");
        let file = std::fs::metadata(dir.join(FILE_NAME)).expect("meta");
        assert_eq!(file.gid(), std::fs::metadata(&dir).expect("meta").gid());
    }

    #[test]
    fn a_bundle_over_the_limit_is_refused() {
        let root = scratch("big");
        let dir = backdrop_dir(&root);
        let big = vec![0u8; usize::try_from(MAX_FILE_BYTES).expect("limit") + 1];
        let error = export_to(&dir, &big, uid(), gid()).expect_err("too large");
        assert!(matches!(error, ExportError::TooLarge(_)), "{error:?}");
    }

    type Written = Arc<Mutex<Vec<Vec<u8>>>>;

    fn collecting() -> (Written, impl FnMut(&[u8]) -> bool + Send + 'static) {
        let written = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&written);
        (written, move |bytes: &[u8]| {
            sink.lock().expect("lock").push(bytes.to_vec());
            true
        })
    }

    #[test]
    fn identical_bytes_are_not_written_twice() {
        let (written, sink) = collecting();
        let (tx, worker) = spawn_worker(|| Some(b"same".to_vec()), sink, Duration::ZERO);
        for _ in 0..5 {
            tx.send(()).expect("send");
        }
        drop(tx);
        worker.join().expect("worker ends");
        assert_eq!(written.lock().expect("lock").len(), 1);
    }

    #[test]
    fn bursts_coalesce_to_the_newest() {
        let (gate_tx, gate_rx) = mpsc::channel::<()>();
        let written = Arc::new(Mutex::new(Vec::new()));
        let sink_written = Arc::clone(&written);
        let mut made = 0u8;
        let produced = Arc::new(Mutex::new(0u8));
        let produced_in = Arc::clone(&produced);
        let (tx, worker) = spawn_worker(
            move || {
                made += 1;
                *produced_in.lock().expect("lock") = made;
                Some(vec![made])
            },
            move |bytes: &[u8]| {
                if sink_written.lock().expect("lock").is_empty() {
                    gate_rx.recv().expect("gate");
                }
                sink_written.lock().expect("lock").push(bytes.to_vec());
                true
            },
            Duration::ZERO,
        );
        tx.send(()).expect("first");
        while *produced.lock().expect("lock") == 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
        // The first write is blocked in the sink: a burst piles up behind it.
        for _ in 0..10 {
            tx.send(()).expect("burst");
        }
        gate_tx.send(()).expect("release");
        drop(tx);
        worker.join().expect("worker ends");
        assert_eq!(*written.lock().expect("lock"), vec![vec![1u8], vec![2u8]]);
        assert_eq!(*produced.lock().expect("lock"), 2);
    }

    #[test]
    fn writes_are_at_least_the_interval_apart() {
        let stamps = Arc::new(Mutex::new(Vec::<Instant>::new()));
        let sink_stamps = Arc::clone(&stamps);
        let mut n = 0u8;
        let (tx, worker) = spawn_worker(
            move || {
                n += 1;
                Some(vec![n])
            },
            move |_bytes: &[u8]| {
                sink_stamps.lock().expect("lock").push(Instant::now());
                true
            },
            Duration::from_millis(120),
        );
        tx.send(()).expect("1");
        std::thread::sleep(Duration::from_millis(20));
        tx.send(()).expect("2");
        std::thread::sleep(Duration::from_millis(300));
        drop(tx);
        worker.join().expect("worker ends");
        let stamps = stamps.lock().expect("lock");
        assert_eq!(stamps.len(), 2);
        assert!(stamps[1].duration_since(stamps[0]) >= Duration::from_millis(115));
    }

    #[test]
    fn a_failed_write_is_tried_again_on_the_next_change() {
        let attempts = Arc::new(Mutex::new(0u32));
        let counted = Arc::clone(&attempts);
        let (tx, worker) = spawn_worker(
            || Some(b"same".to_vec()),
            move |_bytes: &[u8]| {
                let mut attempts = counted.lock().expect("lock");
                *attempts += 1;
                *attempts > 1
            },
            Duration::ZERO,
        );
        tx.send(()).expect("first");
        while *attempts.lock().expect("lock") == 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
        // The same bytes again: the failure is not remembered as a success.
        tx.send(()).expect("second");
        while *attempts.lock().expect("lock") < 2 {
            std::thread::sleep(Duration::from_millis(1));
        }
        // And once written, identical bytes are skipped again.
        tx.send(()).expect("third");
        drop(tx);
        worker.join().expect("worker ends");
        assert_eq!(*attempts.lock().expect("lock"), 2);
    }

    #[test]
    fn the_variable_turns_the_export_off_by_the_shared_rule() {
        assert_eq!(BACKDROP_ENABLED_VAR, "CELESTINA_GREETER_BACKDROP");
        for (value, allowed) in [
            (None, true),
            (Some(""), true),
            (Some("1"), true),
            (Some("yes"), true),
            (Some("0"), false),
            (Some("false"), false),
            (Some(" FALSE "), false),
        ] {
            assert_eq!(export_allowed_by(value), allowed, "{value:?}");
        }
    }

    #[test]
    fn the_worker_ends_when_the_sender_drops_during_the_wait() {
        let (_written, sink) = collecting();
        let mut n = 0u8;
        let (tx, worker) = spawn_worker(
            move || {
                n += 1;
                Some(vec![n])
            },
            sink,
            Duration::from_secs(3600),
        );
        tx.send(()).expect("1");
        tx.send(()).expect("2");
        std::thread::sleep(Duration::from_millis(30));
        let start = Instant::now();
        drop(tx);
        worker.join().expect("worker ends");
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_kick_without_a_change_sends_nothing() {
        let store = store_with_two();
        let (written, sink) = collecting();
        let exporter =
            Exporter::with_sink(&store, bundle_bytes_for_test(&store), sink, Duration::ZERO);
        exporter.kick();
        exporter.kick();
        while written.lock().expect("lock").is_empty() {
            std::thread::sleep(Duration::from_millis(1));
        }
        store.set("DP-2", thumbnail());
        exporter.kick();
        drop(exporter);
        // The first kick and the change write; the repeat does not.
        assert_eq!(written.lock().expect("lock").len(), 2);
    }

    fn bundle_bytes_for_test(
        store: &ThumbnailStore,
    ) -> impl FnMut() -> Option<Vec<u8>> + Send + 'static {
        let store = store.clone();
        move || bundle_bytes(&store)
    }
}
