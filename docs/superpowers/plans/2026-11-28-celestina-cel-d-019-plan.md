# CEL-D-019 Implementation Plan: the corner of minimized windows (Melibea M13-C)

> Written outside the repository on 2026-11-28 and approved by the author that
> day. Committed by `CEL-TRACKS-DOCS-13` of TRK-1. The last section, "The
> author's answers", wins over any earlier line it touches (the fork's state, the
> nest compositor and the landing condition).

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Minimized windows leave the bar and live in a layer surface in the bottom-left corner of every output: a 48 px concave scale at rest, a 156 px blur-only radial with every window on one arc when the pointer reaches it or a window is dragged; a click restores, the wheel turns the arc.

**Architecture:** A new product module `celestina/src/corner/` owns one layer surface per output (`celestina-corner`, Top, bottom-left, 220×220). It paints with the `Painter` directly (no view tree: plates change size while they move, which the toolkit does not animate), keeps its own hit testing, and sets blur and input regions as rect bands of the painted shapes. The window list is the `Bubbles` state the bar piece reads today. The three niri move events are parsed by hand in the stream worker and reach the loop as their own message. The bar piece `bubbles` is deleted.

**Tech Stack:** Rust; `celestina-wayland` (layer shell, regions), `celestina-paint` (`ShapePath`, `slices_of_path`, femtovg), `celestina-ui::anim::Animated`, `serde_json`; `niri-ipc` stays `=26.4.0`.

**Spec:** [the corner of minimized windows](../specs/2026-11-28-celestina-corner-bubbles-design.md), the Celestina part of the Melibea design of the same date. Approved preview: `/home/toni/CODIGO/previews/2026-11-27-drag-to-bubble/index.html` (version 9; look approved 2026-11-27/28, design 2026-11-28), artifact <https://claude.ai/artifact/Dz9jPoo1gqZSpGWMTQ8Siy>. Glass reference: the nested captures in `/home/toni/CODIGO/previews/2026-11-27-drag-to-bubble/nest/` (copy `rest-wall.png`, `open-wall.png`, `rest-text.png`, `open-text.png` into `celestina/docs/evidence/2026-11-28-cel-d-019/` in Task 9). Layer Top is the author's decision of 2026-11-28. Throwaway prototype (reference only, never merged): worktree `/home/toni/CODIGO/CELESTINA.worktrees/spike-m13-corner`, `celestina/src/spike_corner.rs`.

**Branch:** `unit/celestina/CEL-D-019`, opened with `scripts/worktree.sh open celestina CEL-D-019`. Kind `milestone`. Size: ordinary and large; it touches `celestina/scripts/` (sensitive path), so at most three review rounds. Executed in a session of its own.

## Global Constraints

- All sizes are logical px. The surface is 220×220; its local origin is its top-left; **C = (0, 220)** is the screen's bottom-left vertex.
- Namespace `celestina-corner`; `Layer::Top`; `Anchoring::BottomLeft`; `exclusive_zone: -1`; `KeyboardInteractivity::None`.
- Rest: the scale is the part of the 48 px square at C outside the circle of radius 48 centred on the square's inner corner (48, 172). Filled `Role::ControlFill`, blurred, no frame. Shown only while `Bubbles::has_windows()`.
- Open: quarter disc of radius 156 around C. Background is the compositor's blur only: no tint, no grain, no border. Blur fades in the compositor (`falloff-inner 94`, `falloff-outer 156`); the shell only sends the region.
- Arc radius 120. Slot table, angle from the bottom edge: main 45° (plate 40, icon 28); ±1 at 64°/26°; ±2 at 80°/10° (plate 28, icon 20); parking slots ±3 at 96°/−6° (hidden). Slot centre = `(120·cos a, 220 − 120·sin a)`. Main plate rect = (64.85, 115.15, 40, 40), which is the fork's `anchor x=65 y=-105 width=40 height=40`.
- Plates are `Role::ControlFill` discs; hover `Role::ControlHover`, pressed `Role::ControlPressed` with the plate at 0.96 scale. A window without an icon shows its initial, as the bar piece does today.
- Order never changes. Offset of item `i` with main index `m` over `n` items: `k = (i − m) mod n; if k > n/2 { k −= n }`. Shown when `|k| ≤ 2`. No "+N".
- Wheel: `vertical > 0` makes the next item of the list the main one, `< 0` the previous; circular; ignored with fewer than two windows, during a drag, and outside radius 176.
- Open when the pointer enters the rest input region (the scale). Close when it leaves radius 176 (156 + 20) or the surface. On open the main one is the list's last window (Task 0 confirms the list is oldest first).
- Click on a visible plate: restore that window with the plate's current rect in output-local coordinates: `(x, y + output_logical_height − 220, w, h)`.
- Drag: `InteractiveMoveStarted`/`Changed` open the radial on the event's `output` and close it on any other; the main slot shows the moved window's icon at 45 % opacity, 85 % when `in_zone`; the existing windows shift to the side slots; the ghost takes no input. `InteractiveMoveEnded` removes the ghost; the list is still Melibea's alone (the shell never minimizes).
- Motion: plate position and size 200 ms `ONE_UI`; plate opacity 200 ms linear; hover fill 100 ms; radial radius 0→156 in 350 ms `ONE_UI`, back in 200 ms; scale in/out 200 ms opacity with 0.4→1 scale about C in 350 ms. Reduced motion: spatial motion instant (`Reduced::spatial`).
- No blur (`!cx.blur_available`: stock compositor, `--no-blur`): the open quarter disc is painted with `Painter::haze_path` (the opaque fallback). The scale needs nothing extra.
- Zero frames at rest: no `request_redraw`/`redraw_after` while nothing animates, in every state (no windows, rest, open and still).
- `duties.bubbles` off, or link not `Live`: no corner drawn, empty regions, move events ignored.
- Accessible names as today: `copy::bubble_restore(&title)`; the ghost has none. No tooltips, no keyboard path (`Mod+B K` and the restore bind stay).
- Product copy only in `src/copy.rs`; everything else English. No `unwrap`/`expect`/`panic!` in production, no `unsafe`, no new dependency.
- Never touch `src/lock`, `src/polkit`, `.githooks`, any `AGENTS.md`, `docs/contracts|governance|standards`. `celestina/scripts/` is touched only in Task 8.
- Nested runs only through the guarded kit (`scripts/nest-run.sh`, `smoke.sh`), `env -i`, `CELESTINA_DDC=0`, `CELESTINA_BACKLIGHT=0`, a private Cargo target, one nest at a time, `timeout -k 60 2700` (never `-s KILL`, never `pkill` by name). Never run a `celestina` binary or `niri msg` from the agent's own shell.
- M13 niri for nests: `CELESTINA_NEST_NIRI=$HOME/.cache/m13-niri-tgt/release/niri` (fork branch `m13d-pull-and-travel`, tip `6a6534e8`). The installed `~/.local/lib/celestina/niri` has no M13.

