# Unresponsive windows (Melibea U11, Celestina CEL-I-045) — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development. Steps use
> `- [ ]`. Read both repositories' `AGENTS.md`, `celestina/AGENTS.md`,
> `docs/standards/verification.md` and the spec first. One execution session, U11 first, then
> CEL-I-045. No per-task reviewer: the session reads each diff; each unit ends with its own review
> rounds.

**Goal:** Melibea pings the focused window's client and any client asked to close, and reports a
client that has not answered in 5 s as `is_unresponsive`; the shell then shows a persistent notice
with `"Esperar"` and `"Forzar cierre"`, and can end the process safely.

**Architecture:** detection lives in the compositor, the only place that sees the client's `pong`
(per-client state in smithay's `ShellClient` user data, a 1 s calloop timer, the flag carried by the
IPC window records). The shell reads the flag from the raw event lines (its niri-ipc 26.4.0 does not
know it), keeps the window's `pid`, runs a pure state machine for the notices
(`celestina-shell/src/unresponsive.rs`) and ends a process from one worker through a pidfd
(`rustix`, no `unsafe`).

**Tech stack:** Melibea: Rust, smithay rev `54cf9c10`, calloop, `niri-ipc` (fork). Celestina: Rust,
`celestina-shell` (pure), `rustix` 1.1.5 (`process`, `event`, `net` features already enabled in
`celestina/Cargo.toml:131`), serde_json, the shell-owned notices of CEL-I-042.

**Spec:** `docs/superpowers/specs/2026-12-04-celestina-third-wave-design.md`, sections "Melibea U11"
and "CEL-I-045", "Constraints", "Order". Approved preview (2026-12-04, variant A):
`/home/toni/CODIGO/previews/2026-12-04-tercera-ola/index.html`, section 4 (source
`template.html:306-322` and `:541-575`). Research:
`/home/toni/.config/Claude/side-session-notes/local_306a3d35-bdfe-402d-9860-465ab8c52ddd/tercera-ola-hallazgos.md`.

## Global Constraints

- Timing: ping the focused toplevel's client every 2 s while focused; ping at once the client of a
  toplevel that receives a close request; unresponsive when a ping is unanswered for 5 s; cleared
  by the next `pong`. Melibea never kills nor disconnects a client.
- IPC: `is_unresponsive: bool` with `#[serde(default)]` on `Window` and `MinimizedWindow`, the
  `is_suspended` pattern (`niri-ipc/src/lib.rs:1737-1741`, `:1773-1774`); sent through
  `WindowOpenedOrChanged` (and `MinimizedWindowsChanged`) when it changes. A stock niri never sends
  it, so the shell sees `false`.
- Force close: `SIGTERM`, wait 3 s, then `SIGKILL`; refused unless the pid is a process of the
  shell's own user and is neither the shell, its parent, the compositor, PID 1, nor the leader of
  the shell's own session (see decision D3).
- Copy (preview, exact): `"Firefox no responde"` is `"{name} no responde"`; body `"Puedes esperar a
  que vuelva o forzar el cierre; perderás lo que no hayas guardado."`; buttons `"Esperar"`,
  `"Forzar cierre"` (danger); while forcing, body `"Cerrando {name}…"` with the spinner (D7);
  without a usable pid, summary `"No se pudo cerrar {name}"`, body `"No se sabe qué
  proceso es esta ventana. Ciérrala desde la propia aplicación."`, one button `"Descartar"`. Icon
  `hourglass` (STYLE-ICONS-7), warning tint; danger tint for the failure state.
- Shell copy only in `celestina/src/copy.rs`; repository text English; shell dark only.
- `unsafe` forbidden in the shell outside `egl.rs` and `pam.rs`: signals go through `rustix`.
- Tests never signal a process they did not start; never run `celestina` against the live session;
  never `niri msg` against the live socket; never touch `/etc`.
- Melibea: worktree `../NIRI-MELIBEA.worktrees/U11`, branch `U11` from `main` (`913b9222`),
  `CARGO_TARGET_DIR=~/.cache/melibea-u11-tgt` (never `/tmp`); `docs/plans/` stays untracked; never
  `pkill -f niri`; `scripts/install.sh`, merge and push only on the author's word.
- Celestina: session worktree `scripts/worktree.sh open celestina CEL-I-045`; ledger and VAL rows in the last commit;
  commit on the unit branch with `celestina-maintenance:` (the landing applies `--kind milestone`);
  land with `land-unit.py` only on the author's word; never two landings or smokes at once
  (`pgrep -af 'land-unit.py unit'`).

## Review Focus

1. **One client, many windows:** Firefox with three windows hangs → one notice, not three; forcing
   it ends all three. Test: CEL-I-045 Task 2 (`windows_of_one_pid_share_one_notice`).
2. **A pid that is not the app:** X11 windows all come from `xwayland-satellite`, a Flatpak's pid is
   its sandbox, a wrapper may hold the connection. A pid shared by windows of different `app_id`s
   is not usable; a pid that dies while the window stays ends as `"No se pudo cerrar {name}"`.
   Tests: Task 2 (`pid_shared_by_two_apps_is_not_usable`, `window_left_after_exit_fails`).
