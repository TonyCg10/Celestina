//! The session restore (CEL-I-046): keeps a snapshot of the session's windows
//! on disk and, at the shell's first start in a niri session, starts the
//! applications of the last one again and sends each new window to the
//! workspace it had.
//!
//! The decisions are the pure [`celestina_shell::session_restore`] module's;
//! this file holds the IO around them. [`Core`] is single-threaded and takes
//! the time from its caller, so its tests drive it with a fake [`Io`] and
//! fixed instants. [`spawn`] runs it on one worker thread fed through a
//! mailbox that never blocks the loop: the newest model replaces an unread
//! one, so the last model is never lost and no backlog builds.
//!
//! Data-loss guards, in [`Keeper`]'s terms: a change is written 2 s after it
//! settles (at most 10 s after the first), a snapshot with nothing to restore
//! waits 15 s, a log out writes at once and holds writes for 60 s, a lost
//! model (the stream's empty one) holds them too, and nothing is written
//! while a restore runs; a log out in the middle of one writes nothing. A
//! failed write is offered again after the debounce and logged once per run.
//!
//! First start: the marker `$XDG_RUNTIME_DIR/celestina/session-restore`
//! holds the `$NIRI_SOCKET` value of the compositor run it restored. It is
//! written before the first launch, so a shell restarted in the same run
//! never starts anything again; a failed marker write starts nothing.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use celestina_core::desktop_entry::{self, DesktopEntry};
use celestina_core::{atomic_file, xdg, CancellationToken};
use celestina_shell::session_restore::{
    autostarted, capture, first_start, launch_key, marker_text, plan, Autostart, Keeper,
    LiveWindow, LiveWorkspace, Mover, Snapshot, MAX_SNAPSHOT_BYTES, MOVE_WINDOW,
};

use crate::launcher::spawn::spawn as spawn_entry;
use crate::providers::niri::{app_entry, NiriModel, NiriRequest};
use crate::providers::settings::ShellSettings;
use crate::providers::Worker;

/// The switch variable: `0` or `false` turns the session restore off for
/// the process (nests set it), by the shared rule of
/// [`crate::providers::brightness::switch_allows`].
pub const RESTORE_ENABLED_VAR: &str = "CELESTINA_SESSION_RESTORE";

/// The gap between two launches of one restore.
pub const LAUNCH_GAP: Duration = Duration::from_millis(200);
/// How many application ids the resolver remembers before it starts over.
const MAX_RESOLVE_CACHE: usize = 512;
/// The most autostart entries read.
const MAX_AUTOSTART_ENTRIES: usize = 512;
/// The longest marker file read, in bytes.
const MAX_MARKER_BYTES: u64 = 4096;
/// How often the worker looks at the shutdown flag (the [`Worker`] contract).
const POLL: Duration = Duration::from_millis(250);

/// Where the restore reads and writes.
#[derive(Clone, Debug)]
pub struct Paths {
    /// `$XDG_STATE_HOME/celestina/session.json`.
    pub snapshot: PathBuf,
    /// `$XDG_RUNTIME_DIR/celestina/session-restore`.
    pub marker: PathBuf,
    /// The XDG application directories, most specific first.
    pub desktop_dirs: Vec<PathBuf>,
    /// `$XDG_CONFIG_HOME/autostart`, then each `$XDG_CONFIG_DIRS` entry's.
    pub autostart_dirs: Vec<PathBuf>,
}

impl Paths {
    /// The session's paths, or `None` without a state home or a usable
    /// runtime directory.
    #[must_use]
    pub fn from_env() -> Option<Paths> {
        let snapshot = xdg::state_home()?.join("celestina").join("session.json");
        let marker = xdg::runtime_dir()
            .ok()?
            .join("celestina")
            .join("session-restore");
        let config_dirs = std::env::var("XDG_CONFIG_DIRS")
            .ok()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "/etc/xdg".to_owned());
        let autostart_dirs = xdg::config_home()
            .into_iter()
            .chain(
                config_dirs
                    .split(':')
                    .map(PathBuf::from)
                    .filter(|dir| dir.is_absolute()),
            )
            .map(|dir| dir.join("autostart"))
            .collect();
        Some(Paths {
            snapshot,
            marker,
            desktop_dirs: desktop_entry::application_search_dirs(),
            autostart_dirs,
        })
    }
}

/// Whether a value of [`RESTORE_ENABLED_VAR`] allows the session restore.
fn allowed_by(value: Option<&str>) -> bool {
    crate::providers::brightness::switch_allows(value)
}

/// Whether this process may run the session restore at all, read from the
/// environment, with one line when [`RESTORE_ENABLED_VAR`] forbids it. When
/// it does, no worker starts: `session.json` and the marker are neither read
/// nor written, so a nested shell never touches the real session's.
#[must_use]
pub fn allowed_in_env() -> bool {
    let allowed = allowed_by(std::env::var(RESTORE_ENABLED_VAR).ok().as_deref());
    if !allowed {
        tracing::info!("session restore: {RESTORE_ENABLED_VAR} forbids it");
    }
    allowed
}

/// Whether the worker keeps and restores the session under `settings`: the
/// `session.restore` switch, and never on a protected start (the file was
/// not read), as the duties stay off then. Sent again on every clean read.
#[must_use]
pub fn enabled_by(settings: &ShellSettings) -> bool {
    settings.current().session.restore && !settings.is_protected()
}

/// The desktop autostart entries' `OnlyShowIn` and `NotShowIn` are read
/// for: the first name of `$XDG_CURRENT_DESKTOP`, `niri` when unset.
#[must_use]
pub fn current_desktop() -> String {
    let desktop = crate::providers::desktop::current_desktop();
    if desktop.is_empty() {
        "niri".to_owned()
    } else {
        desktop
    }
}

/// An application id's desktop entry, as the snapshot keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub desktop_id: String,
    pub terminal: bool,
}

/// Everything the restore does outside itself.
pub trait Io: Send {
    fn read_snapshot(&mut self) -> Option<Snapshot>;
    /// Whether the snapshot reached the disk.
    fn write_snapshot(&mut self, snapshot: &Snapshot) -> bool;
    fn read_marker(&mut self) -> Option<String>;
    /// Whether the marker reached the disk.
    fn write_marker(&mut self, text: &str) -> bool;
    fn resolve(&mut self, app_id: &str) -> Option<Resolved>;
    fn autostart(&mut self, desktop: &str) -> Autostart;
    fn entry(&mut self, desktop_id: &str) -> Option<DesktopEntry>;
    /// Whether the application was started.
    fn start(&mut self, entry: &DesktopEntry) -> bool;
    /// Whether the compositor's queue took the request.
    fn request(&mut self, request: NiriRequest) -> bool;
}

