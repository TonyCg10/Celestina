//! Restart pending after a kernel update (CEL-D-050): the running kernel's
//! modules are gone, or a newer kernel of the same `pkgbase` is installed.
//!
//! A named worker reads `/usr/lib/modules` when a watch on it or on pacman's
//! directory says something changed, after a resume, and every
//! [`LOCK_LOOK`] while pacman's lock is there. It only reads; the reboot
//! itself is the session menu's.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
        Arc,
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

use celestina_core::{atomic_file, xdg};
use celestina_shell::updates::resumed;
use celestina_wayland::Sender;
use notify_debouncer_full::notify::{EventKind, RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{new_debouncer, DebounceEventResult, Debouncer, RecommendedCache};

use super::Worker;
use crate::message::Message;

/// How often pacman's lock is looked at again, while it is there.
const LOCK_LOOK: Duration = Duration::from_secs(5);
/// A transaction writes many files: they are read once it has been quiet.
const COALESCE: Duration = Duration::from_secs(2);
/// How often the wait looks at the shutdown flag (the [`Worker`] contract).
const SLICE: Duration = Duration::from_millis(500);
/// Changes and presses that may wait; a full queue already holds a look.
const QUEUE: usize = 4;
/// The longest `pkgbase` or announced mark read, in bytes.
const MAX_NAME_BYTES: u64 = 256;

/// Where the pending restart is read and remembered.
#[derive(Clone, Debug)]
pub struct Paths {
    /// `/proc/sys/kernel/osrelease`.
    pub osrelease: PathBuf,
    /// `/usr/lib/modules`.
    pub modules: PathBuf,
    /// `/var/lib/pacman/db.lck`.
    pub lock: PathBuf,
    /// `$XDG_RUNTIME_DIR/celestina/restart-announced`, when there is one.
    pub mark: Option<PathBuf>,
}

impl Paths {
    #[must_use]
    pub fn system() -> Paths {
        Paths {
            osrelease: PathBuf::from("/proc/sys/kernel/osrelease"),
            modules: PathBuf::from("/usr/lib/modules"),
            lock: PathBuf::from("/var/lib/pacman/db.lck"),
            mark: xdg::runtime_dir()
                .ok()
                .map(|dir| dir.join("celestina").join("restart-announced")),
        }
    }
}

/// The kernel that runs, as read when the shell started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Running {
    pub release: String,
    /// Its package line; unknown once its directory is gone.
    pub pkgbase: Option<String>,
}

fn name_in(file: &Path) -> Option<String> {
    let bytes = atomic_file::read_bounded(file, MAX_NAME_BYTES).ok()??;
    let name = String::from_utf8(bytes).ok()?.trim().to_owned();
    (!name.is_empty()).then_some(name)
}

/// The running kernel; `None` when its release cannot be read or is not the
/// name of a directory.
#[must_use]
pub fn running(paths: &Paths) -> Option<Running> {
    // `/proc` files give no length, so they are not read with a bound.
    let release = fs::read_to_string(&paths.osrelease).ok()?.trim().to_owned();
    if release.is_empty() || release.contains('/') || release.starts_with('.') {
        return None;
    }
    let pkgbase = name_in(&paths.modules.join(&release).join("pkgbase"));
    Some(Running { release, pkgbase })
}

fn image_time(kernel: &Path) -> Option<SystemTime> {
    fs::metadata(kernel.join("vmlinuz")).ok()?.modified().ok()
}

/// Whether `running` is no longer the installed kernel of its line. Another
/// line's kernel (an LTS beside it) does not count.
#[must_use]
pub fn pending(modules: &Path, running: &Running) -> bool {
    let own = modules.join(&running.release);
    // The image, not the directory: DKMS leaves files behind in a removed
    // kernel's directory. Only a definite "not there" counts.
    if matches!(own.join("vmlinuz").try_exists(), Ok(false)) {
        return true;
    }
    let Some(pkgbase) = running.pkgbase.as_deref() else {
        return false;
    };
    let ours = image_time(&own);
    let Ok(entries) = fs::read_dir(modules) else {
        return false;
    };
    entries.filter_map(Result::ok).any(|entry| {
        let other = entry.path();
        entry.file_name() != running.release.as_str()
            && name_in(&other.join("pkgbase")).as_deref() == Some(pkgbase)
            && image_time(&other).is_some_and(|theirs| ours.is_none_or(|ours| theirs > ours))
    })
}

