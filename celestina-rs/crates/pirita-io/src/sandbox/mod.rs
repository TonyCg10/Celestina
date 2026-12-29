//! Runs Pirita's Wine processes inside `bwrap`: the host facts a sandbox
//! needs, the shared Wine server folder, the command at every Wine call site
//! and the D-Bus proxy that lets gamemode through.

mod pads;
pub(crate) use pads::virtual_present as virtual_pad_present;

use std::ffi::OsString;
use std::fs::{self, DirBuilder};
use std::io::Read;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use pirita_core::launch::{HostTools, LaunchPlan};
use pirita_core::sandbox::{check_folder, wrap, Display, Folder, SandboxSpec, WineBinds};
use pirita_core::Effective;

use super::paths::Dirs;
use super::script;
use super::tools;

/// Devices every sandbox gets, when present.
const DEVICES: &[&str] = &["/dev/dri", "/dev/ntsync"];
/// Device folders whose nodes are given one by one, by name prefix.
const DEVICE_GLOBS: &[(&str, &str)] = &[
    ("/dev/input", "event"),
    ("/dev", "hidraw"),
    ("/dev", "nvidia"),
];
/// Entries listed per device folder.
const MAX_DEVICES: usize = 256;
/// The host's top-level links into `/usr` (or folders, bound read-only).
const TOP_LINKS: &[&str] = &["/bin", "/lib", "/lib64", "/sbin"];
/// The X servers' sockets: the host's and gamescope's.
const X11_DIR: &str = "/tmp/.X11-unix";
/// The sockets gamescope may make for its child when it runs outside: the
/// first free of `gamescope-0`, `gamescope-1`…
const GAMESCOPE_SOCKETS: [&str; 4] = ["gamescope-0", "gamescope-1", "gamescope-2", "gamescope-3"];
/// How long the proxy may take to make its socket.
const PROXY_WAIT: Duration = Duration::from_secs(2);
/// How long a just-started sandbox is watched for a `bwrap` failure.
const START_WATCH: Duration = Duration::from_millis(500);
/// Bytes of a game's stderr searched for `bwrap`'s own error.
const MAX_START_STDERR: usize = 16 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum SandboxError {
    #[error("bwrap is not installed: an isolated program cannot start")]
    MissingBwrap,
    #[error("no home or runtime folder to build the sandbox from")]
    NoHost,
    #[error("cannot prepare {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("the sandbox did not start: {0}")]
    Start(String),
    #[error("empty command")]
    Empty,
    #[error("cannot start {program}: {source}")]
    Spawn {
        program: PathBuf,
        source: std::io::Error,
    },
}

/// What every sandbox takes from the host, read once per call site.
#[derive(Clone, Debug)]
pub struct Host {
    pub home: PathBuf,
    pub uid: u32,
    pub runtime_dir: PathBuf,
    /// Pirita's data folder: never shown whole to a program.
    pub data: PathBuf,
    pub config_home: Option<PathBuf>,
    pub env: Vec<(String, String)>,
    pub bwrap: Option<PathBuf>,
    pub dbus_proxy: Option<PathBuf>,
}

impl Host {
    pub fn from_env(dirs: &Dirs, env: Vec<(String, String)>) -> Result<Self, SandboxError> {
        let var = |name: &str| {
            env.iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        };
        let home = var("HOME").map(PathBuf::from).ok_or(SandboxError::NoHost)?;
        let runtime_dir = celestina_core::xdg::runtime_dir().map_err(|_| SandboxError::NoHost)?;
        let path = OsString::from(var("PATH").unwrap_or_default());
        Ok(Self {
            home,
            uid: rustix::process::getuid().as_raw(),
            runtime_dir,
            data: dirs.data(),
            config_home: celestina_core::xdg::config_home(),
            bwrap: tools::which(&path, "bwrap"),
            dbus_proxy: tools::which(&path, "xdg-dbus-proxy"),
            env,
        })
    }

    fn var(&self, name: &str) -> Option<&str> {
        self.env
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// `<runtime>/pirita/<name>`, made 0700 when missing.
    fn private_dir(&self, name: &str) -> Result<PathBuf, SandboxError> {
        let dir = self.runtime_dir.join("pirita").join(name);
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .and_then(|()| fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)))
            .map_err(|source| SandboxError::Io {
                path: dir.clone(),
                source,
            })?;
        Ok(dir)
    }
}

/// Where a call runs: its runner (none for a native program), its prefix or
/// private home, and its program's folders.
#[derive(Clone, Copy, Debug)]
pub struct Place<'a> {
    /// The runner's `dist` folder (its `bin/wine` and libraries).
    pub runner: Option<&'a Path>,
    pub prefix: &'a Path,
    pub exe: Option<&'a Path>,
    pub cwd: &'a Path,
}

