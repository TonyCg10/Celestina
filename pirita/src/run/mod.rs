//! `pirita --run <id>`: the watcher that prepares the prefix, starts one
//! program, follows it by its token, counts play time without pauses, and
//! answers Guide.

pub mod centre;
pub mod close;
pub mod guide;
pub mod liveness;
pub mod melibea;
pub mod pause;
pub mod session;
pub mod state;

#[cfg(test)]
mod tests;

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use melibea_client::Message;
use pirita_core::catalogue::{detect, Family, Runner};
use pirita_core::ids::ProgramId;
use pirita_core::launch::{
    needs_import, plan, prefix_env, record, Components, Gpu, LaunchCtx, RunnerLayout,
    RUNNER_LIB_DIRS,
};
use pirita_core::settings::resolve;
use pirita_core::store::{self, BottleFile};
use pirita_core::Program;

use crate::io::paths::Dirs;
use crate::io::{prefix, tools, wine};
use crate::pad::{self, PadEvent};
use liveness::Liveness;
use melibea::{Client, Subscription};
use pause::{PauseState, Tracker};
use session::{Ledger, Session};

/// The pause between two liveness scans.
pub const SCAN_EVERY: Duration = Duration::from_secs(2);
/// The wait between a list change or a resume and the extra scan it asks for.
const QUICK_SCAN: Duration = Duration::from_millis(250);
/// Bytes of a runner's `wineserver` searched for `ntsync` support.
const MAX_WINESERVER: u64 = 32 << 20;
const PROC: &str = "/proc";
const CGROUP: &str = "/sys/fs/cgroup";

#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error("no home folder to keep Pirita's data in")]
    NoHome,
    #[error("no program with id {0}")]
    NoProgram(String),
    #[error("program {program} has no secondary executable {index}")]
    NoSecondary { program: String, index: usize },
    #[error("{0} is already running")]
    AlreadyRunning(String),
    #[error("runner {0} is not installed")]
    NoRunner(String),
    #[error("{0}")]
    Prepare(String),
    #[error("cannot start {program}: {source}")]
    Spawn {
        program: PathBuf,
        source: std::io::Error,
    },
}

