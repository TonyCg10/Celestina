# CEL-I-046 — Restore the last session — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development (recommended)
> or superpowers:executing-plans. Steps use `- [ ]`. Read the root `AGENTS.md`,
> `celestina/AGENTS.md`, `docs/standards/verification.md` and the spec section first. One unit, its
> own session. No visible surface, so no preview.

**Goal:** after a login the applications of the last session start again and each new window moves
to the workspace it had.

**Architecture:** a pure module in `celestina-shell` holds the snapshot, the write debounce, the
restore decisions and the first-start rule. A product worker in `celestina/src/providers/` feeds it
the niri model, does the file IO, starts the applications and sends `MoveWindowToWorkspace`
requests over the existing niri request queue. The app loop only forwards the model, the log-out
and the setting.

**Tech stack:** Rust; `celestina-core` (`desktop_entry`, `atomic_file`, `xdg`); `niri-ipc =26.4.0`
(`Action::MoveWindowToWorkspace { window_id: Option<u64>, reference: WorkspaceReferenceArg, focus: bool }`,
checked in the crate source and in `NIRI-MELIBEA/niri-ipc/src/lib.rs:760`, so stock niri has it).

**Spec:** `docs/superpowers/specs/2026-12-04-celestina-third-wave-design.md`, section "CEL-I-046",
"Constraints", "Left to the builder" (the desktop id resolution).

## Global Constraints

- Snapshot path `$XDG_STATE_HOME/celestina/session.json` (`celestina_core::xdg::state_home()`),
  written atomically, debounced 2 s after a window change, and at log out.
- First start in a session: relaunch one instance per restorable desktop entry, then for 30 s move
  each new window of that `app_id` to its recorded workspace with niri `MoveWindowToWorkspace` by
  window id. Extra windows stay where they open.
- Not restored: no desktop entry, entries started by XDG autostart (`~/.config/autostart`,
  `/etc/xdg/autostart`, with `OnlyShowIn`, `NotShowIn`, `Hidden` read for `XDG_CURRENT_DESKTOP=niri`),
  the shell's own windows, `Terminal=true`.
- Setting `session.restore` (default on) in `shell.json`.
- Tests: pure logic in the domain with fixtures; nothing against the live session; never run
  `celestina` or `celestina-lock` against the live session; nothing writes to NetworkManager,
  BlueZ, PipeWire, udisks or the keyring; nothing touches `/etc`; no test starts a real
  application (a fake `Starter`), no test writes under the real `$XDG_STATE_HOME` or
  `$XDG_RUNTIME_DIR` (every path comes from a `Paths` the test builds in its own temp dir).
- No Spanish copy: the unit adds none. Repository text in English.
- Land and push only on the author's direct word in chat.

## Review Focus

1. **A good snapshot overwritten by an empty one** (log out, the compositor dying, the stream
   dropping, the shell starting in an empty session). Tests: `Keeper` `empty_snapshot_waits_15s`,
   `freeze_holds_writes`, `withdrawn_model_freezes`, `paused_keeper_writes_nothing`; Core
   `no_write_while_restore_runs`.
2. **Two launches of the same session** (shell restarted mid-restore; a new login with the same
   `$XDG_RUNTIME_DIR` under lingering). Tests: Core `marker_is_written_before_the_first_launch`,
   `a_restart_midway_does_not_relaunch`, `new_niri_socket_is_a_first_start_again`,
   `marker_write_failure_launches_nothing`, `no_niri_socket_means_no_restore`.
3. **A duplicate of an application that is already open** (the shell upgraded mid-session; an
   autostart entry whose id differs from its app's). Tests: `plan_skips_apps_already_open`,
   `autostart_matches_by_program_when_ids_differ`.
4. **A hostile or broken `session.json`** (huge, wrong types, a desktop id like `../x.desktop`).
   Tests: `from_bytes_refuses_oversize_and_newer_version`, `from_bytes_bounds_counts_and_text`,
   Core `desktop_id_with_a_slash_is_never_started`.
5. **A target workspace that does not exist** (output unplugged, index past the last workspace).
   Tests: `window_stays_when_its_output_is_gone`, `move_waits_for_a_workspace_that_appears`,
   `moves_stop_after_30s`.

## Decisions taken by the plan (the author may overrule)

- **First start** = a marker file `$XDG_RUNTIME_DIR/celestina/session-restore` holding the value of
  `$NIRI_SOCKET` (its name carries niri's pid, so it is new per compositor run). Absent marker or
  a different value is a first start; the marker is written **before** the first launch, so a
  shell restart never relaunches (at most once; a restart mid-restore loses the rest of that
  restore). No socket value or a failed marker write means no restore.
- The spec's "no windows yet" test is **dropped** (autostart windows may exist at the first
  model). Instead an entry is skipped when a window with its `app_id` is already open at that
  moment.
- Snapshot writes: debounce 2 s, at most 10 s after the first unwritten change; a snapshot with
  no restorable window waits 15 s; a log out, reboot or power off (confirmed, in `app.rs`)
  writes at once and holds writes 60 s; a withdrawn model (stream lost) holds them too; writes
  are paused while a restore runs.
- `app_id` to desktop id: `<app_id>.desktop`, then its lowercase, as `AppIcons` does. No
  `StartupWMClass` (the reader does not parse it); an application it does not find is not restored.
- Shell's own windows: `app_id` equal to `celestina` or starting with `celestina-` (the shell has
  no toplevel today; this is a guard).