/// How long a sandboxed run lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run {
    /// A short tool run (wineboot, regedit, winetricks, `wineserver -k`):
    /// it ends with its caller.
    Tool,
    /// A game: it may outlive the watcher.
    Game,
}

/// A Wine call site's way of starting its process: inside `bwrap`, or
/// unwrapped when the program's isolation is off.
#[derive(Clone, Debug)]
pub struct Sandbox {
    wrapped: Option<(PathBuf, SandboxSpec)>,
}

impl Sandbox {
    /// No isolation: the command runs as it is.
    pub fn off() -> Self {
        Self { wrapped: None }
    }

    pub fn is_on(&self) -> bool {
        self.wrapped.is_some()
    }

    /// Points the sandbox's bus at the proxy's socket.
    pub fn with_bus(mut self, socket: &Path) -> Self {
        if let Some((_, spec)) = &mut self.wrapped {
            spec.bus = Some(socket.to_owned());
        }
        self
    }

    /// Lets the sandbox see `path` (a tool's script, read-only).
    pub fn with_read_only(mut self, path: &Path) -> Self {
        if let Some((_, spec)) = &mut self.wrapped {
            spec.extra_ro.push(path.to_owned());
        }
        self
    }

    /// Lets the sandbox write `path`, a folder of Pirita's own (a cache).
    pub fn with_writable(mut self, path: &Path) -> Self {
        if let Some((_, spec)) = &mut self.wrapped {
            spec.folders.push(Folder {
                path: path.to_owned(),
                writable: true,
            });
        }
        self
    }

    /// Gives the sandbox the network whatever the program's setting (a
    /// download of winetricks).
    pub fn with_network(mut self) -> Self {
        if let Some((_, spec)) = &mut self.wrapped {
            spec.network = true;
        }
        self
    }

    /// The command for `outside` (gamescope and its options, run on the
    /// host) then `inner` (the Wine command, run in the sandbox), with `env`
    /// and `cwd` for the program.
    pub fn command(
        &self,
        outside: &[OsString],
        inner: &[OsString],
        env: &[(String, String)],
        cwd: &Path,
    ) -> Result<Command, SandboxError> {
        let argv: Vec<OsString> = match &self.wrapped {
            Some((bwrap, spec)) => {
                let mut spec = SandboxSpec {
                    cwd: cwd.to_owned(),
                    ..spec.clone()
                };
                if !outside.is_empty() {
                    let sockets = GAMESCOPE_SOCKETS.map(|name| spec.runtime_dir.join(name));
                    spec.extra_ro.extend(sockets);
                } else if !env.iter().any(|(name, _)| name == "DISPLAY") {
                    // Not an X client (gamescope sets its child's `DISPLAY`
                    // itself): it gets neither the X socket nor the host's IPC.
                    spec.display.x11 = None;
                }
                outside
                    .iter()
                    .cloned()
                    .chain(wrap(bwrap, &spec, inner))
                    .collect()
            }
            None => outside.iter().chain(inner).cloned().collect(),
        };
        let (program, args) = argv.split_first().ok_or(SandboxError::Empty)?;
        let mut command = Command::new(program);
        command
            .args(args)
            .env_clear()
            .envs(env.iter().map(|(name, value)| (name, value)))
            .current_dir(cwd);
        Ok(command)
    }
}

