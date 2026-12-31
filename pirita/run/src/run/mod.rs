//! `pirita --run <id>`: the watcher that prepares the prefix, starts one
//! program, follows it by its token, counts play time without pauses, and
//! answers Guide.

pub mod centre;
mod native;
mod scripts;
pub mod state;

#[cfg(test)]
mod tests;

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, ExitCode};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use melibea_client::Message;
use pirita_core::catalogue::{detect, find_runner, Family, Runner};
use pirita_core::ids::ProgramId;
use pirita_core::launch::{
    needs_import, plan, prefix_env, record, Components, Gpu, HostTools, LaunchCtx, LaunchPlan,
    RunnerLayout, RUNNER_LIB_DIRS,
};
use pirita_core::settings::{resolve, Effective};
use pirita_core::store::{self, BottleFile};
use pirita_core::{ScriptFault, ScriptMoment};

use pirita_io::pad::{self, PadEvent};
use pirita_io::paths::Dirs;
use pirita_io::sandbox::{self, BusProxy, Place, Run, Sandbox, SandboxError};
use pirita_io::watch::output;
use pirita_io::watch::{
    guide,
    liveness::{self, Liveness},
    melibea::{self, Client, Subscription},
    pause::Tracker,
    session::{self, Ledger, Session},
    CGROUP, PROC,
};
use pirita_io::{bottles_override, controller, prefix, script, tools, wine};

/// The pause between two liveness scans.
pub const SCAN_EVERY: Duration = Duration::from_secs(2);
/// The wait between a list change or a resume and the extra scan it asks for.
const QUICK_SCAN: Duration = Duration::from_millis(250);
/// Bytes of a runner's `wineserver` searched for `ntsync` support.
const MAX_WINESERVER: u64 = 32 << 20;

#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error("no home folder to keep Pirita's data in")]
    NoHome,
    #[error("no program with id {0}")]
    NoProgram(String),
    #[error("{0} is already running")]
    AlreadyRunning(String),
    #[error("runner {0} is not installed")]
    NoRunner(String),
    #[error("{0} has no execute permission")]
    NotExecutable(PathBuf),
    #[error("{0}")]
    Prepare(String),
    #[error("the before script did not let the game start: {0:?}")]
    Script(ScriptFault),
    #[error(transparent)]
    Sandbox(#[from] SandboxError),
    #[error("gamemode's D-Bus proxy did not start: {0}")]
    Bus(SandboxError),
    /// A program that runs unisolated could not be spawned: no sandbox failed.
    #[error(transparent)]
    Spawn(SandboxError),
}

impl RunError {
    /// The failure the window shows, when the sandbox kept the program from
    /// starting.
    fn failure(&self) -> Option<state::Failure> {
        match self {
            Self::Sandbox(SandboxError::MissingBwrap) => Some(state::Failure::NoBwrap),
            Self::Sandbox(_) => Some(state::Failure::Start),
            Self::Bus(_) => Some(state::Failure::Bus),
            Self::NoRunner(_) => Some(state::Failure::NoRunner),
            Self::NotExecutable(_) => Some(state::Failure::NotExecutable),
            Self::Prepare(_) | Self::Spawn(_) => Some(state::Failure::Launch),
            Self::Script(fault) => Some(state::Failure::Script(ScriptMoment::Before, *fault)),
            _ => None,
        }
    }
}

pub fn main(id: ProgramId) -> ExitCode {
    let mut marker = None;
    match watch(&id, &mut marker) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("pirita: {error}");
            if let Some(failure) = error.failure() {
                match (marker.as_mut(), celestina_core::xdg::runtime_dir()) {
                    (Some(marker), _) => marker.fail(failure),
                    (None, Ok(runtime)) => state::write_failure(&runtime, &id, failure),
                    (None, Err(_)) => {}
                }
            }
            ExitCode::FAILURE
        }
    }
}

