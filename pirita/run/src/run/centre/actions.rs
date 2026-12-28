//! What the control centre asks of the watcher off the UI thread: closing the
//! game, opening console mode or the layer, and who else shares the prefix.

use std::fs::File;
use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use pirita_core::ids::ProgramId;

use crate::run::find_program;
use pirita_io::child::{self, Limits};
use pirita_io::paths::Dirs;
use pirita_io::watch::close::{self, SystemHost};
use pirita_io::watch::liveness::MAX_PIDS;
use pirita_io::watch::melibea::Client;

/// Bytes read of one `cmdline`.
const MAX_CMDLINE: u64 = 4096;
/// The longest `date` may take, and the most it may print.
const DATE_LIMITS: Limits = Limits {
    timeout: Duration::from_secs(2),
    max_output: 64,
};

/// What closing the game needs besides the token.
#[derive(Clone, Debug)]
pub struct CloseCtx {
    /// `None` for a native program.
    pub wineserver: Option<std::path::PathBuf>,
    /// The prefix's environment, for `wineserver -k`.
    pub env: Vec<(String, String)>,
    pub dirs: Dirs,
    /// The folder holding this program's `pirita.toml` (its bottle or loose
    /// folder), which is what programs sharing a prefix have in common.
    pub home_dir: std::path::PathBuf,
    pub program: ProgramId,
    pub sandbox: pirita_io::sandbox::Sandbox,
}

/// "Cerrar el juego", to run on a thread of its own: it waits for the grace
/// period.
pub fn close_game(
    ctx: &CloseCtx,
    token: &str,
    client: Option<&Client>,
    state: pirita_io::watch::pause::PauseState,
) {
    let others = others_using_prefix(Path::new(pirita_io::watch::PROC), ctx, std::process::id());
    let mut host = SystemHost {
        client,
        token,
        wineserver: ctx.wineserver.as_deref(),
        env: &ctx.env,
        sandbox: &ctx.sandbox,
    };
    close::close(&mut host, state, others, close::GRACE);
}

/// Whether another `pirita --run` process keeps a program of this bottle
/// running. An unreadable `/proc` says yes: the shared server stays.
pub fn others_using_prefix(proc_root: &Path, ctx: &CloseCtx, own_pid: u32) -> bool {
    let Ok(entries) = std::fs::read_dir(proc_root) else {
        return true;
    };
    for entry in entries.flatten().take(MAX_PIDS) {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
            continue;
        };
        if pid == own_pid {
            continue;
        }
        let Some(bytes) = read_bounded(&entry.path().join("cmdline")) else {
            continue;
        };
        let Some(id) = run_id_of(&bytes) else {
            continue;
        };
        let Some((manifest, _)) = find_program(&ctx.dirs, &ProgramId(id)) else {
            continue;
        };
        if manifest.parent() == Some(ctx.home_dir.as_path()) {
            return true;
        }
    }
    false
}

fn read_bounded(path: &Path) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_CMDLINE).read_to_end(&mut bytes))
        .ok()?;
    Some(bytes)
}

/// The program id of a `pirita --run ID` command line (NUL-separated); `None`
/// for any other process.
pub fn run_id_of(cmdline: &[u8]) -> Option<String> {
    let mut words = cmdline.split(|byte| *byte == 0);
    let program = words.next()?;
    let name = program.rsplit(|byte| *byte == b'/').next()?;
    if name != b"pirita" {
        return None;
    }
    let mut rest = words;
    while let Some(word) = rest.next() {
        if word == b"--run" {
            let id = rest.next().filter(|id| !id.is_empty())?;
            return std::str::from_utf8(id).ok().map(str::to_owned);
        }
    }
    None
}

/// Starts `pirita --consola`, the window's console mode; `failed` is set if
/// it ends badly.
pub fn open_console(exe: &Path, failed: Arc<AtomicBool>) -> io::Result<()> {
    start(exe, &["--consola"], failed)
}

/// Starts `pirita --sobre <id>`, console mode over the paused game; `failed`
/// is set if it ends badly.
pub fn open_over(exe: &Path, id: &ProgramId, failed: Arc<AtomicBool>) -> io::Result<()> {
    start(exe, &["--sobre", &id.0], failed)
}

/// Starts `pirita` in a group of its own so it outlives this watcher's
/// signals; the game stays paused.
fn start(exe: &Path, args: &[&str], failed: Arc<AtomicBool>) -> io::Result<()> {
    let mut child = Command::new(exe)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    std::thread::Builder::new()
        .name("pirita-console".into())
        .spawn(move || {
            // Reaped here so the console does not linger as a zombie.
            if !child.wait().is_ok_and(|status| status.success()) {
                failed.store(true, Ordering::SeqCst);
            }
        })
        .map(|_| ())
}

/// The Unix second today began at in the local zone (`date` knows the zone);
/// UTC midnight when `date` fails.
pub fn day_start(now: u64) -> u64 {
    let mut command = Command::new("date");
    command.args(["-d", "today 00:00", "+%s"]);
    child::run(command, DATE_LIMITS, None, &mut || true)
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .and_then(|text| text.trim().parse::<u64>().ok())
        .filter(|start| *start <= now)
        .unwrap_or(now - now % 86_400)
}