/// The sandbox of a Wine call for a program that runs with `effective`.
/// Isolation on without `bwrap` is an error, never an unisolated run; a
/// chosen folder that the rules refuse is left out with a warning.
pub fn sandbox(
    host: &Host,
    dirs: &Dirs,
    effective: &Effective,
    place: Place<'_>,
    run: Run,
) -> Result<Sandbox, SandboxError> {
    if !effective.isolate {
        return Ok(Sandbox::off());
    }
    let bwrap = host.bwrap.clone().ok_or(SandboxError::MissingBwrap)?;
    let canonical = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let shared = |path: &Path| {
        check_folder(path, &host.home, &host.data)
            .map_err(|reason| {
                eprintln!("pirita: folder {} is not shared: {reason}", path.display())
            })
            .ok()
    };
    let mut folders: Vec<Folder> = effective
        .folders
        .iter()
        .filter_map(|folder| {
            Some(Folder {
                path: shared(&folder.path)?,
                writable: folder.writable,
            })
        })
        .collect();
    let prefix = canonical(place.prefix);
    let visible = |path: &Path| {
        path.starts_with(&prefix) || folders.iter().any(|folder| path.starts_with(&folder.path))
    };
    // The program's own folder, and its working folder when that lies
    // elsewhere, follow the same rules as a chosen folder.
    let own = |dir: &Path| -> Option<PathBuf> {
        let dir = canonical(dir);
        (!visible(&dir)).then(|| shared(&dir)).flatten()
    };
    let exe_dir = place.exe.and_then(Path::parent).and_then(own);
    if let Some(cwd) = own(place.cwd).filter(|cwd| Some(cwd) != exe_dir.as_ref()) {
        folders.push(Folder {
            path: cwd,
            writable: true,
        });
    }
    let (host_links, mut extra_ro) = top_links();
    if let Some(config) = &host.config_home {
        extra_ro.push(config.join("MangoHud"));
    }
    if let Some(auth) = host.var("XAUTHORITY") {
        extra_ro.push(PathBuf::from(auth));
    }
    extra_ro.push(PathBuf::from("/var/cache/fontconfig"));
    // `resolv.conf` is often a link into `/run`, which the sandbox rebuilds.
    if let Some(dir) = fs::canonicalize("/etc/resolv.conf")
        .ok()
        .and_then(|target| target.parent().map(Path::to_path_buf))
        .filter(|dir| dir.starts_with("/run"))
    {
        extra_ro.push(dir);
    }
    extra_ro.retain(|path| path.exists());
    // One Wine server per prefix: sandboxes of different bottles never meet.
    let key = path_key(&prefix);
    let writable: Vec<&Path> = [Some(prefix.as_path()), exe_dir.as_deref()]
        .into_iter()
        .flatten()
        .chain(
            folders
                .iter()
                .filter(|folder| folder.writable)
                .map(|folder| folder.path.as_path()),
        )
        .collect();
    // What a game may write, scripts may not come from (`script`).
    script::record_writable(dirs, &writable).map_err(|source| SandboxError::Io {
        path: dirs.sessions.clone(),
        source,
    })?;
    let spec = SandboxSpec {
        home: canonical(&host.home),
        uid: host.uid,
        runtime_dir: host.runtime_dir.clone(),
        wine: match place.runner {
            Some(runner) => Some(WineBinds {
                runner: canonical(runner),
                components: canonical(&dirs.components),
                server_dir: host.private_dir(&format!("wine-{key}"))?,
            }),
            None => None,
        },
        prefix,
        exe_dir,
        folders,
        network: effective.network,
        shm_dir: host.private_dir(&format!("shm-{key}"))?,
        display: display(host),
        devices: devices(),
        bus: None,
        extra_ro,
        host_links,
        cwd: PathBuf::new(),
        die_with_parent: run == Run::Tool,
    };
    Ok(Sandbox {
        wrapped: Some((bwrap, spec)),
    })
}

/// [`sandbox`] with the host read from `env`; a program whose isolation is
/// off needs no host facts.
pub fn from_env(
    dirs: &Dirs,
    env: Vec<(String, String)>,
    effective: &Effective,
    place: Place<'_>,
    run: Run,
) -> Result<Sandbox, SandboxError> {
    if !effective.isolate {
        return Ok(Sandbox::off());
    }
    sandbox(&Host::from_env(dirs, env)?, dirs, effective, place, run)
}

/// A short stable name for `path` (FNV-1a), for folders kept per prefix.
fn path_key(path: &Path) -> String {
    let hash = path
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("{hash:016x}")
}

/// `/bin` and the like: links as the host has them, real folders bound.
fn top_links() -> (Vec<(PathBuf, PathBuf)>, Vec<PathBuf>) {
    let mut links = Vec::new();
    let mut folders = Vec::new();
    for top in TOP_LINKS {
        let path = PathBuf::from(top);
        match fs::read_link(&path) {
            Ok(target) => links.push((path, target)),
            Err(_) if path.is_dir() => folders.push(path),
            Err(_) => {}
        }
    }
    (links, folders)
}

fn display(host: &Host) -> Display {
    let present = |path: PathBuf| path.exists().then_some(path);
    let runtime = &host.runtime_dir;
    let wayland = host.var("WAYLAND_DISPLAY").and_then(|name| {
        let path = Path::new(name);
        present(if path.is_absolute() {
            path.to_owned()
        } else {
            runtime.join(path)
        })
    });
    let x11 = present(PathBuf::from(X11_DIR));
    Display {
        wayland,
        x11,
        pipewire: present(runtime.join("pipewire-0")),
        pulse: present(runtime.join("pulse/native")),
    }
}

fn devices() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = DEVICES
        .iter()
        .map(PathBuf::from)
        .filter(|path| path.exists())
        .collect();
    for (dir, prefix) in DEVICE_GLOBS {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        let mut nodes: Vec<PathBuf> = entries
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with(prefix))
            .take(MAX_DEVICES)
            .map(|entry| entry.path())
            .collect();
        nodes.sort();
        found.extend(nodes);
    }
    pads::hidden(found, Path::new("/sys"))
}