/// The `pirita.toml` holding `id`, among bottles then loose programs.
pub fn find_program(dirs: &Dirs, id: &ProgramId) -> Option<(PathBuf, BottleFile)> {
    for root in [&dirs.bottles, &dirs.loose] {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path().join("pirita.toml");
            let Ok(file) = store::load(&path) else {
                continue;
            };
            if file.programs.iter().any(|program| program.id == *id) {
                return Some((path, file));
            }
        }
    }
    None
}

/// Where a runner's `wine`, `wineserver` and libraries are.
pub fn layout(runner: &Runner) -> RunnerLayout {
    let bin = runner.wine.parent().unwrap_or(Path::new("/")).to_owned();
    let dist = bin.parent().unwrap_or(Path::new("/")).to_owned();
    RunnerLayout {
        lib_dirs: RUNNER_LIB_DIRS
            .iter()
            .map(|dir| dist.join(dir))
            .filter(|dir| dir.is_dir())
            .collect(),
        is_proton: runner.family == Family::Proton,
        wine: runner.wine.clone(),
        wineserver: bin.join("wineserver"),
        dist,
    }
}

/// Whether a live watcher already marked `id`.
fn is_live(runtime: &Path, proc_root: &Path, id: &ProgramId) -> bool {
    state::read_all(runtime, proc_root).contains_key(id)
}