/// The real [`Io`]: files under [`Paths`], `setsid` launches and the niri
/// request queue.
pub struct FsIo {
    paths: Paths,
    compositor: Option<SyncSender<NiriRequest>>,
    resolved: HashMap<String, Option<Resolved>>,
}

impl FsIo {
    #[must_use]
    pub fn new(paths: Paths, compositor: Option<SyncSender<NiriRequest>>) -> Self {
        Self {
            paths,
            compositor,
            resolved: HashMap::new(),
        }
    }
}

impl Io for FsIo {
    fn read_snapshot(&mut self) -> Option<Snapshot> {
        let bytes = atomic_file::read_bounded(
            &self.paths.snapshot,
            u64::try_from(MAX_SNAPSHOT_BYTES).unwrap_or(u64::MAX),
        )
        .ok()
        .flatten()?;
        Snapshot::from_bytes(&bytes)
    }

    fn write_snapshot(&mut self, snapshot: &Snapshot) -> bool {
        let Ok(bytes) = snapshot.to_bytes() else {
            return false;
        };
        atomic_file::replace_private(&self.paths.snapshot, &bytes).is_ok()
    }

    fn read_marker(&mut self) -> Option<String> {
        let bytes = atomic_file::read_bounded(&self.paths.marker, MAX_MARKER_BYTES)
            .ok()
            .flatten()?;
        String::from_utf8(bytes).ok()
    }

    fn write_marker(&mut self, text: &str) -> bool {
        atomic_file::replace_private(&self.paths.marker, text.as_bytes()).is_ok()
    }

    fn resolve(&mut self, app_id: &str) -> Option<Resolved> {
        if let Some(known) = self.resolved.get(app_id) {
            return known.clone();
        }
        if self.resolved.len() >= MAX_RESOLVE_CACHE {
            self.resolved.clear();
        }
        let found = app_entry(&self.paths.desktop_dirs, app_id).map(|entry| Resolved {
            desktop_id: entry.id,
            terminal: entry.terminal,
        });
        self.resolved.insert(app_id.to_owned(), found.clone());
        found
    }

    fn autostart(&mut self, desktop: &str) -> Autostart {
        match desktop_entry::scan(
            &self.paths.autostart_dirs,
            &CancellationToken::new(),
            MAX_AUTOSTART_ENTRIES,
        ) {
            Ok(found) => autostarted(&found.entries, desktop),
            Err(_) => Autostart::default(),
        }
    }

    fn entry(&mut self, desktop_id: &str) -> Option<DesktopEntry> {
        desktop_entry::find(&self.paths.desktop_dirs, desktop_id)
    }

    fn start(&mut self, entry: &DesktopEntry) -> bool {
        match spawn_entry(entry) {
            Ok(()) => true,
            Err(err) => {
                tracing::warn!(%err, id = %entry.id, "the session restore did not start an application");
                false
            }
        }
    }

    fn request(&mut self, request: NiriRequest) -> bool {
        self.compositor
            .as_ref()
            .is_some_and(|queue| queue.try_send(request).is_ok())
    }
}

/// A restore that is running: its launches still to come and its mover.
struct Restore {
    queue: VecDeque<DesktopEntry>,
    next_launch: Instant,
    mover: Mover,
    until: Instant,
}

/// The restore's state machine, clock-free and single-threaded.
pub struct Core {
    io: Box<dyn Io>,
    session: Option<String>,
    desktop: String,
    enabled: bool,
    keeper: Keeper,
    /// The snapshot read at start, until the first-start check takes it.
    startup: Option<Snapshot>,
    checked: bool,
    restore: Option<Restore>,
    /// The last model with workspaces, as the pure module reads it.
    last: Option<(Vec<LiveWorkspace>, Vec<LiveWindow>)>,
    write_failure_logged: bool,
}

impl Core {
    /// A core over `io`; `session` is `$NIRI_SOCKET`, `desktop` the first
    /// name of `$XDG_CURRENT_DESKTOP`.
    #[must_use]
    pub fn new(
        mut io: Box<dyn Io>,
        session: Option<String>,
        desktop: String,
        enabled: bool,
    ) -> Self {
        let startup = io.read_snapshot();
        Self {
            io,
            session,
            desktop,
            enabled,
            keeper: Keeper::new(startup.clone()),
            startup,
            checked: false,
            restore: None,
            last: None,
            write_failure_logged: false,
        }
    }

    /// A new compositor model. One with no workspace is the stream's lost
    /// one: writes are held.
    pub fn on_model(&mut self, model: &NiriModel, now: Instant) {
        if model.workspaces.is_empty() {
            self.keeper.withdrawn(now);
            return;
        }
        let workspaces: Vec<LiveWorkspace> = model
            .workspaces
            .iter()
            .map(|workspace| LiveWorkspace {
                id: workspace.id,
                output: workspace.output.clone(),
                idx: workspace.idx,
                name: workspace.name.clone(),
            })
            .collect();
        let windows: Vec<LiveWindow> = model
            .windows
            .iter()
            .map(|window| LiveWindow {
                id: window.id,
                app_id: window.app_id.clone(),
                workspace_id: window.workspace_id,
                column: window.column,
                row: window.row,
            })
            .collect();
        if !self.checked {
            self.checked = true;
            self.begin(&windows, now);
        }
        self.last = Some((workspaces, windows));
        if self.enabled {
            self.observe_last(now);
            self.step_mover(now);
        }
    }

    /// Starts the launches that are due and writes a snapshot that is due.
    pub fn tick(&mut self, now: Instant) {
        if !self.enabled {
            return;
        }
        self.launch_due(now);
        self.end_restore_if_done(now);
        if let Some(snapshot) = self.keeper.take_due(now) {
            self.write(snapshot, now);
        }
    }

    /// A log out, reboot or power off: what is pending is written at once
    /// and writes are held. During a restore nothing is written: half a
    /// restore never replaces the file.
    pub fn freeze(&mut self, now: Instant) {
        let pending = self.keeper.freeze(now);
        if !self.enabled || self.restore.is_some() {
            return;
        }
        if let Some(snapshot) = pending {
            self.write(snapshot, now);
        }
    }

