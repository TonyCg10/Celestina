# Session transitions and synchronized wake — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development. Steps use
> `- [ ]`. Read both repositories' `AGENTS.md`, `celestina/AGENTS.md`,
> `docs/standards/verification.md` and the spec first. Large program, five units in two
> repositories; no per-task reviewer (the session reads each diff); each unit ends with its own
> review rounds (critical layer: up to three, another model).

**Goal:** every change of session state goes through black or a blur instead of a cut, and after a
suspend, an idle power-off, a login or a logout every output stays black until the last one is
ready, then all fade in together.

**Architecture:** Melibea owns a session-wide black veil drawn above everything (the session lock
included) with a synchronized fade-in, plus the crossfade at lock and unlock. Celestina asks for the
veil over the fork's IPC before sleep, power off, reboot and log out, says when its bar is up, and
animates only its own content (the lock's prompt). The greeter, under stock niri, synchronizes and
fades itself.

**Tech stack:** Melibea: Rust, smithay `ff5fa7d`, knuffel, `niri-ipc` (fork), zbus (login1), GLES.
Celestina: Rust, `celestina-ui`/`celestina-paint`, the pure lock policy in
`celestina-rs/crates/celestina-shell/src/lock.rs`, the greeter's own app loop.

**Spec:** `docs/superpowers/specs/2026-12-03-celestina-session-transitions-design.md` (approved by
the author on 2026-12-03). Preview: `/home/toni/CODIGO/previews/2026-12-03-transiciones-sesion/index.html` (launch config
`transiciones-sesion-preview` in `/home/toni/CODIGO/.claude/launch.json`). Research:
`/home/toni/.config/Claude/side-session-notes/local_306a3d35-bdfe-402d-9860-465ab8c52ddd/session-motion-monitor-sync-findings.md`.

## Global Constraints

- Durations: leaving 350 ms (`motion.slow`), arriving 500 ms (`motion.ceiling`), curve
  `curveStandard` `[0.22, 0.25, 0.0, 1.0]`; no transition exceeds 500 ms.
- Wake: ready = first completed page flip per output after entering `Waiting`; margin 300 ms;
  `Waiting` timeout 6 s; `Black` cap 8 s of awake (monotonic) time; startup waits for the shell's
  `VeilIn` with a 3 s cap after the outputs are ready.
- Reduced motion: every transition is a cut; the synchronized wait stays.
- Melibea: work in a worktree `../NIRI-MELIBEA.worktrees/<unit>` on branch `<unit>` from `main`
  (`be860333` at writing); `docs/plans/` stays untracked (copy this plan's unit section to
  `docs/plans/U07-session-veil.md` / `U08-lock-crossfade.md`); test in nested niri only
  (memory: `niri-melibea-nested-testing`); never `pkill -f "niri -c"`; never
  `scripts/install.sh`, push or merge into `main` without the author's word; Cargo target
  `CARGO_TARGET_DIR=~/.cache/melibea-u07-tgt` (and `-u08-`), never `/tmp`. Checks: `cargo fmt --all
  --check`, `cargo clippy --all-targets -- -D warnings` (record upstream baseline failures, as U05
  ruling R5), `cargo test`.
- Celestina: one session worktree per unit (`scripts/worktree.sh open celestina CEL-D-04N`), ledger
  row in `celestina/docs/plans/active/2026-11-25-cel-tracks.md` first, `python3
  scripts/session-checks.py celestina`, commit on the unit branch with `celestina-maintenance:`
  (the landing applies the real kind), land with `land-unit.py` only on the author's word in chat;
  never two landings or smokes at once (`pgrep -af 'land-unit.py unit'`); `timeout -k 60 2700`.
- Security (critical layer): `src/lock/`, `celestina-shell/src/lock.rs`, `crates/celestina-lock`,
  `crates/celestina-greeter`: no passwords in command lines or logs; no live PAM; rehearsals only
  (`celestina/scripts/lock-rehearsal.sh`, `greeter-rehearsal.sh`); never `celestina`,
  `celestina-lock` or `niri msg` against the live session; nothing touches `/etc`, greetd or the live
  niri; tests never depend on `/etc`, `/usr/local` or `/var/lib/celestina-greeter`.
- No motion may delay the lock taking the screen before sleep, or the unlock.
- Shell copy only in `copy.rs` (no new copy is expected); repository text in English; shell dark
  only, no tooltips.
- On a stock niri (no fork actions) the shell behaves as today.

## Review Focus

1. **A veil that never lifts:** suspend refused, shell killed after `VeilOut`, a monitor unplugged
   while `Waiting`, VT switch while `Black` → the desktop comes back within the caps. Tests: U07
   Task 1 (`black_lifts_after_cap`, `waiting_times_out`), Task 3 (`unplugged_output_is_not_waited_for`).
2. **Lock under the veil:** a lock taken while `Black`/`FadingOut` must stay invisible until the
   veil fades in, and the lock must still cover before the inhibitor is released. Tests: U07 Task 1
   (`lock_does_not_touch_veil`), CEL-D-040 Task 1 (`release_waits_for_lock_and_veil`).
3. **Idle wake input:** the waking key reaches the focused client while black (spec: input not
   held). Test: U07 Task 3 (`input_passes_while_waiting`).
4. **Unlock never delayed:** the lock unlocks at once; U08 fades a captured frame; input goes to
   the desktop on the first frame. Test: U08 Task 1 (`unlock_input_is_immediate`).
5. **Greeter output that never answers:** a frame callback that never comes → greeter fades in at
   the 6 s cap. Test: CEL-D-042 Task 1 (`fade_in_after_cap_without_every_output`).

## Units, order and models

Estimate by heuristic, not measurement.

| Unit | Repo | Depends on | Model | Reasoning | Why |
|---|---|---|---|---|---|
| U07 · veil and synchronized wake | Melibea | — | most capable (Opus) | high | compositor state, DRM flips, logind, concurrency |
| CEL-D-042 · greeter fade and sync | Celestina | — | most capable (Opus) | medium | greeter is critical but the change is local motion |
| CEL-D-040 · veil before sleep, power, logout; `VeilIn` at start | Celestina | U07's action names | most capable (Opus) | high | lock policy ordering, security path |
| U08 · lock and unlock crossfade | Melibea | U07 | most capable (Opus) | high | render path, blur, lock state |
| CEL-D-041 · the lock's prompt rises | Celestina | U08 | intermediate (Sonnet) | medium | small motion in the lock's view; plan is precise |
| Review of each unit | — | — | different from implementer (Sonnet for Opus units, Opus for Sonnet units) | high | `/code-review`, up to three rounds |

U07 and CEL-D-042 may run in parallel (different repositories, no shared files). CEL-D-043 stays
reserved.

---

## U07 · Melibea: the veil and the synchronized wake

### Task 1: the veil's state machine (pure)

**Files:**
- Create: `src/ui/veil.rs` (register in `src/ui/mod.rs`)
- Test: in-module `#[cfg(test)] mod tests`

**Interfaces:**
- Produces:
  - `pub struct Veil` with `pub fn new(config: VeilConfig, now: Duration) -> Veil` (starts in
    `Waiting`, `startup: true`)
  - `pub struct VeilConfig { pub enabled: bool, pub margin: Duration /*300 ms*/, pub wait_timeout:
    Duration /*6 s*/, pub black_cap: Duration /*8 s*/, pub startup_cap: Duration /*3 s*/, pub
    out: Duration /*350 ms*/, pub into: Duration /*500 ms*/ }` with `Default` giving those values
  - `pub enum VeilPhase { Clear, FadingOut { start: Duration }, Black { since: Duration }, Waiting
    { since: Duration, ready: HashSet<String>, shell_ready: bool, startup: bool }, FadingIn {
    start: Duration } }`
  - `pub fn fade_out(&mut self, now)` (Clear → FadingOut; no-op otherwise)
  - `pub fn sleep(&mut self, now)` (PrepareForSleep(true): same as `fade_out`)
  - `pub fn wake(&mut self, now)` (resume, session activate, `activate_monitors`: any phase →
    `Waiting { startup: false }`, ready emptied)
  - `pub fn output_ready(&mut self, name: &str, now)`, `pub fn shell_ready(&mut self, now)`,
    `pub fn fade_in_now(&mut self, now)` (`VeilIn`)
  - `pub fn advance(&mut self, now, outputs: &[String]) -> bool` (returns whether a redraw is
    needed; moves FadingOut→Black, Black→FadingIn after `black_cap`, Waiting→FadingIn when every
    name in `outputs` is ready and `margin` has passed since the last became ready (and, when
    `startup`, `shell_ready` or `startup_cap` after outputs ready), or after `wait_timeout`;
    FadingIn→Clear)
  - `pub fn alpha(&self, now) -> f32` (0 clear, 1 black, eased with `curveStandard`)
  - `pub fn reduced_motion` handling: when the config's animations are off, `out`/`into` are zero.

- [ ] **Step 1: Write the failing tests** — `fade_out_reaches_black_in_350ms`,
  `sleep_does_not_restart_a_fade_in_progress` (FadingOut at t=100, `sleep` at t=200 → alpha at
  t=450 is 1.0), `black_lifts_after_cap` (Black at t=0, `advance` at 8 s → FadingIn),
  `waiting_waits_for_every_output_then_margin` (outputs `["DP-1","DP-2","HDMI-A-1"]`, ready at
  0.9 s/1.6 s/3.2 s → still Waiting at 3.4 s, FadingIn at 3.5 s, alpha 0 at 4.0 s),
  `waiting_times_out` (one output never ready → FadingIn at 6 s), `unplugged_output_is_not_waited_for`
  (outputs list shrinks → fades), `startup_waits_for_shell_or_cap`, `veil_in_fades_now`,
  `lock_does_not_touch_veil` (no API for lock exists: assert `Black` survives `advance` calls with
  any lock state — documented by the absence of a lock hook), `disabled_veil_is_always_clear`.
- [ ] **Step 2:** `cargo test veil` → FAIL (module missing).
- [ ] **Step 3:** implement; bezier easing: reuse the crate's existing cubic-bezier helper if
  `src/animation` has one (it does for config curves), else a small solver in the module.
- [ ] **Step 4:** `cargo test veil` → PASS.
- [ ] **Step 5:** commit `Add the session veil's state machine`.

### Task 2: draw the veil and the IPC actions

**Files:**
- Modify: `niri-ipc/src/lib.rs` (new `Action::VeilOut {}` and `Action::VeilIn {}`, beside
  `SetMinimizeDropAnchor` at line ~352, with clap docs)
- Modify: `src/ipc/server.rs` (~813: fork actions handled; reply `Ok(Handled)`)
- Modify: `src/input/mod.rs` (~926/952/1167: dispatch to `Niri::veil_out()` / `veil_in()`)
- Modify: `src/niri.rs` (field `veil: Veil` beside `screen_transition` at ~512; render: one opaque
  `SolidColorRenderElement` black with `alpha` per output, placed above the session lock and the
  screen transition at ~4419-4424; `unfinished_animations_remain |= veil animating` at ~4815)
- Test: `src/tests/veil.rs` (register in `src/tests/mod.rs`), using `src/tests/fixture.rs`

**Interfaces:**
- Consumes: Task 1's `Veil`.
- Produces: IPC JSON lines `{"Action":{"VeilOut":{}}}` and `{"Action":{"VeilIn":{}}}` (exact text
  CEL-D-040 sends); `pub fn veil_out(&mut self)`, `pub fn veil_in(&mut self)` on `Niri`.

- [ ] **Step 1: failing tests** in `src/tests/veil.rs`: `veil_out_action_blacks_every_output`
  (fixture with two outputs; after 350 ms the rendered elements of each output start with an
  opaque black element), `veil_draws_above_session_lock`, `veil_in_clears`,
  `ipc_parses_veil_actions` (`niri-ipc` round trip of both lines).
- [ ] **Step 2:** run → FAIL. **Step 3:** implement. **Step 4:** `cargo test` → PASS.
- [ ] **Step 5:** commit `Draw the session veil and let a client ask for it`.

### Task 3: triggers and readiness

**Files:**
- Modify: `src/dbus/freedesktop_login1.rs` (subscribe to `org.freedesktop.login1.Manager`
  `PrepareForSleep`; new variant `Login1ToNiri::PrepareForSleep(bool)`), `src/niri.rs` ~2256
  (handle it: `true` → `veil.sleep`, `false` → `veil.wake` + `queue_redraw_all`)
- Modify: `src/niri.rs` `activate_monitors` (~3107: `veil.wake` + `queue_redraw_all`)
- Modify: `src/backend/tty.rs` session `Activate` branch (~718-783: `veil.wake`), the flip path
  (`on_vblank` ~1757 / `frame_submitted` ~1884: call `niri.veil.output_ready(name, now)` on a
  completed flip) and `src/backend/winit.rs` / headless (ready on first submitted frame) so nests
  and tests behave
- Modify: `src/niri.rs` startup (`Veil::new` at construction, ~2950)
- Test: `src/tests/veil.rs`, `src/tests/suspend.rs` (existing file: extend)

- [ ] **Step 1: failing tests:** `prepare_for_sleep_true_fades_out`, `resume_waits_for_flips`
  (headless outputs report ready only after their first frame post-wake),
  `idle_power_on_waits_for_every_output`, `input_passes_while_waiting` (a key while `Waiting`
  reaches the focused test client), `redraw_all_on_wake` (every output gets a frame queued even
  with no damage).
- [ ] **Step 2–4:** fail, implement, pass.
- [ ] **Step 5:** commit `Hold the veil black until every output flips after a wake`.

### Task 4: config, nest check, docs

**Files:**
- Modify: the fork's config (`niri-config`): block `veil { off; margin-ms 300; wait-timeout-ms 6000;
  black-cap-ms 8000; startup-cap-ms 3000 }`, all optional; animations-off → reduced motion
- Create: `docs/wiki/Veil.md` (or the fork's page convention used by U06)
- [ ] **Step 1:** config parse tests (`veil_block_defaults`, `veil_off`).
- [ ] **Step 2:** nest check (one run, narrowest proof): nested niri with two outputs, `niri msg
  -s <nest socket> action veil-out` then `veil-in`; one screenshot pair. Never the live socket.
- [ ] **Step 3:** commit `Configure the session veil`.
- **Exit:** review rounds (Sonnet, high, `/code-review`), then ask the author to merge, install
  (`scripts/install.sh`) and log in again; VAL in the fork's notes: suspend and idle wake with the
  three monitors.

## U08 · Melibea: lock and unlock crossfade (variant C)

### Task 1: capture and fade at lock and unlock

**Files:**
- Modify: `src/niri.rs` `unlock` (~6157) and lock acquisition (`LockState::Locked` set at ~3025 and
  ~4877), `src/ui/screen_transition.rs` (add `blur_to: Option<f32>` and `delay: Duration` per
  transition; existing `do-screen-transition` keeps `None` and 250 ms)
- Test: `src/tests/veil.rs` or new `src/tests/lock_transition.rs`

**Interfaces:**
- Consumes: `screen_transition::ScreenTransition`, the blur path already used for glass.
- Produces: `ScreenTransition::new(textures, start_at, duration, blur_to)`.

- [ ] **Step 1: failing tests:** `lock_crossfades_from_the_desktop` (on Locked, a transition exists
  with 350 ms duration, blur_to = the lock backdrop's radius, zero delay),
  `unlock_fades_the_lock_frame_out` (500 ms, no blur), `unlock_input_is_immediate` (a key right
  after unlock reaches the desktop client), `no_crossfade_under_a_black_veil` (veil Black → no
  transition created), `reduced_motion_cuts`.
- [ ] **Step 2–4:** fail, implement, pass. Blur radius: measure the lock backdrop's look in a nest
  (one screenshot pair), record the number in the plan copy.
- [ ] **Step 5:** commit `Crossfade into the session lock and out of it`. **Exit:** as U07.

## CEL-D-042 · Celestina: the greeter fades in together and out to black

### Task 1: synchronized fade-in and exit fade

**Files:**
- Modify: `celestina/crates/celestina-greeter/src/app.rs` (frame callbacks per output; a
  `Reveal` value beside `DimFade` at ~121; `ENTERING_HOLD` path at ~561),
  `celestina/crates/celestina-greeter/src/app/login.rs` (`ENTERING_HOLD` 600 ms → card fade 350 ms,
  then whole-surface fade to black 350 ms before handing over)
- Test: `celestina/crates/celestina-greeter/src/app/tests.rs` (or the module's existing tests file)

**Interfaces:**
- Produces: `pub struct Reveal` with `fn new(outputs: &[OutputId], now) -> Reveal`,
  `fn frame_done(&mut self, output: OutputId, now)`, `fn level(&self, now, reduced: bool) -> f32`
  (1 = black), constants `REVEAL_MARGIN = 300 ms`, `REVEAL_CAP = 6 s`, `REVEAL_IN = 500 ms`,
  `EXIT_CARD = 350 ms`, `EXIT_BLACK = 350 ms`.

- [ ] **Step 1: failing tests:** `black_until_every_output_has_a_frame` (three outputs, frames at
  0.9/1.6/3.2 s → level 1 at 3.4 s, 0 at 4.0 s), `fade_in_after_cap_without_every_output`,
  `reduced_motion_cuts_but_still_waits`, `entering_fades_card_then_screen_before_handover`
  (greetd start-session is sent only after 700 ms; a failure path keeps today's behaviour).
- [ ] **Step 2–4:** fail, implement, pass. `python3 scripts/session-checks.py celestina`.
- [ ] **Step 5:** `celestina/scripts/greeter-rehearsal.sh` (fake greetd and logind, no PAM): steps
  G-1..G-7 green. Evidence `celestina/docs/evidence/2026-12-0X-cel-d-042-greeter-fades.md`, VAL row
  `VAL-CEL-D-042`. Commit `celestina-maintenance: Add …`. **Exit:** review rounds; land on the
  author's word; the author reinstalls with `celestina/contrib/greetd/install.sh`.

## CEL-D-040 · Celestina: the veil before sleep, power off, reboot and log out

### Task 1: the lock policy orders the veil (pure, critical)

**Files:**
- Modify: `celestina-rs/crates/celestina-shell/src/lock.rs` (`Action` ~324: new `Action::VeilOut`;
  `on_sleep_announced` (~524) and `on_lock_and_suspend` (~506) push `VeilOut` before the lock spawn;
  `ReleaseInhibitor` (~595, ~613) and `Suspend` (~738, ~789) only once the lock covers **and** 350
  ms have passed since `VeilOut`, bounded: never later than the lock cover + 350 ms)
- Test: the module's tests (`rig.send`, ~1180-1210)

- [ ] **Step 1: failing tests:** `sleep_announced_asks_for_the_veil_first`,
  `release_waits_for_lock_and_veil` (lock covers at 100 ms → release at 350 ms; covers at 500 ms →
  release at 500 ms), `veil_never_delays_the_lock_spawn` (spawn in the same tick as `VeilOut`),
  `lock_and_suspend_asks_for_the_veil`.
- [ ] **Step 2–4:** fail, implement, pass.

### Task 2: send the fork actions; power, reboot, log out; `VeilIn` at start

**Files:**
- Modify: `celestina/src/providers/niri.rs` (`NiriRequest` ~229: `VeilOut`, `VeilIn`; `action()`
  → `None`; `line()` ~283 → the exact JSON lines of U07 Task 2)
- Modify: `celestina/src/lock/mod.rs` (execute `Action::VeilOut` through the energy/compositor
  spawner)
- Modify: `celestina/src/energy/mod.rs` `power` (~512): for `Reboot`, `PowerOff`, `LogOut`: send
  `VeilOut`, then the existing request 350 ms later on the shell's timer; a failed `VeilOut` (stock
  niri: unknown action) sends the request at once
- Modify: the bar's first presentation on every output (the island/bar present path in
  `celestina/src/app.rs`): send `VeilIn` once per shell start
- Tests: `providers::niri` tests (`veil_lines_are_exact`), `energy` tests
  (`power_off_waits_350ms_after_veil`, `stock_niri_does_not_wait`), app test
  (`veil_in_once_after_bar_presented`)
- [ ] **Steps:** fail, implement, pass; `session-checks.py`; `lock-rehearsal.sh` R-1..R-9 green
  (nested, fake logind, no PAM).
- [ ] **Commit / exit:** evidence `…-cel-d-040-session-veil.md`, `VAL-CEL-D-040` (suspend from the
  menu, power off, log out, login: no cut). Review rounds (security path: up to three). Land on the
  author's word, after U07 is installed.

## CEL-D-041 · Celestina: the lock's prompt rises (variant C)

### Task 1

**Files:**
- Modify: `celestina/crates/celestina-lock/src/view.rs` (prompt rectangle at ~340-370: offset and
  alpha from a `PromptReveal { since }`), `celestina/crates/celestina-lock/src/machine.rs` (start
  time when the prompt is first shown), header comment of `view.rs` ("There is no motion anywhere")
  updated
- Test: `crates/celestina-lock/src/view.rs` tests

- [ ] **Step 1: failing tests:** `prompt_rises_6px_and_fades_in_over_350ms`,
  `prompt_takes_keys_from_the_first_frame` (a key at t=0 edits the field),
  `reduced_motion_shows_the_prompt_at_once`, `no_animation_on_unlock` (success exits at once).
- [ ] **Steps 2–4:** fail, implement, pass; keep the partial-damage rule (only the prompt rectangle
  repaints during the 350 ms). `session-checks.py`; `lock-rehearsal.sh` green.
- [ ] **Commit / exit:** evidence, `VAL-CEL-D-041`, review rounds, land on the author's word.

## Documents

`CEL-TRACKS-DOCS-29` (this worktree) carries the spec, this plan and the amendments of the polkit
and greeter designs for CEL-I-040. Each Celestina unit adds its own ledger row and evidence.