/// `marked` holds the program's live state until the watcher's loop takes it.
fn watch(id: &ProgramId, marked: &mut Option<state::Marker>) -> Result<(), RunError> {
    let dirs = Dirs::from_env().ok_or(RunError::NoHome)?;
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or(RunError::NoHome)?;
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    let (toml_path, mut file) =
        find_program(&dirs, id).ok_or_else(|| RunError::NoProgram(id.0.clone()))?;
    // A bottle from before isolation, run before the window ever loaded it.
    if file.isolation_unset {
        bottles_override::migrate(
            &toml_path,
            &mut file,
            bottles_override::read(&home).as_deref(),
            &home,
            &dirs.data(),
        );
    }
    // Read first, so a start that fails below does not leave it for another.
    let skip_before = celestina_core::xdg::runtime_dir()
        .is_ok_and(|runtime| state::take_skip_before_script(&runtime, id));
    if let Ok(runtime) = celestina_core::xdg::runtime_dir() {
        if is_live(&runtime, Path::new(PROC), id) {
            return Err(RunError::AlreadyRunning(id.0.clone()));
        }
    }
    // Said from the start: preparing a prefix can take long, and a window
    // asked to cancel must have someone to ask.
    let marker = marked.insert(state::Marker::new(
        celestina_core::xdg::runtime_dir().ok().as_deref(),
        id,
    ));
    marker.drop_asks();
    marker.set(state::LiveState::Starting);
    let home_dir = toml_path.parent().unwrap_or(Path::new("/")).to_owned();
    let prefix_dir = home_dir.join("prefix");
    let program = file
        .programs
        .iter()
        .find(|program| program.id == *id)
        .cloned()
        .ok_or_else(|| RunError::NoProgram(id.0.clone()))?;
    let base = file.bottle.base.clone();
    let effective = resolve(&base, &program.settings);
    // Ahead of the preparation: it may mount the disk the game is on.
    let scripts = scripts::Scripts::new(&dirs, &home, &program, &effective);
    // The last run's after script may still be undoing what the before one does.
    if let Ok(runtime) = celestina_core::xdg::runtime_dir() {
        let cancelled = &mut || marker.cancel_asked();
        if state::lock_scripts(&runtime, id, script::LIMIT, cancelled).is_none() {
            return Ok(());
        }
    }
    if !skip_before {
        match scripts.before(&mut || marker.cancel_asked()) {
            script::Outcome::Done | script::Outcome::StillRunning => {}
            script::Outcome::Cancelled => return Ok(()),
            script::Outcome::Failed(fault) => return Err(RunError::Script(fault)),
        }
    }
    if program.native {
        return native::watch(
            native::Job {
                dirs: &dirs,
                home_dir,
                program: &program,
                base: &base,
                scripts,
            },
            marked,
        );
    }
    let wanted = effective.runner.clone();
    let installed = detect(&dirs.roots(&home, &path_var));
    let runner = find_runner(&installed, &wanted, |r| (&r.id, r.source))
        .ok_or_else(|| RunError::NoRunner(wanted.0.clone()))?;
    let runner = layout(runner);
    let host_env: Vec<(String, String)> = pirita_io::host_env();
    let ctx = LaunchCtx {
        prefix: prefix_dir.clone(),
        bottle_dir: home_dir,
        ntsync: ntsync(&runner.wineserver),
        wayland_display: std::env::var_os("WAYLAND_DISPLAY").is_some(),
        gpu: gpu(),
        token: token(),
        tools: tools::check(&path_var).launch(),
        components: Components {
            nvapi: Some(dirs.components.join("nvapi")).filter(|dir| dir.is_dir()),
            latencyflex: Some(dirs.components.join("latencyflex")).filter(|dir| dir.is_dir()),
            root: dirs.components.clone(),
        },
        host_env: host_env.clone(),
        runner,
    };
    let launch = plan(&base, &program, &ctx);
    for warning in &launch.warnings {
        eprintln!("pirita: {warning:?}");
    }
    let host = sandbox::Host::from_env(&dirs, host_env.clone());
    let isolated = |place: Place<'_>, run: Run| -> Result<Sandbox, SandboxError> {
        if !effective.isolate {
            return Ok(Sandbox::off());
        }
        let host = host.as_ref().map_err(|_| SandboxError::NoHost)?;
        sandbox::sandbox(host, &dirs, &effective, place, run)
    };
    if !effective.isolate {
        eprintln!("pirita: {} runs without isolation", id.0);
    }
    let tool_place = Place {
        runner: Some(&ctx.runner.dist),
        prefix: &prefix_dir,
        exe: None,
        cwd: &prefix_dir,
    };
    let tool_sandbox = isolated(tool_place, Run::Tool)?;
    // Before the game's sandbox, which hides the DualSense only if the virtual
    // pad is there; kept until this watcher returns.
    let controller = controller::hold(effective.controller);
    let game_sandbox = isolated(
        Place {
            runner: Some(&ctx.runner.dist),
            prefix: &prefix_dir,
            exe: Some(&program.exe),
            cwd: &launch.cwd,
        },
        Run::Game,
    )?;
    prefix::apply_installs(&launch).map_err(|error| RunError::Prepare(error.to_string()))?;
    let mut applied = None;
    if needs_import(&file.bottle.applied_registry, &launch.registry) {
        let env = prefix_env(&host_env, &ctx.runner, &prefix_dir).into_vec();
        match wine::reg_import(
            &tool_sandbox,
            &ctx.runner.wine,
            &env,
            &prefix_dir,
            &launch.registry,
            &mut || !marker.cancel_asked(),
        ) {
            Ok(()) => applied = Some(record(&launch.registry)),
            Err(error) => eprintln!("pirita: registry not applied: {error}"),
        }
    }
    let last_wine = wine::version(&ctx.runner.wine)
        .map_err(|error| eprintln!("pirita: {error}"))
        .ok();
    // The window may have saved this file while regedit ran: reread it and
    // set only the two fields the watcher owns.
    if applied.is_some() || last_wine.is_some() {
        match store::load(&toml_path) {
            Ok(mut fresh) => {
                if let Some(applied) = applied {
                    fresh.bottle.applied_registry = applied;
                }
                if last_wine.is_some() {
                    fresh.bottle.last_wine = last_wine;
                }
                if let Err(error) = store::save(&toml_path, &fresh) {
                    eprintln!("pirita: {error}");
                }
            }
            Err(error) => eprintln!("pirita: {error}"),
        }
    }
    play(
        Play {
            dirs: &dirs,
            program: id,
            name: program.name.clone(),
            detail: crate::copy::centre_bottle_runner(&file.bottle.name, &wanted.0),
            close: centre::CloseCtx {
                wineserver: Some(ctx.runner.wineserver.clone()),
                env: prefix_env(&host_env, &ctx.runner, &prefix_dir).into_vec(),
                dirs: dirs.clone(),
                home_dir: ctx.bottle_dir.clone(),
                program: id.clone(),
                sandbox: tool_sandbox,
            },
            host: host.as_ref().ok(),
            host_env: &host_env,
            effective: &effective,
            tools: &ctx.tools,
            sandbox: game_sandbox,
            launch: &launch,
            token: ctx.token.clone(),
            window: output::FirstWindow::before,
            controller,
            scripts,
        },
        marked,
    )
}

