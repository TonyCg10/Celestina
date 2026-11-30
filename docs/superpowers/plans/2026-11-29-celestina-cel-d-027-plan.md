# CEL-D-027 Implementation Plan: a workspace unfolds in the workspaces list

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. No per-task reviewer: the session reads each diff; `CEL-D-027.R` is the gate.

**Goal:** A right click (or Menu, or Shift+F10) on a row of the workspaces list widens the list from 240 to 780 px and unfolds that row into a 330 px card holding its windows' pictures, arranged as macOS does; the other rows blur by distance; a click on a picture focuses that window; the bar's surface grows while the list is taller than its room.

**Architecture:** Four pure parts, then wiring. `celestina-wayland` gains a layer surface resize (`SurfaceCtl::set_layer_size`), proved first in a nest (Task 1, go/no-go). `sheet/spread.rs` computes where the pictures go. `tray/card.rs` stays the one owner of the unfold's motion and the rows' blur: the card's pane-free motion is pulled out as `Unfold`, shared by the tray card and the list, and the rows' blur is `RowBlurs` with the curve `CEL-D-028` sets. `WorkspacesBody` holds the unfolded workspace and draws it; the CEL-D-023 picture life (`island/mission_shots.rs`) serves any body that holds pictures through a `ShotHolder` trait. The Island decides how tall the surface must be; the app asks the compositor for it.

**Tech Stack:** Rust; `celestina/crates/celestina-wayland` (runtime, surface); `celestina/crates/celestina-ui` (view, tree: no change expected); `celestina/src/tray/card.rs`; `celestina/src/sheet/{spread (new),shots (new),workspaces,body,mod,mission,geometry}.rs`; `celestina/src/island/{sheets,mod,state,workspaces,mission_shots}.rs`, `island/tests/workspaces_unfold.rs` (new); `celestina/src/{app,catcher}.rs`. No new dependency.

**Spec:** [`2026-11-29-celestina-workspace-unfold-design.md`](../specs/2026-11-29-celestina-workspace-unfold-design.md), §5 and §6, approved by preview version 3 on 2026-11-29 (height B, the macOS-like arrangement, the soft blur by distance, the list growing to 70 % of the output). Private artifact <https://claude.ai/artifact/GWgUwjnFcBT8KPwqE2ovhn>; source `cel-d/preview-pending/d027-space/src.html` in the sessions' notes (`/home/toni/.config/Claude/side-session-notes/local_306a3d35-bdfe-402d-9860-465ab8c52ddd/`): JS `macLayout` and `rowsHTML`, CSS `.card`, `.w`, `.pic`, `.tl`. Where the two differ, the spec wins; the differences found are under "Deviations".