3. **Pid reuse between check and signal:** the process exits and its pid is reused while the shell
   checks it. The signal goes through a pidfd opened before the checks, and a pidfd that is already
   readable aborts. Test: Task 3 (`exited_process_is_not_signalled`).
4. **Launcher-started apps are session leaders:** `launcher/spawn.rs` starts programs with
   `setsid -f`, so a literal "not a session leader" guard would refuse every app the launcher
   started. Test: Task 2 (`session_leader_of_another_session_is_allowed`,
   `own_session_leader_is_refused`).
5. **A pong during the force, or a ping after "Esperar":** a window that answers while being forced
   still finishes the sequence; a waited window is not announced again until it answers and hangs
   again. Tests: Task 2 (`forcing_survives_a_pong`, `waited_window_is_announced_after_a_new_hang`);
   U11 Task 2 (`late_pong_clears_the_flag`).

## Decisions taken while planning (the author should read these)

- **D1 · grouping:** the shell keys a notice by the window's pid when it has a usable one, else by
  window id (`HungKey`). Melibea's state is per client, so the windows of one client flip together.
- **D2 · name in the notice:** the desktop entry's localized `Name` for the window's `app_id`
  (filled by the stream worker beside the icon, so the loop never reads files), else the `app_id`,
  else the title (bounded to 40 characters), else the copy `"Una ventana"` (new copy, not in the
  preview: author to confirm).
- **D3 · session leader:** "not a session leader" is read as "not the leader of the shell's own
  session" (`getsid(pid) == pid && pid == getsid(None)`), because every app the launcher starts is
  the leader of its own `setsid` session.
- **D4 · compositor pid:** taken from `SO_PEERCRED` of a fresh connection to `$NIRI_SOCKET`; unknown
  → refused.
- **D5 · after the kill:** the worker reports 3 s after the process ended; if the window is still in
  the model then, the notice turns into `"No se pudo cerrar {name}"`. No loop timer is needed.
- **D6 · minimized windows:** Melibea reports the flag on `MinimizedWindow` too, but the shell's
  niri provider does not read minimized windows today (`MinimizedWindowsChanged` is skipped), so
  CEL-I-045 announces only windows in the layout. A hung minimized window is announced once it is
  restored and focused.
- **D7 · force once started:** a `pong` during the force does not cancel it. While forcing, the
  notice is CEL-I-042's busy notice: the spinner before `"Cerrando {name}…"` and no buttons (the
  preview showed a disabled `"Esperar"` and a spinner button `"Cerrando…"`; CEL-I-042 chose
  "a spinner replaces the buttons" for every shell notice, and this unit follows it).

## Questions only the author can answer