    /// `session.restore` changed. Off clears the launches still to come and
    /// the mover, and stops writes; the file stays as it is.
    pub fn set_enabled(&mut self, on: bool, now: Instant) {
        if on == self.enabled {
            return;
        }
        self.enabled = on;
        if on {
            self.observe_last(now);
        } else if self.restore.take().is_some() {
            tracing::info!("the session restore stopped: the setting is off");
        }
    }

    /// When [`Core::tick`] has something to do next.
    #[must_use]
    pub fn next_wake(&self) -> Option<Instant> {
        if !self.enabled {
            return None;
        }
        let restore = self.restore.as_ref().map(|restore| {
            if restore.queue.is_empty() {
                restore.until
            } else {
                restore.next_launch
            }
        });
        [restore, self.keeper.due()].into_iter().flatten().min()
    }

    /// The first-start check: once per core, on its first model. It takes
    /// the marker even with the setting off, so turning it on later in the
    /// same compositor run never restores an older snapshot.
    fn begin(&mut self, windows: &[LiveWindow], now: Instant) {
        let marker = self.io.read_marker();
        if !first_start(marker.as_deref(), self.session.as_deref()) {
            return;
        }
        let Some(session) = self.session.as_deref() else {
            return;
        };
        if !self.io.write_marker(&marker_text(session)) {
            tracing::warn!("the session restore marker was not written; nothing is restored");
            return;
        }
        if !self.enabled {
            return;
        }
        let Some(snapshot) = self.startup.take() else {
            return;
        };
        let autostart = self.io.autostart(&self.desktop);
        let open_app_ids: HashSet<String> = windows
            .iter()
            .filter_map(|window| window.app_id.clone())
            .collect();
        let mut entries: HashMap<String, DesktopEntry> = HashMap::new();
        let desktop = self.desktop.as_str();
        let io = &mut self.io;
        let chosen = plan(&snapshot, &open_app_ids, &autostart, &mut |id| {
            let Some(entry) = io.entry(id) else {
                return false;
            };
            // `NoDisplay` is not refused: many real applications set it on
            // helper entries only, and the window's own id led here.
            let allowed = !entry.terminal
                && !entry.hidden
                && entry.is_application
                && entry.shows_in(desktop)
                && launch_key(&entry).is_none_or(|key| !autostart.keys.contains(&key));
            if allowed {
                entries.insert(id.to_owned(), entry);
            }
            allowed
        });
        if chosen.is_empty() {
            return;
        }
        let launched: HashSet<String> = chosen.iter().cloned().collect();
        let queue: VecDeque<DesktopEntry> =
            chosen.iter().filter_map(|id| entries.remove(id)).collect();
        let launches = u32::try_from(queue.len()).unwrap_or(u32::MAX);
        let until = now + LAUNCH_GAP * launches + MOVE_WINDOW;
        self.keeper.pause_until(until);
        tracing::info!(entries = queue.len(), "the session restore starts");
        self.restore = Some(Restore {
            queue,
            next_launch: now,
            mover: Mover::new(&snapshot, &launched, windows.iter().map(|w| w.id), until),
            until,
        });
    }

    fn observe_last(&mut self, now: Instant) {
        let Some((workspaces, windows)) = self.last.as_ref() else {
            return;
        };
        let io = &mut self.io;
        let snapshot = capture(workspaces, windows, &mut |app_id| {
            io.resolve(app_id)
                .filter(|resolved| !resolved.terminal)
                .map(|resolved| resolved.desktop_id)
        });
        self.keeper.observe(snapshot, now);
    }

    fn step_mover(&mut self, now: Instant) {
        let (Some(restore), Some((workspaces, windows))) = (self.restore.as_mut(), &self.last)
        else {
            return;
        };
        for planned in restore.mover.step(workspaces, windows, now) {
            let request = NiriRequest::MoveWindowToWorkspace {
                window_id: planned.window_id,
                workspace_id: planned.workspace_id,
            };
            if !self.io.request(request) {
                tracing::debug!(
                    window = planned.window_id,
                    "the compositor's queue refused a session restore move"
                );
            }
        }
        self.end_restore_if_done(now);
    }

    fn launch_due(&mut self, now: Instant) {
        let Some(restore) = self.restore.as_mut() else {
            return;
        };
        if restore.next_launch > now {
            return;
        }
        if let Some(entry) = restore.queue.pop_front() {
            self.io.start(&entry);
            restore.next_launch = now + LAUNCH_GAP;
        }
    }

    fn end_restore_if_done(&mut self, now: Instant) {
        let done = self.restore.as_ref().is_some_and(|restore| {
            restore.queue.is_empty() && (now >= restore.until || restore.mover.finished(now))
        });
        if done {
            self.restore = None;
            tracing::info!("the session restore ended");
        }
    }

    fn write(&mut self, snapshot: Snapshot, now: Instant) {
        if self.io.write_snapshot(&snapshot) {
            self.keeper.wrote(snapshot);
        } else {
            if !self.write_failure_logged {
                self.write_failure_logged = true;
                tracing::warn!("the session snapshot was not written; it is tried again");
            }
            // Offered again after the debounce, unless a newer one comes.
            self.keeper.observe(snapshot, now);
        }
    }
}

/// What the loop posted and the worker has not read yet.
#[derive(Debug, Default)]
struct Inbox {
    /// The newest model; a newer one replaces it unread.
    model: Option<NiriModel>,
    freeze: bool,
    enabled: Option<bool>,
}

impl Inbox {
    fn is_empty(&self) -> bool {
        self.model.is_none() && !self.freeze && self.enabled.is_none()
    }

    /// A model posted after an unread freeze is dropped: the worker applies
    /// the model before the freeze, so it would land in the snapshot written
    /// at the log out with the applications already closing. The model
    /// posted before the freeze, the session as it was, stays.
    fn post_model(&mut self, model: NiriModel) {
        if !self.freeze {
            self.model = Some(model);
        }
    }
}

/// The one-slot mailbox between the loop and the worker.
#[derive(Debug, Default)]
struct Mailbox {
    inbox: Mutex<Inbox>,
    wake: Condvar,
}