## Deviations from the preview, decided here (author may overturn)

1. The preview grows the radial to 166 px while a drag is in the zone. The fork's falloff is fixed at 94/156, so the radial stays 156.
2. The preview opens inside a 58 px square; the design says "enters the scale". The plan follows the design.
3. While the radial grows, the blur region is a quarter disc of the animated radius; below 94 px its edge is hard for a few frames. Task 9 checks it in the nest; if it reads badly, send the full region at once and animate nothing.

## Review Focus

1. **The list changes while open** (a window restored by `Mod+B`, closed, or Melibea lost): the main one falls back to the last window, no plate keeps a dead id, an empty list closes the radial. Tests in Tasks 3 and 5.
2. **A subscription that starts mid-move, and an `Ended` without `Started`** (fork hand-over): no ghost is left; `Changed` without `Started` opens as `Started` would. Test in Task 5.
3. **The niri stream drops during a drag:** the ghost and the forced open go with the session. Tests in Tasks 4 and 5.
4. **An output that goes away or is unknown** (`output` may name one just disconnected): its corner is forgotten, the event is ignored, nothing is created. Test in Task 5 and Task 6.
5. **Hostile event text:** a move line with a missing field, a wrong type, a 5 MB output name or extra fields never ends the session and never panics; it is skipped like any unknown line. Test in Task 4.

---

### Task 0 (controller): open the unit

