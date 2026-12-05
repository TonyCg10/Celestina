//! How the last session's windows are kept and put back (CEL-I-046).
//!
//! A pure module: it knows nothing of niri's model, files or processes. It
//! holds the snapshot of what was open and where, the rules for when that
//! snapshot is written, and (further down) the decisions of a restore.
//! Everything read from disk is hostile: bounded in size and count, and a
//! desktop id that is not a plain `.desktop` file name is never kept.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::Path;
use std::time::{Duration, Instant};

use celestina_core::desktop_entry::{exec_argv, DesktopEntry};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The snapshot's schema version; a newer file is refused.
pub const SNAPSHOT_VERSION: u32 = 1;
/// The largest snapshot file read, in bytes.
pub const MAX_SNAPSHOT_BYTES: usize = 256 * 1024;
/// The most workspaces a snapshot keeps.
pub const MAX_WORKSPACES: usize = 64;
/// The most windows a snapshot keeps, over all workspaces.
pub const MAX_WINDOWS: usize = 256;
/// The longest text field kept, in characters.
pub const MAX_TEXT_CHARS: usize = 128;
/// How long a change must stay quiet before it is written.
pub const WRITE_DEBOUNCE: Duration = Duration::from_secs(2);
/// The longest a change waits to be written however busy the session is.
pub const WRITE_CAP: Duration = Duration::from_secs(10);
/// How long a snapshot with nothing to restore waits, so a transient empty
/// model does not replace a good file.
pub const EMPTY_HOLD: Duration = Duration::from_secs(15);
/// How long writes stop after a log out or a lost model.
pub const FREEZE_HOLD: Duration = Duration::from_secs(60);

/// One saved window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedWindow {
    pub app_id: String,
    #[serde(default)]
    pub desktop_id: Option<String>,
    #[serde(default)]
    pub is_floating: bool,
}

/// One saved workspace: where it was and what it held.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedWorkspace {
    pub output: String,
    pub idx: u8,
    #[serde(default)]
    pub name: Option<String>,
    pub windows: Vec<SavedWindow>,
}

/// The last session's windows, by workspace.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub version: u32,
    pub workspaces: Vec<SavedWorkspace>,
}

/// A workspace as the compositor's model says it is now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveWorkspace {
    pub id: u64,
    pub output: Option<String>,
    pub idx: u8,
    pub name: Option<String>,
}

/// A window as the compositor's model says it is now. `column == None` means
/// floating.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveWindow {
    pub id: u64,
    pub app_id: Option<String>,
    pub workspace_id: Option<u64>,
    pub column: Option<u16>,
    pub row: Option<u16>,
}

/// Whether an `app_id` is one of the shell's own windows.
#[must_use]
pub fn is_own_app_id(app_id: &str) -> bool {
    app_id == "celestina" || app_id.starts_with("celestina-")
}

fn text_fits(text: &str) -> bool {
    !text.is_empty() && text.chars().count() <= MAX_TEXT_CHARS
}

/// A desktop id is a plain file name ending in `.desktop`, never a path.
fn valid_desktop_id(id: &str) -> bool {
    text_fits(id)
        && id.len() > ".desktop".len()
        && id.ends_with(".desktop")
        && !id.starts_with('.')
        && !id.contains('/')
        && !id.chars().any(char::is_control)
}

impl Snapshot {
    /// A snapshot with nothing in it.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            version: SNAPSHOT_VERSION,
            workspaces: Vec::new(),
        }
    }

    /// How many windows could be started again: those with a desktop id that
    /// are not the shell's own.
    #[must_use]
    pub fn restorable_count(&self) -> usize {
        self.workspaces
            .iter()
            .flat_map(|workspace| &workspace.windows)
            .filter(|window| window.desktop_id.is_some() && !is_own_app_id(&window.app_id))
            .count()
    }

    /// The file's bytes: pretty JSON ending in a newline.
    ///
    /// # Errors
    ///
    /// Returns the serializer's own error, which cannot happen for this shape.
    pub fn to_bytes(&self) -> Result<Vec<u8>, serde_json::Error> {
        let mut bytes = serde_json::to_vec_pretty(self)?;
        bytes.push(b'\n');
        Ok(bytes)
    }

    /// Reads a snapshot file, leniently: counts are clamped and bad entries
    /// dropped. `None` only for a file too large, not JSON, not an object with
    /// a `version`, or from a newer version.
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > MAX_SNAPSHOT_BYTES {
            return None;
        }
        #[derive(Deserialize)]
        struct Wire {
            version: u32,
            #[serde(default)]
            workspaces: Vec<Value>,
        }
        #[derive(Deserialize)]
        struct WireWorkspace {
            output: String,
            idx: u8,
            #[serde(default)]
            name: Option<String>,
            #[serde(default)]
            windows: Vec<Value>,
        }
        let wire: Wire = serde_json::from_slice(bytes).ok()?;
        if wire.version > SNAPSHOT_VERSION {
            return None;
        }
        let workspaces = wire
            .workspaces
            .into_iter()
            .filter_map(|raw| serde_json::from_value::<WireWorkspace>(raw).ok())
            .map(|workspace| SavedWorkspace {
                output: workspace.output,
                idx: workspace.idx,
                name: workspace.name,
                windows: workspace
                    .windows
                    .into_iter()
                    .filter_map(|raw| serde_json::from_value::<SavedWindow>(raw).ok())
                    .collect(),
            })
            .collect();
        Some(normalized(workspaces))
    }
}

/// Applies every bound and drops what cannot be used: over-long or empty
/// text, a desktop id that is not a plain file name, workspaces left empty.
fn normalized(workspaces: Vec<SavedWorkspace>) -> Snapshot {
    let mut budget = MAX_WINDOWS;
    let mut kept = Vec::new();
    for workspace in workspaces {
        if kept.len() >= MAX_WORKSPACES || budget == 0 {
            break;
        }
        if !text_fits(&workspace.output) {
            continue;
        }
        let name = workspace.name.filter(|name| text_fits(name));
        let mut windows = Vec::new();
        for window in workspace.windows {
            if budget == 0 {
                break;
            }
            if !text_fits(&window.app_id) {
                continue;
            }
            budget -= 1;
            windows.push(SavedWindow {
                desktop_id: window.desktop_id.filter(|id| valid_desktop_id(id)),
                ..window
            });
        }
        if windows.is_empty() {
            continue;
        }
        kept.push(SavedWorkspace {
            output: workspace.output,
            idx: workspace.idx,
            name,
            windows,
        });
    }
    Snapshot {
        version: SNAPSHOT_VERSION,
        workspaces: kept,
    }
}