**Branch:** `unit/celestina/CEL-D-027`, opened with `scripts/worktree.sh open celestina CEL-D-027` from the canonical checkout, on `main` **with `CEL-D-028` landed** (the tray blur by distance, the author's single curve of 2026-11-29); if it has not landed, the unit does not start (Task 0). Base read for this plan: `main` `5cbc12eb` (celestina 1.46.x, CEL-D-023 landed); the `CEL-D-028` signatures below were read from its unlanded branch on 2026-11-29. Kind `milestone`. Size: large, executed in a session of its own; at most 2 review rounds.

## Global Constraints

- **Opening:** "A right click on a row of the list whose workspace holds a window unfolds that row. A row of an empty workspace does nothing. With a focused row, the Menu key or Shift+F10 does the same. A right click on the open row, or Escape, folds it. A right click on another row folds one and unfolds the other. The left click on any row is unchanged: it focuses that workspace and closes the list."
- **Shape:** "The list widens from 240 to 780 px. The row's header keeps its look and gains the count of windows at its end (caption size, `TextLo`). Under it, 4 px lower, a card 330 px tall, radius 12, filled `ControlFill` as the tray's card, holds the pictures." Radius 12 is `theme.radius_md`. The count is `copy::window_count(n)` over every window of that workspace (more than 12 included), `theme.type_scale.caption` (11), regular, tabular, `Role::TextLo`, shown only on the open row.
- **Arrangement:** "Each window keeps its size relative to the others (its tile size on screen). One row of pictures for up to 3 windows, two for up to 6, three beyond; the rows are centred, 22 px apart, with 18 px padding; one scale for all pictures, the largest that fits, never more than 0.42 of the window's size. Each picture sits up to 6 px higher or lower than its row's middle, by a rule that depends only on its place, so the same workspace always unfolds the same way. At most 12 pictures; beyond that the first 12 in the list's window order, and the count still says the real total." The window order is `island::workspaces::window_order`; the size is `Window::tile_size`.
- **A picture:** "The window's picture (`CEL-D-023`), radius 8, the application's icon until the picture arrives. Under it, a pill with the 14 px icon and the title in 12 px, cut with an ellipsis. The focused window has the 1.5 px `Accent` outline; the pointer lightens the picture; the keyboard ring goes around the picture and its title." Radius 8 is `theme.radius_sm`; 12 px is `theme.type_scale.row_secondary`; the focused window is the one `mission_rows` marks (niri's focused, else `focused_workspace_window`).
- **The other rows:** blur and opacity by distance from the open row with the curve the author chose on 2026-11-29 for the tray and the list alike (`0.3 + 5.7 * ((d - 1) / 3) ^ 1.6`, capped at 6; opacity `1 - 0.125 * (d - 1) - 0.02`, at least 0.5; d = 0 sharp and opaque), moving in 250 ms. **This unit never writes those numbers in code**: it calls what `tray/card.rs` exports after `CEL-D-028` (`RowBlurs`, `blur_level(distance) -> f32`, `row_opacity(distance) -> f32`). Only one test pins the four approved values, to catch a drift.
- **Motion:** "The list widens and the card unfolds in 350 ms on the open spring; the pictures arrive from a 12 px blur, as the tray's card does. Reduced motion: at once." The open spring is the tray card's: `Easing::OutBack(UNFOLD_OVERSHOOT)` (1.15) over `CARD_MS` (350); the fold is `ONE_UI` over 350 ms; the content's blur is `CONTENT_BLUR` (12).
- **Height:** "as tall as its content up to 70 % of the output's logical height (1008 px on the author's 4K at 1.5); beyond that it scrolls as capsule menus do, keeping the open row in view."
- **Actions:** "A click on a picture focuses that window, switching workspace, and closes the list. A click outside closes the list." The action is the existing `IslandAction::FocusWindow(id)` through `BodyOutcome::FocusWindow`.
- **Changes while open:** "Windows and workspaces update in place. A workspace that loses its last window folds."
- **Surface:** "The surface grows while a menu taller than its room is open, to the height the menu needs, and shrinks back once the menu has closed. The input region and the blur region keep following the shapes, so the extra area takes no click and blurs nothing. The exclusive zone does not change." The fallback (a permanently taller surface) is built only on the author's word (Task 1).
- The mini mission control (`CEL-D-022`, `CEL-D-023`), the overview and the list's left click do not change.
- Product copy only in `celestina/src/copy.rs` (Spanish); everything else English. This unit expects no new copy (`copy::window_count` exists). No new icon, no new token, no new dependency.
- No `unwrap`/`expect`/`panic!` in production; never touch `src/lock`, `src/polkit`, `celestina/scripts/`, `.githooks`, any `AGENTS.md` or `docs/contracts|governance|standards`. No pixel, mean colour or window title in a log line.
- Nested runs only through `celestina/scripts/dev-session.sh --own-bus --once ... --probe ...` or `smoke.sh`, under `env -i` with a private home, `CELESTINA_DDC=0`, `CELESTINA_BACKLIGHT=0`, fake `wpctl`/`pactl`, no system bus, a `nest_guard` in every helper, a private Cargo target under `~/.cache` (`~/.cache/cel-d-027-tgt`), `RUSTUP_HOME=/home/toni/.local/share/rustup` and `CARGO_HOME=/home/toni/.local/share/cargo` passed under `env -i`, one nest at a time (the host nest lock of `scripts/nest-run.sh`), `timeout -k 60 2700` (never `-s KILL`, never `pkill` by name). Never run a `celestina` binary or `niri msg` from the agent's own shell; only the probe, inside the nest and behind `nest_guard`, does.
- Checks from `celestina/`: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`.
- Session commits: `celestina-maintenance: <Imperative subject>` on the unit branch. No push, no `scripts/land-unit.py`, no version edit. The landing (author's word only) uses `--kind milestone` and the full smoke unless a series says otherwise.

## Deviations from the preview and choices the spec leaves open, decided here (author may overturn)

1. **Pictures: the list asks for its own** (spec §7 leaves it to the builder; **flagged for the author**). The list and the mini mission control are never on screen together on one output (one window travels between them), so nothing is shared. The list is one opening of the CEL-D-023 worker for its whole life: once a row has unfolded and its unfold has landed, the pictures of that row's windows not asked yet are asked, in order; a fold keeps them, so unfolding the same row again shows them at once; at most `MAX_SHOTS` (64) per opening. A travel to mission control ends the list's opening and mission control asks for its own, as today.
2. **The title pill:** 18 px tall (16 px line, 1 px padding top and bottom), 8 px side padding, radius `theme.radius_sm` (8), icon to text gap 6, 4 px under the picture, so picture to pill bottom is the 22 px `macLayout` reserves (`tl`); the preview's gap is 6, which overruns that reserve by 2. Fill `Role::Scrim` (`#73000000`), the nearest token to the preview's `rgba(5,6,8,.55)`; text `Role::TextHi`.
3. **No shadow under the pictures.** The preview draws `box-shadow: 0 6px 18px`; the spec names none and the toolkit draws none today. **Flagged for the author.**
4. **The open row's header keeps its look** (spec): the preview greys it (`.lrow.open>.lhead`), the spec says it keeps its look. Not built.
5. **A window with no usable size** (a side 0 or less) counts as 1600 × 1000; every side is clamped to 1..=8192 first, so one hostile size cannot shrink the others to nothing.
6. **The card is 764 px wide**: the 780 list less its 8 px padding on each side, as the preview's `W = H[h].w - 16`.
7. **The width follows the card's spring:** width = 240 + 540 × (card box height / 330), so the list widens on the same spring and overshoot as the card, and narrows with the fold.
8. **The surface stays grown for the list's whole life:** once the list asked for more room it keeps it until no workspaces body is on screen (a fold does not shrink it), and it asks 50 px more than the list's target (`SURFACE_SLACK`, the spring's overshoot), never past the 70 % room. This avoids a resize per fold and a clipped overshoot.
9. **The scroll on unfold** reveals the whole open item (header and card) with the 8 px `REVEAL_MARGIN`, the rule the keyboard focus already uses (`CEL-D-026`); the preview pins the header under the subtitle instead.
10. **The keyboard:** Menu or Shift+F10 unfolds and leaves the focus on the row; Tab then reaches the pictures, in order. A right click on the card or a picture does nothing.
11. **The blur curve is `CEL-D-028`'s** (the author's single curve of 2026-11-29); this unit adds none.

## Review Focus

1. **The surface while it is grown:** the list closes, or travels to mission control, before the configure arrives; the output changes scale or is unplugged with the list unfolded; two outputs, one grown. Expected: no window drawn past the surface, the surface back to 560 once no list is on screen, mission control never taller than 496, no request sent to a gone surface. Tests in Tasks 6 and 7, nest in Task 1 and Task 8.
2. **Clicks in the grown area:** a click on a row or a picture below y 560 reaches the list, not the catcher; a click in the grown band outside the list, or under the surface, closes the list. Tests in Task 7, nest in Tasks 1 and 8.
3. **The model while unfolded:** the open workspace loses its last window (folds), is removed (folds, the list follows), gets a 13th window (12 pictures, count 13), changes focus (outline moves) or its windows resize (the arrangement follows, same rule). Tests in Tasks 5 and 6.
4. **Hostile windows:** sizes (0, 0), (−5, 10), (`i32::MAX`, 1), (1, `i32::MAX`); a 5 MB title; an empty title and app id. Finite places inside the card, a bounded cut, no panic. Tests in Tasks 2 and 5.
5. **Keyboard:** Menu on an empty workspace does nothing; Escape folds an unfolded row, then a second Escape closes the list; Tab reaches a picture and Enter focuses its window; the focused picture scrolls into view on a scrolled list. Tests in Task 6.

---

### Task 0 (controller): open the unit

- [ ] Read `AGENTS.md`, `celestina/AGENTS.md`, `docs/standards/{language,verification,rust-cpp-qt-qml}.md` and `python3 scripts/agent-context.py celestina` in the canonical checkout.
- [ ] **The dependency on `CEL-D-028`:** `git fetch`; `git log origin/main --oneline --grep CEL-D-028` and the `CEL-D-028` row of `celestina/docs/plans/active/2026-11-25-cel-tracks.md` must show it `done`. If it has not landed, **stop** and tell the coordinator: this unit starts only from `main` with `CEL-D-028` in it (no stacking). Then `scripts/worktree.sh open celestina CEL-D-027` from `main`.
- [ ] Confirm, in the worktree, the signatures `CEL-D-028` committed (read from `unit/celestina/CEL-D-028` on 2026-11-29) and record them in the evidence: in `celestina/src/tray/card.rs`, `pub(crate) fn blur_level(distance: usize) -> f32` (0, 0.3, 1.3, 3.3, then 6.0 from distance 4), `pub(crate) fn row_opacity(distance: usize) -> f32` (1, 0.98, 0.855, 0.73, 0.605, then 0.5 from distance 5), `blurred_opacity` gone, `RowBlurs::set_open(open: Option<usize>, count: usize, reduced: bool, now: Instant)`, `RowBlurs::look(index: usize, now: Instant) -> (f32, f32)` (sigma, opacity), `RowBlurs::is_animating(now)`; in `celestina/src/sheet/mod.rs`, `Sheets::reveal_focus(&mut self, now: Instant)` (new signature), `OpenSheet::bar_until`, and its changes to `Sheets::input` (the wheel), `sync`, `paint` and `wants_frame`. If anything landed otherwise, correct Tasks 3, 5 and 6 in the session's copy of the plan before they start.
- [ ] Ledger row after the last row of `celestina/docs/plans/active/2026-11-25-cel-tracks.md`, changing nothing else: `| CEL-D-027 | \`celestina:\` | active | \`celestina/src/sheet\`, \`celestina/src/island\`, \`celestina/src/tray/card.rs\`, \`celestina/src/app.rs\`, \`celestina/src/catcher.rs\`, \`celestina/crates/celestina-wayland\` | CEL-D-028 | Unfold a workspace in the workspaces list: a right click on a row widens the list and shows that workspace's windows as pictures arranged as macOS does, the other rows blurred by distance; the bar's surface grows while the list needs it (the author's request of 2026-11-29; workspace unfold preview version 3, approved 2026-11-29; [design](../../../../docs/superpowers/specs/2026-11-29-celestina-workspace-unfold-design.md), [plan](../../../../docs/superpowers/plans/2026-11-29-celestina-cel-d-027-plan.md)) | [evidence](../../evidence/2026-11-29-cel-d-027-workspace-unfold.md) | VAL-CEL-D-027 |` (match the columns of the rows above it; the dependency column may be named otherwise there).
- [ ] Evidence stub `celestina/docs/evidence/2026-11-29-cel-d-027-workspace-unfold.md` with Date, Scope, Environment, Artifact, Preview (the line from "Spec" above, with the approval date), the `CEL-D-028` finding, and the sections Spike, Procedure, Result, Limits.
- [ ] Nest kit: `cp -a /home/toni/.cache/cel-d-023-nest /home/toni/.cache/cel-d-027-nest`, then in its `run.sh`, `env-run.sh`, `lib.sh` and `probe.sh` replace `cel-d-023` with `cel-d-027` and `celestina-CEL-D-023` with `celestina-CEL-D-027`; delete its old `shots/`, `run-*.log`, `run-*.status`. Keep `guard.sh` as is; every helper in `lib.sh` keeps its `nest_guard`.
- [ ] Baseline: from `celestina/`, `CARGO_TARGET_DIR=~/.cache/cel-d-027-tgt cargo test --workspace --locked` passes before any edit.
- [ ] Commit: `celestina-maintenance: Add the CEL-D-027 ledger row and evidence stub`.

### Task 1: spike, a layer surface that resizes (go/no-go)

**Files:**
- Modify: `celestina/crates/celestina-wayland/src/surface.rs` (`Surface` keeps its `Anchoring` and the size last asked; `fn set_layer_size`)
- Modify: `celestina/crates/celestina-wayland/src/runtime.rs` (`create_layer_surface` stores them; `SurfaceCtl::set_layer_size`; `fn resize_request`; tests)
- Throwaway, never committed: a patch to `celestina/src/app.rs` and `celestina/src/catcher.rs`, saved as `cel-d/sdd/d027/spike-resize.diff` in the sessions' notes
- Create (kit, outside the repo): `/home/toni/.cache/cel-d-027-nest/probe-spike.sh`

**Interfaces:**
- Produces, in `runtime.rs`:
  - `pub(crate) fn resize_request(anchoring: Anchoring, size: (u32, u32), last: (u32, u32)) -> Option<(u32, u32)>`: `None` for `Anchoring::Fill`, for a height of 0, for a width of 0 unless the anchoring is `TopWide`, and when `anchoring.request(size).1 == last`; else `Some(anchoring.request(size).1)` (what goes to `layer.set_size`).
  - `pub fn SurfaceCtl::set_layer_size(&mut self, size: (u32, u32))`: logical px; layer surfaces only (a popup: one `debug` line, nothing sent). Sends `layer.set_size` with `resize_request`'s answer, remembers it, and calls `request_redraw` so the next commit carries it. The compositor's `configure` then resizes the surface through the existing `Surface::configure`; the next `FrameCx::size` is the new one. The exclusive zone is not touched.
- Produces, in `surface.rs`: fields `anchoring: Option<Anchoring>` (None for a popup) and `asked: (u32, u32)`; `pub fn set_layer_size(&mut self, size: (u32, u32)) -> bool` (whether a request was sent).

- [ ] **Step 1: Write the failing tests** (`runtime.rs` tests):

```rust
#[test] fn a_wide_surface_resizes_by_its_height_only()
// resize_request(TopWide, (2560, 1072), (0, 560)) == Some((0, 1072));
// resize_request(TopWide, (0, 1072), (0, 560)) == Some((0, 1072))
#[test] fn the_same_size_or_no_height_asks_nothing()
// (TopWide, (2560, 560), (0, 560)) None; (TopWide, (2560, 0), (0, 560)) None; (Top, (0, 300), (200, 200)) None
#[test] fn a_filling_surface_never_resizes()      // (Fill, (800, 600), (0, 0)) None
#[test] fn a_sized_surface_resizes_both_sides()   // (Top, (400, 300), (200, 200)) == Some((400, 300))
```

- [ ] **Step 2: Run them and see them fail.** From `celestina/`: `CARGO_TARGET_DIR=~/.cache/cel-d-027-tgt cargo test -p celestina-wayland --locked resize`. Expected: FAIL (`resize_request` not defined).
- [ ] **Step 3: Implement** the two functions and the fields. Run the fast checks. Do **not** commit yet.
- [ ] **Step 4: The throwaway patch.** In `app.rs`, after `island.frame(..)` in the Island's frame arm and after the Island's input: when the Island's open sheet is the workspaces list, `cx.ctl.set_layer_size((logical_w, 1072))`, else `(logical_w, 560)` (`logical_w` from the slot's output). In `catcher.rs`, `region_for` takes the Island's height (1072 or 560 as the patch last asked) instead of `SURFACE_SIZE.1`; in `app.rs`, the catcher's frame passes it and the catcher is redrawn when it changes. Save the patch with `git diff > .../spike-resize.diff`.
- [ ] **Step 5: Build** in the private target: `cargo build --release --locked --bin celestina`.
- [ ] **Step 6: The probe** `probe-spike.sh` (sources `lib.sh`, `nest_guard` first, as `probe.sh` does): wait for the shell, record `nmsg -j outputs` extent, open two kit windows (`wopen aa a 200,40,40 "TT-red"`, `wopen bb b 40,160,60 "TT-green"`), record `wlist` and `layers`. Then 20 cycles, each after `calm`: `mark`, left click on the workspaces piece (`lst`), `burst open-N 1.0 "0,0 WIDTHx120"` (the bar band and the list's top), `wlist` and `layers` again, then a click at the logical point (600, 900) (grown area, outside the list), `burst close-N 1.0 ...`, `wlist`. Also once: a click on a list row whose y is past 560 (with six workspaces; `act focus-workspace 6` then back) must focus that workspace, not close the list. Then `shellpid` and the shell's log lines `configure` and `geometry applied` with their times (`RUST_LOG=info,celestina=debug,celestina_wayland=debug`).
- [ ] **Step 7: Run the nest** at scale 1.5, then at 1.0, one at a time, in the background with a status file: `timeout -k 60 2700 sh /home/toni/.cache/cel-d-027-nest/run.sh 1.5 spike15` (and `1.0 spike10`), with `run.sh`'s probe set to `probe-spike.sh`.
- [ ] **Step 8: Decide.** **GO** only if all hold at both scales:
  1. every `set_layer_size` is followed by a `configure` with the new height and a `geometry applied` with that logical height within 50 ms in at least 19 of 20 cycles, and never more than 100 ms;
  2. across every burst, the bar band (y 0 to 56) never changes a pixel beyond the clock and the open pill of the piece, and no frame lacks the bar or shows the list cut at 560 for more than 2 frames;
  3. `wlist` tile sizes and positions are identical before, during and after every cycle (the exclusive zone held); `layers` lists one `celestina-panel` throughout;
  4. the click at (600, 900) closes the list and the click on the row past 560 focuses its workspace;
  5. no `WARN` or `ERROR` from EGL, configure or the runtime in the shell's log, no panic, the shell's exit status 0 or the kit's expected 143.
  Record every number in the evidence's Spike section, with 2 or 3 burst frames as JPEG under `celestina/docs/evidence/2026-11-29-cel-d-027-workspace-unfold/`.
- [ ] **Step 9 (GO):** revert the throwaway patch (`git checkout -- celestina/src/app.rs celestina/src/catcher.rs`), keep the API and its tests, run the fast checks, commit `celestina-maintenance: Let a layer surface ask for a new size after it is created`.
- [ ] **Step 9 (NO-GO):** stop. Revert everything of this task (`git checkout -- .` on the touched files; nothing was committed). Write what failed in the evidence and tell the coordinator, who asks the author whether to build the fallback: a surface permanently `56 + floor(0.7 * output height) + 8` tall per output (1072 on the 4K), with only its regions following the shapes. Nothing of the fallback is built without the author's word; if he says yes, Task 7 changes `island_shape` instead of resizing, and Task 1's API is not needed.

### Task 2: where the pictures go (pure)

**Files:**
- Create: `celestina/src/sheet/spread.rs` (`//!` head: the macOS-like arrangement of an unfolded workspace's pictures, logical px, CEL-D-027); add `pub mod spread;` to `celestina/src/sheet/mod.rs`

**Interfaces:**
- Produces, in `sheet/spread.rs`:
  - `pub const CARD_W: f32 = 764.0; pub const CARD_H: f32 = 330.0; pub const PAD: f32 = 18.0; pub const GAP: f32 = 22.0; pub const TITLE_ROOM: f32 = 22.0; pub const STAGGER: f32 = 6.0; pub const MAX_SCALE: f32 = 0.42; pub const MAX_PICTURES: usize = 12; pub const UNSIZED: (i32, i32) = (1600, 1000); pub const MAX_SIDE: i32 = 8192;`
  - `pub fn lines(n: usize) -> usize`: 0 for 0; 1 up to 3; 2 up to 6; 3 beyond.
  - `pub fn stagger(index: usize) -> f32`: `((index * 37) % 3 - 1) * 6` as in the preview, that is −6, 0, +6 for `index % 3` 0, 1, 2. `index` is the picture's place in the list's window order.
  - `#[derive(Clone, Copy, Debug, PartialEq)] pub struct Place { pub window: u64, pub rect: Rect }` (the picture's rect in the card's coordinates; the pill hangs under it).
  - `#[derive(Clone, Debug, PartialEq)] pub struct Spread { pub scale: f32, pub places: Vec<Place> }`
  - `pub fn spread(windows: &[(u64, (i32, i32))], card: (f32, f32)) -> Spread`: the first `MAX_PICTURES`; each size through `UNSIZED` (a side ≤ 0) then clamped to `1..=MAX_SIDE`; `per = ceil(n / lines(n))`, line `r` holds places `r * per .. (r + 1) * per` (an empty last line is dropped); `scale = min(min over lines of (card.w - 2 PAD - GAP (k - 1)) / Σ widths, (card.h - 2 PAD - lines × TITLE_ROOM - GAP (lines - 1)) / Σ line heights, MAX_SCALE)`, where a line's height is its tallest window; the block is centred vertically: `y0 = PAD + ((card.h - 2 PAD) - (Σ (line height × scale + TITLE_ROOM) + GAP (lines - 1))) / 2`; each line centred horizontally, `GAP` between pictures; a picture's `y = line top + (line height × scale - h) / 2 + stagger(index)`; the next line starts `line height × scale + TITLE_ROOM + GAP` lower. In `f64`, results finite; an empty list or a non-positive card gives scale 0 and no places.

- [ ] **Step 1: Write the failing tests** (`sheet/spread.rs`; `near(a, b)` within 0.01; card `(CARD_W, CARD_H)`):

```rust
#[test] fn lines_follow_the_count()          // 0→0, 1→1, 3→1, 4→2, 6→2, 7→3, 12→3
#[test] fn the_stagger_depends_only_on_the_place()  // 0→-6, 1→0, 2→6, 3→-6, 37→0
#[test] fn the_previews_three_windows()
// [(1,(1420,1008)),(2,(896,976)),(3,(1100,690))]: scale 0.20023;
// rects (18.0, 47.08, 284.33, 201.84), (324.33, 56.29, 179.41, 195.43), (525.74, 90.92, 220.26, 138.16)
#[test] fn one_window_is_capped_by_the_height()
// [(1,(1240,780))]: scale 0.34872; rect (165.79, 12.0, 432.41, 272.0)
#[test] fn a_small_window_stops_at_the_cap()
// [(1,(400,300))]: scale 0.42; rect (298.0, 85.0, 168.0, 126.0)
#[test] fn seven_windows_make_three_lines()
// the preview's 7 (sizes (1420,1008),(896,976),(1100,690),(1180,840),(700,760),(900,1100),(1240,520)):
// scale 0.07002; place 0 (240.41, 12.0, 99.42, 70.58); place 3 (262.68, 135.68, 82.62, 58.81);
// place 6 (338.59, 247.59, 86.82, 36.41)
#[test] fn five_windows_make_two_lines_of_three_and_two()
// five (1600,1000): scale 0.114; places 0..2 at y 12, 18, 24; place 3 (188.6, 170.0, 182.4, 114.0); place 4 x 393.0
#[test] fn at_most_twelve_pictures_in_window_order()
// thirteen (1600,1000) ids 1..=13: 12 places, ids 1..=12, scale 0.06133, place 11 (513.13, 234.67, 98.13, 61.33)
#[test] fn the_same_windows_always_land_in_the_same_places()   // two calls are equal
#[test] fn hostile_sizes_stay_finite_and_inside_the_card()
// (0,0),(−5,10),(i32::MAX,1),(1,i32::MAX) together and alone: every rect finite, w,h > 0,
// x >= 0, x + w <= CARD_W, y >= PAD - STAGGER, y + h <= CARD_H; (0,0) alone == (1600,1000) alone
#[test] fn no_windows_or_no_card_is_empty()   // spread(&[], card) and spread(one, (0.0, -1.0)): scale 0, no places
```

- [ ] **Step 2: Run them and see them fail.** `cargo test -p celestina --locked sheet::spread`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the fast checks. Expected: pass.
- [ ] **Step 5: Commit:** `celestina-maintenance: Add the arrangement of an unfolded workspace's pictures`.

### Task 3: the tray card's unfold and row blur, shared

**Files:**
- Modify: `celestina/src/tray/card.rs` (pull the pane-free motion out of `MenuCard` as `Unfold`; `MenuCard` holds one; add `paint_rows_and_card`; `paint_with_row_blur` delegates to it; tests)

**Interfaces:**
- Consumes (Task 0's record): `blur_level(distance: usize) -> f32`, `row_opacity(distance: usize) -> f32`, `RowBlurs::{set_open, look, is_animating}`. None of their values is written here.
- Produces, in `tray/card.rs`:
  - `#[derive(Clone, Copy, Debug)] pub(crate) struct Unfold` with `pub(crate) fn closed() -> Unfold`, `pub(crate) fn open(&mut self, to: f32, reduced: bool, now: Instant)` (0 → `to` on `Easing::OutBack(UNFOLD_OVERSHOOT)` over `CARD_MS`; at once under `reduced`), `pub(crate) fn retarget(&mut self, to: f32, dur: Duration, now: Instant)` (`ONE_UI`, from where it is), `pub(crate) fn fold(&mut self, now: Instant)` (to 0 on `ONE_UI` over `CARD_MS`; at once when reduced or not open), `pub(crate) fn height(&self, now: Instant) -> f32`, `pub(crate) fn content(&self, now: Instant) -> (f32, f32)` (opacity, blur: today's `MenuCard::content` rules), `pub(crate) fn is_open(&self) -> bool`, `pub(crate) fn gone(&self, now: Instant) -> bool`, `pub(crate) fn moving(&self, now: Instant) -> bool`, `pub(crate) fn landed(&self, now: Instant) -> bool` (open and not moving). `MenuCard` keeps every method and behaviour it has; its `Phase::Waiting` stays its own.
  - `pub(crate) struct CardPaint { pub key: Key, pub clip: Rect, pub radius: f32, pub opacity: f32, pub blur: f32 }`
  - `pub(crate) fn paint_rows_and_card(tree: &mut Tree, painter: &mut Painter, now: Instant, rows: &[(Key, f32, f32)], card: Option<CardPaint>)`: the tree without the blurred rows and without `card.key`, then each blurred row as today, then `card.key`'s node alone under `push_clip(clip, radius)`, at `opacity`, through `Painter::blurred` over `clip` grown by 3 × blur when `blur > MIN_CARD_BLUR_PX`, plain otherwise; nothing for an opacity of 0 or a clip 1 px tall or less. `paint_with_row_blur(tree, painter, now, rows)` becomes `paint_rows_and_card(tree, painter, now, rows, None)`.
  - `fn hidden_keys(rows: &[(Key, f32, f32)], card: Option<&CardPaint>) -> Vec<Key>`: the rows with a blur above 0 or an opacity under 1, then the card's key.
  - `CARD_MS` and `UNFOLD_OVERSHOOT` stay where they are; make `CARD_MS` `pub(crate)` if Task 5 needs it.

- [ ] **Step 1: Write the failing tests** (`tray/card.rs` tests):

```rust
#[test] fn an_unfold_springs_open_and_folds_on_one_ui()
// Unfold::closed().open(330.0, false, t0): height(t0) == 0; height(t0 + 350 ms) == 330; at some t in 100..350 ms it is > 330
// (the overshoot); content(t0) == (0.0, 12.0); content(t0 + 350 ms) == (1.0, 0.0);
// fold at t1: height(t1 + 175 ms) ≈ 330 * (1 - ONE_UI.eval(0.5)); gone(t1 + 350 ms)
#[test] fn an_unfold_under_reduced_motion_is_at_once()
// open(330.0, true, t0): height(t0) == 330, content(t0) == (1.0, 0.0), !moving(t0), landed(t0); fold: gone at once
#[test] fn the_overshoot_stays_within_fifty_px()
// sample height every 5 ms over 0..350 ms after open(330.0, false, t0): max <= 380.0
#[test] fn a_card_painted_alone_is_hidden_from_the_tree_pass()
// the pure seam `fn hidden_keys(rows: &[(Key, f32, f32)], card: Option<&CardPaint>) -> Vec<Key>` that
// paint_rows_and_card hands to Tree::paint_hiding: rows a (0, 1), b (1.3, 0.855) and card c → [b, c];
// no card → [b] (today's paint_with_row_blur list); a sharp opaque row is never hidden
// (celestina-paint has no draw recorder; the clip and the blur are checked in the nest, Task 8)
#[test] fn the_approved_curve_is_the_one_in_force()
// (blur_level(d), row_opacity(d)) for d 0, 1, 4, 6 ≈ (0, 1), (0.3, 0.98), (6.0, 0.605), (6.0, 0.5)
// (skip it if CEL-D-028 already pins the same values in a test of its own)
```

  Every existing test of `tray/card.rs`, `sheet/tray_overflow.rs` and `island/tests/tray_*.rs` passes unchanged: they are the proof that `MenuCard` and `paint_with_row_blur` did not move.
- [ ] **Step 2: Run them and see them fail.** `cargo test -p celestina --locked tray::card`. Expected: FAIL.
- [ ] **Step 3: Implement.** Leave `blur_level`, `row_opacity` and `RowBlurs` as `CEL-D-028` left them.
- [ ] **Step 4: Run** the fast checks. Expected: pass, every tray test unchanged.
- [ ] **Step 5: Commit:** `celestina-maintenance: Share the tray card's unfold motion and its row blur painting`. Tell the coordinator the commit, so the tray session (`CEL-D-028`) knows `Unfold` and `paint_rows_and_card` exist before it touches the file again.

### Task 4: the pictures' life serves any body that holds them

**Files:**
- Create: `celestina/src/sheet/shots.rs` (`//!` head: what a sheet body that draws window pictures offers the Island, CEL-D-023 and CEL-D-027); `pub mod shots;` in `sheet/mod.rs`
- Modify: `celestina/src/sheet/mission.rs` (`MissionBody` implements the trait; `NEXT_OPENING` moves to `sheet/shots.rs` as `next_opening()`)
- Modify: `celestina/src/sheet/body.rs` (`SheetBody::shot_holder`, `shot_holder_mut`)
- Modify: `celestina/src/sheet/mod.rs` (the `mission_open`, `mission_landed`, `mission_openings`, `mission_leaving_until`, `mission_bodies_mut` family becomes the holder family below; `mission_body_mut` stays for mission control's own wiring)
- Modify: `celestina/src/island/mission_shots.rs` (reads holders, not mission bodies)

**Interfaces:**
- Produces, in `sheet/shots.rs`:

```rust
/// A process-unique opening number, from 1 (0 is none).
pub fn next_opening() -> u64;
pub trait ShotHolder {
    fn opening(&self) -> u64;
    /// Whether the body wants pictures now (mission control: always; the list: a row unfolded and landed).
    fn ready(&self, now: Instant) -> bool;
    /// What to capture, in order, picture boxes in device px at `dpr`.
    fn wishes(&self, dpr: f32) -> Vec<ShotWish>;
    fn set_shot(&mut self, window: u64, shot: Shot, now: Instant) -> bool;
    fn take_gone_shots(&mut self, now: Instant) -> Vec<u64>;
    fn clear_shots(&mut self, now: Instant);
}
```

- Produces, in `sheet/body.rs`: `pub fn shot_holder(&self) -> Option<&dyn ShotHolder>` and `pub fn shot_holder_mut(&mut self) -> Option<&mut dyn ShotHolder>` (Mission today; Workspaces from Task 5).
- Produces, in `sheet/mod.rs` (same filters as the methods they replace): `shots_open(&self) -> Option<&dyn ShotHolder>`, `shots_landed(&self, now) -> Option<&dyn ShotHolder>` (open, not closing, `motion.landed(now)` and `ready(now)`), `shot_openings(&self, now) -> Vec<u64>`, `shots_leaving_until(&self) -> Option<Instant>`, `shot_holders_mut(&mut self) -> impl Iterator<Item = &mut dyn ShotHolder>`, and `shots_body_mut(&mut self) -> Option<&mut dyn ShotHolder>` (the open, not closing one).
- `island/mission_shots.rs` keeps every public name (`ShotOrder`, `ShotSettle`, `ShotTextures`, `settle_window_shots`, `sync_window_shots`, `take_shot_orders`, `wants_shot`, `window_shot`, `drop_window_shots`) and its rules; only its reads go through the holder family. Its `//!` head names both menus.

- [ ] **Step 1: Write the failing tests** (`sheet/mod.rs` tests, with a bare mission body as `bare_open` builds one):

```rust
#[test] fn the_open_mission_control_is_a_shot_holder()       // shots_open().map(|h| h.opening()) == Some(body's opening)
#[test] fn a_holder_that_is_not_ready_is_not_landed()          // a fake holder body with ready false: shots_landed None
#[test] fn openings_are_process_unique_from_one()              // two next_opening() differ and are > 0
```

  Every test of `island/tests/mission.rs` (the CEL-D-023 lifecycle) passes unchanged.
- [ ] **Step 2: Run them and see them fail.** `cargo test -p celestina --locked sheet::tests`. Expected: FAIL.
- [ ] **Step 3: Implement.** A pure rename where a holder method mirrors a mission method; no behaviour changes.
- [ ] **Step 4: Run** the fast checks. Expected: pass.
- [ ] **Step 5: Commit:** `celestina-maintenance: Let the window pictures serve any menu body that draws them`.

### Task 5: the list unfolds a row

**Files:**
- Modify: `celestina/src/island/workspaces.rs` (`workspace_windows`; tests)
- Modify: `celestina/src/sheet/workspaces.rs` (constants, keys, `Unfolded`, `list_size_with`, `workspaces_view` with the unfolded row; tests)
- Modify: `celestina/src/sheet/body.rs` (`WorkspacesBody`: the unfold, the rows' blur, the pictures, hover, the titles' cut, `ShotHolder`, the `SheetBody` arms: `size`, `sync`, `takes_escape`, `follows_height`, `paint`, `is_animating`, `shot_holder*`)

**Interfaces:**
- Consumes: Task 2's `spread`, `Place`, `CARD_W`, `CARD_H`; Task 3's `Unfold`, `RowBlurs`, `paint_rows_and_card`, `CardPaint`; Task 4's `ShotHolder`, `next_opening`; `sheet::mission::{Shot, Shots}`; `island::workspaces::MissionWindow`; `launcher::view::fit_end`; `island::pages::activity::truncate_title`; `sheet::workspaces::window_icon`.
- Produces, in `island/workspaces.rs`: `pub fn workspace_windows(model: &NiriModel, workspace: u64) -> Vec<MissionWindow>`: `window_order` of that workspace, mapped as `mission_rows` maps (same focused rule; move that mapping into one private fn both use), not bounded (the count needs them all).
- Produces, in `sheet/workspaces.rs`:
  - `pub const WIDE_W: f32 = 780.0; pub const CARD_GAP: f32 = 4.0; pub const PILL_H: f32 = 18.0; pub const PILL_PAD: f32 = 8.0; pub const PILL_GAP: f32 = 4.0; pub const PILL_ICON: f32 = 14.0; pub const PILL_ICON_GAP: f32 = 6.0;` (`LIST_W`, `ROW_H` stay).
  - Keys: `item_key(id)` `"ws-item"` (the column holding a row and, open, its card), `card_key(id)` `"ws-card"`, `card_content_key(id)` `"ws-card-in"`, `count_key(id)` `"ws-count"`, `tile_key(window)` `"ws-win"`, `picture_key(window)` `"ws-pic"`, `shot_key(window)` `"ws-shot"`, `shot_over_key(window)` `"ws-shot-over"`, `pill_key(window)` `"ws-pill"`, `pill_title_key(window)` `"ws-pill-title"`. `row_key(id)` stays the header row: its click and focus are today's.
  - `pub fn list_size_with(rows: usize, card: Option<f32>) -> (f32, f32)`: `card` is the card's box height now; without it `list_size(rows)`; with it width `LIST_W + (WIDE_W - LIST_W) * (h / CARD_H)` (h may pass `CARD_H` in the overshoot) and height `list_size(rows).1 + CARD_GAP + h`. Six rows and a full card: `(780, 638)`.
  - `pub struct Unfolded<'a> { pub workspace: u64, pub count: usize, pub windows: &'a [MissionWindow], pub places: &'a [Place], pub titles: &'a [String], pub box_h: f32, pub content: (f32, f32), pub hovered: Option<u64>, pub shots: &'a Shots }`
  - `pub fn workspaces_view(theme: &Theme, rows: &[Row], windows: &[Window], unfolded: Option<&Unfolded<'_>>) -> View`: today's list when `None`, node for node. With it: the list is `list_size_with(..).0` wide; every row is wrapped in its `item_key` column; the open row's header gains, after its icons, a growing spacer and the count text; under it, `CARD_GAP` lower, the card: a box `card_key`, height `box_h`, radius `theme.radius_md`, fill `Role::ControlFill`, `.clip()`, holding `card_content_key` (absolute at (0, 0), `CARD_W × CARD_H`) with one tile per place: `tile_key` column at the place's (x, y), width `rect.w`, `.interactive().focusable().ring_outside(4.0)`, radius `radius_sm`, held quiet as mission tiles are; inside it the picture box `picture_key` (`rect.w × rect.h`, radius `radius_sm`, fill `ControlFill`, `ControlHover` when hovered, the 24 px `window_icon` centred, the 1.5 `Accent` stroke when focused), with a shot the `picture` and `over` nodes of `sheet::mission::shot_views`'s pattern (absolute, `at_once`, over `ControlFill` when hovered and the stroke when focused); then, `PILL_GAP` lower, the pill `pill_key` (height `PILL_H`, padding `PILL_PAD` on the sides, radius `radius_sm`, fill `Role::Scrim`, gap `PILL_ICON_GAP`, max width `rect.w`, centred under the picture) with the 14 px icon and `pill_title_key` in `type_scale.row_secondary`, regular, `TextHi`.
- Produces, in `sheet/body.rs`, on `WorkspacesBody` (its `new` and `apply` keep their signatures and add a `model`-free input: the Island passes the windows):
  - `pub fn unfold(&mut self, workspace: u64, windows: Vec<MissionWindow>, reduced: bool, now: Instant) -> bool`: unfolds that row (another open row folds at once into it: one card at a time); `false` and nothing done when `windows` is empty or the row is not listed.
  - `pub fn fold(&mut self, now: Instant) -> bool`; `pub fn unfolded(&self) -> Option<u64>` (open, not folding).
  - `pub fn apply_unfolded(&mut self, windows: Vec<MissionWindow>, now: Instant)`: updates the open row in place (new places from `spread`, titles kept when unchanged as `MissionBody::apply` does); an empty list folds.
  - `pub fn fit(&mut self, now: Instant, measure: &mut Measure<'_>) -> bool`: cuts each pill title with `fit_end(&truncate_title(title), rect.w - 2 * PILL_PAD - PILL_ICON - PILL_ICON_GAP, ..)` in `row_secondary`; measures only after a change, as `MissionBody::fit`.
  - `pub fn take_reveal(&mut self, now: Instant) -> Option<Rect>`: while the unfold moves, and once more when it lands, the open item's rect at its target height (`item_key`'s y, height `ROW_H + CARD_GAP + CARD_H`); then `None`.
  - `pub fn target_size(&self) -> (f32, f32)`: `list_size_with(rows, Some(CARD_H))` while a row is open or opening, else `list_size(rows)`.
  - `size` follows `list_size_with` at `now` (frame by frame, `follows_height` true while the unfold moves, as `TrayOverflowBody` does); the rows other than the open one blur with `RowBlurs::set_open(open position, rows, reduced, now)`; `paint` calls `paint_rows_and_card` with the rows' looks and `CardPaint { key: card_content_key(id), clip: card's painted rect, radius: radius_md, opacity, blur }` from `Unfold::content`.
  - Input: a click or Enter on a tile → `BodyOutcome::FocusWindow(id)`; a click on a header → `FocusWorkspace` as today; `UiEvent::Escape` with a row open → fold and `Keep { changed: true }`; without → `Close`. `takes_escape()` is true while a row is open.
  - `impl ShotHolder for WorkspacesBody`: `opening` from `next_opening()` in `new`; `ready(now)` = a row open and `Unfold::landed(now)`; `wishes(dpr)` = the open row's places in order, each `(ceil(w × dpr), ceil(h × dpr))`; pictures kept by window id across folds, forgotten once the window has left the model (`take_gone_shots`).
  - Tests-only: `pub fn blur_of(&self, pos: usize, now: Instant) -> (f32, f32)`, `pub fn places(&self) -> &[Place]`, `pub fn shown_view(&self) -> View`.

- [ ] **Step 1: Write the failing tests.**

In `island/workspaces.rs`:

```rust
#[test] fn a_workspaces_windows_follow_the_list_order_unbounded()
// 70 windows on workspace 1: 70 MissionWindow in window_order; focused marked as mission_rows marks it
```

In `sheet/workspaces.rs` (helpers `row`, `win` exist; add `mwin(id, size, focused)`):

```rust
#[test] fn without_an_open_row_the_list_is_todays()            // workspaces_view(.., None) == today's view for the same rows
#[test] fn an_open_row_widens_the_list_and_counts_its_windows()
// six rows, row 1 open with 3 windows, box_h 330: root 780 wide, laid out height 638; count_key(1) text "3 ventanas"
// (copy::window_count(3)), caption, TextLo; no count on other rows; card_key(1) at y = header bottom + 4, 764 x 330, radius 12, ControlFill
#[test] fn the_width_follows_the_card()                          // list_size_with(6, Some(165.0)).0 == 510.0; Some(0.0) == 240.0
#[test] fn a_picture_waits_with_its_icon_then_shows_its_shot()
// no shot: picture_key box w x h of the place, ControlFill, icon 24 centred; with a shot: shot_key and shot_over_key absolute, at_once
#[test] fn the_focused_picture_is_outlined_and_the_hovered_one_lightens()
#[test] fn a_pill_holds_the_icon_and_the_title_under_the_picture()
// pill 18 tall, 4 below the picture, fill Scrim, radius 8, title in row_secondary TextHi, max width = picture width
#[test] fn the_count_says_the_real_total_past_twelve()            // 13 windows: 12 tiles, count copy::window_count(13)
```

In `sheet/body.rs` tests (or a `#[cfg(test)] mod` beside `WorkspacesBody`):

```rust
#[test] fn an_empty_workspace_does_not_unfold()                   // unfold(ws, vec![]) == false, unfolded() None
#[test] fn unfolding_another_row_folds_the_first()
#[test] fn the_other_rows_blur_by_distance_and_sharpen_on_fold()
// row 2 of 6 open, reduced: blur_of(p) == (blur_level(d), row_opacity(d)) with d = |p - 2|; fold: all (0, 1)
#[test] fn the_size_follows_the_unfold_frame_by_frame()          // size at t0 = (240, h0); at t0 + 350 ms = target_size(); follows_height while moving
#[test] fn reduced_motion_unfolds_at_once()
#[test] fn escape_folds_first_then_closes()
#[test] fn a_click_on_a_picture_focuses_its_window()              // BodyOutcome::FocusWindow(id)
#[test] fn the_last_window_gone_folds_the_row()                   // apply_unfolded(vec![]) folds
#[test] fn windows_update_in_place()                              // a 4th window: 2 lines, places from spread; titles of the others kept
#[test] fn the_reveal_is_the_open_item_until_it_lands()           // take_reveal Some while moving and once at landing, then None
#[test] fn pictures_are_wished_once_landed_in_device_pixels()
// ready false before landing; after: wishes(1.5) == places' (ceil(w*1.5), ceil(h*1.5)) in order
#[test] fn a_hostile_title_is_cut_and_bounded()                   // 5 MB title: pill title bounded by truncate_title, then cut
```

- [ ] **Step 2: Run them and see them fail.** `cargo test -p celestina --locked sheet::workspaces sheet::body island::workspaces`. Expected: FAIL.
- [ ] **Step 3: Implement.** Every existing `sheet/workspaces.rs` test passes with `None`.
- [ ] **Step 4: Run** the fast checks. Expected: pass.
- [ ] **Step 5: Commit:** `celestina-maintenance: Unfold a workspace's windows inside the workspaces list`.

### Task 6: the Island opens, folds and follows the unfold

**Files:**
- Modify: `celestina/src/island/sheets.rs` (the right click on a list row; Menu and Shift+F10 on a focused row; the model's windows to the open row in `apply_workspaces_sheet`; the reveal)
- Modify: `celestina/src/sheet/mod.rs` (`Sheets::reveal_body_rect`, `reveal_focus` made a caller of it; `Sheets::sync` takes the body's reveal; `workspaces_on_screen`, `workspaces_target_h`)
- Create: `celestina/src/island/tests/workspaces_unfold.rs`; add `mod workspaces_unfold;` beside `mod mission;` at the end of `celestina/src/island/mod.rs`

**Interfaces:**
- Consumes: Task 5's `WorkspacesBody::{unfold, fold, unfolded, apply_unfolded, take_reveal, target_size}`, `island::workspaces::workspace_windows`.
- Produces, in `island/sheets.rs`:
  - `fn workspaces_pointer(&mut self, ev: &InputEvent, anchor: &Anchor, now: Instant) -> Option<Vec<IslandAction>>`: with the list open, a `PointerRelease` of `BTN_RIGHT` on a row header (`sheets.body_rect(workspaces::row_key(id), anchor)`) toggles that row: open → fold; else unfold with `workspace_windows(model, id)` (nothing for an empty workspace); `Some(Vec::new())` when it was a header, `None` otherwise (the body's). Called in `sheet_input`'s `Hit::Body` arm beside `overflow_pointer`.
  - `fn workspaces_menu_key(&mut self, now: Instant) -> Vec<IslandAction>`: the focused header's row toggles the same way. `sheet_input`'s Menu/Shift+F10 arm matches `SheetKind::Workspaces` too.
  - `apply_workspaces_sheet` also passes `workspace_windows(model, open)` to `apply_unfolded` when a row is open; a row whose workspace left the output folds (the list then follows the rows as today).
- Produces, in `sheet/mod.rs`: `fn reveal_body_rect(&mut self, rect: Rect, now: Instant)` (the arithmetic of `CEL-D-028`'s `reveal_focus(&mut self, now: Instant)` on any rect; `reveal_focus` calls it with the focused node's rect, its own signature unchanged); `Sheets::sync` calls it with `take_reveal(now)` of an open workspaces body after `retarget`; `pub fn workspaces_on_screen(&self, now: Instant) -> bool` (a workspaces body open, leaving by travel, or closing, until closed: `mission_openings`' filters); `pub fn workspaces_target_h(&self) -> Option<f32>` (the open workspaces body's `target_size().1`).

- [ ] **Step 1: Write the failing tests** (`island/tests/workspaces_unfold.rs`; reuse `island/tests/mission.rs`'s helpers' pattern: `windowed()`, `set_model` through `note_model`, `click_piece(island, BTN_LEFT, t)`, `step`, a `release(island, BTN_RIGHT, x, y, t)` helper; `node_rect` in surface coordinates):

```rust
#[test] fn a_right_click_on_a_row_unfolds_it()
// list open (left click on the piece), right click on row 1's header: unfolded() == Some(ws 1), kind still Workspaces, no action
#[test] fn a_right_click_on_an_empty_row_does_nothing()
#[test] fn a_second_right_click_folds_and_another_row_takes_over()
#[test] fn the_left_click_on_a_row_still_focuses_the_workspace()  // [IslandAction::FocusWorkspace(id)], sheet closes
#[test] fn a_click_on_a_picture_focuses_its_window_and_closes()   // centre of tile_key(101): [IslandAction::FocusWindow(101)]
#[test] fn menu_and_shift_f10_unfold_the_focused_row()            // Tab to row 1, XKB_KEY_MENU: unfolded; Shift+F10: folded
#[test] fn escape_folds_then_closes()
#[test] fn the_last_window_gone_folds_and_a_removed_workspace_folds()
#[test] fn a_window_that_opens_on_the_open_row_joins_it_in_place()
#[test] fn focus_moving_moves_the_outline()
#[test] fn a_tall_list_scrolls_to_keep_the_open_row_in_view()
// twelve workspaces, row 11 unfolded on a surface of (1920, 1072) with output height 1440: after the unfold the item's rect
// lies inside the window (scroll moved); the window is no taller than 1008
#[test] fn tab_reaches_a_picture_and_enter_focuses_it()
#[test] fn the_list_and_mission_control_still_travel_into_each_other()
// list unfolded, right click on the piece: kind MissionControl on the same window; left click: the list, folded
#[test] fn the_unfolded_list_asks_its_own_pictures_once_landed()
// FakeTextures as in mission.rs: no Shoot before the unfold lands; then one Shoot with the open row's windows in order;
// fold and unfold again: no new Shoot; travel to mission control: End for the list's opening
```

- [ ] **Step 2: Run them and see them fail.** `cargo test -p celestina --locked island::tests::workspaces_unfold`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the fast checks. Expected: pass; every `island::tests::mission` and `island::tests::tray_overflow` test unchanged.
- [ ] **Step 5: Commit:** `celestina-maintenance: Unfold a row of the workspaces list from a right click or the menu keys`.

### Task 7: the surface grows while the list needs it

**Files:**
- Modify: `celestina/src/island/state.rs` (`BASE_SURFACE_H`, `LIST_ROOM_SHARE`, `SURFACE_SLACK`)
- Modify: `celestina/src/sheet/geometry.rs` (`surface_for`; tests)
- Modify: `celestina/src/island/mod.rs` (`set_output_height`, `surface_height`, `page_room` keeps the base height)
- Modify: `celestina/src/island/sheets.rs` (`live_anchor`'s surface per kind; the tray overflow's room on the base height)
- Modify: `celestina/src/app.rs` (`SURFACE_SIZE` from `BASE_SURFACE_H`; `Slot::asked_h`; the Island's output height on `Added`/`Changed`; the request after an Island frame, input and niri message; the catcher's band)
- Modify: `celestina/src/catcher.rs` (`region_for(size, band)`)

**Interfaces:**
- Consumes: Task 1's `SurfaceCtl::set_layer_size`; Task 6's `Sheets::{workspaces_on_screen, workspaces_target_h}`.
- Produces:
  - `island/state.rs`: `pub const BASE_SURFACE_H: f32 = 560.0; pub const LIST_ROOM_SHARE: f32 = 0.7; pub const SURFACE_SLACK: f32 = 50.0;`
  - `sheet/geometry.rs`: `pub fn surface_for(list_h: f32, output_h: f32) -> f32`: `BASE_SURFACE_H` when `output_h` is not finite or ≤ 0 or `list_h` is not finite; else `max(BASE_SURFACE_H, ceil(WINDOW_TOP + min(list_h + SURFACE_SLACK, floor(LIST_ROOM_SHARE * output_h)) + PAGE_MARGIN))`.
  - `island/mod.rs`: `pub fn set_output_height(&mut self, logical_h: u32)`; `pub fn surface_height(&mut self, now: Instant) -> u32`: while `sheets.workspaces_on_screen(now)`, the largest of the height kept for this opening and `surface_for(target, output_h)`, kept; once no list is on screen, `BASE_SURFACE_H` and the kept height forgotten. `page_room(size)` clamps its height to `BASE_SURFACE_H`.
  - `island/sheets.rs`: `live_anchor` gives the live `self.size` as `Anchor::surface` while the sheet kind is `Workspaces`, and `(self.size.0, self.size.1.min(BASE_SURFACE_H))` for every other kind; `open_tray_overflow_sheet` uses `max_height((w, min(h, BASE_SURFACE_H)))`.
  - `app.rs`: `fn island_size_request(asked_h: u32, wanted_h: u32, width: u32) -> Option<(u32, u32)>` (pure: `Some((width, wanted_h))` when they differ and `wanted_h > 0`); `Slot { .., asked_h: u32 }` (starts at `SURFACE_SIZE.1`); after `island.frame(..)`, after the Island's input and after `Message::Niri` reaches an Island, `island.surface_height(now)` goes through `island_size_request` to `set_layer_size`, and the slot's catcher (if any) is redrawn when `asked_h` changed. `OutputEvent::Added` and `Changed` call `set_output_height(info.logical_size.1)`.
  - `catcher.rs`: `pub fn region_for(size: (f32, f32), band: f32) -> Vec<Rect>` (`input_region(size, band)`); the app passes the Island's `asked_h`.

- [ ] **Step 1: Write the failing tests.**

```rust
// sheet/geometry.rs
#[test] fn the_surface_grows_only_past_its_room()
// surface_for(400.0, 1440.0) == 560; (638.0, 1440.0) == 752; (1200.0, 1440.0) == 1072; (900.0, 1080.0) == 820;
// (638.0, 0.0) == 560; (f32::NAN, 1440.0) == 560; (638.0, f32::INFINITY) == 560
// island/tests/workspaces_unfold.rs
#[test] fn the_surface_asks_for_the_lists_height_and_keeps_it_until_it_closes()
// output height 1440, six rows: surface_height 560 with the list folded; unfold row 1: 752; fold: still 752;
// close the list: 752 until its close motion ends, then 560
#[test] fn the_surface_stops_at_seventy_percent_and_the_list_scrolls()   // twelve rows unfolded: 1072; window h 1008; body_overflows
#[test] fn another_menu_never_uses_the_grown_room()
// surface (1920, 1072): mission control with six tall rows is no taller than 496; the Island's page room stays 560-based
#[test] fn without_an_output_height_nothing_grows()                       // set_output_height never called: 560 throughout
// app.rs tests
#[test] fn a_new_height_is_asked_once()
// island_size_request(560, 752, 2560) == Some((2560, 752)); (752, 752, 2560) None; (752, 0, 2560) None
// catcher.rs tests
#[test] fn the_catcher_starts_under_the_islands_live_height()
// region_for((2560.0, 1440.0), 1072.0) == [Rect { x: 0, y: 1072, w: 2560, h: 368 }]; band 1440 or more: empty
```

- [ ] **Step 2: Run them and see them fail.** `cargo test -p celestina --locked geometry catcher workspaces_unfold app::tests`. Expected: FAIL.
- [ ] **Step 3: Implement.** The exclusive zone is not touched anywhere.
- [ ] **Step 4: Run** the fast checks. Expected: pass, the existing `island_shape` tests unchanged (`(640, 560)` stays the created size).
- [ ] **Step 5: Commit:** `celestina-maintenance: Grow the bar's surface while the workspaces list needs the room`.

### Task 8: nest shots, smoke, validation and evidence

**Files:**
- Modify: `celestina/VALIDATION.md`, the evidence record; `celestina/README.md` only if `rg -n -i "workspaces list|right click" celestina/README.md` finds the list's gestures described
- Create: `/home/toni/.cache/cel-d-027-nest/probe.sh` (replaces the copied one); shots under `celestina/docs/evidence/2026-11-29-cel-d-027-workspace-unfold/`

- [ ] **Build** in the private target from the worktree's `celestina/`: `cargo build --release --locked --bin celestina`, `-p celestina-lock -p celestina-lock-verify`, `--example fake-mpris-player`, `--offline --example fake_system_bus`.
- [ ] **Smoke** (no nest of this session alive): `timeout -k 60 2700 sh scripts/smoke.sh --binary ~/.cache/cel-d-027-tgt/release/celestina --only bar,overview` in the background with a status file. Expected: `smoke: OK (only: ...)`.
- [ ] **Nest probe** at scale 1.5 and then 1.0 (`run.sh 1.5 s15`, `run.sh 1.0 s10`, each under `timeout -k 60 2700`): the kit's colour windows reproduce the preview's case (workspace 1: three windows of tile sizes near 1420 × 1008, 896 × 976 and 1100 × 690, one focused; workspace 2: one; workspaces 3 to 6 empty; use `act` to size them). Shots, each read after it is taken:
  1. the list folded and row 1 unfolded, beside the preview's default state; the count, the card's corners, the pill and the outline at 4x crops;
  2. a hovered picture; the keyboard ring on a picture (Tab);
  3. the unfold mid-way (burst over 0.4 s) and the fold;
  4. row 2 unfolded: the far rows blurred, the near one almost sharp;
  5. seven windows (three lines) and thirteen (twelve pictures, count 13);
  6. a click on a picture of workspace 2 focuses it and closes the list;
  7. the last window of the open row closed: it folds;
  8. twelve workspaces on a nest about 1080 logical px tall: the list stops at 70 % and scrolls with the open row in view;
  9. the surface: `layers` before, open, after; a click in the grown band outside the list closes it; the bar band unchanged across the resize;
  10. pictures: the open row's tiles show their windows' colours; a window opened with the row open gets one.
  Record each as seen or not seen; the shell's log holds no title and no pixel.
- [ ] **`VAL-CEL-D-027`** at the end of `VALIDATION.md`, `## VAL-CEL-D-027 — A workspace unfolds in the workspaces list`: status pending; requires the deployed shell after the landing, the `workspaces` piece in the bar and windows on two or more workspaces of one output. Procedure: (1) open the list, right-click a row with windows; (2) right-click it again, then Escape, then another row; (3) right-click an empty workspace's row; (4) Tab to a row, press Menu, then Shift+F10; Tab to a picture and press Enter; (5) with a row open, open and close windows on it until none is left; (6) open it on the 4K with enough workspaces that it scrolls; (7) click outside. Pass: the list widens to 780 and the row's card shows its windows' pictures, sized as on screen, the same arrangement each time; the near row is almost sharp and the far ones blurred, never hidden while there is room; the count is the real total; a click on a picture focuses that window and closes the list; an empty row does nothing; the row folds when its last window goes; the list grows up to 70 % of the screen and keeps the open row in view; the bar never jumps and windows never move when the list grows or shrinks.
- [ ] A `**Note:**` on `VAL-CEL-D-005`: since `CEL-D-027` a right click on a row of the list unfolds it; the left click is unchanged.
- [ ] **Guards** from the repository root: `bash scripts/check-architecture-contract.sh`, `bash scripts/check-documentation-contract.sh`, `python3 scripts/check-language-contract.py`. Expected: exit 0 each.
- [ ] Fill the evidence (commands and exits, the spike's numbers, the shots beside the preview, the deviations, what was not run: the live session, real application pictures, two monitors, touch, AT-SPI); `stop-slop` on the evidence and `VALIDATION.md` text; commit `celestina-maintenance: Add the CEL-D-027 evidence and VAL-CEL-D-027`. Show the author the shots.

## After the tasks

- [ ] `/simplify` on the code, in the session, without subagents; the fast checks again.
- [ ] Final review `CEL-D-027.R`: a model other than every implementer (Fable), high reasoning, `/code-review` on `origin/main...unit/celestina/CEL-D-027`, against this plan, the spec and the preview. At most 2 rounds; the second reads only the fixes.
- [ ] Delivery note `entrega-CEL-D-027.md` in the session's notes folder, outside the repository: branches, HEADs, checks run, the spike's verdict, what was not verified, what waits for the author.
- [ ] Landing only with the author's word, after the documents branch `suite CEL-TRACKS-DOCS-16`: `python3 scripts/land-unit.py unit/celestina/CEL-D-027 --kind milestone --summary "Unfold a workspace in the workspaces list: a right click on a row widens the list and shows that workspace's windows as pictures arranged as macOS does, the other rows blurred by distance; the bar's surface grows while the list needs it (the author's request of 2026-11-29; workspace unfold preview version 3, approved 2026-11-29)"` (full smoke: no `--smoke`).

## Known limits (accept or reject at approval)

- While a window opens, closes or travels, its body is painted through one blurred layer; `Painter::blurred` inside another blurred layer paints flat, so the rows' blur and the pictures' blur-in show sharp for those 350 ms, as the tray's card already does.
- The pictures are still frames taken once per window per opening (CEL-D-023); a window that changes while the list is open keeps its first picture.
- On a nest or output that never reports its logical height, the list does not grow past 496 px; it scrolls.

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Why |
|---|---|---|---|
| Task 0 | this session | n/a | Dependency check, ledger row, stub, kit copy |
| Task 1 | Opus | high | Wayland configure timing, a go/no-go call on nest evidence |
| Task 2 | Sonnet | medium | Pure arithmetic with pinned values |
| Task 3 | Opus | medium | Refactor of a file another session owns; behaviour must not move |
| Task 4 | Opus | medium | The picture lifecycle's traps (CEL-D-023), a trait over two bodies |
| Task 5 | Sonnet | medium | A body modelled on `TrayOverflowBody` and `MissionBody`, pinned views |
| Task 6 | Sonnet | medium | Island wiring on existing patterns, tests given |
| Task 7 | Opus | medium | Surface size, catcher stacking and anchors across kinds |
| Task 8 | Sonnet | medium | Guarded nest shots, smoke and documents from the known kit |
| `/simplify` | this session | n/a | In session, no subagents |
| Final review | Fable | high | `/code-review`, a model different from every implementer; at most 2 rounds |
