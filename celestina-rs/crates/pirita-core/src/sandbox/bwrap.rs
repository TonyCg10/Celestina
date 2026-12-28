//! The `bwrap` command line that isolates one Wine process: a read-only
//! system, an empty home and runtime folder, and only the binds a program needs.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::Folder;

/// The variable that points a client at the session bus.
const BUS_VAR: &str = "DBUS_SESSION_BUS_ADDRESS";

/// The host's sockets a program may use; each is bound only when present.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Display {
    pub wayland: Option<PathBuf>,
    /// `/tmp/.X11-unix`, for `DISPLAY` and for gamescope's own X server.
    pub x11: Option<PathBuf>,
    pub pipewire: Option<PathBuf>,
    pub pulse: Option<PathBuf>,
}

/// What only a Wine sandbox takes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WineBinds {
    pub runner: PathBuf,
    pub components: PathBuf,
    /// Bound at `/tmp/.wine-<uid>`: one folder per prefix, so one
    /// `wineserver` serves a prefix whichever sandbox started it and no
    /// other bottle reaches it.
    pub server_dir: PathBuf,
}

/// Everything one sandbox shows. Paths are host paths, already canonical;
/// the IO side lists only what exists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SandboxSpec {
    pub home: PathBuf,
    pub uid: u32,
    pub runtime_dir: PathBuf,
    /// `None` for a native program.
    pub wine: Option<WineBinds>,
    /// The program's writable private folder: a Wine prefix, or a native
    /// program's home.
    pub prefix: PathBuf,
    pub exe_dir: Option<PathBuf>,
    pub folders: Vec<Folder>,
    pub network: bool,
    /// Bound at `/dev/shm`, one per prefix: esync and fsync share their
    /// objects with the `wineserver` there.
    pub shm_dir: PathBuf,
    pub display: Display,
    /// Device nodes present at launch (`/dev/dri`, `/dev/ntsync`, input, hidraw).
    pub devices: Vec<PathBuf>,
    /// The D-Bus proxy's socket; `None` leaves the sandbox without a bus.
    pub bus: Option<PathBuf>,
    pub extra_ro: Vec<PathBuf>,
    /// `(link, target)`: `/bin` and the like, as symlinks the host has.
    pub host_links: Vec<(PathBuf, PathBuf)>,
    pub cwd: PathBuf,
    /// A short tool run ends with its caller; a game outlives the watcher.
    pub die_with_parent: bool,
}

impl SandboxSpec {
    /// Where the proxy's socket appears inside.
    pub fn bus_inside(&self) -> PathBuf {
        self.runtime_dir.join("bus")
    }

    /// Wine's server folder inside: `/tmp/.wine-<uid>`.
    pub fn wine_server_inside(&self) -> PathBuf {
        PathBuf::from(format!("/tmp/.wine-{}", self.uid))
    }
}

/// `bwrap`'s argument list for `inner` (whose first word is the program to
/// start inside), starting with `bwrap` itself.
pub fn wrap(bwrap: &Path, spec: &SandboxSpec, inner: &[OsString]) -> Vec<OsString> {
    let mut args = Args(vec![bwrap.into()]);
    args.words(&[
        "--unshare-user-try",
        "--unshare-pid",
        "--unshare-uts",
        "--unshare-cgroup-try",
    ]);
    // MIT-SHM hands the X server a System V segment by number, and a number
    // from another IPC namespace is not the client's segment there: Xlib
    // ends the game at its first drawn frame.
    if spec.display.x11.is_none() {
        args.words(&["--unshare-ipc"]);
    }
    if !spec.network {
        args.words(&["--unshare-net"]);
    }
    args.words(&["--new-session"]);
    if spec.die_with_parent {
        args.words(&["--die-with-parent"]);
    }

    args.pair("--ro-bind", "/usr", "/usr");
    for (link, target) in &spec.host_links {
        args.pair("--symlink", target, link);
    }
    args.pair("--ro-bind", "/etc", "/etc");
    args.pair("--ro-bind", "/sys", "/sys");
    args.pair("--ro-bind-try", "/run/udev", "/run/udev");
    args.one("--proc", "/proc");
    args.one("--dev", "/dev");
    for device in &spec.devices {
        args.pair("--dev-bind-try", device, device);
    }
    args.pair("--bind", &spec.shm_dir, "/dev/shm");
    args.one("--tmpfs", "/tmp");
    args.one("--tmpfs", &spec.home);
    args.one("--perms", "0700");
    args.one("--tmpfs", &spec.runtime_dir);

    let display = &spec.display;
    for socket in [
        &display.wayland,
        &display.x11,
        &display.pipewire,
        &display.pulse,
    ]
    .into_iter()
    .flatten()
    {
        args.pair("--ro-bind", socket, socket);
    }
    if let Some(wine) = &spec.wine {
        args.pair("--bind", &wine.server_dir, spec.wine_server_inside());
    }

    for (flag, path) in binds(spec) {
        args.pair(flag, path, path);
    }
    if let Some(bus) = &spec.bus {
        args.pair("--ro-bind", bus, spec.bus_inside());
    }

    // The environment is the caller's, already reduced to the launch's
    // variables; it is not cleared here, so what gamescope sets for its
    // child (its `DISPLAY`, its Wayland socket) reaches the game.
    match &spec.bus {
        Some(_) => {
            let address = format!("unix:path={}", spec.bus_inside().display());
            args.pair("--setenv", BUS_VAR, address);
        }
        None => args.one("--unsetenv", BUS_VAR),
    }
    args.one("--chdir", &spec.cwd);
    args.words(&["--"]);
    args.0.extend(inner.iter().cloned());
    args.0
}

/// The program's own binds, parents before children so a read-only folder
/// never covers a writable one bound under it.
fn binds(spec: &SandboxSpec) -> Vec<(&'static str, &Path)> {
    let mut binds: Vec<(&'static str, &Path)> = Vec::new();
    if let Some(wine) = &spec.wine {
        binds.push(("--ro-bind", &wine.runner));
        binds.push(("--ro-bind", &wine.components));
    }
    binds.push(("--bind", &spec.prefix));
    if let Some(dir) = spec
        .exe_dir
        .as_deref()
        .filter(|dir| !dir.starts_with(&spec.prefix))
    {
        binds.push(("--bind", dir));
    }
    for folder in &spec.folders {
        let flag = if folder.writable {
            "--bind"
        } else {
            "--ro-bind"
        };
        binds.push((flag, &folder.path));
    }
    for path in &spec.extra_ro {
        binds.push(("--ro-bind-try", path));
    }
    binds.sort_by_key(|(_, path)| path.components().count());
    binds
}

struct Args(Vec<OsString>);

impl Args {
    fn words(&mut self, words: &[&str]) {
        self.0.extend(words.iter().map(OsString::from));
    }

    fn one(&mut self, flag: &str, value: impl AsRef<std::ffi::OsStr>) {
        self.0.push(flag.into());
        self.0.push(value.as_ref().to_owned());
    }

    fn pair(
        &mut self,
        flag: &str,
        first: impl AsRef<std::ffi::OsStr>,
        second: impl AsRef<std::ffi::OsStr>,
    ) {
        self.one(flag, first);
        self.0.push(second.as_ref().to_owned());
    }
}
