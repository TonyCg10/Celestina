//! The monitor a game opens on: niri's connected outputs, and sending each new
//! window of a launch to the chosen one, once, over niri's IPC.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::output::{ask, is_bridge, reply, wine_app_id, DEADLINE};

/// Most outputs listed, and most characters of a model's name.
const MAX_OUTPUTS: usize = 16;
const MAX_MODEL: usize = 64;
/// How often new windows are looked for while the game opens, and after.
const EVERY: Duration = Duration::from_millis(500);
const EVERY_LATER: Duration = Duration::from_secs(2);
/// How long a native game's first unknown X11 window is taken as its own.
const OPENING: Duration = Duration::from_secs(60);
/// How long a window is judged: its process may not be scanned yet.
const JUDGED: Duration = Duration::from_secs(10);
/// Most windows remembered, and processes looked at for another `wineserver`.
const MAX_SEEN: usize = 4096;
const MAX_PROCESSES: usize = 4096;
/// Most bytes read of a process's environment.
const MAX_ENVIRON: u64 = 64 * 1024;
/// Most windows of one launch that are placed.
const MAX_PLACED: usize = 256;
/// Most bytes read of a process's command line.
const MAX_CMDLINE: u64 = 4096;

/// A connected output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    /// `DP-1`: what niri's actions take and what a manifest stores.
    pub connector: String,
    /// The monitor's model, empty when it does not say.
    pub model: String,
}

/// The outputs niri draws on, by connector; `None` without niri. Blocks up to
/// half a second: not for a UI thread.
pub fn outputs() -> Option<Vec<Screen>> {
    let socket = std::env::var_os("NIRI_SOCKET")?;
    outputs_over(Path::new(&socket))
}

fn outputs_over(socket: &Path) -> Option<Vec<Screen>> {
    let listed = ask(socket, "Outputs", Instant::now() + DEADLINE)?;
    let mut screens: Vec<Screen> = listed
        .as_object()?
        .iter()
        // A disabled output has no place a window could go to.
        .filter(|(_, output)| !output.get("logical").is_some_and(Value::is_null))
        .filter(|(connector, _)| pirita_core::output_name_ok(connector))
        .map(|(connector, output)| Screen {
            connector: connector.clone(),
            model: output
                .get("model")
                .and_then(Value::as_str)
                .filter(|model| *model != "Unknown")
                .map_or_else(String::new, |model| {
                    let printable = model.chars().filter(|c| !c.is_control());
                    printable
                        .take(MAX_MODEL)
                        .collect::<String>()
                        .trim()
                        .to_owned()
                }),
        })
        .collect();
    screens.sort_by(|a, b| a.connector.cmp(&b.connector));
    screens.truncate(MAX_OUTPUTS);
    Some(screens)
}

/// The windows of one launch on their way to the chosen output. A window is
/// sent once: where the person takes it afterwards is theirs.
#[derive(Debug)]
pub struct Placement {
    socket: PathBuf,
    proc_root: PathBuf,
    native: bool,
    output: String,
    /// Windows open before the launch, and those already dealt with.
    before: HashSet<u64>,
    placed: HashSet<u64>,
    /// When each new window was first seen.
    first_seen: HashMap<u64, Instant>,
    /// The app ids other X11 programs had before the launch.
    others: Vec<String>,
    /// The app id a native game's unnamed X11 windows were taken by.
    adopted: Option<String>,
    since: Instant,
    next: Instant,
}

impl Placement {
    pub(super) fn new(
        socket: PathBuf,
        before: &[u64],
        others: &[String],
        proc_root: PathBuf,
        native: bool,
        output: String,
        now: Instant,
    ) -> Placement {
        Placement {
            socket,
            proc_root,
            native,
            output,
            before: before.iter().copied().collect(),
            placed: HashSet::new(),
            first_seen: HashMap::new(),
            others: others.to_vec(),
            adopted: None,
            since: now,
            next: now,
        }
    }