impl Mailbox {
    fn lock(&self) -> MutexGuard<'_, Inbox> {
        self.inbox
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn post(&self, change: impl FnOnce(&mut Inbox)) {
        change(&mut self.lock());
        self.wake.notify_one();
    }

    /// Waits until something is posted or `deadline`, whichever is first.
    fn wait(&self, deadline: Instant) -> Inbox {
        let mut inbox = self.lock();
        while inbox.is_empty() {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            inbox = match self.wake.wait_timeout(inbox, deadline - now) {
                Ok((inbox, _)) => inbox,
                Err(poisoned) => poisoned.into_inner().0,
            };
        }
        std::mem::take(&mut *inbox)
    }
}

/// The loop's side of the restore worker. No method blocks on IO.
#[derive(Debug)]
pub struct SessionRestoreHandle {
    mailbox: Arc<Mailbox>,
}

impl SessionRestoreHandle {
    /// A new compositor model; an unread one is replaced. Between a freeze
    /// and the worker reading it, models are dropped.
    pub fn model(&self, model: &NiriModel) {
        let model = model.clone();
        self.mailbox.post(|inbox| inbox.post_model(model));
    }

    /// A confirmed log out, reboot or power off is about to be asked for.
    pub fn freeze(&self) {
        self.mailbox.post(|inbox| inbox.freeze = true);
    }

    /// `session.restore` changed.
    pub fn set_enabled(&self, on: bool) {
        self.mailbox.post(|inbox| inbox.enabled = Some(on));
    }
}