/// A restart that can be offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offer {
    /// It was announced before, by this shell or an earlier one: it comes
    /// back without its card opening.
    pub quiet: bool,
}

/// What the worker tells the loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestartEvent {
    /// What can be offered now; `None` while nothing is pending or pacman
    /// holds its lock.
    Offer(Option<Offer>),
    /// The press was checked again and the restart still holds.
    Confirmed,
}

/// What wakes the worker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wake {
    Changed,
    Confirm,
}

/// What the worker knows between looks.
struct Watched {
    paths: Paths,
    running: Running,
    offered: bool,
}

impl Watched {
    /// Looks again and publishes a change; whether the lock is there, or
    /// `None` when the loop is gone.
    fn look(&mut self, publish: &mut impl FnMut(RestartEvent) -> bool) -> Option<bool> {
        // Unreadable counts as held: nothing is offered in doubt.
        let locked = self.paths.lock.try_exists().unwrap_or(true);
        let offer = !locked && pending(&self.paths.modules, &self.running);
        if offer != self.offered {
            self.offered = offer;
            let told = offer.then(|| Offer {
                quiet: self.announce(),
            });
            if !publish(RestartEvent::Offer(told)) {
                return None;
            }
        }
        Some(locked)
    }

    /// Remembers that this kernel's restart is announced; whether it already
    /// was.
    fn announce(&self) -> bool {
        let Some(mark) = self.paths.mark.as_deref() else {
            return false;
        };
        if name_in(mark).as_deref() == Some(self.running.release.as_str()) {
            return true;
        }
        let written = mark
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .map_err(|err| err.to_string())
            .and_then(|()| {
                atomic_file::replace_private(mark, self.running.release.as_bytes())
                    .map_err(|err| err.to_string())
            });
        if let Err(err) = written {
            tracing::warn!(%err, "restart: the announcement is not remembered");
        }
        false
    }

    /// A press on "restart": the lock and the modules are read again.
    fn confirm(&mut self, publish: &mut impl FnMut(RestartEvent) -> bool) -> Option<bool> {
        let locked = self.look(publish)?;
        if self.offered && !publish(RestartEvent::Confirmed) {
            return None;
        }
        Some(locked)
    }
}

/// The loop's way to the worker.
#[derive(Debug)]
pub struct RestartProvider {
    wakes: SyncSender<Wake>,
}

impl RestartProvider {
    /// Asks for the press to be checked; [`RestartEvent::Confirmed`] answers
    /// it, or the offer is withdrawn.
    pub fn confirm(&self) {
        if self.wakes.try_send(Wake::Confirm).is_err() {
            tracing::warn!("restart: the worker did not take the press");
        }
    }
}

/// Starts the worker, publishing into `sender`.
///
/// # Errors
///
/// The failure to start the thread.
pub fn spawn(
    sender: Sender<Message>,
    shutdown: &Arc<AtomicBool>,
) -> io::Result<(RestartProvider, Worker)> {
    spawn_with(Paths::system(), shutdown, move |event| {
        sender.send(Message::Restart(event)).is_ok()
    })
}

fn spawn_with(
    paths: Paths,
    shutdown: &Arc<AtomicBool>,
    mut publish: impl FnMut(RestartEvent) -> bool + Send + 'static,
) -> io::Result<(RestartProvider, Worker)> {
    let (wakes, queue) = mpsc::sync_channel(QUEUE);
    let changes = wakes.clone();
    let flag = Arc::clone(shutdown);
    let worker = Worker::spawn("restart", shutdown, move || {
        let Some(running) = running(&paths) else {
            tracing::warn!("restart: the running kernel is unknown; nothing is offered");
            return;
        };
        // Before the first look, so a change in between is not missed. Dropped
        // when the worker returns, which ends the watch.
        let dirs = [Some(paths.modules.as_path()), paths.lock.parent()];
        let _watch = watch(dirs.into_iter().flatten(), changes);
        let watched = Watched {
            paths,
            running,
            offered: false,
        };
        run(watched, &queue, &flag, &mut publish);
    })?;
    Ok((RestartProvider { wakes }, worker))
}