/// What is open now, as a snapshot. Workspaces sort by output then index;
/// in each, tiled windows by column, row, id and floating ones after by id.
/// A window without an `app_id` or a known workspace, and a workspace with no
/// window, are left out. `resolve` turns an `app_id` into a desktop id.
pub fn capture(
    workspaces: &[LiveWorkspace],
    windows: &[LiveWindow],
    resolve: &mut dyn FnMut(&str) -> Option<String>,
) -> Snapshot {
    let mut ordered: Vec<&LiveWorkspace> = workspaces.iter().collect();
    ordered.sort_by(|a, b| (&a.output, a.idx, a.id).cmp(&(&b.output, b.idx, b.id)));
    let mut saved = Vec::new();
    for workspace in ordered {
        let mut members: Vec<(&LiveWindow, &str)> = windows
            .iter()
            .filter(|window| window.workspace_id == Some(workspace.id))
            .filter_map(|window| {
                window
                    .app_id
                    .as_deref()
                    .filter(|app| !app.is_empty())
                    .map(|app| (window, app))
            })
            .collect();
        members.sort_by_key(|(window, _)| match window.column {
            Some(column) => (false, column, window.row.unwrap_or(0), window.id),
            None => (true, 0, 0, window.id),
        });
        if members.is_empty() {
            continue;
        }
        saved.push(SavedWorkspace {
            output: workspace.output.clone().unwrap_or_default(),
            idx: workspace.idx,
            name: workspace.name.clone(),
            windows: members
                .into_iter()
                .map(|(window, app)| SavedWindow {
                    app_id: app.to_owned(),
                    desktop_id: resolve(app),
                    is_floating: window.column.is_none(),
                })
                .collect(),
        });
    }
    normalized(saved)
}

/// A snapshot waiting to be written.
#[derive(Debug)]
struct Pending {
    snapshot: Snapshot,
    first_change: Instant,
    last_change: Instant,
}

/// When the snapshot reaches the disk: debounced, capped, and held back when
/// a write could replace a good file with a worse one.
#[derive(Debug)]
pub struct Keeper {
    on_disk: Option<Snapshot>,
    pending: Option<Pending>,
    hold_until: Option<Instant>,
}

impl Keeper {
    /// A keeper over what the file holds now (`None`: no readable file).
    #[must_use]
    pub fn new(on_disk: Option<Snapshot>) -> Self {
        Self {
            on_disk,
            pending: None,
            hold_until: None,
        }
    }

    /// Takes the latest capture.
    pub fn observe(&mut self, snapshot: Snapshot, now: Instant) {
        if self.on_disk.as_ref() == Some(&snapshot) {
            self.pending = None;
            return;
        }
        match &mut self.pending {
            Some(pending) if pending.snapshot == snapshot => {}
            Some(pending) => {
                pending.snapshot = snapshot;
                pending.last_change = now;
            }
            None => {
                self.pending = Some(Pending {
                    snapshot,
                    first_change: now,
                    last_change: now,
                });
            }
        }
    }

    /// The model is gone (stream lost): hold writes for [`FREEZE_HOLD`].
    pub fn withdrawn(&mut self, now: Instant) {
        self.hold(now + FREEZE_HOLD);
    }

    /// A log out: returns what is pending to write at once, then holds writes
    /// for [`FREEZE_HOLD`].
    pub fn freeze(&mut self, now: Instant) -> Option<Snapshot> {
        self.hold(now + FREEZE_HOLD);
        self.pending.take().map(|pending| pending.snapshot)
    }

    /// No write before `until` (a restore is running).
    pub fn pause_until(&mut self, until: Instant) {
        self.hold(until);
    }

    fn hold(&mut self, until: Instant) {
        self.hold_until = Some(self.hold_until.map_or(until, |held| held.max(until)));
    }

    /// When the pending snapshot is due, if there is one.
    #[must_use]
    pub fn due(&self) -> Option<Instant> {
        let pending = self.pending.as_ref()?;
        let rule = if pending.snapshot.restorable_count() == 0 {
            pending.last_change + EMPTY_HOLD
        } else {
            (pending.last_change + WRITE_DEBOUNCE).min(pending.first_change + WRITE_CAP)
        };
        Some(self.hold_until.map_or(rule, |held| rule.max(held)))
    }

    /// The pending snapshot if it is due at `now`; it is not offered again
    /// until a later change.
    pub fn take_due(&mut self, now: Instant) -> Option<Snapshot> {
        if self.due()? > now {
            return None;
        }
        self.pending.take().map(|pending| pending.snapshot)
    }

    /// The snapshot was written: it is now what the file holds.
    pub fn wrote(&mut self, snapshot: Snapshot) {
        self.on_disk = Some(snapshot);
    }
}

/// The most applications one restore starts.
pub const MAX_LAUNCHES: usize = 32;
/// How long after a restore's last launch its windows are still moved.
pub const MOVE_WINDOW: Duration = Duration::from_secs(30);

/// The marker's one line for a compositor run: its `NIRI_SOCKET` value.
#[must_use]
pub fn marker_text(session: &str) -> String {
    format!("{}\n", session.trim())
}

/// Whether this is the first start of the shell in this compositor run: a
/// session value is known and the marker (if any) holds another. No session
/// value means no restore.
#[must_use]
pub fn first_start(marker: Option<&str>, session: Option<&str>) -> bool {
    let Some(session) = session.map(str::trim).filter(|value| !value.is_empty()) else {
        return false;
    };
    marker.map(str::trim) != Some(session)
}