    /// Sends the new windows of the processes `pids` to the output. With the
    /// output not connected they stay where they opened. In doubt a window is
    /// left. Blocks on niri, half a second at most: not for a UI thread.
    pub fn step(&mut self, pids: &[u32], now: Instant) {
        if now < self.next || pids.is_empty() || self.placed.len() >= MAX_PLACED {
            return;
        }
        let opening = now.duration_since(self.since) < OPENING;
        self.next = now + if opening { EVERY } else { EVERY_LATER };
        // One deadline for every ask of this tick.
        let until = Instant::now() + DEADLINE;
        let Some(windows) = ask(&self.socket, "Windows", until) else {
            return;
        };
        let mut new: Vec<(u64, Option<u64>)> = Vec::new();
        for window in windows.as_array().into_iter().flatten() {
            let Some(id) = window.get("id").and_then(Value::as_u64) else {
                continue;
            };
            if self.before.contains(&id) || self.placed.contains(&id) {
                continue;
            }
            if self.first_seen.len() >= MAX_SEEN && !self.first_seen.contains_key(&id) {
                continue;
            }
            let seen = *self.first_seen.entry(id).or_insert(now);
            if now.duration_since(seen) < JUDGED && self.is_ours(window, pids, opening) {
                new.push((id, window.get("workspace_id").and_then(Value::as_u64)));
            }
        }
        if new.is_empty() {
            return;
        }
        // Asked again for the next tick if niri does not answer.
        let Some(workspaces) = ask(&self.socket, "Workspaces", until) else {
            return;
        };
        let outputs: Vec<(Option<u64>, &str)> = workspaces
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|workspace| {
                let id = workspace.get("id").and_then(Value::as_u64);
                Some((id, workspace.get("output")?.as_str()?))
            })
            .collect();
        // Every connected output has a workspace.
        let connected = outputs.iter().any(|(_, name)| *name == self.output);
        for (id, workspace) in new {
            // Those left unsent are looked at again on the next tick.
            if self.placed.len() >= MAX_PLACED || Instant::now() >= until {
                break;
            }
            self.placed.insert(id);
            let there = workspace.is_some()
                && outputs
                    .iter()
                    .any(|(at, name)| *at == workspace && *name == self.output);
            if connected && !there {
                let action = serde_json::json!({"Action": {"MoveWindowToMonitor": {
                    "id": id,
                    "output": self.output,
                }}});
                let answer = reply(&self.socket, &action.to_string(), until);
                if answer.is_none_or(|answer| answer.get("Ok").is_none()) {
                    eprintln!("pirita: window {id} not moved to {}", self.output);
                }
            }
        }
    }

    fn is_ours(&mut self, window: &Value, pids: &[u32], opening: bool) -> bool {
        let Some(pid) = window
            .get("pid")
            .and_then(Value::as_u64)
            .and_then(|pid| u32::try_from(pid).ok())
        else {
            return false;
        };
        if pids.contains(&pid) {
            return true;
        }
        // niri gives X11's windows the bridge's pid, so they are told apart by
        // app id, and another program's must not be taken.
        if !is_bridge(&self.proc_root, pid) {
            return false;
        }
        let app = window
            .get("app_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_ascii_lowercase();
        if app.is_empty() {
            false
        } else if self.native {
            self.is_native(window, app, pids, opening)
        } else {
            self.is_wine(&app, pids)
        }
    }

    /// A native game's: one named after what it runs; else, while it opens,
    /// the first app id nobody else had.
    fn is_native(&mut self, window: &Value, app: String, pids: &[u32], opening: bool) -> bool {
        if wine_app_id(window) || self.others.contains(&app) {
            return false;
        }
        if pids.iter().any(|pid| self.runs(*pid, &app)) {
            return true;
        }
        if self.adopted.is_none() && opening {
            self.adopted = Some(app.clone());
        }
        self.adopted == Some(app)
    }

    fn is_wine(&self, app: &str, pids: &[u32]) -> bool {
        // Proton's ids without a Steam game behind them name no program.
        if matches!(
            app,
            "wine" | "steam_proton" | "steam_app_0" | "steam_app_default"
        ) {
            return !self.another_wineserver(pids);
        }
        if let Some(number) = app.strip_prefix("steam_app_") {
            // A Steam game's, unless the launch itself runs under that id.
            return pids.iter().any(|pid| self.has_steam_id(*pid, number));
        }
        app.ends_with(".exe") && pids.iter().any(|pid| self.runs(*pid, app))
    }

    /// Whether a Wine that is not this launch's is up, or cannot be ruled out.
    fn another_wineserver(&self, pids: &[u32]) -> bool {
        let Ok(entries) = std::fs::read_dir(&self.proc_root) else {
            return true;
        };
        entries
            .flatten()
            .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
            .take(MAX_PROCESSES)
            .filter(|pid| !pids.contains(pid))
            .any(|pid| {
                self.read(pid, "comm", 64)
                    .is_some_and(|comm| comm.starts_with(b"wineserver"))
            })
    }

    fn has_steam_id(&self, pid: u32, number: &str) -> bool {
        let wanted = [
            format!("SteamAppId={number}"),
            format!("SteamGameId={number}"),
        ];
        self.read(pid, "environ", MAX_ENVIRON)
            .is_some_and(|environ| {
                environ
                    .split(|byte| *byte == 0)
                    .any(|entry| wanted.iter().any(|w| w.as_bytes() == entry))
            })
    }

    /// At most `limit` bytes of `/proc/<pid>/<file>`.
    fn read(&self, pid: u32, file: &str, limit: u64) -> Option<Vec<u8>> {
        let mut bytes = Vec::new();
        let path = self.proc_root.join(pid.to_string()).join(file);
        std::fs::File::open(path)
            .and_then(|open| open.take(limit).read_to_end(&mut bytes))
            .ok()?;
        Some(bytes)
    }

    /// Whether an argument of `pid` names the executable `name`.
    fn runs(&self, pid: u32, name: &str) -> bool {
        self.read(pid, "cmdline", MAX_CMDLINE).is_some_and(|line| {
            line.split(|byte| *byte == 0).any(|argument| {
                let text = String::from_utf8_lossy(argument).to_ascii_lowercase();
                text.rsplit(['/', '\\']).next() == Some(name)
            })
        })
    }
}

#[cfg(test)]
mod tests;