/// A prepared launch, ready to start and follow.
struct Play<'a> {
    dirs: &'a Dirs,
    program: &'a ProgramId,
    name: String,
    /// The control centre's line under the name.
    detail: String,
    close: centre::CloseCtx,
    host: Option<&'a sandbox::Host>,
    host_env: &'a [(String, String)],
    effective: &'a Effective,
    tools: &'a HostTools,
    sandbox: Sandbox,
    launch: &'a LaunchPlan,
    token: String,
    /// Read just before the start, so the game's window is a new one.
    window: fn() -> output::FirstWindow,
    /// Given back when the game ends, before the after script.
    controller: Option<controller::Hold>,
    scripts: scripts::Scripts,
}

/// Starts the launch, follows it until it ends and records its play time.
fn play(job: Play<'_>, marked: &mut Option<state::Marker>) -> Result<(), RunError> {
    let id = job.program;
    // Only gamemode reaches the session bus, through a filtering proxy that
    // lives as long as this watcher follows the game.
    let proxy = match (
        job.host,
        sandbox::needs_bus(job.effective, job.tools, &job.sandbox),
    ) {
        (Some(host), true) => Some(bus_proxy(host, job.host_env, &job.token)?),
        _ => None,
    };
    let game_sandbox = match &proxy {
        Some(proxy) => job.sandbox.with_bus(proxy.socket()),
        None => job.sandbox,
    };
    // "Cancelar" pressed while the prefix was being prepared.
    if marked
        .as_ref()
        .is_some_and(|marker| marker.take(state::Ask::Close))
    {
        return Ok(());
    }
    let window = (job.window)().send_to(job.effective.output.clone());
    let child = sandbox::start(&game_sandbox, job.launch).map_err(|error| {
        if game_sandbox.is_on() {
            RunError::Sandbox(error)
        } else {
            RunError::Spawn(error)
        }
    })?;
    let started = session::unix_now();
    let base = session::totals(&job.dirs.sessions, centre::day_start(started))
        .ok()
        .and_then(|sums| sums.get(id).copied())
        .unwrap_or_default();
    let Some(marker) = marked.take() else {
        return Ok(());
    };
    let paused = centre::run(
        child,
        centre::Job {
            token: job.token,
            close: job.close,
            facts: centre::Facts {
                name: job.name,
                detail: job.detail,
                today: base.today,
                total: base.total,
            },
            base,
            started,
            marker,
            window,
        },
    );
    drop(proxy);
    let session = Session {
        program: id.clone(),
        start: started,
        end: session::unix_now(),
        paused_secs: paused.as_secs(),
    };
    if let Err(error) = Ledger::append(&job.dirs.sessions, &session) {
        eprintln!("pirita: play time not recorded: {error}");
    }
    drop(job.controller);
    let runtime = celestina_core::xdg::runtime_dir().ok();
    let _running = runtime
        .as_deref()
        .and_then(|runtime| state::lock_scripts(runtime, id, script::LIMIT, &mut || false));
    if let Some(fault) = job.scripts.after() {
        if let Ok(runtime) = celestina_core::xdg::runtime_dir() {
            // Why the game did not open says more than its after script.
            if !state::read_failures(&runtime).contains_key(id) {
                let failure = state::Failure::Script(ScriptMoment::After, fault);
                state::write_failure(&runtime, id, failure);
            }
        }
    }
    Ok(())
}