/// What XDG autostart already starts: desktop ids and launch keys
/// ([`launch_key`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Autostart {
    pub ids: HashSet<String>,
    pub keys: HashSet<String>,
}

/// Reads autostart entries for `desktop` (`XDG_CURRENT_DESKTOP`): an entry
/// counts when it is not `Hidden` and shows in that desktop.
#[must_use]
pub fn autostarted(entries: &[DesktopEntry], desktop: &str) -> Autostart {
    let mut found = Autostart::default();
    for entry in entries
        .iter()
        .filter(|entry| !entry.hidden && entry.shows_in(desktop))
    {
        found.ids.insert(entry.id.clone());
        if let Some(key) = launch_key(entry) {
            found.keys.insert(key);
        }
    }
    found
}

/// Programs that start another program named in their arguments: for these
/// the program name says nothing about what runs.
const LAUNCHERS: &[&str] = &[
    "flatpak",
    "snap",
    "steam",
    "gtk-launch",
    "dex",
    "systemd-run",
    "env",
    "sh",
    "bash",
    "dash",
    "zsh",
    "python",
    "python3",
];

/// Whether `program` (a file name) is a launcher or a wrapper
/// ([`LAUNCHERS`], or any `python3.x`).
fn is_launcher(program: &str) -> bool {
    LAUNCHERS.contains(&program)
        || program
            .strip_prefix("python3.")
            .is_some_and(|minor| !minor.is_empty() && minor.bytes().all(|b| b.is_ascii_digit()))
}

/// What autostart and a restore compare an entry's `Exec` by: the file name
/// of the program it runs, or, for a launcher or wrapper (`flatpak run X`,
/// `sh -c ...`), that file name and every argument after it with the field
/// codes removed, so one Flatpak in autostart does not stand for all of them.
#[must_use]
pub fn launch_key(entry: &DesktopEntry) -> Option<String> {
    // The field codes go away entirely: `%c` and `%i` would otherwise expand
    // to the entry's own name and icon, which two entries for the same
    // command need not share.
    let bare = DesktopEntry {
        exec: entry.exec.clone(),
        ..DesktopEntry::default()
    };
    let mut argv = exec_argv(&bare)?.into_iter();
    let first = argv.next()?;
    let program = Path::new(&first)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())?;
    if !is_launcher(&program) {
        return Some(program);
    }
    // NUL never occurs in an argument, so a launcher's key never equals a
    // plain program name nor another split of the same words.
    Some(
        std::iter::once(program)
            .chain(argv)
            .collect::<Vec<_>>()
            .join("\0"),
    )
}

/// The desktop ids to start, in snapshot order, once each, at most
/// [`MAX_LAUNCHES`]. Skips windows with no desktop id, the shell's own, an
/// application already open, an autostart id, and what `allowed` refuses.
pub fn plan(
    snapshot: &Snapshot,
    open_app_ids: &HashSet<String>,
    autostart: &Autostart,
    allowed: &mut dyn FnMut(&str) -> bool,
) -> Vec<String> {
    let mut chosen: Vec<String> = Vec::new();
    for window in snapshot
        .workspaces
        .iter()
        .flat_map(|workspace| &workspace.windows)
    {
        if chosen.len() >= MAX_LAUNCHES {
            break;
        }
        let Some(desktop_id) = window.desktop_id.as_deref() else {
            continue;
        };
        if is_own_app_id(&window.app_id)
            || open_app_ids.contains(&window.app_id)
            || autostart.ids.contains(desktop_id)
            || chosen.iter().any(|id| id == desktop_id)
        {
            continue;
        }
        if allowed(desktop_id) {
            chosen.push(desktop_id.to_owned());
        }
    }
    chosen
}

/// One window to send to one workspace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    pub window_id: u64,
    pub workspace_id: u64,
}

/// Where a saved window was: its place in the snapshot and its workspace.
#[derive(Clone, Debug)]
struct Slot {
    position: usize,
    output: String,
    idx: u8,
    name: Option<String>,
}

impl Slot {
    fn target(&self, workspaces: &[LiveWorkspace]) -> Option<u64> {
        let by_name = self.name.as_deref().and_then(|name| {
            workspaces
                .iter()
                .find(|workspace| workspace.name.as_deref() == Some(name))
        });
        by_name
            .or_else(|| {
                workspaces.iter().find(|workspace| {
                    workspace.output.as_deref() == Some(self.output.as_str())
                        && workspace.idx == self.idx
                })
            })
            .map(|workspace| workspace.id)
    }
}

/// Sends each new window of a restored application to the workspace it had,
/// until the restore ends.
#[derive(Debug)]
pub struct Mover {
    slots: HashMap<String, VecDeque<Slot>>,
    seen: HashSet<u64>,
    assigned: BTreeMap<u64, Slot>,
    done: HashSet<u64>,
    until: Instant,
}

impl Mover {
    /// A mover for the windows of the applications in `launched` (desktop
    /// ids), until `until` (the restore's end: the last launch plus
    /// [`MOVE_WINDOW`]). Windows in `open_window_ids` are never moved.
    #[must_use]
    pub fn new(
        snapshot: &Snapshot,
        launched: &HashSet<String>,
        open_window_ids: impl IntoIterator<Item = u64>,
        until: Instant,
    ) -> Self {
        let mut slots: HashMap<String, VecDeque<Slot>> = HashMap::new();
        let windows = snapshot.workspaces.iter().flat_map(|workspace| {
            workspace
                .windows
                .iter()
                .map(move |window| (workspace, window))
        });
        for (position, (workspace, window)) in windows.enumerate() {
            let wanted = window
                .desktop_id
                .as_ref()
                .is_some_and(|id| launched.contains(id));
            if !wanted || is_own_app_id(&window.app_id) {
                continue;
            }
            slots
                .entry(window.app_id.clone())
                .or_default()
                .push_back(Slot {
                    position,
                    output: workspace.output.clone(),
                    idx: workspace.idx,
                    name: workspace.name.clone(),
                });
        }
        Self {
            slots,
            seen: open_window_ids.into_iter().collect(),
            assigned: BTreeMap::new(),
            done: HashSet::new(),
            until,
        }
    }