- **Q1 · icon tint:** the preview tints the `hourglass` warning (danger for the failure). CEL-I-042
  draws shell notice icons untinted. Either CEL-I-045 adds an icon role to `Incoming` (a small
  change to CEL-I-042's domain, about 20 lines) or the icon stays untinted. This plan assumes the
  role is added in Task 4 unless the author says no.
- **Q2 · fallback name:** `"Una ventana"` (D2) is new copy.

## Units, sizes, order and models

Estimate by heuristic, not measurement.

| Unit | Size | Tier at landing | Review rounds |
|---|---|---|---|
| U11 (Melibea) | small (two chunks, one new file plus wiring) | none (fork; `scripts/install.sh` on the author's word) | 2 |
| CEL-I-045 (Celestina) | ordinary, not light (milestone, >150 lines) | large (`milestone`, new zone `src/unresponsive`, ≥3 zones; full smoke because `app.rs` is shared) | 3 (signals a process: security path) |

| Chunk | Model | Reasoning | Why |
|---|---|---|---|
| U11.1 · ping state and IPC flag | Sonnet | medium | small pure state and a serde field; plan is precise |
| U11.2 · timer, pong, close paths, fixture tests | Opus | high | compositor event loop, smithay user data, focus semantics |
| U11.R · review | Fable | high | differs from both implementers; `/code-review` |
| CEL-I-045.1 · provider keeps pid, name and flag | Sonnet | medium | parsing with recorded lines; clear interfaces |
| CEL-I-045.2 · pure notice state and pid judge | Opus | high | security rules, grouping, races |
| CEL-I-045.3 · force-close worker | Opus | high | signals, pidfd, worker shutdown |
| CEL-I-045.4 · loop glue and copy | Sonnet | medium | wiring to CEL-I-042's notices |
| CEL-I-045.R · review | Fable | high | differs from Opus and Sonnet; `/code-review`, up to three rounds |

Order: U11 (merge and install wait for the author) → CEL-I-045 (needs CEL-I-042 landed; can be built
before U11 is installed, its tests use recorded lines). Before each review: `/simplify` on the code
in the session, `stop-slop` on docs and evidence.

---

## U11 · Melibea: ping and the unresponsive flag

> The execution session copies this section, from this heading to "VAL-U11", unchanged to
> `NIRI-MELIBEA/docs/plans/U11-unresponsive-ping.md` (untracked, as U07), with the line
> `# U11 · unresponsive ping (copy of the approved plan section, 2026-12-04)` and the spec path on
> top, and later appends a "State" section as U07 did.

Checks (from the worktree): `cargo +nightly fmt --all --check`,
`cargo clippy --all-targets -- -D warnings`, `cargo test`. Record any baseline failure of `main`
before the first change.

### Task 1 (U11.1): per-client ping state and the IPC field

**Files:**
- Create: `src/window/ping.rs` (starts with `//! Pings to xdg_wm_base clients and the unresponsive
  flag they produce.`; register `pub mod ping;` in `src/window/mod.rs`)
- Modify: `niri-ipc/src/lib.rs` (`Window` after `is_suspended` at `:1741`, `MinimizedWindow` after
  `:1774`: `#[serde(default)] pub is_unresponsive: bool` with a doc line "Whether the window's
  client has not answered a ping for 5 s. Absent from a niri without the flag, which reads as
  `false`."), `niri-ipc/src/state.rs:462` (test literal)
- Modify: `src/ipc/server.rs` `make_ipc_window` (`:861`) and `make_ipc_minimized_window` (`:881`):
  `is_unresponsive: mapped.is_unresponsive()`; `ipc_refresh_windows` change test (`:1083`): add
  `|| ipc_win.is_unresponsive != mapped.is_unresponsive()`
- Modify: `src/window/mapped.rs` (beside `is_suspended` at `:633`): `pub fn is_unresponsive(&self)
  -> bool { ping::is_unresponsive(self.toplevel()) }`

**Interfaces:**
- Produces (in `src/window/ping.rs`):
  - `pub const PING_INTERVAL: Duration = 2 s`, `pub const PING_TIMEOUT: Duration = 5 s`
  - `#[derive(Debug, Default)] pub struct PingState { pending_since: Option<Duration>, last_sent:
    Option<Duration>, unresponsive: bool }` with
    `pub fn due(&self, now: Duration) -> bool` (no pending ping and `last_sent` is `None` or
    `now - last_sent >= PING_INTERVAL`), `pub fn sent(&mut self, now: Duration)`,
    `pub fn pong(&mut self) -> bool` (clears pending and the flag; returns whether the flag
    changed), `pub fn check(&mut self, now: Duration) -> bool` (sets the flag when
    `now - pending_since >= PING_TIMEOUT`; returns whether it changed),
    `pub fn is_unresponsive(&self) -> bool`
  - `fn with_state<T>(client: &ShellClient, f: impl FnOnce(&mut PingState) -> T) -> Option<T>`
    (smithay `ShellClient::with_data`, `insert_if_missing(|| RefCell::new(PingState::default()))`;
    `None` for a dead client)
  - `pub fn ping(client: &ShellClient, now: Duration)` (sends with `SERIAL_COUNTER.next_serial()`;
    `PingError::PingAlreadyPending` keeps the older `pending_since`; `DeadSurface` is ignored)
  - `pub fn pong(client: &ShellClient) -> bool`, `pub fn check(client: &ShellClient, now: Duration)
    -> bool`, `pub fn is_unresponsive(toplevel: &ToplevelSurface) -> bool`
  - `pub fn request_close(toplevel: &ToplevelSurface, now: Duration)` (`send_close()` then
    `ping(&toplevel.client(), now)`, ignoring `due`)

- [ ] **Step 1: Write the failing tests** (in-module `#[cfg(test)] mod tests`, pure `PingState`):
  `first_ping_is_due_at_once`, `next_ping_is_due_after_2s` (sent at 0 → `due(1999 ms)` false after a
  pong, `due(2000 ms)` true), `no_ping_while_one_is_pending`, `unanswered_for_5s_is_unresponsive`
  (`check(4999 ms)` false, `check(5000 ms)` true and returns `true` once, then `false`),
  `pong_clears_the_flag` (returns `true`), `pong_without_flag_reports_no_change`. In
  `niri-ipc/src/lib.rs` tests: `a_window_from_an_older_niri_is_responsive` (the existing
  `WINDOW_JSON_WITHOUT_IS_SUSPENDED` → `!is_unresponsive`) and
  `minimized_window_without_the_flag_is_responsive`.
- [ ] **Step 2:** `cargo test ping:: && cargo test -p niri-ipc responsive` → FAIL (missing items).
- [ ] **Step 3:** implement the items above; `ipc_refresh_minimized_windows` needs no change (it
  compares whole records).
- [ ] **Step 4:** same commands → PASS.
- [ ] **Step 5:** commit `Track xdg_wm_base pings per client and report unresponsive windows`.

### Task 2 (U11.2): ping the focused client, pong, close requests

**Files:**
- Modify: `src/handlers/xdg_shell.rs` (`impl XdgShellHandler for State` at `:51`): add
  `fn client_pong(&mut self, client: ShellClient) { ping::pong(&client); }` (the IPC refresh after
  the dispatch reports the change)
- Modify: `src/niri.rs` beside the 1 s timer at `:3005`: a second `Timer::from_duration(1 s)`
  whose callback runs `state.ping_tick(get_monotonic_time())` and returns
  `TimeoutAction::ToDuration(1 s)`
- Modify: `src/window/ping.rs`: `impl State { pub fn ping_tick(&mut self, now: Duration) }`: ping
  the client of `self.niri.layout.focus()` when `due(now)`; then `check(now)` the client of every
  window in `self.niri.layout.windows()` and `minimized_windows()`
- Modify: close paths, `send_close()` → `ping::request_close(toplevel, get_monotonic_time())`:
  `src/input/mod.rs:1431`, `:1443`, `:1448`, `:3099`; `src/handlers/mod.rs:550`. Layer-surface
  closes stay as they are.
- Modify: `src/tests/client.rs`: `State` gains `pub hold_pings: bool`, `pub held_pings: Vec<u32>`,
  `pub pings_seen: usize`; the `XdgWmBase` dispatch (`:872-886`) counts each ping and holds its
  serial when `hold_pings`, else pongs; `Client::release_pings(&mut self)` pongs every held serial.
- Create: `src/tests/unresponsive.rs` (register in `src/tests/mod.rs`; reuse `map_window` and the
  `ipc_window` / `ipc_minimized_window` helpers of `src/tests/suspend.rs`, moving them to a shared
  place only if both files need them)

**Interfaces:**
- Consumes: Task 1's `ping::*`.
- Produces: `State::ping_tick(&mut self, now: Duration)` (tests call it with explicit times);
  IPC records with `is_unresponsive`, which CEL-I-045 reads from `WindowOpenedOrChanged`
  (`{"WindowOpenedOrChanged":{"window":{…,"is_unresponsive":true,…}}}`) and `WindowsChanged`.

- [ ] **Step 1: Write the failing tests** in `src/tests/unresponsive.rs` (time `t0 =
  get_monotonic_time()`, ticks at explicit offsets, `f.double_roundtrip(id)` after each tick,
  `f.niri_state().ipc_refresh_layout()` before reading records):
  - `focused_client_that_answers_stays_responsive` (ticks 0..10 s every 1 s → never flagged)
  - `focused_client_is_pinged_every_2s` (ticks at 0, 1, 2, 3, 4 s → `pings_seen == 3`)
  - `silent_focused_client_turns_unresponsive_after_5s` (`hold_pings`; tick 0 → flag false at
    4.9 s, true at 5 s; `ipc_window(id).is_unresponsive` true)
  - `late_pong_clears_the_flag` (then `release_pings()`, roundtrip, refresh → false)
  - `unfocused_client_is_not_pinged` (two clients, the second focused; the first's `pings_seen`
    stays 0 over 10 s)
  - `close_request_pings_an_unfocused_client` (`run_ipc_action(Action::CloseWindow { id:
    Some(first) })` → `pings_seen == 1`; held; tick at +5 s → flagged)
  - `minimized_window_reports_the_flag` (flag, then `Action::MinimizeWindow`, →
    `ipc_minimized_window(id).is_unresponsive`)
  - `every_window_of_a_client_shares_the_flag` (one client, two windows)
- [ ] **Step 2:** `cargo test unresponsive` → FAIL.
- [ ] **Step 3:** implement.
- [ ] **Step 4:** `cargo test` (whole suite) → PASS; `cargo +nightly fmt --all --check`, `cargo
  clippy --all-targets -- -D warnings` → 0 (or the recorded baseline).
- [ ] **Step 5:** add a paragraph to `MELIBEA-NATIVE-MINIMIZATION.md` after the suspended-window
  section (`:94-105`): the ping, its 2 s and 5 s, the flag, and that Melibea never kills. Commit
  `Ping the focused client and flag a window whose client stops answering`.

### Exit

- Nest: none by default; the fixture tests prove the logic. Run one only if a reviewer finds a path
  the fixture cannot reach (nested niri, `niri msg -s <nest socket> -j windows`, never the live
  socket).
- `/simplify`, then review rounds (Fable, high, `/code-review`; at most 2). Then ask the author to
  merge into `main`, run `scripts/install.sh` and log in again.

### VAL-U11 (author, after install and a new login)

- Open a `kitty`, run `kill -STOP <its pid>` from another terminal, focus the stopped window: about
  5 to 8 s later `niri msg -j windows` shows `"is_unresponsive": true` for it. `kill -CONT` →
  `false` within 2 s. Nothing is killed.

---

## CEL-I-045 · Celestina: the unresponsive notice (variant A)

### What CEL-I-042 gives this unit

Names from `docs/superpowers/plans/2026-12-04-celestina-notices-updates-plan.md` (Tasks 042.1 to
042.3). If CEL-I-042 landed with other names, use the landed ones and note the mapping in the
evidence; behaviour does not change.

- `celestina_shell::notifications::NoticeSource` (this unit adds the variant `Unresponsive`),
  `ShellOrigin { source, slot: u64 }`, `Origin::Shell(ShellOrigin)`; `Incoming` gains `origin`,
  `danger: Option<String>` (the action key drawn red) and `busy: bool` (a `loader-circle` spinner
  before the body replaces every button).
- A post with a live `ShellOrigin` updates it in place; `expire_timeout: 0` never expires.
- `App::raise_notice(&mut self, incoming: Incoming) -> bool` posts; `NotificationsCommand::CloseOwn
  (ShellOrigin)` withdraws.
- Events arrive in `Message::Notifications(NotificationsEvent::Shell(ShellNoticeEvent))` and are
  routed to `App::shell_notice(&mut self, event, ctl)`, dispatched by `source`:
  `ShellNoticeEvent::Invoked { origin, key }` and `ShellNoticeEvent::Closed { origin, reason }`.
  A `Closed` whose reason is the producer's own `CloseOwn` (`CloseReason::Requested`) is ignored;
  a dismissal by the person counts as `"Esperar"`.
- Not in CEL-I-042: a tinted notice icon. See question Q1.

### Task 1 (CEL-I-045.1): the provider keeps pid, name and flag

**Files:**
- Create: `celestina/src/providers/niri_unresponsive.rs` (head comment as `niri_mode.rs`; register
  in `src/providers/mod.rs`)
- Modify: `celestina/src/providers/niri.rs`: `Window` (`:113`) gains `pub pid: Option<i32>`,
  `pub app_name: Option<String>`, `pub is_unresponsive: bool`; `reduce` (`:497-560`) sets `pid:
  window.pid.filter(|pid| *pid > 1)`; `AppIcons` (`:171`) caches `(icon, name)` per `app_id` and
  `fill` sets both (`new()` reads `Locale::from_env()`; `with_dirs` keeps its signature and no
  locale); `session` (`:928`) keeps `unresponsive: HashSet<u64>`, applies the flags of each
  `WindowsChanged` / `WindowOpenedOrChanged` line, retains only ids still in
  `state.windows.windows`, and marks the model after `reduce` with `mark_unresponsive`
- Modify: the head comment of `niri.rs` (one sentence: the flag is read from the raw line, as the
  fork's other fields)
- Modify: the four `Window { … }` literals in tests (`src/shelf/state.rs:1322`,
  `src/shelf/pictures.rs:756`, `src/shelf/paint.rs:562`, `:568`) with `..Window::default()` if not
  already

**Interfaces:**
- Produces:
  - `pub enum FlagUpdate { All(Vec<u64>), One { id: u64, unresponsive: bool } }` (`All` lists the
    flagged ids of a `WindowsChanged`, at most `MAX_WINDOWS`)
  - `pub fn parse_unresponsive(line: &str) -> Option<FlagUpdate>` (only those two variants; minimal
    serde structs; a missing field reads `false`)
  - `pub fn mark_unresponsive(model: &mut NiriModel, ids: &HashSet<u64>)`
  - `Window::pid`, `Window::app_name`, `Window::is_unresponsive` (what Task 4 reads)

- [ ] **Step 1: Write the failing tests:** in `niri_unresponsive.rs`:
  `flagged_window_opened_or_changed_reads_true`, `stock_niri_line_reads_false` (a recorded
  26.4.0 line without the field → `One { unresponsive: false }`),
  `windows_changed_lists_flagged_ids`, `other_variants_are_none`, `malformed_line_is_none`; in
  `niri.rs` tests: `reduce_keeps_the_pid` (pid 4242 kept; pid 1 and 0 → `None`),
  `session_publishes_a_flag_change_alone` (a fake socket stream as the existing session tests at
  `:1950`: the same window line twice, the second with `"is_unresponsive":true` → a second model
  with the flag), `closed_window_drops_its_flag`, `app_icons_fill_the_localized_name` (a temp
  `.desktop` with `Name=Firefox` and `Name[es]=Firefox ES`, locale `es_ES.UTF-8`).
- [ ] **Step 2:** from `celestina/`: `cargo test -p celestina niri_unresponsive && cargo test -p
  celestina providers::niri` → FAIL.
- [ ] **Step 3:** implement.
- [ ] **Step 4:** same commands → PASS.
- [ ] **Step 5:** commit `celestina-maintenance: Keep the window pid, name and unresponsive flag`.

### Task 2 (CEL-I-045.2): the notice state and the pid judge (pure)

**Files:**
- Create: `celestina-rs/crates/celestina-shell/src/unresponsive.rs` (register in `lib.rs`)
- Test: in-module tests

**Interfaces:**
- Produces:
  - `pub struct WindowFacts { pub id: u64, pub pid: Option<i32>, pub app_id: Option<String>,
    pub name: String, pub unresponsive: bool }` (every window of the model; the product fills
    `name` by D2)
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)] pub enum HungKey {
    Pid(i32), Window(u64) }` (by D1; a pid shared by windows of two `app_id`s is not usable, so
    those windows key by `Window`) with `pub fn slot(self) -> u64` (`Window(id)` → `id`,
    `Pid(p)` → `1 << 63 | p as u64`) and `pub fn from_slot(slot: u64) -> Option<HungKey>`, the
    `ShellOrigin::slot` of the notice
  - `pub enum NoticeView { Hung { name: String }, Forcing { name: String }, CouldNotClose { name:
    String } }`
  - `pub enum Effect { Show { key: HungKey, view: NoticeView }, Withdraw { key: HungKey }, Force {
    key: HungKey, pid: i32 } }`
  - `pub enum ForceOutcome { Ended, Refused(Refusal), Failed }`
  - `pub struct Unresponsive` (`Default`) with `pub fn sync(&mut self, windows: &[WindowFacts]) ->
    Vec<Effect>`, `pub fn wait(&mut self, key: HungKey) -> Vec<Effect>` (`"Esperar"`, the dismiss
    button and `"Descartar"`), `pub fn force(&mut self, key: HungKey) -> Vec<Effect>`,
    `pub fn force_finished(&mut self, key: HungKey, outcome: ForceOutcome) -> Vec<Effect>`
  - Phases per key: `Announced`, `Waited`, `Forcing`, `Failed`. Rules: an unresponsive key not
    tracked → `Announced` + `Show Hung`; `Announced`/`Failed` with no unresponsive window left →
    `Withdraw` and forget (a `Failed` key whose windows are all gone too); `Waited` forgets once no
    window of the key is unresponsive, silently; `Forcing` ignores the flag and ends only when its
    windows are gone (`Withdraw`) or on `force_finished`; `force` on `Announced` with a `Pid` key
    → `Forcing` + `Show Forcing` + `Force`, with a `Window` key → `Failed` + `Show
    CouldNotClose`; `force_finished(Ended)` with windows of the key still present → `Failed` +
    `Show CouldNotClose` (D5), `Refused`/`Failed` → the same.
  - The judge: `pub struct SelfFacts { pub uid: u32, pub shell: i32, pub parent: Option<i32>,
    pub compositor: Option<i32>, pub own_session: i32 }`, `pub struct ProcFacts { pub uids: [u32;
    4], pub sid: i32 }`, `pub enum Refusal { NotAProcess, Init, Shell, ShellParent, Compositor,
    CompositorUnknown, OtherUser, OwnSessionLeader }`, `pub fn judge(pid: i32, proc: &ProcFacts,
    me: &SelfFacts) -> Result<(), Refusal>` (order as listed; `OtherUser` unless all four uids equal
    `me.uid`; `OwnSessionLeader` when `proc.sid == pid && pid == me.own_session`), `pub fn
    status_uids(status: &str) -> Option<[u32; 4]>` (the `Uid:` line of `/proc/<pid>/status`)

- [ ] **Step 1: Write the failing tests:** `slot_round_trips` (both kinds; a pid slot never equals
  a window slot below `1 << 63`), `hung_window_is_announced_once`,
  `answer_withdraws_the_notice`, `closed_window_withdraws_the_notice`,
  `waited_window_is_not_announced_again_while_hung`,
  `waited_window_is_announced_after_a_new_hang` (answer, then hang → `Show Hung`),
  `windows_of_one_pid_share_one_notice`, `pid_shared_by_two_apps_is_not_usable` (keys by window;
  `force` → `CouldNotClose`), `force_without_pid_could_not_close`,
  `force_with_pid_shows_forcing_and_asks_once` (a second `force` emits nothing),
  `forcing_survives_a_pong`, `window_left_after_exit_fails` (`force_finished(Ended)` with the
  window present → `CouldNotClose`), `window_gone_after_exit_withdraws`; judge:
  `refuses_init_shell_parent_and_compositor`, `unknown_compositor_is_refused`,
  `other_user_is_refused` (any of the four uids differs), `own_session_leader_is_refused`,
  `session_leader_of_another_session_is_allowed`, `ordinary_process_is_allowed`,
  `status_uids_reads_the_uid_line` (a recorded `/proc/self/status` excerpt; a missing or short line
  → `None`).
- [ ] **Step 2:** `cd celestina-rs && cargo test -p celestina-shell unresponsive` → FAIL.
- [ ] **Step 3:** implement (a `BTreeMap<HungKey, Entry>`; bounded by the model's `MAX_WINDOWS`).
- [ ] **Step 4:** same → PASS; `cargo clippy -p celestina-shell --all-targets -- -D warnings` → 0.
- [ ] **Step 5:** commit `celestina-maintenance: Add the unresponsive-window notice state and pid judge`.

### Task 3 (CEL-I-045.3): the force-close worker

**Files:**
- Create: `celestina/src/unresponsive/mod.rs` (the module's head comment: what it does, the guards,
  why a pidfd), `celestina/src/unresponsive/kill.rs`
- Modify: `celestina/src/lib.rs` (`pub mod unresponsive;`), `celestina/src/message.rs`
  (`Message::ForceClosed { key: HungKey, outcome: ForceOutcome }`)

**Interfaces:**
- Consumes: Task 2's `judge`, `status_uids`, `SelfFacts`, `ProcFacts`, `ForceOutcome`, `HungKey`.
- Produces:
  - `pub const GRACE: Duration = 3 s` (TERM → KILL), `pub const SETTLE: Duration = 3 s` (D5),
    `pub const KILL_WAIT: Duration = 1 s`, `pub const FORCE_QUEUE: usize = 4`
  - `pub fn self_facts(niri_socket: Option<&Path>) -> SelfFacts` (`getuid`, `getpid`, `getppid`,
    `getsid(None)`; compositor from `rustix::net::sockopt::socket_peercred` of a fresh
    `UnixStream::connect`, `None` on any error)
  - `pub fn force(pid: i32, me: &SelfFacts, shutdown: &AtomicBool) -> ForceOutcome`: `Pid::from_raw`
    → `pidfd_open(pid, PidfdFlags::empty())`; read `/proc/<pid>/status` (at most 4 KiB) and
    `getsid(Some(pid))`; `judge`; `poll` the pidfd with zero timeout: readable (already exited) →
    `Failed` without a signal; `pidfd_send_signal(SIGTERM)`; poll up to `GRACE` in 250 ms slices
    (shutdown aborts with `Failed`); still alive → `pidfd_send_signal(SIGKILL)`, poll up to
    `KILL_WAIT`; exited → sleep `SETTLE` (sliced) → `Ended`; otherwise `Failed`.
  - `pub struct ForceCloser` with `pub fn spawn(shutdown: &Arc<AtomicBool>, sender:
    Sender<Message>) -> io::Result<(ForceCloser, Worker)>` and `pub fn request(&self, key:
    HungKey, pid: i32) -> bool` (`false` when the queue of `FORCE_QUEUE` is full; the loop then
    answers `force_finished(key, Failed)`). One worker, sequential; `self_facts` read per request.

- [ ] **Step 1: Write the failing tests** (in `kill.rs`; each test starts its own child with
  `std::process::Command::new("sleep").arg("30")`, a stub that ignores `TERM` with `sh -c 'trap ""
  TERM; exec sleep 30'`, and reaps it; `SelfFacts` is built by hand with `compositor: Some(i32::MAX)`, since a test has no niri socket):
  `term_ends_a_process_that_obeys` (outcome `Ended`, the child exited by `SIGTERM`; `SETTLE`
  overridden by a test-only parameter so the test takes < 1 s: give `force` an internal
  `force_with(pid, me, timings, shutdown)` with `Timings { grace, settle, kill_wait }`),
  `kill_follows_when_term_is_ignored` (exit by `SIGKILL` after `grace`),
  `exited_process_is_not_signalled` (child already reaped → `Failed`, no signal sent),
  `judge_refusal_sends_nothing` (`me.compositor = Some(child pid)` → `Refused(Compositor)`, child
  still alive), `shutdown_aborts_the_wait`, `self_facts_without_socket_has_no_compositor`.
- [ ] **Step 2:** `cd celestina && cargo test -p celestina unresponsive::kill` → FAIL.
- [ ] **Step 3:** implement; no `unsafe`, no `unwrap` in production paths.
- [ ] **Step 4:** same → PASS.
- [ ] **Step 5:** commit `celestina-maintenance: Add the force-close worker for an unresponsive window`.

### Task 4 (CEL-I-045.4): the loop, the notices and the copy

**Files:**
- Modify: `celestina/src/copy.rs` (beside the polkit notice copy, `:316-325`):
  `pub fn unresponsive_summary(name: &str) -> String` (`"{name} no responde"`),
  `pub const UNRESPONSIVE_BODY`, `pub fn unresponsive_closing(name: &str) -> String`
  (`"Cerrando {name}…"`), `pub const UNRESPONSIVE_WAIT` (`"Esperar"`), `pub const
  UNRESPONSIVE_FORCE` (`"Forzar cierre"`), `pub fn unresponsive_failed(name: &str) -> String`
  (`"No se pudo cerrar {name}"`), `pub const UNRESPONSIVE_FAILED_BODY`, `pub const
  UNRESPONSIVE_DISMISS` (`"Descartar"`, or CEL-I-042's own if it has one), `pub const
  UNRESPONSIVE_UNNAMED` (`"Una ventana"`, D2, Q2); exact texts from "Global Constraints"
- Modify: `celestina-rs/crates/celestina-shell/src/notifications.rs`: `NoticeSource::Unresponsive`;
  and, unless the author answers no to Q1, `Incoming::icon_role: Option<IconRole>` with `pub enum
  IconRole { Warning, Danger }` (honoured only for a `Shell` origin, as `danger` and `busy`), drawn
  by the banner and Island notice view with `Role::Warning` / `Role::Danger` (test
  `a_shell_notice_icon_takes_its_role`, `a_bus_notice_icon_has_no_role`)
- Modify: `celestina/src/unresponsive/mod.rs`: `pub struct UnresponsiveNotices { state:
  Unresponsive, closer: Option<ForceCloser> }` with
  `pub fn follow(&mut self, model: &NiriModel) -> Vec<Outgoing>`,
  `pub fn chosen(&mut self, event: &ShellNoticeEvent) -> Vec<Outgoing>` (origin slot →
  `HungKey::from_slot`; keys `"wait"`, `"force"`, `"dismiss"`; `Closed` with reason
  `Requested` ignored, any other `Closed` → `wait`),
  `pub fn finished(&mut self, key: HungKey, outcome: ForceOutcome) -> Vec<Outgoing>`;
  `pub enum Outgoing { Raise(Incoming), Close(ShellOrigin) }`;
  `fn incoming(key: HungKey, view: &NoticeView) -> Incoming` (app name `copy::POLKIT_NOTICE_APP`,
  icon `hourglass`, `expire_timeout: 0`, origin `Origin::Shell(ShellOrigin { source:
  NoticeSource::Unresponsive, slot: key.slot() })`; `Hung`: actions `wait`/`force`, `danger:
  Some("force")`, icon role warning; `Forcing`: `busy: true`, body `unresponsive_closing`;
  `CouldNotClose`: action `dismiss`, icon role danger);
  `fn facts(model: &NiriModel) -> Vec<WindowFacts>` (name by D2). A `Force` effect calls
  `closer.request(key, pid)`; a refused request answers `finished(key, Failed)` at once.
- Modify: `celestina/src/app.rs`: field `unresponsive: UnresponsiveNotices` (the worker spawned with
  the other providers, joined on exit); in `Message::Niri` (`:4939`), after `self.model =
  Some(model)`, one call that applies `follow`; in `App::shell_notice`, the arm for
  `NoticeSource::Unresponsive` applies `chosen`; `Message::ForceClosed` applies `finished`. One
  helper `fn apply_unresponsive(&mut self, out: Vec<Outgoing>)` sends `Raise` through
  `raise_notice` (a `false` is logged once) and `Close` as `NotificationsCommand::CloseOwn`. Keep
  the additions to `app.rs` to these few lines.
- Modify: `celestina/README.md` (one line under the notices: the unresponsive notice and its
  guards), `celestina/STATUS.md` if it lists recent units

**Interfaces:**
- Consumes: Task 1's `Window` fields; Task 2's `Unresponsive`, `HungKey`; Task 3's `ForceCloser`;
  CEL-I-042's names ("What CEL-I-042 gives this unit").

- [ ] **Step 1: Write the failing tests** (in `unresponsive/mod.rs`, with a fake model and no
  worker: `closer: None` makes `force` answer `Failed` at once):
  `flag_posts_the_hung_notice` (summary `copy::unresponsive_summary("Firefox")`, body
  `copy::UNRESPONSIVE_BODY`, actions `wait` and `force`, `force` is the danger action, persistent),
  `answer_withdraws`, `wait_dismisses_without_reposting`,
  `own_close_is_not_taken_for_a_wait` (`Closed { reason: Requested }` → nothing),
  `force_shows_the_spinner_then_ends`
  (with a `ForceCloser` test double that records the request), `no_pid_offers_only_dismiss`,
  `name_falls_back_to_app_id_then_title_then_unnamed`, `stock_niri_model_posts_nothing` (every
  `is_unresponsive` false → no command).
- [ ] **Step 2:** `cargo test -p celestina unresponsive::tests` → FAIL. **Step 3:** implement.
  **Step 4:** PASS.
- [ ] **Step 5:** `python3 scripts/session-checks.py celestina` (from the session worktree's root)
  → 0; `bash scripts/check-architecture-contract.sh` → 0; `cd celestina-rs && cargo test -p
  celestina-shell && cargo clippy -p celestina-shell --all-targets -- -D warnings` → 0; the
  language guard on `copy.rs` passes inside the architecture contract.
- [ ] **Step 6:** commit `celestina-maintenance: Announce an unresponsive window and offer to force it closed`.

### Ledger, evidence, VAL and landing

- **Ledger row:** the unit writes its row in
  `celestina/docs/plans/active/2026-11-25-cel-tracks.md` (after the last `CEL-I-04x` row, same
  columns as CEL-D-040's, base prefix `celestina:`, VAL `VAL-CEL-I-045`), its inventory
  `celestina/docs/inventories/2026-11-25-cel-tracks/CEL-I-045.numstat.tsv`, its evidence and its
  VAL row in its last commit, as CEL-I-041 and CEL-D-040 did; a landing before it on `main` means
  the rows are rebuilt from `main`. Intended change: "Add the unresponsive-window notice: the niri
  provider keeps each window's pid and Melibea's `is_unresponsive` flag; a window whose client
  stops answering gets a persistent notice with wait and force close (danger); force close checks
  that the pid belongs to the session's user and is not the shell, its parent, the compositor,
  PID 1 or the session's leader, then sends `SIGTERM`, waits 3 s and sends `SIGKILL` through a
  pidfd; a stock niri shows nothing (the author's request of 2026-12-04; third-wave preview,
  variant A, approved 2026-12-04; design
  `docs/superpowers/specs/2026-12-04-celestina-third-wave-design.md`; plan
  `docs/superpowers/plans/2026-12-04-celestina-unresponsive-windows-plan.md`)".
- **Evidence:** `celestina/docs/evidence/2026-12-0X-cel-i-045-unresponsive-notice.md` (form of
  CEL-I-041's): scope (ordinary unit, files), commands and exits, the CEL-I-042 name mapping (if any), review
  line (rounds, fixed, deferred), limits (below). Link the preview and its approval date.
- **VAL row** in `celestina/VALIDATION.md` after the last row:
  `## VAL-CEL-I-045 — An unresponsive window is announced and can be forced closed`; status
  pending; related implementation CEL-I-045; requires Melibea U11 installed (the author's word; from
  the next login) and the deployed shell after the landing; procedure: (1) open a `kitty`, from
  another terminal `kill -STOP <its pid>`, focus it and wait about 8 s; (2) press `"Esperar"`, then
  `kill -CONT` and `kill -STOP` again; (3) press `"Forzar cierre"`; (4) repeat with a window whose
  process answers again (`kill -CONT` while the notice is up); pass: (1) the notice appears with the
  look of the approved preview (hourglass, red force button); (2) it goes, and comes back only after
  the second stop; (3) the spinner shows and the window closes within about 4 s (a stopped process
  ignores `SIGTERM` until `SIGKILL`); (4) the notice goes away by itself; result not run.
- **Verification (light path):** no nest, no smoke in the session; the landing's full smoke is the
  one smoke. The author tries it live (VAL).
- **Exit:** `/simplify`, `stop-slop` on evidence and README; review rounds (Fable, high,
  `/code-review`, at most three: the force path signals processes); land on the author's word with
  `python3 scripts/land-unit.py <branch> --kind milestone` from the canonical checkout.

### Left unseen

- A real hung client in Melibea (only the fixture's held pings) until VAL-U11; the notice's look
  (danger button, spinner, tinted icon) until VAL-CEL-I-045; minimized hung windows (D6);
  `xwayland-satellite` and Flatpak pids (handled by the shared-pid rule and D5, not tried).