/// The D-Bus proxy for gamemode. A failure keeps the game from starting
/// and is shown in the window.
fn bus_proxy(
    host: &sandbox::Host,
    host_env: &[(String, String)],
    token: &str,
) -> Result<BusProxy, RunError> {
    let address = host_env
        .iter()
        .find(|(name, _)| name == "DBUS_SESSION_BUS_ADDRESS")
        .map(|(_, value)| value.as_str())
        .ok_or_else(|| RunError::Bus(SandboxError::Start("no session bus".to_owned())))?;
    BusProxy::start(host, address, token).map_err(RunError::Bus)
}

/// Follows the launch until only `wineserver` is left; returns the time it
/// spent frozen. `bridge` carries the pause state to the control centre and
/// its commands back.
fn follow(
    mut child: Child,
    token: &str,
    bridge: &mut centre::Bridge,
    window: output::FirstWindow,
) -> Duration {
    let client = Client::from_env().ok();
    let guide = guide_events();
    let mut subscription: Option<Subscription> = None;
    let mut last_attempt: Option<Instant> = None;
    let mut tracker = Tracker::new();
    let mut liveness = Liveness::default();
    let mut launcher_done = false;
    // A list change or a resume reads the cgroup again soon, without
    // waiting out the scan period; only the regular scan ends the session.
    let mut quick_scan: Option<Instant> = None;
    // The launcher's windows and the game's, to the chosen monitor.
    let mut placement = window.placement(Instant::now());
    let mut alive: Vec<u32> = Vec::new();
    let mut opening = Opening::new(window, Instant::now());
    bridge.set_starting(true);
    loop {
        if !launcher_done {
            // Reap the launcher; a launcher that exits leaves its game running.
            launcher_done = matches!(child.try_wait(), Ok(Some(_)));
        }
        let now = Instant::now();
        let scan = liveness::scan(Path::new(PROC), Path::new(CGROUP), token);
        tracker.on_scan(scan.frozen, now);
        if liveness.feed(&scan) {
            let paused = tracker.paused(Instant::now());
            // Before the marker goes: a reader always finds one or the other.
            if opening.waiting() && !bridge.is_closing() {
                let secs = opening.since.elapsed().as_secs();
                bridge.fail(state::Failure::Ended(
                    u32::try_from(secs).unwrap_or(u32::MAX),
                ));
            }
            bridge.ended();
            return paused;
        }
        bridge.publish(tracker.state(), tracker.paused(now), now);
        alive.clone_from(&scan.alive);
        let until = now + SCAN_EVERY;
        while Instant::now() < until {
            let changed = if let Some(client) = &client {
                pump(client, &mut subscription, &mut last_attempt, &mut tracker)
            } else {
                thread::sleep(melibea::POLL);
                false
            };
            let pressed = guide.try_recv().is_ok();
            if pressed {
                if let Some(client) = &client {
                    bridge.guide(client);
                }
                // Presses queued until the answer came are that press.
                while guide.try_recv().is_ok() {}
            }
            let asked = bridge.commands(client.as_ref(), token);
            if changed || asked || pressed {
                quick_scan = Some(Instant::now() + QUICK_SCAN);
            }
            let now = Instant::now();
            if quick_scan.is_some_and(|at| now >= at) {
                quick_scan = None;
                let scan = liveness::scan(Path::new(PROC), Path::new(CGROUP), token);
                tracker.on_scan(scan.frozen, now);
                alive = scan.alive;
            }
            if let Some(window) = opening.over(&alive, now) {
                bridge.set_window(window);
                bridge.set_starting(false);
            }
            if let Some(placement) = &mut placement {
                if !bridge.is_closing() {
                    placement.step(&alive, now);
                }
            }
            bridge.publish(tracker.state(), tracker.paused(now), now);
        }
    }
}

/// How often the first window is looked for.
const WINDOW_EVERY: Duration = Duration::from_millis(500);
/// A game with no window by then counts as running.
const WINDOW_LIMIT: Duration = Duration::from_secs(60);

/// The wait for a game's first window.
pub(crate) struct Opening {
    window: Option<output::FirstWindow>,
    since: Instant,
    next: Instant,
}