    /// The moves to ask for now. A new window takes the next slot of its
    /// `app_id`; one whose target workspace does not exist yet waits.
    pub fn step(
        &mut self,
        workspaces: &[LiveWorkspace],
        windows: &[LiveWindow],
        now: Instant,
    ) -> Vec<Move> {
        if now >= self.until {
            return Vec::new();
        }
        let existing: HashSet<u64> = windows.iter().map(|window| window.id).collect();
        self.assigned.retain(|id, _| existing.contains(id));
        for window in windows {
            if !self.seen.insert(window.id) {
                continue;
            }
            let slot = window
                .app_id
                .as_deref()
                .and_then(|app| self.slots.get_mut(app))
                .and_then(VecDeque::pop_front);
            if let Some(slot) = slot {
                self.assigned.insert(window.id, slot);
            }
        }
        let mut moves: Vec<(usize, Move)> = Vec::new();
        for (window_id, slot) in &self.assigned {
            if self.done.contains(window_id) {
                continue;
            }
            let Some(target) = slot.target(workspaces) else {
                continue;
            };
            self.done.insert(*window_id);
            let current = windows
                .iter()
                .find(|window| window.id == *window_id)
                .and_then(|window| window.workspace_id);
            if current != Some(target) {
                moves.push((
                    slot.position,
                    Move {
                        window_id: *window_id,
                        workspace_id: target,
                    },
                ));
            }
        }
        moves.sort_by_key(|(position, _)| *position);
        moves.into_iter().map(|(_, planned)| planned).collect()
    }