- [ ] `scripts/worktree.sh open celestina CEL-D-019` from the canonical checkout (needs `CEL-TRACKS-DOCS-13` landed, so the row's plan link resolves).
- [ ] Add the ledger row after `CEL-D-018` in `celestina/docs/plans/active/2026-11-25-cel-tracks.md`: unit `CEL-D-019`, prefix `celestina:`, status `active`, areas `celestina/src/corner`, `celestina/src/providers/niri.rs`, `celestina/src/pieces`, `celestina/scripts`, `celestina/docs/decisions/0003-no-dock.md`; intended change: "Replace the bar's bubbles with a corner of minimized windows: a concave scale in the bottom-left corner of every output opens into a blur-only radial with every window on one arc; a click restores, the wheel turns the arc, and a dragged window shows where it will land (Melibea M13; the author's request of 2026-11-27; drag-to-bubble preview version 9 approved 2026-11-28; `[plan](../../../../docs/superpowers/plans/2026-11-28-celestina-cel-d-019-plan.md)`)"; validation `VAL-CEL-D-019`.
- [ ] Evidence stub `celestina/docs/evidence/2026-11-28-cel-d-019-corner-bubbles.md` (Date, Scope, Environment, Artifact, Preview with the approval dates, Procedure, Result, Limits).
- [ ] Read `/home/toni/CODIGO/MELIBEA/src` for where the projection is ordered and record in the evidence whether the newest minimized window is last. If it is first, the "main on open" rule of Task 3 uses index 0; say so in the evidence.
- [ ] Baseline: from `celestina/`, `cargo test --workspace --locked` passes before any edit.

### Task 1: toolkit seams

**Files:** Modify `celestina/crates/celestina-wayland/src/runtime.rs` (`Anchoring`, `Anchoring::request`); `celestina/crates/celestina-paint/src/painter.rs`.

**Produces:**
- `Anchoring::BottomLeft` → `(Anchor::BOTTOM | Anchor::LEFT, size)`.
- `pub fn Painter::fill_path(&mut self, path: &ShapePath, color: Color)`: fills non-zero through the existing `backend.fill_path`.

- [ ] Test (beside the existing `Anchoring::request` tests; add the module if there is none): `assert_eq!(Anchoring::BottomLeft.request((220, 220)), (Anchor::BOTTOM | Anchor::LEFT, (220, 220)))`. Run `cargo test -p celestina-wayland anchoring` → FAIL (no variant).
- [ ] Add the variant and the arm. Run → PASS.
- [ ] Add `Painter::fill_path` with a doc line; test it the way `haze_path_uses_the_same_plan_as_haze` tests its sibling if the backend can be observed there, otherwise a doc test is not needed and Task 6's frame test covers it. `cargo test -p celestina-paint` → PASS.
- [ ] Commit: `celestina-milestone: Add the bottom-left anchoring and a plain path fill to the toolkit`.

### Task 2: geometry (pure)

**Files:** Create `celestina/src/corner/geometry.rs`, `celestina/src/corner/mod.rs` (only `pub mod geometry;` for now); modify `celestina/src/lib.rs` (`pub mod corner;`). Each new file starts with a `//!` line.

**Produces:**
```rust
pub const SIDE: f32 = 220.0;
pub const REST: f32 = 48.0;
pub const OPEN_RADIUS: f32 = 156.0;
pub const ARC_RADIUS: f32 = 120.0;
pub const CLOSE_RADIUS: f32 = 176.0;
pub const BAND: f32 = 2.0;
/// Distance from C of a point in surface coordinates.
pub fn distance(x: f32, y: f32) -> f32;
pub fn quarter_disc(radius: f32) -> ShapePath;   // prototype's shape
pub fn concave_scale(side: f32) -> ShapePath;    // prototype's shape
pub struct Slot { pub angle: f32, pub plate: f32, pub icon: f32, pub alpha: f32 }
/// The slot at fractional offset `k`, clamped to −3..=3.
pub fn slot(k: f32) -> Slot;
/// The plate's square, centred on the arc, for `slot`.
pub fn plate_rect(slot: &Slot) -> Rect;
pub fn icon_rect(slot: &Slot) -> Rect;
pub fn in_scale(x: f32, y: f32) -> bool;         // inside the rest shape
pub fn regions(path: &ShapePath) -> Vec<Rect>;   // slices_of_path(path, BAND)
pub fn output_local(rect: Rect, output_height: f32) -> Rect;
```
`slot(k)`: angle is piecewise linear through (−3, −6), (−2, 10), (−1, 26), (0, 45), (1, 64), (2, 80), (3, 96); `plate = 28 + 12·max(0, 1 − |k|)`; `icon = 20 + 8·max(0, 1 − |k|)`; `alpha = clamp(3 − |k|, 0, 1)`. A non-finite `k` counts as 3 (hidden).

- [ ] Tests (`geometry::tests`), written first:
  - `slots_match_the_approved_table`: for k in −2..=2 the (angle, plate, icon) are (10, 28, 20), (26, 28, 20), (45, 40, 28), (64, 28, 20), (80, 28, 20) and alpha is 1; at ±3 alpha is 0.
  - `the_main_plate_is_the_forks_anchor`: `plate_rect(&slot(0.0))` is within 0.2 px of (64.85, 115.15, 40, 40), and `output_local(that, 1440.0).y` is within 0.2 of 1335.15.
  - `a_half_way_slot_is_between_its_neighbours`: `slot(0.5)` has angle 54.5, plate 34, icon 24.
  - `the_scale_tapers_to_the_edges`: `in_scale(1.0, 219.0)`, `in_scale(10.0, 210.0)`; not `in_scale(30.0, 190.0)` (inside the circle), not `in_scale(49.0, 219.0)`.
  - `regions_cover_the_shapes`: `regions(&quarter_disc(156.0))` is non-empty, every rect lies inside (0..=157, 63..=220), and the union's lowest band reaches x ≥ 155; `regions(&concave_scale(48.0))` lies inside the 49 px square at C.
  - `non_finite_input_is_safe`: `slot(f32::NAN).alpha == 0.0`; `distance(f32::NAN, 0.0)` is not less than any radius.
- [ ] Run `cargo test -p celestina corner::geometry` → FAIL; implement; → PASS.
- [ ] Commit: `celestina-milestone: Add the corner's geometry`.

### Task 3: the carousel (pure)

**Files:** Create `celestina/src/corner/carousel.rs`; modify `corner/mod.rs`.

**Produces:**
```rust
/// An item of the arc: a minimized window, or the window being dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Item { Window(u64), Ghost(u64) }
#[derive(Debug, Default)]
pub struct Carousel { chosen: Option<u64> }   // the main window the wheel chose
impl Carousel {
    /// The arc's items in order: `windows`, then the ghost if any.
    pub fn items(windows: &[u64], ghost: Option<u64>) -> Vec<Item>;
    /// The main item: the ghost if any; else the chosen window if it is
    /// still listed; else the last window.
    pub fn main(&self, windows: &[u64], ghost: Option<u64>) -> Option<Item>;
    /// Offset of every item from the main one (the rule in Global Constraints).
    pub fn offsets(&self, windows: &[u64], ghost: Option<u64>) -> Vec<(Item, i32)>;
    /// One wheel step; `forward` is `vertical > 0`. False when nothing changed.
    pub fn step(&mut self, windows: &[u64], forward: bool) -> bool;
    /// Forgets a chosen window that is no longer listed, and the choice
    /// altogether when the radial closes (`reset`).
    pub fn reconcile(&mut self, windows: &[u64]);
    pub fn reset(&mut self);
}
```
A ghost whose id is also in `windows` (the projection arrived before `Ended`) is dropped from `items`.

- [ ] Tests first (`carousel::tests`):
  - `the_last_window_is_main_on_open`: windows [1,2,3] → offsets [(W1,−2),(W2,−1),(W3,0)].
  - `offsets_wrap_past_half`: windows 1..=7, main 7 → W1..W3 at 1,2,3; W4..W6 at −3,−2,−1 (so exactly five have `|k| ≤ 2`).
  - `two_windows_sit_at_zero_and_one`: [1,2] → [(W1,1),(W2,0)].
  - `a_step_moves_the_main_without_reordering`: [1,2,3], `step(forward)` → main W1 (wraps), again → W2; `step(false)` back to W1; `items` order unchanged throughout.
  - `a_step_needs_two_windows`: one window → `step` returns false.
  - `the_ghost_is_main_and_the_windows_shift`: [1,2,3] + ghost 9 → items [W1,W2,W3,G9], main index 3, n = 4 → W1 at 1, W2 at 2, W3 at −1, G9 at 0.
  - `a_vanished_choice_falls_back_to_the_last`: choose W1, then windows [2,3] → after `reconcile`, main W3. (Review Focus 1.)
  - `a_ghost_already_minimized_is_not_doubled`: windows [1,9], ghost 9 → items [W1,W9].
  - `no_items_no_main`: empty → `main` is `None`, `offsets` empty.
- [ ] `cargo test -p celestina corner::carousel` → FAIL; implement; → PASS.
- [ ] Commit: `celestina-milestone: Add the corner's carousel`.

### Task 4: niri move events

**Files:** Create `celestina/src/providers/niri_move.rs`; modify `celestina/src/providers/mod.rs`, `celestina/src/providers/niri.rs` (`spawn`, `stream_worker`, `session`, their tests), `celestina/src/message.rs`.

**Produces:**
```rust
// providers/niri_move.rs
pub const MAX_OUTPUT_NAME: usize = 64;
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MoveEvent {
    Started { window: u64, output: String, in_zone: bool },
    Changed { window: u64, output: String, in_zone: bool },
    Ended { window: u64, minimized: bool },
    /// The stream ended while a move was in flight (made by the worker).
    Lost,
}
/// `Some` for a well-formed line of one of the three variants, else `None`.
pub fn parse_move_event(line: &str) -> Option<MoveEvent>;
// message.rs
Message::NiriMove(MoveEvent)
```
Wire format (fork hand-over, exact): `{"InteractiveMoveStarted":{"window":7,"output":"DP-1","in_zone":false}}`, `{"InteractiveMoveChanged":{"window":7,"output":"DP-1","in_zone":true}}`, `{"InteractiveMoveEnded":{"window":7,"minimized":true}}`. Decode with private `#[derive(Deserialize)]` structs and `serde_json`; unknown extra fields are accepted (the fork may add some); an `output` longer than `MAX_OUTPUT_NAME` chars, a missing field or a wrong type gives `None`.

In `session`, the `Ok(None)` branch of `parse_event` first tries `parse_move_event(text)`: on `Some`, the event is published at once (not coalesced) and nothing is logged; on `None` the existing skip log runs. The worker's `publish` closure becomes a sink over
`pub enum StreamNews { Model(NiriModel), Move(MoveEvent) }`; `spawn` maps it to `Message::Niri` / `Message::NiriMove`. The session remembers whether a move is in flight (`Started`/`Changed` seen, no `Ended`); when it ends for any reason with one in flight, `stream_worker` publishes `MoveEvent::Lost` before the empty model.

- [ ] Tests first:
  - `niri_move::tests::the_three_lines_decode` (the three lines above → the three values).
  - `…::extra_fields_are_accepted`; `…::hostile_lines_are_refused` (missing `in_zone`; `"window":"7"`; `"output":7`; an output of 5 MiB; `{"InteractiveMoveStarted":null}`; a truncated line; another variant name) → all `None`, no panic. (Review Focus 5.)
  - In `niri.rs` tests, beside `a_session_skips_unknown_events_and_flushes_the_last_burst`: `a_session_publishes_move_events_in_order_and_does_not_log_them` (lines Started, Changed, Ended → three `StreamNews::Move`, `SkipLog` empty) and `a_session_that_ends_mid_move_publishes_lost` (Started then the socket closes → `Move(Lost)` then the empty model). (Review Focus 3.)
  - `unknown_events_are_skipped_not_fatal` still passes with `MinimizedWindowsChanged`.
- [ ] `cargo test -p celestina providers::niri` → FAIL; implement; → PASS.
- [ ] Update the `//!` head of `niri.rs` (the paragraph on events newer than niri-ipc 26.4.0).
- [ ] Commit: `celestina-milestone: Read niri's interactive move events`.

### Task 5: the corner's state (pure)

**Files:** Create `celestina/src/corner/state.rs`; modify `corner/mod.rs`. Move `initial` and `title` from `celestina/src/pieces/bubbles.rs` to `corner/state.rs` as `pub(crate)` (the piece keeps importing them until Task 7 deletes it), with their two tests (`the_icon_comes_from_the_icon_name_else_the_initial`, `hostile_titles_stay_bounded`) rewritten against the new home.

**Produces:**
```rust
pub struct Drag { pub window: u64, pub in_zone: bool, pub icon: Option<String> }
pub enum Effect { Redraw, Restore { window_id: u64, plate: Rect } }
/// One output's corner: what is shown and how it moves. No Wayland, no paint.
pub struct Corner { /* open, hovered: Option<Item>, pressed: Option<Item>,
                      drag: Option<Drag>, carousel: Carousel,
                      radius: Animated, scale: Animated,
                      plates: Vec<Plate> (item, pos: Animated, alpha: Animated, hover: Animated) */ }
pub struct Plate { pub item: Item, pub rect: Rect, pub icon_rect: Rect, pub alpha: f32,
                   pub fill: PlateFill /* Rest | Hover(f32) | Pressed */, pub scale: f32 }
pub struct Picture { pub scale_alpha: f32, pub scale_size: f32, pub radius: f32, pub plates: Vec<Plate> }
impl Corner {
    pub fn new() -> Corner;
    /// The projection or the duty changed. `windows` is empty unless live and on.
    pub fn set_windows(&mut self, windows: &[u64], now: Instant, reduced: Reduced) -> bool;
    pub fn pointer(&mut self, ev: &InputEvent, windows: &[u64], now: Instant, reduced: Reduced) -> Vec<Effect>;
    /// A move event already known to be for this output (`Some(drag)`) or
    /// for another one / ended / lost (`None`).
    pub fn set_drag(&mut self, drag: Option<Drag>, windows: &[u64], now: Instant, reduced: Reduced) -> bool;
    pub fn picture(&self, now: Instant) -> Picture;
    pub fn is_open(&self) -> bool;          // by pointer or by drag
    pub fn is_animating(&self, now: Instant) -> bool;
    pub fn label(&self, item: Item, windows: &[Window]) -> Option<String>;
}
```
Rules: `PointerMotion` inside `in_scale` while closed and windows non-empty → open. While open: motion beyond `CLOSE_RADIUS`, or `PointerLeave`, closes (not while a drag holds it open); hover is the topmost visible plate (alpha > 0.5) whose disc contains the point, never the ghost. `PointerPress` button `BTN_LEFT` on a plate arms it; `PointerRelease` on the same plate → `Effect::Restore` with that plate's rect now; a release elsewhere disarms. `Axis` → `carousel.step` (Global Constraints). Closing calls `carousel.reset()`. A plate whose offset changes by more than 1 in one update (a wrap) does not fly: its position is set and its alpha fades 0→1. A new item fades in; a removed item is dropped at once. `set_windows(&[])` closes and clears hover, pressed and the choice.

- [ ] Tests first (`state::tests`, with a fixed `Instant` base and `now + ms`):
  - `motion_in_the_scale_opens_and_leaving_176_closes` (also `PointerLeave` closes).
  - `nothing_opens_without_windows`.
  - `the_radius_takes_350_ms_and_the_plates_200`: at +350 ms `picture.radius == 156`, `is_animating` false; plates at their table rects.
  - `reduced_motion_is_instant`: with `Reduced::Spatial`, the first `picture` after opening is final.
  - `a_click_restores_with_the_plates_rect`: three windows, press+release on the main plate → `Effect::Restore { window_id: last, plate: (64.85,115.15,40,40) ± 0.2 }`; press on one plate and release on another → nothing.
  - `the_wheel_turns_and_wraps_with_a_fade`: seven windows, one forward step → the item that wrapped has alpha 0 at +0 ms and is at its new slot (no flight); the others are mid-way at +100 ms.
  - `the_wheel_is_ignored_outside_176_and_during_a_drag`.
  - `a_drag_opens_with_a_ghost_at_45_percent_then_85`: `set_drag(Some(in_zone:false))` → open, main plate is `Ghost`, alpha target 0.45; `in_zone:true` → 0.85; the ghost is never hovered or pressed.
  - `the_pointer_cannot_close_a_drags_radial`; `set_drag(None)` closes it unless the pointer is inside 176.
  - `ended_without_started_leaves_no_ghost` and `changed_without_started_opens` (Review Focus 2).
  - `the_list_emptying_closes_and_forgets` and `a_restored_main_falls_back` (Review Focus 1).
  - `at_rest_nothing_animates`: closed with windows, open and settled, and empty: `is_animating` false.
  - `labels_name_the_window_and_the_ghost_has_none`.
- [ ] `cargo test -p celestina corner::state` → FAIL; implement; → PASS.
- [ ] Commit: `celestina-milestone: Add the corner's state`.

### Task 6: the surfaces, the painting and the wiring

**Files:** Modify `celestina/src/corner/mod.rs` (`Corners`), `celestina/src/app.rs`. No other consumer.

**Consumes:** Tasks 1–5; `App::restore_window(window_id, output, bubble: Option<Rect>)` (unchanged); `Bubbles` state; `NiriModel::windows` (`id`, `app_id`, `icon`) for the ghost's icon.

**Produces:**
```rust
pub const NAMESPACE: &str = "celestina-corner";
pub fn spec(output: OutputId) -> LayerSpec;     // Global Constraints
pub struct Corners { /* live: Vec<(OutputId, name: String, height: f32, SurfaceId, Corner)> */ }
impl Corners {
    pub fn owns(&self, surface: SurfaceId) -> bool;
    pub fn add(&mut self, info: &OutputInfo, surface: SurfaceId);
    pub fn remove_output(&mut self, output: OutputId) -> Option<SurfaceId>;
    pub fn surfaces(&self) -> Vec<SurfaceId>;
    /// The projection, the duty or reduced motion changed: surfaces to redraw.
    pub fn sync(&mut self, bubbles: &Bubbles, on: bool, now: Instant, reduced: Reduced) -> Vec<SurfaceId>;
    /// A move event: surfaces to redraw. Unknown outputs are ignored.
    pub fn moved(&mut self, event: &MoveEvent, model: Option<&NiriModel>, bubbles: &Bubbles, now: Instant, reduced: Reduced) -> Vec<SurfaceId>;
    pub fn input(&mut self, surface: SurfaceId, ev: &InputEvent, bubbles: &Bubbles, now: Instant, reduced: Reduced) -> (bool /*redraw*/, Option<(u64, String, Rect)> /*restore: id, output, output-local rect*/);
    pub fn frame(&mut self, cx: &mut FrameCx<'_>, painter: &mut Painter, bubbles: &Bubbles);
}
```
`frame`, in order: `painter.begin(cx.size, cx.scale as f32, cx.blur_available)`; if the picture is empty, `end`, set both regions to `&[]`, return. Otherwise: scale (if `scale_alpha > 0`): `push_state`, `scale_about(0, 220, scale_size)`, `opacity(scale_alpha)`, `fill_path(&concave_scale(48), ControlFill)`, `pop_state`. Radial (if `radius > 0`): `haze_path(&quarter_disc(radius))` only when `!cx.blur_available`; then each plate with `opacity(alpha)`, `fill_rounded` (role by `fill`), and `icon(&IconKey::Theme(name), icon_rect, None)` or the initial as text. `end`. Regions: blur = `regions(&quarter_disc(radius))` when `radius > 0`, else `regions(&concave_scale(48))` when the scale shows; input = `regions(&quarter_disc(CLOSE_RADIUS))` clipped to the surface when open, the scale's bands at rest, `&[]` otherwise. Regions are sent only when they differ from the last ones sent (keep the last pair per corner). `cx.ctl.request_redraw()` only while `is_animating(cx.now)`.

`App` wiring, each next to the catcher's or the bubbles' existing line:
- field `corners: corner::Corners`; `OutputEvent::Added`: when `duties.bubbles == Duty::On`, `ctl.create_layer_surface(corner::spec(info.id))` → `corners.add`; an error is logged like the Island's. Output removed: `corners.remove_output`.
- `apply_phone_and_bubbles`: duty turned on → create the missing surfaces for `self.outputs`; turned off → `destroy_surface` each and forget them.
- `bubbles_news` (after `bubbles::reduce` returned true), the settings change and the appearance change: `corners.sync(...)` and redraw the surfaces it returns.
- `Message::NiriMove(ev)` → `corners.moved(...)`; `Message::Niri(model)` with an empty model needs nothing more (the worker sends `Lost`).
- `Shell::frame`: `if self.corners.owns(cx.surface)` → frame with the painter borrowed as the catcher's branch does (skip and `request_redraw` if it is in use).
- `Shell::input`: `if self.corners.owns(surface)` → `corners.input`; on a restore call `self.restore_window(id, &output, Some(rect))`; return (the event never reaches the Island).

- [ ] Tests first (`corner::tests`, using `crate::test_support` the way `catcher.rs` and the Island tests build a frame; if no recording painter exists there, test `Corners` through its pure outputs and leave pixels to Task 9):
  - `the_spec_is_the_designs`: namespace, `Layer::Top`, `Anchoring::BottomLeft`, (220, 220), −1, `KeyboardInteractivity::None`.
  - `a_restore_carries_output_local_coordinates`: output height 1440, click on the main plate → rect y ≈ 1335.15 and the output's name.
  - `a_move_opens_only_the_named_output`: two outputs, `Started{output:"DP-1"}` → only DP-1's corner is open; `Changed{output:"HDMI-A-1"}` → DP-1 closes, HDMI-A-1 opens; `Ended` → both closed.
  - `an_unknown_output_is_ignored` and `a_removed_output_forgets_its_corner` (Review Focus 4).
  - `the_duty_off_draws_nothing`: `sync(.., on = false, ..)` → every picture empty, `moved` returns nothing.
  - `the_ghost_takes_its_icon_from_the_model`: model window 7 with icon "kitty" → the ghost plate's icon is "kitty"; an unknown window → the initial "?".
  - `lost_clears_every_drag` (Review Focus 3).
  - `regions_follow_the_picture`: empty → both empty; rest → both the scale's bands; open and settled → blur is the 156 quarter disc's bands, input the 176 one's.
- [ ] `cargo test -p celestina corner` → FAIL; implement; → PASS. Then `cargo clippy --workspace --all-targets --locked -- -D warnings`.
- [ ] Commit: `celestina-milestone: Add the corner surface of minimized windows`.

### Task 7: remove the bar piece

**Files:** Delete `celestina/src/pieces/bubbles.rs`. Modify `celestina/src/pieces/mod.rs` (the table, `PieceAction::RestoreWindow`, `PieceAction::OpenSelector`, the id list test at :486, `tests_support`), `celestina/src/island/mod.rs` (`IslandAction::RestoreWindow`, `IslandAction::OpenSelector`, the match at :1950), `celestina/src/app.rs` (the two arms at :2269), `celestina/src/copy.rs` (`PIECE_BUBBLES`, `bubbles_more`), every `BarCx` literal that names `bubbles:` if the field has no reader left.

- [ ] First: `rg -n 'RestoreWindow|OpenSelector|bubbles_more|PIECE_BUBBLES|cx\.bubbles|pieces::bubbles' celestina/src celestina/tests`. Anything still produced or read by code other than the piece stays; record the list in the evidence. Expected: nothing else produces either action, so both variants and their arms go (no dead path).
- [ ] Change the table test: the id list no longer holds `"bubbles"`, and `piece("bubbles")` is `None`. Add `a_layout_naming_bubbles_ignores_it_and_logs_once` beside the unknown-id tests of `celestina/src/bar/view.rs` (:319). Run → FAIL.
- [ ] Delete and edit. `duties.bubbles` and `celestina-rs/crates/celestina-shell/src/settings.rs` are untouched: the default `bar` layout there does not place the piece (check with `rg -n '"bubbles"' celestina-rs/crates/celestina-shell/src/settings.rs`; if a default layout names it, remove it there and fix its tests).
- [ ] `cargo test --workspace --locked` → PASS; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo fmt --all -- --check`.
- [ ] Commit: `celestina-milestone: Remove the bubbles piece from the bar`.

### Task 8: the nest profile and the smoke (sensitive path)

**Files:** Modify `celestina/scripts/dev-session.kdl`, `celestina/scripts/dev-session.sh`, `celestina/scripts/smoke/phone.sh`, `celestina/scripts/smoke/cutover.sh`; the Rust tests that read these scripts as text (`celestina/tests/duty_files.rs`, `celestina/tests/lock_scripts.rs`) only if they fail.

- [ ] `dev-session.kdl`: after the shell's layer rule, add
  ```kdl
  layer-rule {
      match namespace="^celestina-corner$"
      background-effect {
          xray false
          noise 0.0
          saturation 1.0
          falloff-inner 94
          falloff-outer 156
      }
  }
  ```
  and, at the top level, the zone that makes the fork send move events:
  ```kdl
  minimize-drop-zone {
      corner "bottom-left"
      radius 200
      anchor x=65 y=-105 width=40 height=40
  }
  ```
- [ ] `dev-session.sh`, the block after the first failed `validate`: extend the Python strip so that, when the binary refuses the profile, it also drops (a) inside the rule whose marker is `match namespace="^celestina-corner$"` the lines `noise`, `saturation`, `falloff-inner`, `falloff-outer`, and (b) the whole top-level `minimize-drop-zone { … }` block. The second message names what was dropped: `>> this niri has no corner falloff or drop zone; the corner's blur has a hard edge and no drag is reported`. The existing strip of the shell's rule is unchanged. Without Python the profile is refused as today.
- [ ] `smoke/cutover.sh`: remove `"bubbles"` from the fixture's `bar.end` (:109). The duty stays `"on"`.
- [ ] `smoke/phone.sh`:
  - metrics run (duties on, one fake window): unchanged budget, zero frames at rest; add `grep -q 'corner: surface created' "$run.err"` and, from the run's wrapper, list the layers with the nest's own binary (as `cutover.sh` does at :156) and fail unless one has namespace `celestina-corner` in layer `Top`.
  - verbs run: unchanged.
  - absent run: fail if any layer is named `celestina-corner` with a non-empty picture, i.e. the journal must hold `corner: nothing to show`.
  Add the two journal lines to `corner/mod.rs` at `info` (one per state change, never per frame).
- [ ] Run, in the session worktree, with the M13 niri and then with the installed one (two runs, one at a time):
  `CELESTINA_NEST_NIRI=$HOME/.cache/m13-niri-tgt/release/niri timeout -k 60 2700 sh celestina/scripts/smoke.sh --binary <built binary> --only phone,cutover,bar` → exit 0; the same without `CELESTINA_NEST_NIRI` → exit 0 and the "no corner falloff" line. Record both in the evidence, with each niri's `--version`.
- [ ] Commit: `celestina-milestone: Add the corner's layer rule to the nest and its checks to the smoke`.

### Task 9: records, nest pictures, validation rows

**Files:** Modify `celestina/docs/decisions/0003-no-dock.md`, `celestina/docs/decisions/README.md` (only if its index states the ruling), `celestina/README.md` (the pieces list; the niri configuration section gains the corner's layer rule and the `minimize-drop-zone` block, marked as needing the fork with M13), `celestina/STATUS.md`, `celestina/VALIDATION.md`, the evidence record; create `celestina/docs/evidence/2026-11-28-cel-d-019/` with the copied reference captures and the new ones.

- [ ] ADR 0003, amended in place (as ADR 0016 and 0021 were): status line gains "amended 2026-11-28"; a section **Amendment (2026-11-28, the author's request of 2026-11-27)**: the shell still has no dock (no launcher, favourites or running-application list on an edge); the corner of minimized windows is not one: it shows native minimized state only, per output, in the bottom-left corner, and replaces the bar's bubbles. Consequences: the two bullets stay; add "the corner never gains launching, pinning, grouping or reordering without a new discussion".
- [ ] Nest pictures with the M13 niri, through the guarded kit only: rest and open over the wallpaper and over a light window, at scale 1.5 and 1.0; the open state is reached by the kit's pointer if it has one, otherwise by a recorded hand run of the author (then mark the open captures "author's run"). Put them beside the reference captures and compare: scale shape, 156 px fade, plate sizes and angles (measure the main plate's centre: 84.85 px from the left, 84.85 px from the bottom). Record deviation 3's verdict.
- [ ] `VALIDATION.md`, new section `VAL-CEL-D-019 — Minimized windows live in the corner`, status pending, **Requires:** the fork with M13 installed, the layer rule and the `minimize-drop-zone` block in the live niri configuration (the author's edits), the deployed shell after the landing. Rows (each with a pass condition):
  1. Rest: with one minimized window the scale shows in the bottom-left corner of each of the three outputs and follows the monitor's corner; with none there is nothing.
  2. Open: the pointer in the corner opens the radial; the blur fades to nothing by 156 px with no line; no tint, no border; leaving by more than 20 px closes it.
  3. Arc: five windows sit at the approved places; with seven, the wheel brings the hidden ones in; the order never changes; no "+N".
  4. Restore: a click on a main and on a side plate restores that window, travelling from that plate, on each output.
  5. Drag: starting to drag a window opens the radial on the output under the pointer with the window's icon dimmed in the middle; it brightens inside the zone; dropping there minimizes and the window becomes the main one; dropping outside does nothing new.
  6. Fullscreen: over a fullscreen window the corner neither shows nor takes the pointer.
  7. Look over light and over dark windows (the author accepted the near-invisible plates over light on 2026-11-28).
  8. The bar no longer shows bubbles; a `shell.json` that still names `"bubbles"` starts cleanly.
  9. `duties.bubbles` off: no corner; back on: it returns without a restart.
  10. Reduced motion: nothing slides.
  11. Idle cost: with the radial closed and with it open and still, the shell draws no frame.
- [ ] `STATUS.md`: one line for CEL-D-019 (keep the preflight byte budget: `python3 scripts/check-documentation-contract.py` or the guard the repo names must pass).
- [ ] Evidence: commands, exits, both smoke runs, what was not run (real pointer drag, three outputs, touch, AT-SPI), the unit's line count.
- [ ] `bash scripts/check-architecture-contract.sh` → exit 0; the language and documentation guards it does not cover, as `CONTRIBUTING.md` lists them.
- [ ] Commit: `celestina-milestone: Record the corner in the decisions, the manual and the validation rows`.

### Task 10 (controller): close

- [ ] `/simplify` on the code, in the session, no subagents; `stop-slop` on the documents.
- [ ] Final review `CEL-D-019.R` with `/code-review` at high effort by a model other than the implementers', against this plan, the spec and the preview. At most three rounds; each later round reads only the fixes.
- [ ] Ask the author for the landing: `python3 scripts/land-unit.py unit/celestina/CEL-D-019 --kind milestone` (full smoke; see "Blocks").

## Blocks and conditions

- The fork's M13 stack (`m13a-blur-falloff`, `m13b-drop-zone`, `m13d-pull-and-travel`) is unmerged and uninstalled; the author's order is `u04-shell-glass` first, then the stack.
- Buildable and testable now: every task. Unit tests need no compositor. Nests use `CELESTINA_NEST_NIRI`.
- Not provable by an agent in any nest: a real pointer drag (the pull cue, move events from a real move), three outputs, touch.
- Landing before the fork is installed is mechanically possible (the profile strip keeps the installed niri's smoke green) but deploys a shell whose live corner has a hard-edged blur and no drag hint, with the bar piece already gone. Recommended: land after the fork is installed and the live niri configuration carries the rule and the zone.

## The author's answers (2026-11-28)

- Plan, its model table and the three deviations above: approved.
- Decision record 0003: amend it in place in CEL-D-019 (no discussion first), citing the author's request of 2026-11-27 and the approved preview.
- `celestina-style/DESIGN.md`: a named exception for the corner of minimized windows only (blur-only glass, no tint); the rest of the shell keeps today's glass. Vehicle: widen STYLE-T1 with one row that changes only `DESIGN.md`, landed before CEL-D-019.
- The Celestina part of the Melibea design is copied into `docs/superpowers/specs/` of Celestina by CEL-TRACKS-DOCS-13, beside this plan; the original stays in Melibea.
- Landing: only after the fork's M13 niri is installed (done 2026-11-28: `~/.local/lib/celestina/niri` = fork main `84c63d84`, effective at the author's next login) and the live niri config carries the `celestina-corner` layer rule and the `minimize-drop-zone` block (the author's edits).
- Nests may now use the installed niri or `CELESTINA_NEST_NIRI=$HOME/.cache/m13-niri-tgt/release/niri`; both have the M13 stack, the installed one also U01–U04.