/// Starts the restore worker over the real files and launcher.
///
/// # Errors
///
/// The failure to start the thread.
pub fn spawn(
    paths: Paths,
    session: Option<String>,
    desktop: String,
    enabled: bool,
    compositor: Option<SyncSender<NiriRequest>>,
    shutdown: &Arc<AtomicBool>,
) -> io::Result<(SessionRestoreHandle, Worker)> {
    let mailbox = Arc::new(Mailbox::default());
    let inbox = Arc::clone(&mailbox);
    let stop = Arc::clone(shutdown);
    let worker = Worker::spawn("session-restore", shutdown, move || {
        let io = Box::new(FsIo::new(paths, compositor));
        let mut core = Core::new(io, session, desktop, enabled);
        while !stop.load(Ordering::Acquire) {
            let poll = Instant::now() + POLL;
            let deadline = core.next_wake().map_or(poll, |wake| wake.min(poll));
            let posted = inbox.wait(deadline);
            let now = Instant::now();
            if let Some(on) = posted.enabled {
                core.set_enabled(on, now);
            }
            if let Some(model) = posted.model {
                core.on_model(&model, now);
            }
            if posted.freeze {
                core.freeze(now);
            }
            core.tick(now);
        }
    })?;
    Ok((SessionRestoreHandle { mailbox }, worker))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::niri::{Window, Workspace};
    use std::collections::HashMap;
    use std::time::Duration;

    use celestina_shell::session_restore::{SavedWindow, SavedWorkspace, SNAPSHOT_VERSION};

    const SOCKET: &str = "/run/user/1000/niri.wayland-1.100.sock";

    #[derive(Default)]
    struct State {
        calls: Vec<String>,
        snapshot: Option<Snapshot>,
        marker: Option<String>,
        marker_fails: bool,
        write_fails: bool,
        written: Vec<Snapshot>,
        entries: HashMap<String, DesktopEntry>,
        autostart: Autostart,
        requests: Vec<NiriRequest>,
        refuse_requests: usize,
    }

    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<State>>);

    impl Fake {
        fn state(&self) -> std::sync::MutexGuard<'_, State> {
            self.0.lock().expect("the fake's state")
        }

        fn with_apps(apps: &[&str]) -> Self {
            let fake = Self::default();
            for app in apps {
                fake.add(entry(app));
            }
            fake
        }

        fn add(&self, entry: DesktopEntry) {
            self.state().entries.insert(entry.id.clone(), entry);
        }

        fn started(&self) -> Vec<String> {
            self.state()
                .calls
                .iter()
                .filter_map(|call| call.strip_prefix("start:").map(str::to_owned))
                .collect()
        }

        fn writes(&self) -> usize {
            self.state().written.len()
        }

        fn core(&self, enabled: bool) -> Core {
            Core::new(
                Box::new(self.clone()),
                Some(SOCKET.to_owned()),
                "niri".to_owned(),
                enabled,
            )
        }
    }

    impl Io for Fake {
        fn read_snapshot(&mut self) -> Option<Snapshot> {
            let mut state = self.state();
            state.calls.push("read_snapshot".to_owned());
            state.snapshot.clone()
        }
        fn write_snapshot(&mut self, snapshot: &Snapshot) -> bool {
            let mut state = self.state();
            state.calls.push("write_snapshot".to_owned());
            if state.write_fails {
                return false;
            }
            state.written.push(snapshot.clone());
            state.snapshot = Some(snapshot.clone());
            true
        }
        fn read_marker(&mut self) -> Option<String> {
            let mut state = self.state();
            state.calls.push("read_marker".to_owned());
            state.marker.clone()
        }
        fn write_marker(&mut self, text: &str) -> bool {
            let mut state = self.state();
            state.calls.push("write_marker".to_owned());
            if state.marker_fails {
                return false;
            }
            state.marker = Some(text.to_owned());
            true
        }
        fn resolve(&mut self, app_id: &str) -> Option<Resolved> {
            let state = self.state();
            let id = format!("{app_id}.desktop");
            state.entries.get(&id).map(|entry| Resolved {
                desktop_id: id,
                terminal: entry.terminal,
            })
        }
        fn autostart(&mut self, _desktop: &str) -> Autostart {
            let mut state = self.state();
            state.calls.push("autostart".to_owned());
            state.autostart.clone()
        }
        fn entry(&mut self, desktop_id: &str) -> Option<DesktopEntry> {
            self.state().entries.get(desktop_id).cloned()
        }
        fn start(&mut self, entry: &DesktopEntry) -> bool {
            self.state().calls.push(format!("start:{}", entry.id));
            true
        }
        fn request(&mut self, request: NiriRequest) -> bool {
            let mut state = self.state();
            if state.refuse_requests > 0 {
                state.refuse_requests -= 1;
                return false;
            }
            state.requests.push(request);
            true
        }
    }

    fn entry(app: &str) -> DesktopEntry {
        DesktopEntry {
            id: format!("{app}.desktop"),
            name: app.to_owned(),
            exec: format!("/usr/bin/{app}-bin --new"),
            is_application: true,
            ..DesktopEntry::default()
        }
    }

    fn saved(app: &str) -> SavedWindow {
        SavedWindow {
            app_id: app.to_owned(),
            desktop_id: Some(format!("{app}.desktop")),
            is_floating: false,
        }
    }

    /// One workspace on `DP-1` at index 2 holding `apps`.
    fn snapshot(apps: &[&str]) -> Snapshot {
        Snapshot {
            version: SNAPSHOT_VERSION,
            workspaces: vec![SavedWorkspace {
                output: "DP-1".to_owned(),
                idx: 2,
                name: None,
                windows: apps.iter().map(|app| saved(app)).collect(),
            }],
        }
    }

    fn workspace(id: u64, idx: u8) -> Workspace {
        Workspace {
            id,
            idx,
            name: None,
            output: Some("DP-1".to_owned()),
            is_active: idx == 1,
            is_focused: idx == 1,
            columns: 0,
        }
    }

    fn window(id: u64, app: &str, workspace_id: u64) -> Window {
        Window {
            id,
            app_id: Some(app.to_owned()),
            workspace_id: Some(workspace_id),
            column: Some(1),
            row: Some(1),
            ..Window::default()
        }
    }

    /// Workspaces 1 (index 1) and 7 (index 2) on `DP-1`, with `windows`.
    fn model(windows: Vec<Window>) -> NiriModel {
        NiriModel {
            workspaces: vec![workspace(1, 1), workspace(7, 2)],
            windows,
            outputs: vec!["DP-1".to_owned()],
            focused_workspace_window: None,
            casts: Vec::new(),
        }
    }

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    fn secs(value: u64) -> Duration {
        Duration::from_secs(value)
    }

    #[test]
    fn first_start_relaunches_each_entry_once_in_snapshot_order_with_a_gap() {
        let fake = Fake::with_apps(&["a", "b", "c"]);
        fake.state().snapshot = Some(snapshot(&["a", "b", "a", "c"]));
        let base = Instant::now();
        let mut core = fake.core(true);
        core.on_model(&model(Vec::new()), base);
        assert!(fake.started().is_empty(), "nothing before the first tick");
        core.tick(base);
        assert_eq!(fake.started(), ["a.desktop"]);
        core.tick(base + ms(199));
        assert_eq!(fake.started(), ["a.desktop"]);
        assert_eq!(core.next_wake(), Some(base + ms(200)));
        core.tick(base + ms(200));
        core.tick(base + ms(399));
        assert_eq!(fake.started(), ["a.desktop", "b.desktop"]);
        core.tick(base + ms(400));
        core.tick(base + secs(5));
        assert_eq!(fake.started(), ["a.desktop", "b.desktop", "c.desktop"]);
    }

    #[test]
    fn marker_is_written_before_the_first_launch() {
        let fake = Fake::with_apps(&["a"]);
        fake.state().snapshot = Some(snapshot(&["a"]));
        let base = Instant::now();
        let mut core = fake.core(true);
        core.on_model(&model(Vec::new()), base);
        core.tick(base);
        let calls = fake.state().calls.clone();
        let marker = calls.iter().position(|call| call == "write_marker");
        let start = calls.iter().position(|call| call == "start:a.desktop");
        assert!(marker.is_some() && start.is_some(), "{calls:?}");
        assert!(marker < start, "{calls:?}");
        assert_eq!(
            fake.state().marker.as_deref(),
            Some(marker_text(SOCKET).as_str())
        );
    }

    #[test]
    fn marker_write_failure_launches_nothing() {
        let fake = Fake::with_apps(&["a"]);
        fake.state().snapshot = Some(snapshot(&["a"]));
        fake.state().marker_fails = true;
        let base = Instant::now();
        let mut core = fake.core(true);
        core.on_model(&model(Vec::new()), base);
        core.tick(base);
        core.tick(base + secs(1));
        assert!(fake.started().is_empty());
    }

    #[test]
    fn no_niri_socket_means_no_restore() {
        let fake = Fake::with_apps(&["a"]);
        fake.state().snapshot = Some(snapshot(&["a"]));
        let base = Instant::now();
        let mut core = Core::new(Box::new(fake.clone()), None, "niri".to_owned(), true);
        core.on_model(&model(Vec::new()), base);
        core.tick(base + secs(1));
        assert!(fake.started().is_empty());
        assert!(!fake.state().calls.iter().any(|call| call == "write_marker"));
    }

    #[test]
    fn same_session_marker_launches_nothing() {
        let fake = Fake::with_apps(&["a"]);
        fake.state().snapshot = Some(snapshot(&["a"]));
        fake.state().marker = Some(marker_text(SOCKET));
        let base = Instant::now();
        let mut core = fake.core(true);
        core.on_model(&model(Vec::new()), base);
        core.tick(base + secs(1));
        assert!(fake.started().is_empty());
    }

    #[test]
    fn a_restart_midway_does_not_relaunch() {
        let fake = Fake::with_apps(&["a", "b"]);
        fake.state().snapshot = Some(snapshot(&["a", "b"]));
        let base = Instant::now();
        let mut first = fake.core(true);
        first.on_model(&model(Vec::new()), base);
        first.tick(base);
        assert_eq!(fake.started(), ["a.desktop"]);
        drop(first);
        let mut second = fake.core(true);
        second.on_model(&model(Vec::new()), base + ms(100));
        second.tick(base + secs(1));
        assert_eq!(
            fake.started(),
            ["a.desktop"],
            "the rest of that restore is lost"
        );
    }

    #[test]
    fn new_niri_socket_is_a_first_start_again() {
        let fake = Fake::with_apps(&["a"]);
        fake.state().snapshot = Some(snapshot(&["a"]));
        fake.state().marker = Some(marker_text("/run/user/1000/niri.wayland-1.99.sock"));
        let base = Instant::now();
        let mut core = fake.core(true);
        core.on_model(&model(Vec::new()), base);
        core.tick(base);
        assert_eq!(fake.started(), ["a.desktop"]);
    }

    #[test]
    fn windows_open_at_the_first_model_with_the_same_app_id_are_not_relaunched() {
        let fake = Fake::with_apps(&["a", "b"]);
        fake.state().snapshot = Some(snapshot(&["a", "b"]));
        let base = Instant::now();
        let mut core = fake.core(true);
        core.on_model(&model(vec![window(5, "a", 1)]), base);
        core.tick(base);
        core.tick(base + secs(1));
        assert_eq!(fake.started(), ["b.desktop"]);
        assert!(
            fake.state().requests.is_empty(),
            "a window open before the restore is never moved"
        );
    }

    #[test]
    fn terminal_entries_and_autostart_entries_are_not_launched() {
        let fake = Fake::with_apps(&["ok", "listed"]);
        fake.add(DesktopEntry {
            terminal: true,
            ..entry("tty")
        });
        fake.add(DesktopEntry {
            exec: "/opt/thing/prog --tray".to_owned(),
            ..entry("other")
        });
        {
            let mut state = fake.state();
            state.autostart.ids.insert("listed.desktop".to_owned());
            state.autostart.keys.insert("prog".to_owned());
            state.snapshot = Some(snapshot(&["tty", "listed", "other", "ok"]));
        }
        let base = Instant::now();
        let mut core = fake.core(true);
        core.on_model(&model(Vec::new()), base);
        for step in 0..10 {
            core.tick(base + ms(200 * step));
        }
        assert_eq!(fake.started(), ["ok.desktop"]);
    }

    #[test]
    fn desktop_id_with_a_slash_is_never_started() {
        let bytes = br#"{"version":1,"workspaces":[{"output":"DP-1","idx":2,"windows":[{"app_id":"x","desktop_id":"../x.desktop"}]}]}"#;
        let read = Snapshot::from_bytes(bytes).expect("the file reads");
        assert_eq!(read.workspaces[0].windows[0].desktop_id, None);
        let fake = Fake::with_apps(&["x"]);
        fake.add(DesktopEntry {
            id: "../x.desktop".to_owned(),
            ..entry("x")
        });
        fake.state().snapshot = Some(read);
        let base = Instant::now();
        let mut core = fake.core(true);
        core.on_model(&model(Vec::new()), base);
        core.tick(base + secs(1));
        assert!(fake.started().is_empty());

        let scratch = Scratch::new("slash");
        let apps = scratch.dir("apps");
        write_entry(&scratch.0, "x.desktop", "X");
        let mut io = FsIo::new(scratch.paths(vec![apps]), None);
        assert!(io.entry("../x.desktop").is_none());
    }

    #[test]
    fn disabled_setting_launches_and_writes_nothing() {
        let fake = Fake::with_apps(&["a"]);
        fake.state().snapshot = Some(snapshot(&["a"]));
        let base = Instant::now();
        let mut core = fake.core(false);
        core.on_model(&model(vec![window(5, "b", 1)]), base);
        for step in 0..100 {
            core.tick(base + secs(step));
        }
        assert!(fake.started().is_empty());
        assert_eq!(fake.writes(), 0);
        // The first start is taken all the same: a later restart in this
        // compositor run with the setting on restores nothing.
        assert!(fake.state().calls.iter().any(|call| call == "write_marker"));
        core.set_enabled(true, base + secs(100));
        core.tick(base + secs(101));
        assert!(fake.started().is_empty());
        let mut again = fake.core(true);
        again.on_model(&model(vec![window(5, "b", 1)]), base + secs(102));
        again.tick(base + secs(103));
        assert!(fake.started().is_empty());
    }

    #[test]
    fn turning_it_off_mid_restore_stops_launches() {
        let fake = Fake::with_apps(&["a", "b", "c"]);
        fake.state().snapshot = Some(snapshot(&["a", "b", "c"]));
        let base = Instant::now();
        let mut core = fake.core(true);
        core.on_model(&model(Vec::new()), base);
        core.tick(base);
        core.set_enabled(false, base + ms(100));
        core.tick(base + ms(400));
        core.on_model(&model(vec![window(42, "a", 1)]), base + ms(500));
        core.tick(base + secs(5));
        assert_eq!(fake.started(), ["a.desktop"]);
        assert!(fake.state().requests.is_empty());
    }

    #[test]
    fn new_window_is_moved_to_its_recorded_workspace_by_id() {
        let fake = Fake::with_apps(&["a"]);
        fake.state().snapshot = Some(snapshot(&["a"]));
        let base = Instant::now();
        let mut core = fake.core(true);
        core.on_model(&model(Vec::new()), base);
        core.tick(base);
        core.on_model(&model(vec![window(42, "a", 1)]), base + secs(2));
        assert_eq!(
            fake.state().requests,
            [NiriRequest::MoveWindowToWorkspace {
                window_id: 42,
                workspace_id: 7,
            }]
        );
    }

    #[test]
    fn moves_stop_when_the_restore_ends() {
        let fake = Fake::with_apps(&["a"]);
        fake.state().snapshot = Some(snapshot(&["a"]));
        let base = Instant::now();
        let mut core = fake.core(true);
        core.on_model(&model(Vec::new()), base);
        core.tick(base);
        // One launch: the restore ends one gap plus 30 s after it starts.
        core.on_model(&model(vec![window(42, "a", 1)]), base + ms(30_200));
        assert!(fake.state().requests.is_empty());
    }

    #[test]
    fn the_last_launch_still_gets_30s_of_moves() {
        let fake = Fake::with_apps(&["a", "b", "c"]);
        fake.state().snapshot = Some(snapshot(&["a", "b", "c"]));
        let base = Instant::now();
        let mut core = fake.core(true);
        core.on_model(&model(Vec::new()), base);
        for step in 0..3 {
            core.tick(base + ms(200 * step));
        }
        assert_eq!(fake.started(), ["a.desktop", "b.desktop", "c.desktop"]);
        // `c` started at 400 ms; its window 30.1 s later is still moved.
        core.on_model(&model(vec![window(44, "c", 1)]), base + ms(30_500));
        assert_eq!(
            fake.state().requests,
            [NiriRequest::MoveWindowToWorkspace {
                window_id: 44,
                workspace_id: 7,
            }]
        );
    }

    #[test]
    fn hidden_non_application_and_other_desktop_entries_are_not_launched() {
        let fake = Fake::with_apps(&["ok"]);
        fake.add(DesktopEntry {
            hidden: true,
            ..entry("hidden")
        });
        fake.add(DesktopEntry {
            is_application: false,
            ..entry("link")
        });
        fake.add(DesktopEntry {
            only_show_in: vec!["GNOME".to_owned()],
            ..entry("gnome")
        });
        fake.add(DesktopEntry {
            not_show_in: vec!["niri".to_owned()],
            ..entry("notniri")
        });
        fake.add(DesktopEntry {
            only_show_in: vec!["niri".to_owned()],
            no_display: true,
            ..entry("helper")
        });
        fake.state().snapshot = Some(snapshot(&[
            "hidden", "link", "gnome", "notniri", "helper", "ok",
        ]));
        let base = Instant::now();
        let mut core = fake.core(true);
        core.on_model(&model(Vec::new()), base);
        for step in 0..10 {
            core.tick(base + ms(200 * step));
        }
        assert_eq!(
            fake.started(),
            ["helper.desktop", "ok.desktop"],
            "NoDisplay alone does not refuse an entry"
        );
    }

    #[test]
    fn a_protected_start_turned_on_later_keeps_the_session_and_restores_nothing() {
        let fake = Fake::with_apps(&["a", "b"]);
        fake.state().snapshot = Some(snapshot(&["a"]));
        let base = Instant::now();
        // The worker spawned off (a protected start); the first model takes
        // the first start.
        let mut core = fake.core(false);
        core.on_model(&model(vec![window(5, "b", 7)]), base);
        // The first clean read sends the value in force; a second read
        // sends it again, which changes nothing.
        core.set_enabled(true, base + secs(1));
        core.set_enabled(true, base + secs(2));
        for step in 2..10 {
            core.tick(base + secs(step));
        }
        assert!(fake.started().is_empty(), "the first start was taken");
        assert_eq!(fake.state().written, [snapshot(&["b"])]);
    }

    #[test]
    fn the_variable_turns_the_restore_off_by_the_shared_rule() {
        assert_eq!(RESTORE_ENABLED_VAR, "CELESTINA_SESSION_RESTORE");
        for (value, allowed) in [
            (None, true),
            (Some(""), true),
            (Some("1"), true),
            (Some("0"), false),
            (Some("false"), false),
            (Some(" FALSE "), false),
        ] {
            assert_eq!(allowed_by(value), allowed, "{value:?}");
        }
    }

    #[test]
    fn a_full_request_queue_drops_the_move_and_goes_on() {
        let fake = Fake::with_apps(&["a", "b"]);
        fake.state().snapshot = Some(snapshot(&["a", "b"]));
        let base = Instant::now();
        let mut core = fake.core(true);
        core.on_model(&model(Vec::new()), base);
        core.tick(base);
        core.tick(base + ms(200));
        fake.state().refuse_requests = 1;
        core.on_model(&model(vec![window(42, "a", 1)]), base + secs(1));
        core.on_model(
            &model(vec![window(42, "a", 1), window(43, "b", 1)]),
            base + secs(2),
        );
        assert_eq!(
            fake.state().requests,
            [NiriRequest::MoveWindowToWorkspace {
                window_id: 43,
                workspace_id: 7,
            }],
            "the refused move is not asked again"
        );
    }

    /// A core in a session that already restored: the marker matches.
    fn settled(fake: &Fake) -> Core {
        fake.state().marker = Some(marker_text(SOCKET));
        fake.core(true)
    }

    #[test]
    fn change_is_written_after_2s() {
        let fake = Fake::with_apps(&["a"]);
        let base = Instant::now();
        let mut core = settled(&fake);
        core.on_model(&model(vec![window(42, "a", 7)]), base);
        core.tick(base + ms(1999));
        assert_eq!(fake.writes(), 0);
        assert_eq!(core.next_wake(), Some(base + secs(2)));
        core.tick(base + secs(2));
        assert_eq!(fake.state().written, [snapshot(&["a"])]);
    }

    #[test]
    fn a_failed_write_is_tried_again_after_the_debounce() {
        let fake = Fake::with_apps(&["a"]);
        fake.state().write_fails = true;
        let base = Instant::now();
        let mut core = settled(&fake);
        core.on_model(&model(vec![window(42, "a", 7)]), base);
        core.tick(base + secs(2));
        assert_eq!(fake.writes(), 0);
        fake.state().write_fails = false;
        core.tick(base + secs(3));
        assert_eq!(fake.writes(), 0, "the retry waits its own debounce");
        core.tick(base + secs(4));
        assert_eq!(fake.state().written, [snapshot(&["a"])]);
    }

    #[test]
    fn no_write_while_restore_runs() {
        let fake = Fake::with_apps(&["a"]);
        fake.state().snapshot = Some(snapshot(&["a", "a"]));
        let base = Instant::now();
        let mut core = fake.core(true);
        core.on_model(&model(Vec::new()), base);
        core.tick(base);
        core.on_model(&model(vec![window(42, "a", 7)]), base + secs(1));
        for step in 2..30 {
            core.tick(base + secs(step));
        }
        assert_eq!(fake.writes(), 0);
        core.tick(base + ms(30_200));
        assert_eq!(fake.state().written, [snapshot(&["a"])]);
    }

    #[test]
    fn empty_model_after_a_restore_is_not_written_for_15s() {
        let fake = Fake::with_apps(&["a"]);
        fake.state().snapshot = Some(snapshot(&["a"]));
        let base = Instant::now();
        let mut core = fake.core(true);
        core.on_model(&model(Vec::new()), base);
        core.tick(base);
        core.on_model(&model(vec![window(42, "a", 7)]), base + secs(1));
        core.tick(base + secs(31));
        assert_eq!(fake.writes(), 0, "the restored session equals the file");
        core.on_model(&model(Vec::new()), base + secs(32));
        core.tick(base + secs(46));
        assert_eq!(fake.writes(), 0);
        core.tick(base + secs(47));
        assert_eq!(fake.state().written, [Snapshot::empty()]);
    }

    #[test]
    fn freeze_writes_at_once_and_later_models_write_nothing_for_60s() {
        let fake = Fake::with_apps(&["a", "b"]);
        let base = Instant::now();
        let mut core = settled(&fake);
        core.on_model(&model(vec![window(42, "a", 7)]), base);
        core.freeze(base + secs(1));
        assert_eq!(fake.state().written, [snapshot(&["a"])]);
        core.on_model(&model(vec![window(43, "b", 7)]), base + secs(2));
        core.tick(base + secs(60));
        assert_eq!(fake.writes(), 1);
        core.tick(base + secs(61));
        assert_eq!(fake.writes(), 2);
    }

    #[test]
    fn freeze_during_a_restore_writes_nothing() {
        let fake = Fake::with_apps(&["a", "b"]);
        fake.state().snapshot = Some(snapshot(&["a", "b"]));
        let base = Instant::now();
        let mut core = fake.core(true);
        core.on_model(&model(Vec::new()), base);
        core.tick(base);
        core.on_model(&model(vec![window(42, "a", 7)]), base + secs(1));
        core.freeze(base + secs(2));
        assert_eq!(fake.writes(), 0, "half a restore never replaces the file");
    }

    #[test]
    fn withdrawn_model_freezes_writes() {
        let fake = Fake::with_apps(&["a"]);
        let base = Instant::now();
        let mut core = settled(&fake);
        core.on_model(&model(vec![window(42, "a", 7)]), base);
        core.on_model(&NiriModel::default(), base + secs(1));
        core.tick(base + secs(3));
        core.tick(base + secs(60));
        assert_eq!(fake.writes(), 0);
        core.tick(base + secs(61));
        assert_eq!(fake.state().written, [snapshot(&["a"])]);
    }

    #[test]
    fn handle_keeps_the_newest_model() {
        let handle = SessionRestoreHandle {
            mailbox: Arc::new(Mailbox::default()),
        };
        handle.model(&model(vec![window(1, "a", 1)]));
        handle.model(&model(vec![window(2, "b", 1)]));
        handle.freeze();
        let taken = handle.mailbox.wait(Instant::now());
        assert_eq!(taken.model, Some(model(vec![window(2, "b", 1)])));
        assert!(taken.freeze);
        assert!(handle.mailbox.wait(Instant::now()).is_empty());
    }

    #[test]
    fn a_model_posted_after_an_unread_freeze_is_dropped() {
        let handle = SessionRestoreHandle {
            mailbox: Arc::new(Mailbox::default()),
        };
        handle.model(&model(vec![window(1, "a", 1)]));
        handle.freeze();
        // The applications start closing while the worker is busy.
        handle.model(&model(Vec::new()));
        let taken = handle.mailbox.wait(Instant::now());
        assert_eq!(taken.model, Some(model(vec![window(1, "a", 1)])));
        assert!(taken.freeze);
        // Once the worker has read the freeze, models are taken again.
        handle.model(&model(vec![window(2, "b", 1)]));
        let taken = handle.mailbox.wait(Instant::now());
        assert_eq!(taken.model, Some(model(vec![window(2, "b", 1)])));
        assert!(!taken.freeze);
    }

    /// A fresh directory for one test, removed when the guard drops.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let directory = std::env::temp_dir().join(format!(
                "celestina-session-restore-{name}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&directory);
            std::fs::create_dir_all(&directory).expect("a test directory");
            Self(directory)
        }

        fn dir(&self, name: &str) -> PathBuf {
            let dir = self.0.join(name);
            std::fs::create_dir_all(&dir).expect("a directory");
            dir
        }

        fn paths(&self, desktop_dirs: Vec<PathBuf>) -> Paths {
            Paths {
                snapshot: self.0.join("state").join("session.json"),
                marker: self.0.join("runtime").join("session-restore"),
                desktop_dirs,
                autostart_dirs: vec![self.0.join("autostart")],
            }
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn write_entry(dir: &std::path::Path, id: &str, name: &str) {
        let body = format!("[Desktop Entry]\nType=Application\nName={name}\nExec={name}\n");
        std::fs::write(dir.join(id), body).expect("a desktop file");
    }

    #[test]
    fn fs_io_writes_the_snapshot_private_and_atomically() {
        use std::os::unix::fs::PermissionsExt;
        let scratch = Scratch::new("write");
        let paths = scratch.paths(Vec::new());
        let file = paths.snapshot.clone();
        let mut io = FsIo::new(paths, None);
        assert!(io.write_snapshot(&snapshot(&["a"])));
        let mode = std::fs::metadata(&file)
            .expect("the file")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(io.read_snapshot(), Some(snapshot(&["a"])));
        let siblings: Vec<_> = std::fs::read_dir(file.parent().expect("a parent"))
            .expect("the directory")
            .filter_map(Result::ok)
            .map(|item| item.file_name())
            .collect();
        assert_eq!(siblings, ["session.json"]);
        assert!(io.write_marker("socket\n"));
        assert_eq!(io.read_marker().as_deref(), Some("socket\n"));
    }

    #[test]
    fn fs_io_reads_garbage_as_none() {
        let scratch = Scratch::new("garbage");
        let paths = scratch.paths(Vec::new());
        let mut io = FsIo::new(paths.clone(), None);
        assert_eq!(io.read_snapshot(), None, "no file");
        std::fs::create_dir_all(paths.snapshot.parent().expect("a parent")).expect("a dir");
        std::fs::write(&paths.snapshot, b"{not json").expect("a file");
        assert_eq!(io.read_snapshot(), None);
        std::fs::write(&paths.snapshot, vec![b' '; MAX_SNAPSHOT_BYTES + 1]).expect("a file");
        assert_eq!(io.read_snapshot(), None);
    }

    #[test]
    fn fs_io_resolves_app_id_then_lowercase() {
        let scratch = Scratch::new("resolve");
        let apps = scratch.dir("apps");
        write_entry(&apps, "firefox.desktop", "Firefox");
        let mut io = FsIo::new(scratch.paths(vec![apps]), None);
        assert_eq!(
            io.resolve("Firefox"),
            Some(Resolved {
                desktop_id: "firefox.desktop".to_owned(),
                terminal: false,
            })
        );
        assert_eq!(io.resolve("unknown"), None);
    }

    #[test]
    fn fs_io_request_without_a_queue_is_refused() {
        let scratch = Scratch::new("queue");
        let mut io = FsIo::new(scratch.paths(Vec::new()), None);
        assert!(!io.request(NiriRequest::FocusWindow(1)));
        let (queue, received) = std::sync::mpsc::sync_channel(1);
        let mut io = FsIo::new(scratch.paths(Vec::new()), Some(queue));
        assert!(io.request(NiriRequest::FocusWindow(1)));
        assert!(
            !io.request(NiriRequest::FocusWindow(2)),
            "a full queue refuses"
        );
        assert_eq!(received.try_recv(), Ok(NiriRequest::FocusWindow(1)));
    }
}