/// Whether a launch needs the D-Bus proxy: only an isolated game whose
/// gamemode wrapper runs.
pub fn needs_bus(effective: &Effective, tools: &HostTools, sandbox: &Sandbox) -> bool {
    sandbox.is_on() && effective.gamemode && tools.gamemoderun.is_some()
}

/// `xdg-dbus-proxy` for one game: only GameMode's name is reachable through
/// its socket. Killed, and its socket removed, on drop.
pub struct BusProxy {
    child: Child,
    socket: PathBuf,
}

impl BusProxy {
    /// Starts the proxy for the session bus at `address`; waits for its
    /// socket at most [`PROXY_WAIT`].
    pub fn start(host: &Host, address: &str, token: &str) -> Result<Self, SandboxError> {
        let proxy = host
            .dbus_proxy
            .as_deref()
            .ok_or_else(|| SandboxError::Start("xdg-dbus-proxy is not installed".to_owned()))?;
        let socket = host.private_dir("")?.join(format!("bus-{token}"));
        let child = Command::new(proxy)
            .arg(address)
            .arg(&socket)
            .args(["--filter", "--talk=com.feralinteractive.GameMode"])
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|source| SandboxError::Io {
                path: proxy.to_owned(),
                source,
            })?;
        let mut proxy = Self { child, socket };
        let start = Instant::now();
        while !proxy.socket.exists() {
            if start.elapsed() >= PROXY_WAIT || matches!(proxy.child.try_wait(), Ok(Some(_))) {
                return Err(SandboxError::Start(
                    "the D-Bus proxy made no socket".to_owned(),
                ));
            }
            thread::sleep(Duration::from_millis(20));
        }
        Ok(proxy)
    }

    pub fn socket(&self) -> &Path {
        &self.socket
    }
}

impl Drop for BusProxy {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_file(&self.socket);
    }
}

/// Starts `launch`: gamescope (when on) on the host, the rest in `sandbox`.
/// A sandbox that fails to start is an error, never a retry without it.
pub fn start(sandbox: &Sandbox, launch: &LaunchPlan) -> Result<Child, SandboxError> {
    let outside = launch.outside.min(launch.argv.len());
    let (outer, inner) = launch.argv.split_at(outside);
    let mut command = sandbox.command(outer, inner, &launch.env, &launch.cwd)?;
    let program = PathBuf::from(command.get_program());
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(if sandbox.is_on() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
    let mut child = command
        .spawn()
        .map_err(|source| SandboxError::Spawn { program, source })?;
    if sandbox.is_on() {
        watch_start(&mut child)?;
    }
    Ok(child)
}

/// Watches a just-started game for [`START_WATCH`]: a `bwrap` that exits
/// with its own error line means the sandbox never started. The rest of the
/// game's stderr is read and dropped.
fn watch_start(child: &mut Child) -> Result<(), SandboxError> {
    let first = child.stderr.take().map(drain);
    let start = Instant::now();
    while start.elapsed() < START_WATCH {
        match child.try_wait() {
            Ok(Some(status)) if !status.success() => {
                // Let the drain catch the last bytes of an exited child.
                thread::sleep(Duration::from_millis(50));
                let text = first
                    .as_ref()
                    .map(|kept| kept.lock().unwrap_or_else(PoisonError::into_inner).clone())
                    .unwrap_or_default();
                return match bwrap_error(&text) {
                    Some(line) => Err(SandboxError::Start(line)),
                    None => Ok(()),
                };
            }
            Ok(Some(_)) | Err(_) => return Ok(()),
            Ok(None) => thread::sleep(Duration::from_millis(20)),
        }
    }
    Ok(())
}

/// `bwrap`'s own error line (`bwrap: …`) in `stderr`.
pub fn bwrap_error(stderr: &[u8]) -> Option<String> {
    String::from_utf8_lossy(stderr)
        .lines()
        .find(|line| line.starts_with("bwrap: "))
        .map(|line| line.chars().take(200).collect())
}

/// Reads `stderr` to its end on a thread, keeping its first bytes.
fn drain(stderr: ChildStderr) -> Arc<Mutex<Vec<u8>>> {
    let kept = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&kept);
    let spawned = thread::Builder::new()
        .name("pirita-stderr".into())
        .spawn(move || {
            let mut stderr = stderr;
            let mut buffer = [0u8; 4096];
            while let Ok(read @ 1..) = stderr.read(&mut buffer) {
                let mut kept = sink.lock().unwrap_or_else(PoisonError::into_inner);
                let room = MAX_START_STDERR.saturating_sub(kept.len());
                kept.extend_from_slice(&buffer[..read.min(room)]);
            }
        });
    if let Err(error) = spawned {
        eprintln!("pirita: no stderr reader: {error}");
    }
    kept
}