pub fn main(id: ProgramId, secondary: Option<usize>) -> ExitCode {
    match watch(&id, secondary) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("pirita: {error}");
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

/// `program` with its `index`-th secondary executable in place of the main
/// one, and that executable's folder as the working directory; everything
/// else (arguments, settings, identity) stays the program's.
pub fn with_secondary(mut program: Program, index: usize) -> Result<Program, RunError> {
    let Some(secondary) = program.secondary.get(index) else {
        return Err(RunError::NoSecondary {
            program: program.id.0.clone(),
            index,
        });
    };
    let exe = secondary.exe.clone();
    program.cwd = exe.parent().map(Path::to_path_buf);
    program.exe = exe;
    // The game's arguments are the game's: a launcher starts without them.
    program.args.clear();
    Ok(program)
}

/// Whether a live watcher already marked `id`.
fn is_live(runtime: &Path, proc_root: &Path, id: &ProgramId) -> bool {
    state::read_all(runtime, proc_root).contains_key(id)
}

fn watch(id: &ProgramId, secondary: Option<usize>) -> Result<(), RunError> {
    let dirs = Dirs::from_env().ok_or(RunError::NoHome)?;
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or(RunError::NoHome)?;
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    let (toml_path, file) =
        find_program(&dirs, id).ok_or_else(|| RunError::NoProgram(id.0.clone()))?;
    if let Ok(runtime) = celestina_core::xdg::runtime_dir() {
        if is_live(&runtime, Path::new(PROC), id) {
            return Err(RunError::AlreadyRunning(id.0.clone()));
        }
    }
    let home_dir = toml_path.parent().unwrap_or(Path::new("/")).to_owned();
    let prefix_dir = home_dir.join("prefix");
    let program = file
        .programs
        .iter()
        .find(|program| program.id == *id)
        .cloned()
        .ok_or_else(|| RunError::NoProgram(id.0.clone()))?;
    let program = match secondary {
        Some(index) => with_secondary(program, index)?,
        None => program,
    };
    let base = file.bottle.base.clone();
    let wanted = resolve(&base, &program.settings).runner;
    let runner = detect(&dirs.roots(&home, &path_var))
        .into_iter()
        .find(|runner| runner.id == wanted)
        .ok_or_else(|| RunError::NoRunner(wanted.0.clone()))?;
    let runner = layout(&runner);
    let host_env: Vec<(String, String)> = crate::io::host_env();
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
    prefix::apply_installs(&launch).map_err(|error| RunError::Prepare(error.to_string()))?;
    let mut applied = None;
    if needs_import(&file.bottle.applied_registry, &launch.registry) {
        let env = prefix_env(&host_env, &ctx.runner, &prefix_dir).into_vec();
        match wine::reg_import(&ctx.runner.wine, &env, &prefix_dir, &launch.registry) {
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
    let child = spawn(&launch.argv, &launch.env, &launch.cwd)?;
    let started = session::unix_now();
    let base = session::totals(&dirs.sessions, centre::day_start(started))
        .ok()
        .and_then(|sums| sums.get(id).copied())
        .unwrap_or_default();
    let paused = centre::run(
        child,
        centre::Job {
            token: ctx.token.clone(),
            close: centre::CloseCtx {
                wineserver: ctx.runner.wineserver.clone(),
                env: prefix_env(&host_env, &ctx.runner, &prefix_dir).into_vec(),
                dirs: dirs.clone(),
                home_dir: ctx.bottle_dir.clone(),
                program: id.clone(),
            },
            facts: centre::Facts {
                name: program.name.clone(),
                detail: crate::copy::centre_bottle_runner(&file.bottle.name, &wanted.0),
                today: base.today,
                total: base.total,
            },
            base,
            started,
        },
    );
    let session = Session {
        program: id.clone(),
        start: started,
        end: session::unix_now(),
        paused_secs: paused.as_secs(),
    };
    // A launcher's time is not the game's.
    if secondary.is_some() {
        return Ok(());
    }
    if let Err(error) = Ledger::append(&dirs.sessions, &session) {
        eprintln!("pirita: play time not recorded: {error}");
    }
    Ok(())
}

fn spawn(
    argv: &[std::ffi::OsString],
    env: &[(String, String)],
    cwd: &Path,
) -> Result<Child, RunError> {
    let Some((program, args)) = argv.split_first() else {
        return Err(RunError::Prepare("empty command".to_owned()));
    };
    Command::new(program)
        .args(args)
        .env_clear()
        .envs(env.iter().map(|(name, value)| (name, value)))
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|source| RunError::Spawn {
            program: PathBuf::from(program),
            source,
        })
}

/// Follows the launch until only `wineserver` is left; returns the time it
/// spent frozen. `bridge` carries the pause state to the control centre and
/// its commands back.
fn follow(mut child: Child, token: &str, bridge: &mut centre::Bridge) -> Duration {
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
            bridge.ended();
            return paused;
        }
        bridge.publish(tracker.state(), tracker.paused(now), now);
        let until = now + SCAN_EVERY;
        while Instant::now() < until {
            let changed = if let Some(client) = &client {
                pump(client, &mut subscription, &mut last_attempt, &mut tracker)
            } else {
                thread::sleep(melibea::POLL);
                false
            };
            if guide.try_recv().is_ok() {
                if let Some(client) = &client {
                    let window = match tracker.state() {
                        PauseState::Paused { window_id } => window_id,
                        PauseState::Running => None,
                    };
                    if let Err(error) = client.send(guide::on_press(window)) {
                        eprintln!("pirita: Guide: {error}");
                    }
                }
            }
            let asked = bridge.commands(client.as_ref(), token);
            if changed || asked {
                quick_scan = Some(Instant::now() + QUICK_SCAN);
            }
            let now = Instant::now();
            if quick_scan.is_some_and(|at| now >= at) {
                quick_scan = None;
                let scan = liveness::scan(Path::new(PROC), Path::new(CGROUP), token);
                tracker.on_scan(scan.frozen, now);
            }
            bridge.publish(tracker.state(), tracker.paused(now), now);
        }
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
            false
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
            let _pad = pad::spawn(move |event| event != PadEvent::Guide || send.send(()).is_ok());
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