    /// Whether there is nothing more to do: the window has passed, or every
    /// slot has been placed.
    #[must_use]
    pub fn finished(&self, now: Instant) -> bool {
        now >= self.until
            || (self.slots.values().all(VecDeque::is_empty)
                && self.assigned.keys().all(|id| self.done.contains(id)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn ws(id: u64, output: &str, idx: u8, name: Option<&str>) -> LiveWorkspace {
        LiveWorkspace {
            id,
            output: Some(output.to_owned()),
            idx,
            name: name.map(str::to_owned),
        }
    }

    fn win(id: u64, app: &str, ws: u64, pos: Option<(u16, u16)>) -> LiveWindow {
        LiveWindow {
            id,
            app_id: Some(app.to_owned()),
            workspace_id: Some(ws),
            column: pos.map(|p| p.0),
            row: pos.map(|p| p.1),
        }
    }

    fn resolve_all(app_id: &str) -> Option<String> {
        Some(format!("{app_id}.desktop"))
    }

    fn saved(app: &str, desktop: Option<&str>) -> SavedWindow {
        SavedWindow {
            app_id: app.to_owned(),
            desktop_id: desktop.map(str::to_owned),
            is_floating: false,
        }
    }

    fn snap(apps: &[&str]) -> Snapshot {
        Snapshot {
            version: SNAPSHOT_VERSION,
            workspaces: vec![SavedWorkspace {
                output: "DP-1".into(),
                idx: 1,
                name: None,
                windows: apps
                    .iter()
                    .map(|a| saved(a, Some(&format!("{a}.desktop"))))
                    .collect(),
            }],
        }
    }

    #[test]
    fn capture_orders_columns_then_floating() {
        let workspaces = [ws(1, "DP-1", 1, None)];
        let windows = [
            win(1, "c2r1", 1, Some((2, 1))),
            win(2, "c1r2", 1, Some((1, 2))),
            win(3, "c1r1", 1, Some((1, 1))),
            win(4, "float", 1, None),
        ];
        let snapshot = capture(&workspaces, &windows, &mut resolve_all);
        let list = &snapshot.workspaces[0].windows;
        let ids: Vec<&str> = list.iter().map(|w| w.app_id.as_str()).collect();
        assert_eq!(ids, ["c1r1", "c1r2", "c2r1", "float"]);
        let floating: Vec<bool> = list.iter().map(|w| w.is_floating).collect();
        assert_eq!(floating, [false, false, false, true]);
    }

    #[test]
    fn capture_leaves_out_windows_without_app_id_or_workspace() {
        let workspaces = [ws(1, "DP-1", 1, None), ws(2, "DP-1", 2, None)];
        let mut no_app = win(1, "x", 1, Some((1, 1)));
        no_app.app_id = None;
        let mut no_ws = win(2, "y", 1, Some((1, 1)));
        no_ws.workspace_id = None;
        let ghost = win(3, "z", 99, Some((1, 1)));
        let kept = win(4, "kept", 1, Some((1, 1)));
        let snapshot = capture(&workspaces, &[no_app, no_ws, ghost, kept], &mut resolve_all);
        assert_eq!(snapshot.workspaces.len(), 1);
        assert_eq!(snapshot.workspaces[0].windows.len(), 1);
        assert_eq!(snapshot.workspaces[0].windows[0].app_id, "kept");
    }

    #[test]
    fn capture_keeps_workspace_output_idx_and_name() {
        let workspaces = [
            ws(5, "HDMI-A-1", 2, Some("web")),
            ws(4, "DP-1", 3, None),
            ws(3, "DP-1", 1, None),
        ];
        let windows = [
            win(1, "a", 5, Some((1, 1))),
            win(2, "b", 4, Some((1, 1))),
            win(3, "c", 3, Some((1, 1))),
        ];
        let snapshot = capture(&workspaces, &windows, &mut resolve_all);
        let got: Vec<(&str, u8, Option<&str>)> = snapshot
            .workspaces
            .iter()
            .map(|w| (w.output.as_str(), w.idx, w.name.as_deref()))
            .collect();
        assert_eq!(
            got,
            [
                ("DP-1", 1, None),
                ("DP-1", 3, None),
                ("HDMI-A-1", 2, Some("web"))
            ]
        );
    }

    #[test]
    fn capture_records_none_for_an_unresolved_desktop_id() {
        let workspaces = [ws(1, "DP-1", 1, None)];
        let windows = [win(1, "mystery", 1, Some((1, 1)))];
        let snapshot = capture(&workspaces, &windows, &mut |_| None);
        assert_eq!(snapshot.workspaces[0].windows[0].desktop_id, None);
        assert_eq!(snapshot.restorable_count(), 0);
    }

    #[test]
    fn own_app_ids_are_not_restorable() {
        assert!(is_own_app_id("celestina"));
        assert!(is_own_app_id("celestina-x"));
        assert!(!is_own_app_id("celestinax"));
        assert!(!is_own_app_id("siderita"));
        let snapshot = Snapshot {
            version: SNAPSHOT_VERSION,
            workspaces: vec![SavedWorkspace {
                output: "DP-1".into(),
                idx: 1,
                name: None,
                windows: vec![
                    saved("celestina", Some("celestina.desktop")),
                    saved("siderita", Some("siderita.desktop")),
                    saved("celestina-x", Some("celestina-x.desktop")),
                ],
            }],
        };
        assert_eq!(snapshot.restorable_count(), 1);
    }

    #[test]
    fn snapshot_roundtrips_and_ends_with_newline() {
        let snapshot = snap(&["a", "b"]);
        let bytes = snapshot.to_bytes().expect("serializes");
        assert_eq!(bytes.last(), Some(&b'\n'));
        assert_eq!(Snapshot::from_bytes(&bytes), Some(snapshot));
    }

    #[test]
    fn from_bytes_refuses_oversize_and_newer_version() {
        assert_eq!(
            Snapshot::from_bytes(&vec![b' '; MAX_SNAPSHOT_BYTES + 1]),
            None
        );
        assert_eq!(
            Snapshot::from_bytes(br#"{"version":2,"workspaces":[]}"#),
            None
        );
    }

    #[test]
    fn from_bytes_refuses_garbage() {
        assert_eq!(Snapshot::from_bytes(b"not json"), None);
        assert_eq!(Snapshot::from_bytes(b"[]"), None);
        assert_eq!(Snapshot::from_bytes(b""), None);
    }

    #[test]
    fn from_bytes_bounds_counts_and_text() {
        let many_ws = Snapshot {
            version: SNAPSHOT_VERSION,
            workspaces: (0..100)
                .map(|i| SavedWorkspace {
                    output: "DP-1".into(),
                    idx: u8::try_from(i).unwrap_or(0),
                    name: None,
                    windows: vec![saved("a", Some("a.desktop"))],
                })
                .collect(),
        };
        let back = Snapshot::from_bytes(&many_ws.to_bytes().expect("ok")).expect("reads");
        assert_eq!(back.workspaces.len(), MAX_WORKSPACES);

        let many_win = Snapshot {
            version: SNAPSHOT_VERSION,
            workspaces: vec![SavedWorkspace {
                output: "DP-1".into(),
                idx: 1,
                name: None,
                windows: (0..300).map(|_| saved("a", Some("a.desktop"))).collect(),
            }],
        };
        let back = Snapshot::from_bytes(&many_win.to_bytes().expect("ok")).expect("reads");
        assert_eq!(back.workspaces[0].windows.len(), MAX_WINDOWS);

        let long = "x".repeat(1000);
        let hostile = Snapshot {
            version: SNAPSHOT_VERSION,
            workspaces: vec![SavedWorkspace {
                output: "DP-1".into(),
                idx: 1,
                name: None,
                windows: vec![
                    saved(&long, Some("a.desktop")),
                    saved("slash", Some("../x.desktop")),
                    saved("suffix", Some("plain")),
                    saved("fine", Some("fine.desktop")),
                ],
            }],
        };
        let back = Snapshot::from_bytes(&hostile.to_bytes().expect("ok")).expect("reads");
        let windows = &back.workspaces[0].windows;
        assert_eq!(windows.len(), 3);
        assert_eq!(windows[0].desktop_id, None);
        assert_eq!(windows[1].desktop_id, None);
        assert_eq!(windows[2].desktop_id.as_deref(), Some("fine.desktop"));
    }

    #[test]
    fn from_bytes_skips_wrong_typed_entries() {
        let text = br#"{"version":1,"workspaces":[7,{"output":"DP-1","idx":1,"windows":[3,{"app_id":"a"}]}]}"#;
        let back = Snapshot::from_bytes(text).expect("reads");
        assert_eq!(back.workspaces.len(), 1);
        assert_eq!(back.workspaces[0].windows.len(), 1);
        assert_eq!(back.workspaces[0].windows[0].app_id, "a");
    }

    fn at(base: Instant, secs: u64) -> Instant {
        base + Duration::from_secs(secs)
    }

    #[test]
    fn change_is_written_after_the_debounce() {
        let t0 = Instant::now();
        let mut keeper = Keeper::new(Some(snap(&["a"])));
        keeper.observe(snap(&["a", "b"]), t0);
        assert_eq!(keeper.due(), Some(at(t0, 2)));
        assert_eq!(keeper.take_due(at(t0, 1)), None);
        assert_eq!(keeper.take_due(at(t0, 2)), Some(snap(&["a", "b"])));
        assert_eq!(keeper.due(), None);
    }

    #[test]
    fn a_busy_session_still_writes_within_the_cap() {
        let t0 = Instant::now();
        let mut keeper = Keeper::new(None);
        let names: Vec<String> = (0..20).map(|i| format!("app{i}")).collect();
        for i in 0..12u64 {
            let apps: Vec<&str> = names
                .iter()
                .take(1 + usize::try_from(i).unwrap_or(0))
                .map(String::as_str)
                .collect();
            keeper.observe(snap(&apps), at(t0, i));
            let due = keeper.due().expect("pending");
            assert!(due <= at(t0, 10), "due {due:?} past the cap");
        }
    }

    #[test]
    fn same_as_disk_writes_nothing() {
        let t0 = Instant::now();
        let mut keeper = Keeper::new(Some(snap(&["a"])));
        keeper.observe(snap(&["a"]), t0);
        assert_eq!(keeper.due(), None);
        keeper.observe(snap(&["a", "b"]), t0);
        assert!(keeper.due().is_some());
        keeper.observe(snap(&["a"]), at(t0, 1));
        assert_eq!(keeper.due(), None);
    }

    #[test]
    fn empty_snapshot_waits_15s() {
        let t0 = Instant::now();
        let mut keeper = Keeper::new(Some(snap(&["a"])));
        keeper.observe(Snapshot::empty(), t0);
        assert_eq!(keeper.take_due(at(t0, 14)), None);
        assert_eq!(keeper.take_due(at(t0, 15)), Some(Snapshot::empty()));

        let mut keeper = Keeper::new(Some(snap(&["a"])));
        keeper.observe(Snapshot::empty(), t0);
        keeper.observe(snap(&["b"]), at(t0, 3));
        assert_eq!(keeper.due(), Some(at(t0, 5)));
    }

    #[test]
    fn freeze_writes_pending_now_and_holds_writes() {
        let t0 = Instant::now();
        let mut keeper = Keeper::new(Some(snap(&["a"])));
        keeper.observe(snap(&["a", "b"]), t0);
        assert_eq!(keeper.freeze(at(t0, 1)), Some(snap(&["a", "b"])));
        keeper.observe(snap(&["c"]), at(t0, 2));
        assert_eq!(keeper.take_due(at(t0, 60)), None);
        assert_eq!(keeper.take_due(at(t0, 61)), Some(snap(&["c"])));
    }

    #[test]
    fn freeze_with_nothing_pending_returns_none() {
        let t0 = Instant::now();
        let mut keeper = Keeper::new(Some(snap(&["a"])));
        assert_eq!(keeper.freeze(t0), None);
        keeper.observe(snap(&["a"]), t0);
        assert_eq!(keeper.freeze(t0), None);
    }

    #[test]
    fn withdrawn_model_freezes() {
        let t0 = Instant::now();
        let mut keeper = Keeper::new(Some(snap(&["a"])));
        keeper.observe(snap(&["b"]), t0);
        keeper.withdrawn(at(t0, 1));
        assert_eq!(keeper.take_due(at(t0, 60)), None);
        assert_eq!(keeper.take_due(at(t0, 61)), Some(snap(&["b"])));
    }

    #[test]
    fn paused_keeper_writes_nothing() {
        let t0 = Instant::now();
        let mut keeper = Keeper::new(Some(snap(&["a"])));
        keeper.pause_until(at(t0, 30));
        keeper.observe(snap(&["b"]), t0);
        assert_eq!(keeper.take_due(at(t0, 29)), None);
        assert_eq!(keeper.take_due(at(t0, 30)), Some(snap(&["b"])));
    }

    #[test]
    fn wrote_updates_the_disk_copy() {
        let t0 = Instant::now();
        let mut keeper = Keeper::new(None);
        keeper.observe(snap(&["a"]), t0);
        let written = keeper.take_due(at(t0, 2)).expect("due");
        keeper.wrote(written);
        keeper.observe(snap(&["a"]), at(t0, 3));
        assert_eq!(keeper.due(), None);
    }

    // ---- first start, autostart, plan ----

    #[test]
    fn first_start_when_no_marker() {
        assert!(first_start(None, Some("/run/user/1000/niri.1.sock")));
    }

    #[test]
    fn not_first_start_when_marker_equals_session() {
        let session = "/run/user/1000/niri.1.sock";
        assert!(!first_start(Some(&marker_text(session)), Some(session)));
    }

    #[test]
    fn first_start_when_session_differs() {
        assert!(first_start(
            Some(&marker_text("/run/user/1000/niri.1.sock")),
            Some("/run/user/1000/niri.2.sock")
        ));
    }

    #[test]
    fn no_session_value_is_never_a_first_start() {
        assert!(!first_start(None, None));
        assert!(!first_start(Some("x"), None));
    }

    #[test]
    fn empty_session_value_is_never_a_first_start() {
        assert!(!first_start(None, Some("")));
        assert!(!first_start(None, Some("  \n")));
    }

    fn entry(id: &str, extra: &str) -> DesktopEntry {
        let text =
            format!("[Desktop Entry]\nType=Application\nName=X\nExec=/usr/bin/{id}\n{extra}\n");
        celestina_core::desktop_entry::parse(id, &text).expect("parses")
    }

    #[test]
    fn autostarted_reads_hidden_and_show_in_for_niri() {
        let entries = [
            entry("plain.desktop", ""),
            entry("hidden.desktop", "Hidden=true"),
            entry("gnome.desktop", "OnlyShowIn=GNOME;"),
            entry("niri.desktop", "OnlyShowIn=niri;"),
            entry("not.desktop", "NotShowIn=niri;"),
        ];
        let found = autostarted(&entries, "niri");
        let mut ids: Vec<&str> = found.ids.iter().map(String::as_str).collect();
        ids.sort_unstable();
        assert_eq!(ids, ["niri.desktop", "plain.desktop"]);
    }

    #[test]
    fn autostart_matches_by_program_when_ids_differ() {
        let text =
            "[Desktop Entry]\nType=Application\nName=Blueman\nExec=/usr/bin/blueman-applet\n";
        let blueman =
            celestina_core::desktop_entry::parse("blueman.desktop", text).expect("parses");
        let found = autostarted(&[blueman], "niri");
        assert!(found.ids.contains("blueman.desktop"));
        assert!(found.keys.contains("blueman-applet"));
        assert_eq!(found.keys.len(), 1);
    }

    fn exec_entry(id: &str, exec: &str) -> DesktopEntry {
        let text =
            format!("[Desktop Entry]\nType=Application\nName={id}\nIcon={id}\nExec={exec}\n");
        celestina_core::desktop_entry::parse(id, &text).expect("parses")
    }

    /// Whether autostart `exec` (in its own entry) stands for `restored`.
    fn blocks(exec: &str, restored: &str) -> bool {
        let found = autostarted(&[exec_entry("auto.desktop", exec)], "niri");
        launch_key(&exec_entry("app.desktop", restored))
            .is_some_and(|key| found.keys.contains(&key))
    }

    #[test]
    fn one_flatpak_in_autostart_does_not_stand_for_another() {
        assert!(!blocks(
            "flatpak run org.a.A",
            "/usr/bin/flatpak run org.b.B %U"
        ));
        assert!(blocks(
            "flatpak run org.a.A",
            "/usr/bin/flatpak run org.a.A %U"
        ));
        // `%c` and `%i` expand to each entry's own name and icon; the key
        // drops them like the file codes.
        assert!(blocks("flatpak run org.a.A %c", "flatpak run %i org.a.A"));
    }

    #[test]
    fn wrappers_compare_the_whole_command() {
        assert!(!blocks("sh -c 'one --tray'", "sh -c 'two'"));
        assert!(blocks("env A=1 tool", "/usr/bin/env A=1 tool %f"));
        assert!(!blocks("python3.12 -m a", "python3.12 -m b"));
        assert!(!blocks(
            "steam steam://rungameid/1",
            "steam steam://rungameid/2"
        ));
        assert!(!blocks("gtk-launch a", "gtk-launch b"));
        assert!(!blocks("dex a.desktop", "dex b.desktop"));
        assert!(!blocks("systemd-run --user a", "systemd-run --user b"));
        assert!(!blocks("snap run a", "snap run b"));
        assert!(!blocks("bash a", "bash b"));
        assert!(!blocks("python3 a", "python3 b"));
        // `python3.x` with no digits is an ordinary program name.
        assert!(blocks("python3.x a", "python3.x b"));
    }

    #[test]
    fn a_plain_program_in_autostart_blocks_it_whatever_its_arguments() {
        assert!(blocks("solaar --window=hide", "solaar"));
        assert!(blocks("/usr/bin/solaar --window=hide", "solaar %u"));
        assert!(!blocks("solaar --window=hide", "blueman-manager"));
    }

    fn open(apps: &[&str]) -> HashSet<String> {
        apps.iter().map(|a| (*a).to_owned()).collect()
    }

    fn allow_all(_: &str) -> bool {
        true
    }

    #[test]
    fn plan_lists_each_desktop_id_once_in_snapshot_order() {
        let snapshot = snap(&["b", "a", "b", "c"]);
        let got = plan(&snapshot, &open(&[]), &Autostart::default(), &mut allow_all);
        assert_eq!(got, ["b.desktop", "a.desktop", "c.desktop"]);
    }

    #[test]
    fn plan_skips_apps_already_open() {
        let snapshot = snap(&["a", "b"]);
        let got = plan(
            &snapshot,
            &open(&["a"]),
            &Autostart::default(),
            &mut allow_all,
        );
        assert_eq!(got, ["b.desktop"]);
    }

    #[test]
    fn plan_skips_autostart_ids_and_own_windows_and_missing_desktop_ids() {
        let mut snapshot = snap(&["a", "auto", "celestina-x", "ok"]);
        snapshot.workspaces[0].windows.push(saved("nodesk", None));
        let autostart = Autostart {
            ids: open(&["auto.desktop"]),
            keys: HashSet::new(),
        };
        let got = plan(&snapshot, &open(&[]), &autostart, &mut allow_all);
        assert_eq!(got, ["a.desktop", "ok.desktop"]);
    }

    #[test]
    fn plan_skips_what_allowed_refuses() {
        let snapshot = snap(&["a", "b", "c"]);
        let got = plan(&snapshot, &open(&[]), &Autostart::default(), &mut |id| {
            id != "b.desktop"
        });
        assert_eq!(got, ["a.desktop", "c.desktop"]);
    }

    #[test]
    fn plan_is_capped_at_32() {
        let names: Vec<String> = (0..40).map(|i| format!("app{i}")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let got = plan(
            &snap(&refs),
            &open(&[]),
            &Autostart::default(),
            &mut allow_all,
        );
        assert_eq!(got.len(), MAX_LAUNCHES);
        assert_eq!(got[0], "app0.desktop");
    }

    // ---- the mover ----

    fn two_ws_snapshot() -> Snapshot {
        Snapshot {
            version: SNAPSHOT_VERSION,
            workspaces: vec![
                SavedWorkspace {
                    output: "DP-1".into(),
                    idx: 2,
                    name: None,
                    windows: vec![saved("firefox", Some("firefox.desktop"))],
                },
                SavedWorkspace {
                    output: "DP-1".into(),
                    idx: 3,
                    name: None,
                    windows: vec![saved("firefox", Some("firefox.desktop"))],
                },
            ],
        }
    }

    fn launched(ids: &[&str]) -> HashSet<String> {
        open(ids)
    }

    fn live_ws() -> Vec<LiveWorkspace> {
        vec![
            ws(10, "DP-1", 1, None),
            ws(11, "DP-1", 2, None),
            ws(12, "DP-1", 3, None),
        ]
    }

    #[test]
    fn new_window_takes_the_next_slot_of_its_app_id() {
        let t0 = Instant::now();
        let mut mover = Mover::new(
            &two_ws_snapshot(),
            &launched(&["firefox.desktop"]),
            [],
            t0 + MOVE_WINDOW,
        );
        let windows = [
            win(1, "firefox", 10, Some((1, 1))),
            win(2, "firefox", 10, Some((2, 1))),
        ];
        let moves = mover.step(&live_ws(), &windows, t0);
        assert_eq!(
            moves,
            [
                Move {
                    window_id: 1,
                    workspace_id: 11
                },
                Move {
                    window_id: 2,
                    workspace_id: 12
                }
            ]
        );
    }

    #[test]
    fn extra_windows_stay() {
        let t0 = Instant::now();
        let mut mover = Mover::new(
            &two_ws_snapshot(),
            &launched(&["firefox.desktop"]),
            [],
            t0 + MOVE_WINDOW,
        );
        let windows = [
            win(1, "firefox", 10, Some((1, 1))),
            win(2, "firefox", 10, Some((2, 1))),
            win(3, "firefox", 10, Some((3, 1))),
        ];
        let moves = mover.step(&live_ws(), &windows, t0);
        assert_eq!(moves.len(), 2);
        assert!(moves.iter().all(|m| m.window_id != 3));
    }

    #[test]
    fn windows_open_before_stay() {
        let t0 = Instant::now();
        let mut mover = Mover::new(
            &two_ws_snapshot(),
            &launched(&["firefox.desktop"]),
            [7],
            t0 + MOVE_WINDOW,
        );
        let windows = [
            win(7, "firefox", 10, Some((1, 1))),
            win(8, "firefox", 10, Some((2, 1))),
        ];
        let moves = mover.step(&live_ws(), &windows, t0);
        assert_eq!(
            moves,
            [Move {
                window_id: 8,
                workspace_id: 11
            }]
        );
    }

    #[test]
    fn window_already_on_target_makes_no_move() {
        let t0 = Instant::now();
        let mut mover = Mover::new(
            &two_ws_snapshot(),
            &launched(&["firefox.desktop"]),
            [],
            t0 + MOVE_WINDOW,
        );
        let windows = [win(1, "firefox", 11, Some((1, 1)))];
        assert!(mover.step(&live_ws(), &windows, t0).is_empty());
        assert!(mover.step(&live_ws(), &windows, t0).is_empty());
    }

    #[test]
    fn target_is_found_by_name_before_index() {
        let t0 = Instant::now();
        let mut snapshot = two_ws_snapshot();
        snapshot.workspaces[0].name = Some("web".into());
        let mut mover = Mover::new(
            &snapshot,
            &launched(&["firefox.desktop"]),
            [],
            t0 + MOVE_WINDOW,
        );
        let workspaces = [
            ws(10, "DP-1", 1, None),
            ws(11, "DP-1", 2, None),
            ws(20, "DP-1", 5, Some("web")),
        ];
        let windows = [win(1, "firefox", 10, Some((1, 1)))];
        let moves = mover.step(&workspaces, &windows, t0);
        assert_eq!(
            moves,
            [Move {
                window_id: 1,
                workspace_id: 20
            }]
        );
    }

    #[test]
    fn window_stays_when_its_output_is_gone() {
        let t0 = Instant::now();
        let mut mover = Mover::new(
            &two_ws_snapshot(),
            &launched(&["firefox.desktop"]),
            [],
            t0 + MOVE_WINDOW,
        );
        let workspaces = [ws(30, "HDMI-A-1", 2, None)];
        let windows = [win(1, "firefox", 30, Some((1, 1)))];
        assert!(mover.step(&workspaces, &windows, t0).is_empty());
    }

    #[test]
    fn move_waits_for_a_workspace_that_appears() {
        let t0 = Instant::now();
        let mut mover = Mover::new(
            &two_ws_snapshot(),
            &launched(&["firefox.desktop"]),
            [],
            t0 + MOVE_WINDOW,
        );
        let windows = [win(1, "firefox", 10, Some((1, 1)))];
        let early = [ws(10, "DP-1", 1, None)];
        assert!(mover.step(&early, &windows, t0).is_empty());
        let moves = mover.step(&live_ws(), &windows, at(t0, 5));
        assert_eq!(
            moves,
            [Move {
                window_id: 1,
                workspace_id: 11
            }]
        );
    }

    #[test]
    fn a_window_is_moved_once() {
        let t0 = Instant::now();
        let mut mover = Mover::new(
            &two_ws_snapshot(),
            &launched(&["firefox.desktop"]),
            [],
            t0 + MOVE_WINDOW,
        );
        let windows = [win(1, "firefox", 10, Some((1, 1)))];
        assert_eq!(mover.step(&live_ws(), &windows, t0).len(), 1);
        assert!(mover.step(&live_ws(), &windows, at(t0, 1)).is_empty());
    }

    #[test]
    fn moves_in_one_step_follow_snapshot_order() {
        let t0 = Instant::now();
        let snapshot = Snapshot {
            version: SNAPSHOT_VERSION,
            workspaces: vec![SavedWorkspace {
                output: "DP-1".into(),
                idx: 2,
                name: None,
                windows: vec![saved("a", Some("a.desktop")), saved("b", Some("b.desktop"))],
            }],
        };
        let mut mover = Mover::new(
            &snapshot,
            &launched(&["a.desktop", "b.desktop"]),
            [],
            t0 + MOVE_WINDOW,
        );
        // The window of `b` has the lower id but its slot is second.
        let windows = [win(1, "b", 10, Some((1, 1))), win(2, "a", 10, Some((2, 1)))];
        let moves = mover.step(&live_ws(), &windows, t0);
        let order: Vec<u64> = moves.iter().map(|m| m.window_id).collect();
        assert_eq!(order, [2, 1]);
    }

    #[test]
    fn moves_stop_after_30s() {
        let t0 = Instant::now();
        let mut mover = Mover::new(
            &two_ws_snapshot(),
            &launched(&["firefox.desktop"]),
            [],
            t0 + MOVE_WINDOW,
        );
        let windows = [win(1, "firefox", 10, Some((1, 1)))];
        assert!(!mover.finished(at(t0, 29)));
        assert!(mover.step(&live_ws(), &windows, at(t0, 30)).is_empty());
        assert!(mover.finished(at(t0, 30)));
    }

    #[test]
    fn windows_of_apps_not_launched_are_never_moved() {
        let t0 = Instant::now();
        let mut mover = Mover::new(
            &two_ws_snapshot(),
            &launched(&["other.desktop"]),
            [],
            t0 + MOVE_WINDOW,
        );
        let windows = [win(1, "firefox", 10, Some((1, 1)))];
        assert!(mover.step(&live_ws(), &windows, t0).is_empty());
        assert!(mover.finished(t0));
    }

    #[test]
    fn finished_when_every_slot_is_placed() {
        let t0 = Instant::now();
        let mut mover = Mover::new(
            &two_ws_snapshot(),
            &launched(&["firefox.desktop"]),
            [],
            t0 + MOVE_WINDOW,
        );
        assert!(!mover.finished(t0));
        let one = [win(1, "firefox", 10, Some((1, 1)))];
        let _ = mover.step(&live_ws(), &one, t0);
        assert!(!mover.finished(at(t0, 1)));
        let two = [one[0].clone(), win(2, "firefox", 10, Some((2, 1)))];
        let _ = mover.step(&live_ws(), &two, at(t0, 2));
        assert!(mover.finished(at(t0, 2)));
    }
}