impl Opening {
    pub(crate) fn new(window: output::FirstWindow, now: Instant) -> Self {
        Self {
            window: Some(window),
            since: now,
            next: now,
        }
    }

    pub(crate) fn waiting(&self) -> bool {
        self.window.is_some()
    }

    /// The game's window when the wait ends on this call: a window of
    /// `pids`, or none at the limit.
    pub(crate) fn over(&mut self, pids: &[u32], now: Instant) -> Option<Option<u64>> {
        let window = self.window.as_ref()?;
        if now < self.next {
            return None;
        }
        self.next = now + WINDOW_EVERY;
        let limit = now.duration_since(self.since) >= WINDOW_LIMIT;
        let found = (!pids.is_empty()).then(|| window.first(pids)).flatten();
        let ended = found.or(limit.then_some(None))?;
        self.window = None;
        Some(ended)
    }
}

/// Reads what the subscription has (waiting at most one poll), connecting
/// again at most once a second; whether the suspended list changed.
fn pump(
    client: &Client,
    subscription: &mut Option<Subscription>,
    last_attempt: &mut Option<Instant>,
    tracker: &mut Tracker,
) -> bool {
    let Some(open) = subscription else {
        if last_attempt.is_none_or(|at| at.elapsed() >= melibea::RECONNECT) {
            *last_attempt = Some(Instant::now());
            *subscription = client.subscribe().ok();
            if subscription.is_some() {
                tracker.resubscribed();
            }
        } else {
            thread::sleep(melibea::POLL);
        }
        return false;
    };
    match open.next_message() {
        Ok(Some(Message::Suspended { revision, windows })) => {
            tracker.on_suspended(revision, &windows, Instant::now());
            true
        }
        Ok(_) => false,
        Err(_) => {
            *subscription = None;
            tracker.unlinked();
            true
        }
    }
}

/// Guide presses, once this watcher holds the Guide lock.
fn guide_events() -> Receiver<()> {
    let (send, receive) = mpsc::channel();
    let Ok(runtime) = celestina_core::xdg::runtime_dir() else {
        return receive;
    };
    let spawned = thread::Builder::new()
        .name("pirita-guide".into())
        .spawn(move || {
            let Ok(_lock) = guide::Lock::acquire(&runtime) else {
                return;
            };
            let _pad =
                pad::spawn(move |_, event| event != PadEvent::Guide || send.send(()).is_ok());
            // The lock and the gamepad are held until the watcher's process ends.
            loop {
                thread::park();
            }
        });
    if let Err(error) = spawned {
        eprintln!("pirita: no Guide: {error}");
    }
    receive
}

fn ntsync(wineserver: &Path) -> bool {
    if File::open("/dev/ntsync").is_err() {
        return false;
    }
    let mut bytes = Vec::new();
    let read =
        File::open(wineserver).and_then(|file| file.take(MAX_WINESERVER).read_to_end(&mut bytes));
    read.is_ok() && bytes.windows(6).any(|window| window == b"ntsync")
}

/// The GPU vendor a discrete-GPU launch aims at: NVIDIA when present, then
/// AMD, else Intel.
fn gpu() -> Gpu {
    let mut vendors = Vec::new();
    if let Ok(cards) = fs::read_dir("/sys/class/drm") {
        for card in cards.flatten().take(64) {
            let mut text = String::new();
            let read = File::open(card.path().join("device/vendor"))
                .and_then(|file| file.take(16).read_to_string(&mut text));
            if read.is_ok() {
                vendors.push(text.trim().to_owned());
            }
        }
    }
    if vendors.iter().any(|vendor| vendor == "0x10de") {
        Gpu::Nvidia
    } else if vendors.iter().any(|vendor| vendor == "0x1002") {
        Gpu::Amd
    } else {
        Gpu::Intel
    }
}

/// 128 random bits as hex; the time and pid when `/dev/urandom` is closed.
fn token() -> String {
    let mut bytes = [0u8; 16];
    if File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .is_ok()
    {
        return bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    format!("{nanos:x}-{:x}", std::process::id())
}