- Launches are spaced 200 ms in snapshot order, at most 32 entries. `is_floating` is saved and
  only orders floating windows after tiled ones; it is not applied. Moves use `focus: false`.
- `session.restore` off: no snapshot write and no restore; the file is left as it is.

## Size, tier, rounds, models

Size: **small** (two chunks, about ten files). Not light (new feature, over 150 lines). Expected
landing tier by `docs/standards/verification.md`: **large** (kind `milestone`; zones
`celestina-rs/crates/celestina-shell`, `celestina/src/providers`, `celestina/src` modules
`app`/`main`; `providers/` and `celestina-shell/` are in `shared`), so the **full smoke**, once,
at landing. No sensitive path is touched (no `src/lock`, `polkit`, `scripts/`, `celestina/scripts/`,
`landing-tiers.toml`), so not critical. Do not add a new zone under `celestina/src`: the
product code goes in `providers/`, which is why no smoke-path edit is needed.

Review rounds: 2 (cap; the second rereads the first's fixes). Before the review: `/simplify` on
the code in the session itself, `stop-slop` on the documents.

The table is a heuristic estimate, not a measurement.

| Chunk | Model | Reasoning | Why |
|---|---|---|---|
| CEL-I-046.1 · pure module and setting | Sonnet | medium | the plan fixes behaviour and tests; plain Rust |
| CEL-I-046.2 · worker, niri request, wiring, docs, rows | Opus or Fable (the most capable) | high | threads, process spawn, data-loss guards, loop wiring |
| CEL-I-046.R · final review | a model different from both implementers (Fable if .2 used Opus; Opus if .2 used Fable) | high | `/code-review`; up to 2 rounds |

Verification, proportionate: the unit tests, `session-checks.py`, one smoke (the landing's).
No nest unless a fake-IO test cannot show a behaviour; if one is needed use
`dev-session.sh --own-bus`. Not seen by anyone before the author logs in: a real login restoring
real applications, the order of columns, browsers restoring their own windows, and the timing of
the 30 s window. Those are the `VAL-CEL-I-046` row.

Session setup: `scripts/worktree.sh open celestina CEL-I-046` (ledger row is written at
landing, see Chunk .2 Task 5). Commits on the unit branch use `celestina-maintenance:` (the
landing applies the real kind).

---

## CEL-I-046.1 · pure module and setting

### Task 1: the snapshot, capture, and the writing rules

**Files:**
- Create: `celestina-rs/crates/celestina-shell/src/session_restore.rs`
- Modify: `celestina-rs/crates/celestina-shell/src/lib.rs` (add `pub mod session_restore;` and a
  bullet in the module list: "how the last session's windows are kept and put back")
- Test: in-module `#[cfg(test)] mod tests`

**Interfaces (Produces):**
- Constants: `SNAPSHOT_VERSION: u32 = 1`, `MAX_SNAPSHOT_BYTES: usize = 256 * 1024`,
  `MAX_WORKSPACES: usize = 64`, `MAX_WINDOWS: usize = 256`, `MAX_TEXT_CHARS: usize = 128`,
  `WRITE_DEBOUNCE = 2 s`, `WRITE_CAP = 10 s`, `EMPTY_HOLD = 15 s`, `FREEZE_HOLD = 60 s`.
- `#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)] pub struct Snapshot { pub version: u32, pub workspaces: Vec<SavedWorkspace> }`
- `pub struct SavedWorkspace { pub output: String, pub idx: u8, pub name: Option<String>, pub windows: Vec<SavedWindow> }`
- `pub struct SavedWindow { pub app_id: String, pub desktop_id: Option<String>, pub is_floating: bool }`
- `impl Snapshot { pub fn empty() -> Self; pub fn restorable_count(&self) -> usize; pub fn to_bytes(&self) -> Result<Vec<u8>, serde_json::Error>; pub fn from_bytes(bytes: &[u8]) -> Option<Self> }`
  (`restorable_count` = windows with `desktop_id` and not own).
- Domain input types, so the module knows nothing of `NiriModel`:
  `pub struct LiveWorkspace { pub id: u64, pub output: Option<String>, pub idx: u8, pub name: Option<String> }`,
  `pub struct LiveWindow { pub id: u64, pub app_id: Option<String>, pub workspace_id: Option<u64>, pub column: Option<u16>, pub row: Option<u16> }`
  (`column == None` means floating).
- `pub fn is_own_app_id(app_id: &str) -> bool`
- `pub fn capture(workspaces: &[LiveWorkspace], windows: &[LiveWindow], resolve: &mut dyn FnMut(&str) -> Option<String>) -> Snapshot`:
  workspaces sorted by (output, idx); windows per workspace tiled by (column, row, id), then
  floating by id; windows without `app_id` or `workspace_id` are left out; workspaces with no
  window are left out (their name and place are still recoverable from a window's slot).
- `pub struct Keeper` with `new(on_disk: Option<Snapshot>) -> Self`,
  `observe(&mut self, snapshot: Snapshot, now: Instant)`, `withdrawn(&mut self, now: Instant)`,
  `freeze(&mut self, now: Instant) -> Option<Snapshot>`, `pause_until(&mut self, until: Instant)`,
  `due(&self) -> Option<Instant>`, `take_due(&mut self, now: Instant) -> Option<Snapshot>`,
  `wrote(&mut self, snapshot: Snapshot)`.
  Rules: `observe` equal to what is on disk clears the pending write; otherwise the write is due
  at `min(last_change + WRITE_DEBOUNCE, first_change + WRITE_CAP)`, or at
  `last_change + EMPTY_HOLD` (no cap) when `restorable_count() == 0`; `take_due` and `due` honour a
  hold (`freeze`: `FREEZE_HOLD`; `withdrawn`: `FREEZE_HOLD`; `pause_until`); `freeze` returns the
  pending snapshot (empty or not) due now, or `None` when disk already equals it.

- [ ] **Step 1: write the failing tests** (names and the assertion that matters):
  - `capture_orders_columns_then_floating`: three tiled windows in columns 2, 1, 1 (rows 1, 2, 1)
    and one floating give `app_id`s in order `[c1r1, c1r2, c2r1, floating]`, and `is_floating`
    true only for the last.
  - `capture_leaves_out_windows_without_app_id_or_workspace`.
  - `capture_keeps_workspace_output_idx_and_name`.
  - `capture_records_none_for_an_unresolved_desktop_id`.
  - `own_app_ids_are_not_restorable`: `celestina` and `celestina-x` own; `celestinax`, `siderita`
    not; `restorable_count` skips them.
  - `snapshot_roundtrips_and_ends_with_newline`.
  - `from_bytes_refuses_oversize_and_newer_version` (`MAX_SNAPSHOT_BYTES + 1` bytes; `version: 2`
    both `None`); `from_bytes_refuses_garbage`.
  - `from_bytes_bounds_counts_and_text`: 100 workspaces keep 64; 300 windows keep 256; a 1 000-char
    `app_id` is dropped with its window; a `desktop_id` containing `/` or not ending `.desktop`
    becomes `None`.
  - Keeper: `change_is_written_after_the_debounce` (due = +2 s), `a_busy_session_still_writes_within_the_cap`
    (changes every 1 s: due never later than first + 10 s), `same_as_disk_writes_nothing`,
    `empty_snapshot_waits_15s` (empty observed over a non-empty disk: not due at +14 s, due at +15 s;
    a non-empty observe afterwards re-arms to 2 s), `freeze_writes_pending_now_and_holds_writes`
    (freeze returns the pending snapshot; `take_due` is `None` for 59 s, works at 60 s),
    `freeze_with_nothing_pending_returns_none`, `withdrawn_model_freezes`,
    `paused_keeper_writes_nothing` (until the pause ends), `wrote_updates_the_disk_copy`.
- [ ] **Step 2:** `cd celestina-rs && cargo test -p celestina-shell --locked session_restore` → FAIL
  (module missing).
- [ ] **Step 3: implement** the types and functions above. `from_bytes` is lenient: it clamps
  counts and drops over-long or invalid entries instead of failing, and only refuses on size,
  JSON, or `version > SNAPSHOT_VERSION`. Reuse `celestina_shell::bounded::bounded` for text limits
  if it fits, else count chars.
- [ ] **Step 4:** the same command → PASS.
- [ ] **Step 5:** commit `celestina-maintenance: Add the session snapshot and its write rules`.

### Task 2: first start, the launch plan, autostart and the mover

**Files:**
- Modify: `celestina-rs/crates/celestina-shell/src/session_restore.rs`
- Test: same module

**Interfaces (Produces):**
- `pub fn first_start(marker: Option<&str>, session: Option<&str>) -> bool` (true only when
  `session` is `Some` and non-empty and differs from the marker's value); `pub fn marker_text(session: &str) -> String`
  (the marker's one line; `first_start` reads it back with the same trimming).
- `pub struct Autostart { pub ids: HashSet<String>, pub programs: HashSet<String> }` and
  `pub fn autostarted(entries: &[DesktopEntry], desktop: &str) -> Autostart`: an entry counts when
  `!hidden && shows_in(desktop)`; `programs` holds the basename of `exec_argv(entry)[0]`.
- `pub fn plan(snapshot: &Snapshot, open_app_ids: &HashSet<String>, autostart: &Autostart, allowed: &mut dyn FnMut(&str) -> bool) -> Vec<String>`:
  desktop ids in snapshot order, once each, at most `MAX_LAUNCHES = 32`; skips a window with no
  `desktop_id`, an own `app_id`, an `app_id` open now, a desktop id in `autostart.ids`, and any
  `allowed(desktop_id) == false` (the caller says "exists, not `Terminal=true`, program not in
  `autostart.programs`").
- `pub struct Move { pub window_id: u64, pub workspace_id: u64 }`
- `pub struct Mover` with `new(snapshot: &Snapshot, launched: &HashSet<String>, open_window_ids: impl IntoIterator<Item = u64>, now: Instant) -> Self`,
  `step(&mut self, workspaces: &[LiveWorkspace], windows: &[LiveWindow], now: Instant) -> Vec<Move>`,
  `finished(&self, now: Instant) -> bool` (`MOVE_WINDOW = 30 s` after `new`, or nothing left to place).
  Behaviour: one queue of slots per `app_id`, from windows whose desktop id was launched, in
  snapshot order; each window id not seen before takes the next slot of its `app_id`; the target
  workspace is the live one with the slot's name, else the live one with the slot's output and
  idx; no target yet means the window stays pending and `step` tries again; a window already on
  its target is done with no move; each window is moved once; moves in one step are ordered by
  slot position.

- [ ] **Step 1: write the failing tests**:
  - `first_start_when_no_marker`, `not_first_start_when_marker_equals_session`,
    `first_start_when_session_differs`, `no_session_value_is_never_a_first_start`,
    `empty_session_value_is_never_a_first_start`.
  - `autostarted_reads_hidden_and_show_in_for_niri`: fixtures from `desktop_entry::parse` text:
    plain entry counts; `Hidden=true` no; `OnlyShowIn=GNOME;` no; `OnlyShowIn=niri;` yes;
    `NotShowIn=niri;` no.
  - `autostart_matches_by_program_when_ids_differ`: autostart `blueman.desktop` with
    `Exec=/usr/bin/blueman-applet` puts `blueman-applet` in `programs`; the caller's `allowed`
    test (written in Chunk .2) uses it; here assert `programs` content.
  - `plan_lists_each_desktop_id_once_in_snapshot_order`, `plan_skips_apps_already_open`,
    `plan_skips_autostart_ids_and_own_windows_and_missing_desktop_ids`,
    `plan_skips_what_allowed_refuses`, `plan_is_capped_at_32`.
  - Mover: `new_window_takes_the_next_slot_of_its_app_id` (two windows of `firefox` recorded on
    workspaces 2 and 3; two new ones get 2 then 3), `extra_windows_stay`, `windows_open_before_stay`,
    `window_already_on_target_makes_no_move`, `target_is_found_by_name_before_index`,
    `window_stays_when_its_output_is_gone`, `move_waits_for_a_workspace_that_appears`,
    `a_window_is_moved_once`, `moves_in_one_step_follow_snapshot_order`, `moves_stop_after_30s`,
    `windows_of_apps_not_launched_are_never_moved`, `finished_when_every_slot_is_placed`.
- [ ] **Step 2:** `cd celestina-rs && cargo test -p celestina-shell --locked session_restore` → FAIL.
- [ ] **Step 3: implement.** `Mover` state: `slots: HashMap<String, VecDeque<Slot>>`,
  `seen: HashSet<u64>`, `assigned: BTreeMap<u64, Slot>`, `done: HashSet<u64>`, `until: Instant`.
  Drop an assigned window that no longer exists.
- [ ] **Step 4:** the same command → PASS.
- [ ] **Step 5:** commit `celestina-maintenance: Add the session restore plan and mover`.

### Task 3: the `session.restore` setting

**Files:**
- Modify: `celestina-rs/crates/celestina-shell/src/settings.rs` (a `SessionSettings { restore: bool }`
  with `Default` restore true, a `session` field on `Settings` beside `launcher`, default in
  `impl Default for Settings`, `skip_serializing_if` when it equals the default; the field read
  with `lenient`, and `restore` with `lenient_true`)
- Test: in the module's tests

- [ ] **Step 1: write the failing tests**: `session_restore_defaults_on`;
  `session_restore_false_is_read`; `session_restore_wrong_type_stays_on` (`{"session":{"restore":"no"}}`
  and `{"session":7}` both give `restore == true`); `default_session_is_not_written`
  (`to_bytes` of defaults has no `"session"` key); `session_restore_false_roundtrips`.
- [ ] **Step 2:** `cd celestina-rs && cargo test -p celestina-shell --locked settings` → FAIL.
- [ ] **Step 3: implement** as above; `SCHEMA_VERSION` stays 1 (additive, lenient).
- [ ] **Step 4:** the same command → PASS; then `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets --locked -- -D warnings` in `celestina-rs/` → exit 0.
- [ ] **Step 5:** commit `celestina-maintenance: Add the session.restore setting`.

---

## CEL-I-046.2 · worker, niri request, wiring, docs, rows

### Task 4: `MoveWindowToWorkspace` on the niri request queue

**Files:**
- Modify: `celestina/src/providers/niri.rs` (`NiriRequest::MoveWindowToWorkspace { window_id: u64, workspace_id: u64 }`
  beside `FocusWindow` at ~236; its arm in `action()` ~264 builds
  `Action::MoveWindowToWorkspace { window_id: Some(id), reference: WorkspaceReferenceArg::Id(ws), focus: false }`;
  `fork_name()` already falls through `_`; `line()` already encodes typed actions)
- Test: the `tests` module of the same file

- [ ] **Step 1: failing test** `move_window_to_workspace_line_is_the_typed_action`: the request's
  `line()` parses back (`serde_json::from_str::<Request>`) to
  `Request::Action(Action::MoveWindowToWorkspace { window_id: Some(42), reference: WorkspaceReferenceArg::Id(7), focus: false })`,
  and `fork_name()` is `None`.
- [ ] **Step 2:** `cd celestina && cargo test --locked -p celestina move_window_to_workspace` → FAIL.
- [ ] **Step 3:** implement; fix every exhaustive `match` on `NiriRequest` the compiler names.
- [ ] **Step 4:** the same command → PASS.
- [ ] **Step 5:** commit `celestina-maintenance: Add the move-window-to-workspace niri request`.

### Task 5: the worker

**Files:**
- Create: `celestina/src/providers/session_restore.rs`; register in `celestina/src/providers/mod.rs`
  (`pub mod session_restore;`, alphabetical)
- Test: in-module `#[cfg(test)] mod tests` (fake `Io`, temp dirs under `std::env::temp_dir()` as
  `providers/desktop.rs` does at ~251; no new crate)

**Interfaces:**
- Consumes: Task 1 to 3's items; `NiriModel`/`Workspace`/`Window` from `providers/niri.rs`
  (a model with no workspaces is the withdrawn one: `StreamNews::Model(NiriModel::default())`
  is what the stream publishes when it is lost); `launcher::spawn::spawn(&DesktopEntry)`;
  `celestina_core::{atomic_file::replace_private, atomic_file::read_bounded, desktop_entry::{find, scan, exec_argv}, xdg}`;
  the request queue `SyncSender<NiriRequest>` (`provider.requests.clone()`, the `compositor`
  variable in `main.rs` ~213).
- Produces:
  - `pub struct Paths { pub snapshot: PathBuf, pub marker: PathBuf, pub desktop_dirs: Vec<PathBuf>, pub autostart_dirs: Vec<PathBuf> }`
    and `Paths::from_env() -> Option<Paths>` (state home, `runtime_dir()`,
    `application_search_dirs()`, autostart dirs = `$XDG_CONFIG_HOME/autostart` then each
    `$XDG_CONFIG_DIRS` entry (default `/etc/xdg`) joined with `autostart`).
  - `pub struct Resolved { pub desktop_id: String, pub terminal: bool }`
  - `pub trait Io { fn read_snapshot(&mut self) -> Option<Snapshot>; fn write_snapshot(&mut self, s: &Snapshot) -> bool; fn read_marker(&mut self) -> Option<String>; fn write_marker(&mut self, text: &str) -> bool; fn resolve(&mut self, app_id: &str) -> Option<Resolved>; fn autostart(&mut self, desktop: &str) -> Autostart; fn entry(&mut self, desktop_id: &str) -> Option<DesktopEntry>; fn start(&mut self, entry: &DesktopEntry) -> bool; fn request(&mut self, request: NiriRequest) -> bool; }`
    and `pub struct FsIo` (the real one over `Paths`: `resolve` tries `<app_id>.desktop` then its
    lowercase through `find`, with a bounded cache of 512; `entry` uses `find`, which already
    refuses ids with `/`; `start` calls `launcher::spawn::spawn`; the snapshot is written with
    `replace_private` and read with `read_bounded(MAX_SNAPSHOT_BYTES)`; `request` is `try_send`).
  - `pub struct Core` with `new(io: Box<dyn Io>, session: Option<String>, desktop: String, enabled: bool, now: Instant) -> Self`,
    `on_model(&mut self, model: &NiriModel, now: Instant)`, `tick(&mut self, now: Instant)`,
    `freeze(&mut self, now: Instant)`, `set_enabled(&mut self, on: bool, now: Instant)`,
    `next_wake(&self) -> Option<Instant>`.
  - `pub struct SessionRestoreHandle` with `model(&self, model: &NiriModel)` (never blocks; a
    one-slot mailbox where the newest model wins, so the last model is never lost),
    `freeze(&self)`, `set_enabled(&self, on: bool)`, and
    `pub fn spawn(paths: Paths, session: Option<String>, desktop: String, enabled: bool, compositor: Option<SyncSender<NiriRequest>>, shutdown: &Arc<AtomicBool>) -> io::Result<(SessionRestoreHandle, Worker)>`.
    The worker waits on a condvar until `next_wake()` or a message, looks at `shutdown` at least
    every 250 ms (`Worker` contract), and runs `Core`.

`Core` flow: at `new`, read the on-disk snapshot into `Keeper::new`. On the first model that has
workspaces and while enabled: read the marker; if `first_start`, **write the marker** (a failure
ends the restore), read the snapshot, build `Autostart`, compute `plan` with
`allowed = |id| entry(id).is_some_and(|e| !e.terminal && program not in autostart.programs)`,
queue the entries (one started per `LAUNCH_GAP = 200 ms` in `tick`), build the `Mover` with the
launched ids and the window ids already open, and `pause_until(now + launches * 200 ms + 30 s)`.
The check runs once per `Core` whatever its result. Every model: a withdrawn one calls
`withdrawn`; otherwise `capture` (resolving through the cache), `observe`, and `mover.step` →
`request(MoveWindowToWorkspace)`. `tick`: start due launches; `take_due` → `write_snapshot` →
`wrote` on success. `freeze` writes `Keeper::freeze`'s snapshot at once. `set_enabled(false)`
clears queued launches and the mover and stops writes.

- [ ] **Step 1: failing tests** (fake `Io` recording calls in order; `Instant` values built from
  one base):
  - `first_start_relaunches_each_entry_once_in_snapshot_order_with_a_gap` (starts at +0, +200,
    +400 ms; not before).
  - `marker_is_written_before_the_first_launch` (call log order).
  - `marker_write_failure_launches_nothing`; `no_niri_socket_means_no_restore`.
  - `same_session_marker_launches_nothing`; `a_restart_midway_does_not_relaunch` (a second `Core`
    over the same fake marker after the first launched one entry); `new_niri_socket_is_a_first_start_again`.
  - `windows_open_at_the_first_model_with_the_same_app_id_are_not_relaunched`.
  - `terminal_entries_and_autostart_entries_are_not_launched` (also an entry whose program is in
    `autostart.programs`).
  - `desktop_id_with_a_slash_is_never_started` (snapshot `"../x.desktop"` reaches `Core` as
    `desktop_id: None` through `from_bytes`; and `FsIo::entry("../x.desktop")` is `None`).
  - `disabled_setting_launches_and_writes_nothing`; `turning_it_off_mid_restore_stops_launches`.
  - `new_window_is_moved_to_its_recorded_workspace_by_id` (the sink gets
    `NiriRequest::MoveWindowToWorkspace { window_id: 42, workspace_id: 7 }`).
  - `moves_stop_after_30s`.
  - `change_is_written_after_2s` (first `write_snapshot` at +2 s with the captured snapshot);
    `no_write_while_restore_runs`; `empty_model_after_a_restore_is_not_written_for_15s`.
  - `freeze_writes_at_once_and_later_models_write_nothing_for_60s`;
    `withdrawn_model_freezes_writes`; `a_full_request_queue_drops_the_move_and_goes_on`.
  - `fs_io_writes_the_snapshot_private_and_atomically` (temp dir: file mode `0600`, content parses,
    no leftover temporary sibling); `fs_io_reads_garbage_as_none`;
    `fs_io_resolves_app_id_then_lowercase` (a `Firefox.desktop`-less dir with `firefox.desktop`:
    app id `Firefox` resolves to `firefox.desktop`; an unknown id is `None`);
    `paths_from_env_never_default_to_the_real_runtime_dir` is **not** written: tests build `Paths`
    by hand and never call `from_env`.
  - `handle_keeps_the_newest_model` (mailbox: two models posted before the worker wakes, only the
    second is processed).
- [ ] **Step 2:** `cd celestina && cargo test --locked -p celestina session_restore` → FAIL.
- [ ] **Step 3: implement.** Keep `Core` single-threaded and clock-free (every method takes
  `now`); only `SessionRestoreHandle::spawn` owns a thread. The worker never calls `tracing` at
  info for each model; log once: the restore's start (count of entries), its end, and a failed
  write once per run.
- [ ] **Step 4:** the same command → PASS.
- [ ] **Step 5:** commit `celestina-maintenance: Add the session restore worker`.

### Task 6: wire the loop and start-up

**Files:**
- Modify: `celestina/src/app.rs` (a field `session_restore: Rc<OnceCell<SessionRestoreHandle>>` and
  `with_session_restore(...)` beside `with_media`, at the builder chain used in `main.rs` ~92;
  in `message` at `Message::Niri(model)` ~4939, call `handle.model(&model)` before
  `self.model = Some(model)`; in the verb arm for `Verb::Session(_)` ~2441, call
  `handle.freeze()` **before** `energy::verbs::run` when the action is `PowerAction::LogOut`,
  `Reboot` or `PowerOff` (not suspend); in the settings change handler near `media.apply(&after)`
  ~1340, call `handle.set_enabled(after.session.restore)` when it changed)
- Modify: `celestina/src/main.rs` (create the slot beside `media`; inside the `run` setup closure
  after `compositor` is known (~213) call `SessionRestoreHandle::spawn` with
  `Paths::from_env()` (a `None` logs one warning and starts nothing),
  `std::env::var(SOCKET_PATH_ENV).ok()`, the first name of `XDG_CURRENT_DESKTOP` (default
  `niri`), `settings_read.session.restore` and `compositor.clone()`; push the worker to
  `workers`; set the slot)
- Test: `celestina/src/app.rs` tests only if a fake handle is cheap; otherwise a source-level
  check is enough. The behaviour is covered by Task 5.

- [ ] **Step 1:** write one failing test where `app.rs` already tests verbs with fakes:
  `log_out_freezes_the_session_snapshot_before_the_power_request` (a fake handle records `freeze`
  before the energy fake records `LogOut`); if the existing test helpers cannot inject the
  handle, record that in the evidence and rely on Task 5's `freeze_*` tests.
- [ ] **Step 2:** `cd celestina && cargo test --locked -p celestina log_out_freezes` → FAIL (or
  skip as said).
- [ ] **Step 3:** implement the wiring. Confirm in the code that the session menu's confirmed log
  out reaches the `Verb::Session` arm (`src/session_menu/mod.rs:67`, `src/command.rs:506`); a
  path that does not (a niri keybind quitting by itself) is covered by the withdrawn-model rule,
  not by this hook.
- [ ] **Step 4:** `python3 scripts/session-checks.py celestina` from the session worktree root,
  exit 0 (fmt, clippy `-D warnings`, workspace tests; writes the check stamp). Then, from
  `celestina-rs/`: `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets --locked -- -D warnings`,
  `cargo test --workspace --locked` (the domain crate is not a member of the `celestina`
  workspace, so the session script does not run its tests). Then
  `bash scripts/check-architecture-contract.sh` and the language guard (below).
- [ ] **Step 5:** commit `celestina-maintenance: Restore the last session's applications`.

### Task 7: documents, ledger row, validation row, evidence

**Files:**
- Modify: `celestina/README.md` (a short paragraph near the other `shell.json` keys: what the
  restore does, `session.restore`, the snapshot and marker paths, the limits below)
- Modify: `celestina/STATUS.md` (one line if it lists shipped functions; look first)
- Create at landing: the ledger row, the VAL row, the evidence file, the inventory (the landing
  and `scripts/` tools write the inventory; the unit writes the other three, as CEL-I-041 and
  CEL-D-040 did)
- Modify: `celestina/docs/plans/active/2026-11-25-cel-tracks.md` (append the row after the last
  one; columns as the existing rows: id, `celestina:`, status, inventory link, size, intended
  change, evidence link, VAL id)
- Modify: `celestina/VALIDATION.md` (append the VAL block at the end)
- Create: `celestina/docs/evidence/2026-12-0X-cel-i-046-session-restore.md` (header and sections as
  `2026-12-04-cel-i-041-greeter-focus-numlock.md`: Date, Scope, Environment, Artifact,
  Procedure, Result, Limits, Landing left for the landing to append)

Proposed ledger row, "Intended change" (the numbers and links follow the CEL-D-040 row):

`Restore the last session's applications after a login: the shell keeps a snapshot of each workspace's windows in $XDG_STATE_HOME/celestina/session.json (written 2 s after a change and at log out), and on the first start of the shell in a niri session it starts each restorable desktop entry once and, for 30 s, moves each new window of that app_id to its recorded workspace with niri's MoveWindowToWorkspace; entries with no desktop file, with Terminal=true, started by XDG autostart or belonging to the shell are left out, columns and widths stay approximate, and session.restore in shell.json turns it off (the author's request of 2026-12-04; third wave design docs/superpowers/specs/2026-12-04-celestina-third-wave-design.md; plan docs/superpowers/plans/2026-12-04-celestina-session-restore-plan.md)`

Proposed VAL block:

```
## VAL-CEL-I-046 — The applications of the last session come back on their workspaces

- **Status:** pending
- **Related implementation:** CEL-I-046 (the shell keeps a snapshot of the
  session's windows and restores them at the first start in a session)
- **Requires:** the deployed shell after the landing of CEL-I-046 and a new
  login; `session.restore` not set to false
- **Procedure:** (1) With three or four applications open on two workspaces
  (include Firefox with two windows and one terminal-only program), wait
  3 s, then log out from the session menu and log in again. (2) Wait 30 s.
  (3) Restart the shell by hand (`celestina` started the usual way) and
  look again. (4) Set `session.restore` to false, repeat (1)
- **Pass condition:** (1) and (2) each desktop application starts once and
  its window ends on its workspace, in about the recorded order; the
  terminal-only program and any autostarted application are not started
  twice; Firefox opens its own windows and they land one by one. (3)
  nothing starts again. (4) nothing starts and no `session.json` change is
  written
- **Result:** not run
- **Evidence:** none
```

Evidence limits to write, as they are true of the unit: no real login and no live niri were
used; columns and widths are approximate; `StartupWMClass` is not read; an application that
changes its `app_id` after mapping is not matched; a restart of the shell in the middle of a
restore loses the rest of it; a window that an application moves by itself after the 30 s stays
there; staleness of an old snapshot is not checked.

- [ ] **Step 1:** write the README paragraph, the ledger row, the VAL block and the evidence
  (short, at most 40 lines before the landing section). Run `stop-slop` on the documents.
- [ ] **Step 2:** language guard from the worktree root (expect no output):
  `PYTHONPATH=scripts python3 -c "import importlib.util as u;s=u.spec_from_file_location('c','scripts/check-language-contract.py');m=u.module_from_spec(s);s.loader.exec_module(m);p='celestina/README.md';[print(l) for l in m.suspicious_lines(open(p).read(),suffix='.md',path=p)]"`
  (repeat for each new or changed `.md`).
- [ ] **Step 3:** `/simplify` on the code, in the session itself, no subagents. Re-run
  `python3 scripts/session-checks.py celestina` and the `celestina-rs` checks.
- [ ] **Step 4:** commit `celestina-maintenance: Document the session restore`.

### Review and exit

- [ ] **CEL-I-046.R · final review:** a model different from both implementers, reasoning high,
  with `/code-review`, over the whole unit diff against `main`. Maximum 2 rounds (the second
  rereads the first's fixes). A defect of the unit's goal after round 2 is fixed and checked by
  the session; the rest goes to pending items.
- [ ] **Exit:** report the evidence and ask the author for his word to land. Landing, on his word
  only: `scripts/land-unit.py unit/celestina/CEL-I-046 --kind milestone` (the expected tier is
  large with the full smoke; never two smokes or landings at once:
  `pgrep -af 'land-unit.py unit'`; `timeout -k 60 2700`). Push only on his word.

## What stays unseen by the session

A real login with real applications; the column order after the moves; browsers restoring their
own windows; the author's actual `.desktop` ids against the `app_id`s his applications report
(the fastest check is `niri msg windows` against `ls /usr/share/applications`, read-only, by the
author); the 30 s window on his machine. All of it is `VAL-CEL-I-046`.

## Self-review (done by the planner)

- Spec coverage: snapshot content and path (Task 1), debounce and log-out write (Tasks 1, 5, 6),
  first start and no double launch (Tasks 2, 5), moves by window id with the checked niri-ipc
  action (Tasks 2, 4, 5), the four exclusions (Tasks 1, 2, 5), `session.restore` (Tasks 3, 6),
  no visible surface, rows (Task 7).
- Type consistency: `Snapshot`, `LiveWorkspace`, `LiveWindow`, `Keeper`, `Mover`, `Move`, `Autostart`
  are defined in Tasks 1 and 2 and used by name in Task 5; `NiriRequest::MoveWindowToWorkspace
  { window_id, workspace_id }` is the same in Tasks 4 and 5.
- Not checked while planning: that `celestina-rs` has no extra check list beyond fmt, clippy and
  tests; whether `app.rs` has a fake that can inject the handle (Task 6 allows the fallback);
  what `NIRI_SOCKET` looks like on the author's session (its name should carry niri's pid, read
  from `niri-ipc`'s `SOCKET_PATH_ENV` use, not from a live session).