/// Watches `dirs`, not what is below them; `None`, logged, when none can be:
/// the look at start, the resumes and the presses still happen.
fn watch<'a>(
    dirs: impl Iterator<Item = &'a Path>,
    wakes: SyncSender<Wake>,
) -> Option<Debouncer<RecommendedWatcher, RecommendedCache>> {
    let mut debouncer = match new_debouncer(COALESCE, None, move |result: DebounceEventResult| {
        let concerned = match &result {
            Ok(events) => events
                .iter()
                .any(|event| !matches!(event.event.kind, EventKind::Access(_))),
            // Lost events: anything may have changed.
            Err(_) => true,
        };
        if concerned {
            // A full queue already holds a look; a gone worker hears nothing.
            let _ = wakes.try_send(Wake::Changed);
        }
    }) {
        Ok(debouncer) => debouncer,
        Err(err) => {
            tracing::warn!(%err, "restart: the kernels are not watched");
            return None;
        }
    };
    for dir in dirs {
        if let Err(err) = debouncer.watch(dir, RecursiveMode::NonRecursive) {
            tracing::warn!(%err, dir = %dir.display(), "restart: not watched");
        }
    }
    Some(debouncer)
}

fn run(
    mut watched: Watched,
    queue: &Receiver<Wake>,
    shutdown: &AtomicBool,
    publish: &mut impl FnMut(RestartEvent) -> bool,
) {
    let mut wake = Some(Wake::Changed);
    // When the lock is looked at again; `None` while there is none.
    let mut again: Option<Instant> = None;
    let (mut mono, mut wall) = (Instant::now(), SystemTime::now());
    while !shutdown.load(Ordering::Acquire) {
        let (now_mono, now_wall) = (Instant::now(), SystemTime::now());
        let woke = resumed(
            now_mono.saturating_duration_since(mono),
            now_wall.duration_since(wall).unwrap_or(Duration::ZERO),
        );
        (mono, wall) = (now_mono, now_wall);
        let due = woke || again.is_some_and(|at| at <= now_mono);
        let locked = match wake.take() {
            Some(Wake::Confirm) => watched.confirm(publish),
            Some(Wake::Changed) => watched.look(publish),
            None if due => watched.look(publish),
            None => Some(again.is_some()),
        };
        let Some(locked) = locked else {
            return;
        };
        again = locked.then(|| {
            again
                .filter(|at| *at > now_mono)
                .unwrap_or(now_mono + LOCK_LOOK)
        });
        match queue.recv_timeout(SLICE) {
            Ok(next) => wake = Some(next),
            Err(RecvTimeoutError::Timeout) => {}
            // No watch and no loop to press: only resumes are left.
            Err(RecvTimeoutError::Disconnected) => thread::sleep(SLICE),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;

    use super::*;

    struct Dir(PathBuf);

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    impl Dir {
        fn new(name: &str) -> Dir {
            let path = std::env::temp_dir()
                .join(format!("celestina-restart-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(path.join("modules")).expect("a temporary directory");
            Dir(path)
        }

        fn paths(&self) -> Paths {
            Paths {
                osrelease: self.0.join("osrelease"),
                modules: self.0.join("modules"),
                lock: self.0.join("db.lck"),
                mark: Some(self.0.join("run/restart-announced")),
            }
        }

        /// A kernel of `pkgbase` whose image was built `built` seconds in.
        fn kernel(&self, release: &str, pkgbase: &str, built: u64) {
            let dir = self.paths().modules.join(release);
            fs::create_dir_all(&dir).expect("a kernel directory");
            fs::write(dir.join("pkgbase"), format!("{pkgbase}\n")).expect("pkgbase");
            let image = File::create(dir.join("vmlinuz")).expect("vmlinuz");
            image
                .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(built))
                .expect("a time");
        }

        /// The kernel "6.1-1" of `linux`, running.
        fn booted(&self) -> Running {
            self.kernel("6.1-1", "linux", 100);
            fs::write(self.paths().osrelease, "6.1-1\n").expect("osrelease");
            running(&self.paths()).expect("a running kernel")
        }

        fn remove(&self, release: &str) {
            fs::remove_dir_all(self.paths().modules.join(release)).expect("removed");
        }
    }

    fn watched(dir: &Dir, running: Running) -> Watched {
        Watched {
            paths: dir.paths(),
            running,
            offered: false,
        }
    }

    /// What one call published.
    fn told(call: impl FnOnce(&mut dyn FnMut(RestartEvent) -> bool)) -> Vec<RestartEvent> {
        let mut events = Vec::new();
        call(&mut |event| {
            events.push(event);
            true
        });
        events
    }

    fn look(watched: &mut Watched) -> Vec<RestartEvent> {
        told(|mut publish| {
            watched.look(&mut publish);
        })
    }

    #[test]
    fn a_removed_running_kernel_asks_for_a_restart() {
        let dir = Dir::new("removed");
        let running = dir.booted();
        assert!(!pending(&dir.paths().modules, &running));
        dir.remove("6.1-1");
        assert!(pending(&dir.paths().modules, &running));
    }

    #[test]
    fn leftovers_of_a_removed_kernel_still_ask_for_a_restart() {
        let dir = Dir::new("leftovers");
        let running = dir.booted();
        fs::remove_file(dir.paths().modules.join("6.1-1").join("vmlinuz")).expect("removed");
        assert!(pending(&dir.paths().modules, &running));
    }

    #[test]
    fn a_newer_same_pkgbase_asks_for_a_restart() {
        let dir = Dir::new("newer");
        let running = dir.booted();
        dir.kernel("6.0-1", "linux", 50);
        assert!(!pending(&dir.paths().modules, &running), "an older one");
        dir.kernel("6.2-1", "linux", 200);
        assert!(pending(&dir.paths().modules, &running));
    }

    #[test]
    fn another_kernel_line_does_not() {
        let dir = Dir::new("line");
        let running = dir.booted();
        dir.kernel("6.6-1-lts", "linux-lts", 200);
        assert!(!pending(&dir.paths().modules, &running));
    }

    #[test]
    fn a_pacman_lock_holds_the_offer() {
        let dir = Dir::new("lock");
        let mut watched = watched(&dir, dir.booted());
        dir.remove("6.1-1");
        fs::write(dir.paths().lock, "").expect("a lock");
        assert_eq!(look(&mut watched), []);
        fs::remove_file(dir.paths().lock).expect("unlocked");
        assert_eq!(
            look(&mut watched),
            [RestartEvent::Offer(Some(Offer { quiet: false }))]
        );
        // A transaction that starts before the press withdraws it.
        fs::write(dir.paths().lock, "").expect("a lock");
        let pressed = told(|mut publish| {
            watched.confirm(&mut publish);
        });
        assert_eq!(pressed, [RestartEvent::Offer(None)]);
    }

    #[test]
    fn a_press_that_still_holds_confirms_the_restart() {
        let dir = Dir::new("press");
        let mut watched = watched(&dir, dir.booted());
        dir.remove("6.1-1");
        look(&mut watched);
        let pressed = told(|mut publish| {
            watched.confirm(&mut publish);
        });
        assert_eq!(pressed, [RestartEvent::Confirmed]);
    }

    #[test]
    fn a_restarted_shell_offers_the_restart_quietly() {
        let dir = Dir::new("quiet");
        let running_before = dir.booted();
        dir.remove("6.1-1");
        let offer = |quiet| [RestartEvent::Offer(Some(Offer { quiet }))];
        assert_eq!(
            look(&mut watched(&dir, running_before)),
            offer(false),
            "the first time"
        );
        // The next shell no longer finds the running kernel's `pkgbase`.
        let later = running(&dir.paths()).expect("a running kernel");
        assert_eq!(later.pkgbase, None);
        assert_eq!(look(&mut watched(&dir, later)), offer(true));
    }
}
