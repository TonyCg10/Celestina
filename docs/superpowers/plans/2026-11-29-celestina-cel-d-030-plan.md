# CEL-D-030 Implementation Plan: the seams the window shelf needs (nothing visible)

> Written outside the repository on 2026-11-29 from the design the author approved that day. Not
> approved itself yet: the author approves this plan and its model table before Task 0. It is
> committed with the design by the next free `CEL-TRACKS-DOCS` unit as
> `docs/superpowers/plans/2026-11-29-celestina-cel-d-030-plan.md`.
>
> **The id.** `CEL-D-030` is the next free `CEL-D` id on 2026-11-29 (`CEL-D-027`, `CEL-D-028`
> and `CEL-D-029` are other sessions'). If the id is taken when the unit opens, use the next free one
> and rename: the branch, the worktree, the ledger row, the evidence file, the commit subjects, the
> review name and every `CEL-D-030` / `CEL-D-031` in this file (the shelf is always this unit's
> id plus one).

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. No reviewer per task: the session reads each diff; `CEL-D-030.R` is the gate.

**Goal:** Land, with tests and with nothing a person can see, the five seams the shelf of minimized windows (`CEL-D-031`) is built on: a tilted picture in the painter, a whole-left-edge anchoring in the toolkit, a pure bake of a window picture, a capture worker with two askers, and the niri provider's shelf event, drop-anchor actions and tile-size memory.

**Architecture:** Each seam lives where its layer already is: `celestina-paint` (strip geometry as a pure function, one non-antialiased image fill per strip), `celestina-wayland` (one more `Anchoring`), `celestina-shell` (the bake beside the existing box filter, sharing it), `celestina/src/capture/windows*` (the worker keeps its menu lane byte for byte in behaviour and gains a shelf lane with its own cancel flag, queue and connection; shrinking and baking move from the Wayland client to the worker's rules) and `celestina/src/providers` (hand-parsed event, hand-written requests on the existing request queue). The shelf's consumer does not exist yet: the two new messages reach `App` and are dropped there in a one-line arm that `CEL-D-031` replaces.

**Tech Stack:** Rust (toolchain pinned by `celestina/rust-toolchain.toml`); femtovg 0.27 behind `celestina-paint`'s `Backend`; smithay-client-toolkit layer shell; `wayland-protocols` 0.32.13; `serde_json`; `niri-ipc = "=26.4.0"` unchanged. No new dependency.

**Spec:** [the shelf of minimized windows](../specs/2026-11-29-celestina-window-shelf-design.md), section 7 (and 8.2 "Sizes", 8.3, 8.5 for what the seams must serve). Approved by the author on 2026-11-29. Throwaway prototype, reference only and never merged: worktree `/home/toni/CODIGO/CELESTINA.worktrees/spike-shelf`, branch `spike/shelf` (`git -C <that worktree> diff main...spike/shelf`); its facts are in the session notes (`organizador/hechos-spike.md`, not committed). The unit starts from `main` and writes each seam anew.

**Branch:** `unit/celestina/CEL-D-030`, opened with `scripts/worktree.sh open celestina CEL-D-030`. Kind `maintenance`. Size: ordinary (far more than 150 lines), off the sensitive paths of `docs/standards/verification.md`, so at most two review rounds. Small enough in tasks to run in one session; the author decides. Base when written: `main` `198baad4`; every line anchor below is of that commit.

## Global Constraints

- Nothing a person sees changes. The mini mission control's pictures behave exactly as before: every existing test of `capture/windows.rs`, `capture/windows/link.rs`, `island/tests/mission.rs` and `sheet/mission.rs` stays green with its name and its assertions; only test stand-ins change where this plan says so.
- Fixed names, relied on by other plans, never renamed: the event `MinimizeShelfChanged { output, covered }`, the actions `SetMinimizeDropAnchor { anchor }` and `ClearMinimizeDropAnchor { output }`, `Painter::picture_tilted`.
- Values: eye 520 logical px and turn 22 degrees are the shelf's (tests use them, the seam takes any); strips 4 to 8 device px; 400 ms per window (`SHOT_TIMEOUT`); frame plus read-back at most 128 MiB (`MAX_FRAME_BYTES_IN_FLIGHT`); at most 64 windows per menu opening (`MAX_SHOTS`); at most 64 shelf wishes waiting; one worker thread in the process, one capture at a time; baked border 2 texels; hairline 1 texel.
- English everywhere except `celestina/src/copy.rs`; this unit adds no product copy.
- `unsafe` stays forbidden outside `crates/celestina-wayland/src/egl.rs` and `crates/celestina-lock-verify/src/pam.rs`. No production `unwrap`, `expect` or `panic!`; no `#[allow]`, TODO, FIXME or HACK. No new dependency.
- Pixels stay in memory. No pixel, mean colour or window title in a log line; every new `Debug` prints sizes only.
- `celestina-shell` knows nothing of Wayland, GL or D-Bus; the toolkit crates know nothing of the shelf, the menu or niri.
- `niri-ipc` stays `=26.4.0`. Fork-only text is parsed and written by hand.
- Never touch `src/lock`, `src/polkit`, `celestina/scripts/`, `.githooks`, any `AGENTS.md`, `docs/contracts|governance|standards`, or any other sensitive path.
- Never run `celestina`, `celestina-lock` or `niri msg` against the live session. Nests only, through `celestina/scripts/dev-session.sh` or `celestina/scripts/smoke.sh`, under the host-wide nest lock, `env -i` with a private home, `CELESTINA_DDC=0`, `CELESTINA_BACKLIGHT=0`, fake `wpctl`/`pactl`, a private Cargo target, one nest at a time, bounded by `timeout -k 60 2700`; never `-s KILL`, never `pkill` by name.
- Local commits only, subject `celestina-maintenance: <Add|Fix|Update|Replace|Remove> ...` (the ledger registers the prefix `celestina:`). Nothing is pushed, landed, deployed or activated without the author's word. No version edit: a `maintenance` landing bumps nothing.
- Each new file starts with a `//!` line that says what it is. Tasks run in order, one writer at a time.

Fast checks, from `celestina/` (and the same three from `celestina-rs/` for Task 3):

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Root guard, from the worktree's root: `bash scripts/check-architecture-contract.sh`.

## Decisions taken here (the design left them open; the author may overturn)

1. **The anchoring is `Anchoring::LeftTall`**, not `Left`: the existing pattern is `TopWide` (an edge plus the stretched axis), and `LeftTall` is its mirror.
2. **The bake starts from the captured frame, not from a `Thumb`.** `thumbnail::Thumb` is always opaque: `crop_scale` drops the alpha of the premultiplied `Argb8888` frame, which is a composite over black. The shelf needs the composite over the `card` colour, so `bake` takes the `Frame` and keeps the alpha through the box filter. The box filter stays one function, shared with `crop_scale`.
3. **The picture is fitted, not cropped.** Section 7 says "the box to cover", section 2 says "shrunk to fit a 160×108 box keeping the window's proportion". The bake fits: the whole window, its proportion kept, never magnified. The wish's field is `within`.
4. **The worker's seam moves.** `Shooter::shoot` returns the raw checked frame (`RawShot`) and the worker's rules shrink it (the menu) or bake it (the shelf). So the bake runs on the worker's thread and is testable with the stand-in.
5. **Two lanes, two connections.** The menu lane keeps its connection per opening exactly as today; the shelf lane opens its own while it has wishes and drops it when its queue empties. Never two captures at once: one thread. A menu opening waits for a shelf shot already in flight (at most 400 ms).
6. **The shelf's cancel is a generation**, owned by `ShotsLink`: a lock (and later the duty going off) ends it, which drops the waiting wishes, stops the shot in flight and makes late replies refusable. The menu's `end` does not touch it and it does not touch the menu's opening.
7. **Strip width** is `clamp(4 × scale, 4, 8)` device px: 4 at scale 1, 6 at 1.5, 8 from scale 2.
8. **The shelf event has a `Lost`**, as the move events do: when the stream ends after a shelf event was seen, the worker publishes it so the shelf can count every strip as covered again (design 8.2).
9. **A niri without the fork's actions is asked once.** Its answer to an unknown action is `{"Err":"error parsing request..."}`; the request worker then remembers that the fork's actions are absent for the life of the process, logs one `debug` line and drops later ones unsent. Any other refusal is logged at `debug` once per action name and is not remembered.
10. **`NiriRequest` loses `Copy` and `Eq`** (it now carries an output name and `f64`); it keeps `Clone`, `Debug`, `PartialEq`.
11. **All requests share one hand-written exchange** (write one line, read one line), which is what `niri_ipc::socket::Socket::send` does, so typed and fork requests travel the same path; the reply line is bounded.
12. **The tile-size memory is this unit's type and the shelf's instance.** `TileSizes` (pure, tested) is defined here; `CEL-D-031` owns the value and feeds it. An instance fed and never read would be dead state in a unit with no consumer.
13. **No decision record here.** The record the design asks for (the shelf as the second surface that captures windows, 0028 today) belongs to `CEL-D-031`: after this unit no product path captures for anything but the menu.
14. **The hover veil is not baked** (the prototype baked it): `CEL-D-031` draws it as a second pass.

## Review Focus

Each line names the task whose tests pin it.

1. **Hostile capture sizes.** A frame of 8193 px, a zero side, a stride too small, bytes shorter than the announced size: one failed window, one `debug` line, the next wish runs, nothing is allocated from the announced numbers. Task 3 (`a_zero_box_or_a_hostile_frame_is_refused`), Task 4 (`a_hostile_frame_is_one_failed_window_in_either_lane`, and the existing `a_window_buffer_must_fit_the_budget`).
2. **A zero-size box.** A shelf wish whose `within` has a zero side is never queued and never shot. Task 3 (same test), Task 4 (`a_shelf_wish_with_an_empty_box_is_refused`).
3. **Scale 1 and scale 2.5.** Fitted sizes, strip counts and strip widths at both. Task 1 (`strip_width_follows_the_scale`, `the_strip_count_follows_the_projected_width`), Task 3 (`fit_size_keeps_the_proportion_inside_the_box`).
4. **A 1×1 picture.** It bakes to 5×5 with one opaque texel and never divides by zero; a tilted 1 px rectangle draws one strip. Task 3 (`a_one_by_one_window_bakes`), Task 1 (`a_tiny_or_hostile_rectangle_is_safe`).
5. **A shelf wish for a window that closes meanwhile.** `NotListed` or `Refused`: skipped, the next wish runs, nothing published for it. Task 4 (`a_shelf_window_that_closed_is_skipped_and_the_next_runs`).
6. **A niri without the fork's actions.** One request, one `debug` line, no retry, the typed requests unaffected. Task 6 (`a_niri_without_the_fork_is_asked_once`, `another_refusal_does_not_mark_the_fork_absent`).
7. **A lock in the middle of a shot**, of either asker: the shot stops within one poll, nothing is published, a reply already on its way is refused, and both askers are dropped by the one lock path. Task 4 (`a_shelf_shot_in_flight_is_not_published_after_its_generation_ends`, `dropping_the_shelf_changes_the_generation_and_refuses_old_replies`, `a_lock_drops_the_shelfs_generation_with_the_menus_pictures`, and the existing `ending_the_opening_publishes_nothing_more_and_drops_the_link`).
8. **The two askers together.** Neither cancels the other; the menu goes first. Task 4 (`menu_wishes_go_before_shelf_wishes`, `a_menu_opening_and_its_end_leave_the_shelf_queue_alone`, `ending_the_shelf_generation_leaves_the_menu_alone`).

## Files

| File | Change |
|---|---|
| `celestina/crates/celestina-paint/src/tilt.rs` (new) | `Tilt`, `Strip`, `strip_px`, `tilt_strips`: the pure geometry |
| `celestina/crates/celestina-paint/src/backend.rs` | `fill_image_plain`; `blit_image` delegates to it |
| `celestina/crates/celestina-paint/src/painter.rs`, `lib.rs` | `Painter::picture_tilted`; exports |
| `celestina/crates/celestina-wayland/src/runtime.rs` | `Anchoring::LeftTall` |
| `celestina-rs/crates/celestina-shell/src/thumbnail.rs` | the box filter becomes a shared private function |
| `celestina-rs/crates/celestina-shell/src/thumbnail/bake.rs` (new) | `fit_size`, `BakeStyle`, `Baked`, `bake` |
| `celestina/src/capture/windows.rs` | two lanes; `RawShot`, `ShelfWish`, `ShelfReply`, `Reply` |
| `celestina/src/capture/windows/wayland.rs` | `shoot` returns the raw frame |
| `celestina/src/capture/windows/link.rs` | the shelf's generation; `ask_shelf`, `drop_shelf`, `takes_shelf` |
| `celestina/src/providers/niri_shelf.rs` (new) | `ShelfEvent`, `parse_shelf_event` |
| `celestina/src/providers/tile_sizes.rs` (new) | `TileSizes` |
| `celestina/src/providers/niri.rs`, `mod.rs` | stream publishes shelf events; requests as lines; `ForkActions` |
| `celestina/src/message.rs`, `celestina/src/app.rs` | `Message::ShelfShot`, `Message::NiriShelf`; the lock drops both askers |
| `celestina/src/island/tests/mission.rs` | one new test |
| `celestina/docs/plans/active/2026-11-25-cel-tracks.md`, `celestina/docs/evidence/2026-11-29-cel-d-030-shelf-seams.md`, `celestina/STATUS.md` | ledger row, evidence, status line |

---

### Task 0 (controller): open the unit

- [ ] From the canonical checkout `/home/toni/CODIGO/CELESTINA`: `git worktree list` and the ledger. On 2026-11-29 the worktrees `celestina-CEL-D-027` and `celestina-CEL-D-029` were other sessions' and `CEL-D-028` was landing. If a worktree, a branch or a ledger row already claims `CEL-D-030`, take the next free id and rename as the header says; never use another session's worktree.
- [ ] `scripts/worktree.sh open celestina CEL-D-030`. It needs the documents unit landed, so the row's design and plan links resolve; if it is not, stop and ask the author.
- [ ] `python3 scripts/agent-context.py celestina` and read what it lists under "Read now".
- [ ] Add the ledger row after the last `CEL-D` row of `celestina/docs/plans/active/2026-11-25-cel-tracks.md` (columns at line 86): unit `CEL-D-030`, prefix `celestina:`, status `active`, files `celestina/crates/celestina-paint`, `celestina/crates/celestina-wayland/src/runtime.rs`, `celestina-rs/crates/celestina-shell/src/thumbnail*`, `celestina/src/capture/windows*`, `celestina/src/providers`, `celestina/src/app.rs`, `celestina/src/message.rs`; diffstat `pending`; intended change: "Add the seams the shelf of minimized windows needs, with nothing visible: a picture drawn turned in perspective, an anchoring to the whole left edge, the bake of a window picture, a capture worker that serves the menu and the shelf without one cancelling the other, and niri's shelf event, drop-anchor actions and remembered tile sizes (the author's request of 2026-11-29; design `docs/superpowers/specs/2026-11-29-celestina-window-shelf-design.md` section 7, approved 2026-11-29; plan `docs/superpowers/plans/2026-11-29-celestina-cel-d-030-plan.md`)"; evidence link to the stub below; author validation `VAL-CEL-D-023` (the menu's pictures, unchanged).
- [ ] Evidence stub `celestina/docs/evidence/2026-11-29-cel-d-030-shelf-seams.md` with the headings of `2026-11-29-cel-d-023-window-thumbnails.md`: Date, Scope (say `ordinary unit, kind maintenance, nothing visible, no preview needed`), Environment, Artifact, Procedure, Result, Limits, Follow-up.
- [ ] Baseline before any edit, from `celestina/` and from `celestina-rs/`: `cargo test --workspace --locked` passes. Record the two test counts in the evidence.
- [ ] Commit: `celestina-maintenance: Add the ledger row and the evidence stub of the shelf seams`.

### Task 1 (`CEL-D-030.1`): the painter draws a picture turned in perspective

**Files:**
- Create: `celestina/crates/celestina-paint/src/tilt.rs`
- Modify: `celestina/crates/celestina-paint/src/backend.rs:633-641` (`blit_image`), `painter.rs` (after `picture`, line 673-685), `lib.rs:6-27`
- Test: `tilt.rs`'s own `tests` module (the crate's painter tests are pure functions; no GL context exists in tests)

**Interfaces:**
- Consumes: `Backend::{save, restore, translate, scale}` (`backend.rs:515-535`), `Painter.pixmaps`, `Painter.dpr`.
- Produces:

```rust
// tilt.rs, re-exported from lib.rs: pub use tilt::{strip_px, tilt_strips, Strip, Tilt};
/// How a flat rectangle is turned about its left edge, its right edge going away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tilt {
    /// The turn in degrees; 0 is flat. Used clamped to 0..=80.
    pub degrees: f32,
    /// The eye's distance in front of the middle of the left edge, logical px.
    pub eye: f32,
    /// The size factor, about the middle of the left edge.
    pub scale: f32,
}
impl Tilt {
    pub const FLAT: Tilt = Tilt { degrees: 0.0, eye: 520.0, scale: 1.0 };
    /// A point `u` logical px from the left edge of the scaled rectangle:
    /// its projected distance from the left edge and the factor its height
    /// takes: s = eye / (eye + u sin a), x = u cos a · s.
    #[must_use] pub fn project(self, u: f32) -> (f32, f32);
}
/// One vertical strip: `u0..u1` in the scaled rectangle, `x0..x1` projected
/// (both logical px from the left edge), `s` the height factor at its middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strip { pub u0: f32, pub u1: f32, pub x0: f32, pub x1: f32, pub s: f32 }
/// The strip width in device px for an output scale: clamp(4 · dpr, 4, 8); 4 when not finite.
#[must_use] pub fn strip_px(dpr: f32) -> f32;
/// The strips of a rectangle `width` logical px wide whose picture reaches `pad`
/// logical px past it on each side. Empty when nothing can be drawn.
#[must_use] pub fn tilt_strips(width: f32, pad: f32, tilt: Tilt, dpr: f32) -> Vec<Strip>;

// backend.rs
/// Fills `rect` with `image` mapped onto `placement`, with no antialiased fringe.
pub(crate) fn fill_image_plain(&mut self, rect: Rect, image: ImageHandle, placement: Rect);

// painter.rs
/// Draws picture `id` as the perspective projection of `rect` (the flat,
/// unscaled rectangle, logical px) turned as `tilt` says about its left edge.
/// The picture's texels cover `rect` grown by `pad` logical px on every side
/// (the baked transparent border). A released id draws nothing.
pub fn picture_tilted(&mut self, id: PixmapId, rect: Rect, pad: f32, tilt: Tilt);
```

`tilt_strips` rules, which the signature does not fix:
- `u_min = -pad · scale`, `u_max = (width + pad) · scale`; `n = ceil((project(u_max).0 - project(u_min).0) · dpr / strip_px(dpr))`, clamped to `1..=1024`.
- The `n + 1` boundaries are computed once (`u_min + (u_max - u_min) · i / n`, the last one exactly `u_max`) and each is projected once; neighbouring strips share the same two numbers, so they tile bit for bit.
- Empty for: any non-finite input, `width <= 0`, `pad < 0`, `eye <= 0`, `scale <= 0`, `dpr <= 0`, or `eye + u_min · sin a <= 0`.

`picture_tilted` body, per strip, with `(ox, oy) = (rect.x, rect.y + rect.h / 2)`, `k = tilt.scale`, `sx = (x1 - x0) / (u1 - u0)`: `backend.save()`; `backend.translate(ox + x0 - u0 · sx, oy)` (the backend's, unsnapped; `Painter::translate` rounds to device px and would open seams); `backend.scale(sx, s)`; `backend.fill_image_plain(Rect { x: u0, y: -(rect.h / 2 + pad) · k, w: u1 - u0, h: (rect.h + 2 pad) · k }, image, Rect { x: -pad · k, y: -(rect.h / 2 + pad) · k, w: (rect.w + 2 pad) · k, h: (rect.h + 2 pad) · k })`; `backend.restore()`. The current opacity applies as to every fill.

- [ ] **Step 1: failing tests** in `tilt.rs` (`const SHELF: Tilt = Tilt { degrees: 22.0, eye: 520.0, scale: 1.0 };`):

```rust
#[test] fn the_far_edge_at_22_degrees_and_eye_520()
// SHELF.project(160.0): x within 0.01 of 133.017, s within 1e-4 of 0.89665;
// so a 160x108 rect at (20, 400) has corners (20, 400), (20, 508),
// (153.02, 454 - 54 s = 405.58), (153.02, 502.42), each within 0.02.
// SHELF.project(0.0) == (0.0, 1.0).
#[test] fn zero_degrees_is_the_flat_rectangle()
// tilt_strips(160.0, 0.0, Tilt::FLAT, 1.0): first.x0 == 0.0, last.x1 == 160.0,
// and for every strip x0 == u0, x1 == u1, s == 1.0; 40 strips.
#[test] fn strips_tile_the_quad_with_no_gap_or_overlap()
// for degrees in [0, 8, 22, 45, 80], pad in [0.0, 1.26], dpr in [1.0, 1.5, 2.5]:
// strips[i].u1.to_bits() == strips[i + 1].u0.to_bits() and the same for x1/x0;
// first.u0 == -pad, last.u1 == 160.0 + pad.
#[test] fn the_right_edge_moves_monotonically()
// every strip has u1 > u0 and x1 > x0; for degrees > 0, s strictly falls strip after strip.
#[test] fn strip_width_follows_the_scale()
// strip_px: 1.0 -> 4.0, 1.5 -> 6.0, 2.0 -> 8.0, 2.5 -> 8.0, 0.5 -> 4.0, NAN -> 4.0.
#[test] fn the_strip_count_follows_the_projected_width()
// tilt_strips(160.0, 0.0, SHELF, dpr).len(): 34 at 1.0, 34 at 1.5, 42 at 2.5.
#[test] fn the_size_factor_scales_about_the_left_edge()
// Tilt { scale: 1.06, ..SHELF }: first.u0 == 0.0, last.u1 within 1e-4 of 169.6.
#[test] fn a_tiny_or_hostile_rectangle_is_safe()
// width 1.0 at dpr 1.0 -> exactly one strip; width 0.0, -3.0, NAN, eye 0.0, eye NAN,
// scale 0.0, dpr 0.0, pad -1.0, degrees NAN -> empty; degrees 400.0 is drawn as 80;
// width 1.0e9 -> at most 1024 strips.
```

- [ ] **Step 2:** `cargo test -p celestina-paint tilt` → FAIL (no module).
- [ ] **Step 3:** implement `tilt.rs`; in `backend.rs` add `fill_image_plain` with the body `blit_image` has today (`Paint::image(.., placement.., 0.0, 1.0).with_anti_alias(false)`, a plain `path.rect(rect)`), and make `blit_image(rect, image)` call `fill_image_plain(rect, image, rect)`; add `Painter::picture_tilted`.
- [ ] **Step 4:** `cargo test -p celestina-paint` → PASS; the three fast checks → pass.
- [ ] **Step 5:** commit `celestina-maintenance: Add a picture drawn turned in perspective to the painter`.

### Task 2 (`CEL-D-030.2`): the toolkit anchors a surface to the whole left edge

**Files:** Modify `celestina/crates/celestina-wayland/src/runtime.rs:96-136` (`Anchoring`, `Anchoring::request`), `:145-146` (`LayerSpec.size`'s doc), tests at `:1432-1472`.

**Interfaces:**
- Produces: `Anchoring::LeftTall` → `(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT, (size.0, 0))`. Doc line: "Anchored to the left, top and bottom edges: the spec's width; the compositor gives it the output's height and tells it in the configure."

What `CEL-D-031` reads, verified in the code and needing no change: `create_layer_surface` (`runtime.rs:941-996`) hands the requested size, here `(width, 0)`, to `Surface::new`; `Surface::configure` (`surface.rs:408-424`) takes the configure's size when both sides are non-zero, and the first frame is drawn from that configure (`handlers.rs:166-187`), so a frame never sees a zero height. The product reads the surface's logical size from `FrameCx::size` and the output's from `OutputInfo::logical_size`; with `exclusive_zone: -1` the surface spans the whole output height, under the bar's exclusive zone.

- [ ] **Step 1: failing test** beside `a_wide_surface_spans_the_top_edge_and_asks_only_for_its_height`:

```rust
#[test]
fn a_tall_surface_spans_the_left_edge_and_asks_only_for_its_width() {
    let (anchor, size) = Anchoring::LeftTall.request((250, 900));
    assert_eq!(anchor, Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT);
    assert_eq!(size, (250, 0), "the compositor gives it the output's height");
}
```

- [ ] **Step 2:** `cargo test -p celestina-wayland a_tall_surface` → FAIL (no variant).
- [ ] **Step 3:** add the variant and its arm; extend `LayerSpec.size`'s doc ("and a `LeftTall` one its height").
- [ ] **Step 4:** fast checks → pass (no other `match` on `Anchoring` exists outside `request`).
- [ ] **Step 5:** commit `celestina-maintenance: Add an anchoring to the whole left edge to the toolkit`.

### Task 3 (`CEL-D-030.3`): the bake, pure

**Files:**
- Modify: `celestina-rs/crates/celestina-shell/src/thumbnail.rs` (head comment; `crop_scale` at `:249-305`; `mod bake; pub use bake::{...}`)
- Create: `celestina-rs/crates/celestina-shell/src/thumbnail/bake.rs`
- Test: `bake.rs`'s `tests` module; `thumbnail.rs`'s existing tests are the characterization of the box filter

**Interfaces:**
- Consumes: `thumbnail::{Frame, PixelFormat, ThumbError, PREVIEW_MAX_SIDE, validate, span}`.
- Produces:

```rust
// thumbnail.rs (private, shared by crop_scale and bake)
/// The box-filter means of the `crop` (x, y, w, h, inside a validated frame)
/// shrunk to `out` (w, h, each at least 1 and at most the crop's): one
/// [b, g, r, a] per output pixel, row by row, the four bytes as stored.
fn box_means(frame: &Frame<'_>, crop: (u64, u64, u64, u64), out: (u64, u64),
             emit: &mut dyn FnMut([u8; 4])) -> Result<(), ThumbError>;

// thumbnail/bake.rs, re-exported from thumbnail.rs
/// The transparent texels around a baked picture, on every side.
pub const BAKE_BORDER: u32 = 2;
/// The largest size of `source`'s proportion that fits `within`, never larger
/// than `source`, each side at least 1 and at most PREVIEW_MAX_SIDE. The side
/// that binds takes the box's; the other is rounded to nearest. `None` when
/// any of the four numbers is zero.
#[must_use] pub fn fit_size(source: (u32, u32), within: (u32, u32)) -> Option<(u32, u32)>;
/// How a picture is finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BakeStyle {
    /// The opaque colour under the picture: red, green, blue.
    pub backing: [u8; 3],
    /// The inner hairline, straight red, green, blue, alpha.
    pub hairline: [u8; 4],
    /// The corner radius in texels; used clamped to half the shorter side.
    pub radius: u32,
}
/// A baked picture: straight RGBA8 rows, the picture in the middle and
/// BAKE_BORDER transparent texels around it.
#[derive(Clone, PartialEq, Eq)]
pub struct Baked { pub width: u32, pub height: u32, pub rgba: Vec<u8> }
impl Baked {
    /// The picture's own size, without the border.
    #[must_use] pub fn content(&self) -> (u32, u32);
}
impl fmt::Debug for Baked { /* width, height, bytes: never pixels */ }
/// # Errors
/// As `crop_scale`; `ThumbError::EmptyCrop` when `within` has a zero side.
pub fn bake(frame: &Frame<'_>, within: (u32, u32), style: &BakeStyle) -> Result<Baked, ThumbError>;
```

`bake`, in order (the signature and tests do not fix these):
1. `validate(frame)`; `(w, h) = fit_size((frame.width, frame.height), within)` or `EmptyCrop`.
2. `box_means` of the whole frame to `(w, h)`. Alpha is the fourth byte for `Argb8888` and 255 for `Xrgb8888`.
3. Composite, the source being premultiplied: `c = min(255, c_src + round(backing_c · (255 - a) / 255))`. Every texel is now opaque.
4. Coverage of a rounded rectangle `(w, h, r)` at texel `(x, y)`: inside a corner square, `clamp(r - d + 0.5, 0, 1)` with `d` the distance from the corner circle's centre to the texel's centre `(x + 0.5, y + 0.5)`; elsewhere 1. `r = min(style.radius, min(w, h) / 2)`.
5. `outer` = coverage of `(w, h, r)`; `inner` = 0 on the outermost ring of texels, elsewhere the coverage of `(w - 2, h - 2, max(r - 1, 0))` at `(x - 1, y - 1)`; `ring = outer - inner`. Colour: `c + round((hairline_c - c) · ring · hairline_a / 255)`. Alpha: `round(outer · 255)`.
6. Output `(w + 4, h + 4)`: the picture at `(2, 2)`; every border texel has alpha 0 and the colour of the nearest picture texel.

- [ ] **Step 1: failing tests** in `bake.rs` (helpers as `thumbnail.rs`'s tests build frames: bytes are B, G, R, A; `const PLAIN: BakeStyle = BakeStyle { backing: [11, 12, 16], hairline: [255, 255, 255, 0], radius: 0 };`; `at(&baked, x, y)` reads the output texel):

```rust
#[test] fn fit_size_keeps_the_proportion_inside_the_box()
// ((1884, 2040), (170, 115)) -> Some((106, 115))      scale 1
// ((1884, 2040), (424, 287)) -> Some((265, 287))      scale 2.5
// ((3840, 2160), (170, 115)) -> Some((170, 96))
// ((100, 50), (170, 115)) -> Some((100, 50))          never magnified
// ((1, 1), (170, 115)) -> Some((1, 1));  ((8000, 10), (170, 115)) -> Some((170, 1))
// ((5000, 5000), (4000, 4000)) -> Some((640, 640))
// ((0, 5), (170, 115)), ((5, 5), (0, 115)), ((5, 5), (170, 0)) -> None
#[test] fn the_bake_is_the_fitted_size_plus_the_border()
// an opaque 8x4 frame, within (8, 4), PLAIN -> width 12, height 8, rgba.len() 384, content() (8, 4).
#[test] fn a_translucent_source_is_opaque_over_the_backing()
// a 4x4 Argb8888 frame of [0, 0, 120, 128], PLAIN -> at(3, 3) == [125, 6, 8, 255].
#[test] fn xrgb_ignores_the_padding_byte()
// a 4x4 Xrgb8888 frame of [1, 2, 3, 0], PLAIN -> at(3, 3) == [3, 2, 1, 255].
#[test] fn the_corners_are_cut_and_the_centre_is_whole()
// an opaque 40x30 frame, within (40, 30), radius 8, hairline alpha 0. Alpha, at output
// coordinates (picture + 2): (2, 2) -> 0; (41, 31) -> 0; (4, 4) -> 184; (10, 2) -> 255;
// (22, 17) -> 255.
#[test] fn the_hairline_is_one_texel_inside_the_edge()
// an opaque 40x30 frame of [30, 20, 10, 255], radius 0, hairline [255, 255, 255, 36]:
// picture texels (20, 0), (0, 15), (39, 15), (20, 29) -> [45, 53, 62, 255];
// (20, 1) and (20, 15) -> [10, 20, 30, 255].
#[test] fn the_border_is_transparent_and_repeats_the_edge_colour()
// a 40x30 opaque frame whose red is 5 * x, PLAIN: output (0, 10), (1, 10) -> red 0, alpha 0;
// (42, 10), (43, 10) -> red 195, alpha 0; (0, 0) and (43, 33) -> alpha 0; no border texel has alpha.
#[test] fn a_one_by_one_window_bakes()
// a 1x1 frame [30, 20, 10, 255], within (170, 115), radius 8, hairline alpha 0 -> 5x5;
// at(2, 2) == [10, 20, 30, 255]; the other 24 texels are [10, 20, 30, 0].
#[test] fn a_zero_box_or_a_hostile_frame_is_refused()
// within (0, 115) -> Err(EmptyCrop); width 8193 -> BadDimensions; stride 4 for width 2 ->
// BadStride; 3 bytes for 2x2 -> ShortData; nothing panics.
#[test] fn a_baked_picture_prints_sizes_not_pixels()
```

- [ ] **Step 2:** from `celestina-rs/`, `cargo test -p celestina-shell thumbnail` → FAIL (no module).
- [ ] **Step 3:** move the two filter loops of `crop_scale` into `box_means` (four sums, not three) and make `crop_scale` call it, emitting `[r, g, b, 255]` as today. Run `cargo test -p celestina-shell thumbnail::tests` → every existing test passes unchanged (`downscale_averages_blocks`, `downscale_mean_rounds_to_nearest`, `premultiplied_argb_is_made_opaque_never_passed_on_as_straight_alpha`, `odd_sizes_cover_every_source_pixel_once_per_axis`, `hostile_dimensions_are_refused_before_reading` and the rest).
- [ ] **Step 4:** implement `bake.rs`; extend `thumbnail.rs`'s head comment with one paragraph on the baked window picture (it has alpha and a border; the preview stays opaque).
- [ ] **Step 5:** the three fast checks from `celestina-rs/` and from `celestina/` → pass.
- [ ] **Step 6:** commit `celestina-maintenance: Add the bake of a window picture to the shell's pure domain`.

### Task 4 (`CEL-D-030.4`): one capture worker, two askers

**Files:**
- Modify: `celestina/src/capture/windows.rs` (head `:1-26`; types `:45-69`; `Shooter` `:137-170`; `Command`, `ShotsHandle`, `spawn`, `Live` `:172-268`; `State`, `run` `:270-441`; the tests' stand-in `:451-592`)
- Modify: `celestina/src/capture/windows/wayland.rs:256-302` (`shoot`), its head `:1-32`, its imports `:37`
- Modify: `celestina/src/capture/windows/link.rs` (head; `ShotsLink`)
- Modify: `celestina/src/message.rs:164-166` (one variant after `WindowShot`), `celestina/src/app.rs:3121-3134` (`drop_window_shots`), `:4324-4329` (the arm)
- Test: the `tests` modules of `windows.rs` and `link.rs`; `celestina/src/island/tests/mission.rs` (after `a_lock_status_line_drops_every_islands_pictures`, `:1147`)

**Interfaces:**
- Consumes: Task 3's `bake`, `BakeStyle`, `Baked`; `thumbnail::{cover_side, crop_scale, Frame, Rect}`; `capture::BufferSpec`.
- Produces:

```rust
// capture/windows.rs
/// How many shelf wishes may wait; more are dropped.
pub const MAX_SHELF_PENDING: usize = 64;

/// One window's frame as the compositor gave it: checked geometry and the
/// bytes read back. `Debug` prints the geometry and the length only.
pub struct RawShot { pub spec: BufferSpec, pub bytes: Vec<u8> }
impl RawShot { #[must_use] pub fn frame(&self) -> Frame<'_>; }

/// What the shelf wants of one window: its id, the box its picture must fit
/// in device pixels, and how the picture is finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShelfWish { pub window: u64, pub within: (u32, u32), pub style: BakeStyle }

/// One baked window picture for the shelf, tagged with the generation that asked.
#[derive(Clone, Debug, PartialEq)]
pub struct ShelfReply { pub generation: u64, pub window: u64, pub picture: Baked }

/// What the worker publishes: which asker it is for, and the picture.
#[derive(Clone, Debug, PartialEq)]
pub enum Reply { Menu(ShotReply), Shelf(ShelfReply) }

pub trait Shooter: Send + 'static {
    type Link;
    fn open(&mut self, stop: &dyn Fn() -> bool) -> Result<Self::Link, OpenError>;      // unchanged
    fn idle(&mut self, _link: &mut Self::Link) -> bool { true }                         // unchanged
    /// Captures `window` over `link`: the raw frame, with nothing shrunk.
    fn shoot(&mut self, link: &mut Self::Link, window: u64, deadline: Instant,
             stop: &dyn Fn() -> bool) -> Result<RawShot, ShotError>;
}

impl ShotsHandle {
    pub fn shoot(&self, opening: u64, wishes: Vec<ShotWish>) -> Result<(), Gone>;      // unchanged
    pub fn end(&self, opening: u64);                                                    // unchanged
    /// Makes `generation` the shelf's current one and queues `wishes` behind
    /// its earlier ones. Generation 0 is "none" and is ignored.
    pub fn shelf(&self, generation: u64, wishes: Vec<ShelfWish>) -> Result<(), Gone>;
    /// Ends the shelf's `generation` if it is still current.
    pub fn end_shelf(&self, generation: u64);
}
pub fn spawn(shooter: impl Shooter, publish: impl FnMut(Reply) -> bool + Send + 'static,
             shutdown: &Arc<AtomicBool>) -> io::Result<(ShotsHandle, Worker)>;

// capture/windows/link.rs
impl ShotsLink {
    pub fn is_running(&self) -> bool;                                                   // unchanged
    pub fn carry_out(&mut self, orders: Vec<ShotOrder>, spawner: &dyn Spawner);         // unchanged
    /// Asks the worker for the shelf's pictures, starting it when none runs.
    /// The generation the replies will carry.
    pub fn ask_shelf(&mut self, wishes: Vec<ShelfWish>, spawner: &dyn Spawner) -> u64;
    /// A lock, or the shelf going away: what waits is dropped, the shot in
    /// flight stops and every reply of the old generation is refused.
    pub fn drop_shelf(&mut self);
    /// Whether `reply` is of the generation in force.
    #[must_use] pub fn takes_shelf(&self, reply: &ShelfReply) -> bool;
}

// message.rs
/// One baked window picture for the shelf of minimized windows, from the
/// window-shot worker, tagged with the shelf's generation (CEL-D-030).
Message::ShelfShot(crate::capture::windows::ShelfReply)

// app.rs
/// A lock: the shelf's generation ends and every Island forgets its window
/// pictures; the textures to free.
pub(crate) fn drop_all_shots(islands: &mut Islands, shots: &mut ShotsLink, now: Instant) -> Vec<PixmapId>;
```

The worker's rules (`run`), the part no signature fixes:
- Two lanes with the fields `State` has today (`tag`, `link`, `queue`, `taken`, `dead`, `relinked`), the menu's over `ShotWish`, the shelf's over `ShelfWish`. The handle holds two `Arc<AtomicU64>`: `current` (the menu's opening, as today) and `shelf` (the generation). `Command` gains `Shelf { generation, wishes }`.
- **The menu lane is today's code:** `reset` on a new opening, `accept` up to `MAX_SHOTS` per opening, the link kept while the opening is current, reopened once after a loss and then dead, dropped with the opening.
- **The shelf lane:** a command of a generation that is not current is stale; a new generation resets the lane. `accept` skips a wish whose `within` has a zero side and a window already waiting, and takes wishes only while fewer than `MAX_SHELF_PENDING` wait (the bound is on what waits, not on the generation). The lane holds its link only while it has wishes: when its queue is empty the link is dropped and `dead` and `relinked` clear, so the next batch tries afresh. An `open` that fails with `Unavailable` or `Lost` drops what waits (one `debug` line); a link lost twice with wishes still waiting drops them (one `debug` line).
- **Each turn:** read the commands (block for `POLL` only when both queues are empty); bring both lanes in line with their atomics; take the menu's next wish, else the shelf's; when the turn's job is not the menu's and the menu holds a link, pump it (`Shooter::idle`) as today's idle branch does; open the job's lane's link if it has none; shoot with the deadline `SHOT_TIMEOUT` and the job's own stop (`shutdown`, or its lane's atomic no longer its tag); if that stop is raised, publish nothing.
- **Finishing, on the worker's thread:** the menu: `crop_scale(&raw.frame(), whole, cover_side((w, h), wish.tile))` → `Reply::Menu`; the shelf: `bake(&raw.frame(), wish.within, &wish.style)` → `Reply::Shelf`. A filter error is `ShotError::Failed`: one `debug` line with the window id and the error, the next wish runs.
- Log lines keep the prefix `window shots:`; shelf lines say `shelf window {id}`. No title, no pixel.

`WaylandShooter::shoot` (`wayland.rs:256-302`) takes `window: u64` instead of `&ShotWish`, and its last eight lines (`Frame`, `cover_side`, `crop_scale`) become `Ok(RawShot { spec, bytes })`. Everything before them, and the drop of the shot before the bytes are used, stays.

`ShotsLink`: a field `shelf_generation: u64` that starts at 1 and a field for the generation a failed start gave up. `ask_shelf` starts the worker as `carry_out` does (a failed start is one `warn`, "the shelf keeps its boxes", once per generation), calls `handle.shelf(generation, wishes)`, drops a handle that answers `Gone`, and returns the generation. `drop_shelf` calls `handle.end_shelf(generation)` when a worker runs, then adds one to the generation. `Live::spawn` maps `Reply::Menu` to `Message::WindowShot` and `Reply::Shelf` to `Message::ShelfShot`.

`App`: `drop_window_shots` (`app.rs:3124`) calls `drop_all_shots(&mut self.islands, &mut self.shots, Instant::now())` in place of `self.islands.drop_window_shots(..)`; nothing else in it changes. The new arm, beside `Message::WindowShot`, is exactly `Message::ShelfShot(_) => {}`: nothing asks for a shelf picture in this unit, so none arrives. **`CEL-D-031` replaces that arm's body** with: if `self.shots.takes_shelf(&reply)`, hand `reply` to the shelf; **and it calls** `self.shots.ask_shelf(wishes, &crate::capture::windows::Live::new(sender.clone()))` when a window enters the list, at start and after an unlock, and `self.shots.drop_shelf()` when the duty goes off.

- [ ] **Step 1: the stand-in follows the seam.** In `windows.rs`'s tests: `Fake::shoot` takes `window: u64` and returns `raw(window)`, a 1×1 `RawShot` (`BufferSpec { format: Argb8888, width: 1, height: 1, stride: 4 }`, bytes `[252, 251, (window % 200) as u8, 255]`), so the menu's picture is the `Thumb` `picture(window)` builds today; `Shared` gains `unlisted: Mutex<Vec<u64>>` (answers `ShotError::NotListed`), `short: Mutex<Vec<u64>>` (answers a `RawShot` whose spec says 4×4 and whose bytes are 3 long) and `in_flight`/`max_in_flight` counters; `Rig.replies` is a `Receiver<Reply>`, `windows_of` reads `Reply::Menu` windows, and a new `shelf_windows_of(&rig, count)` reads `Reply::Shelf` windows; `shelf_wish(window)` is `ShelfWish { window, within: (170, 115), style: BakeStyle { backing: [11, 12, 16], hairline: [255, 255, 255, 36], radius: 8 } }`. In `link.rs`'s tests `Idle::shoot` follows the signature. No existing test's name or assertion changes.
- [ ] **Step 2: failing tests.**

```rust
// windows.rs
#[test] fn a_shelf_wish_is_baked_on_the_worker_and_tagged_with_its_generation()
// shelf(7, [shelf_wish(30)]) -> Reply::Shelf { generation: 7, window: 30, picture } with
// picture.width == 5, picture.height == 5, picture.content() == (1, 1).
#[test] fn menu_wishes_go_before_shelf_wishes()
// gate on 30; shelf(1, [30, 31, 32]); started; shoot(1, [wish(10), wish(11)]); release ->
// shared.shots windows in order: 30, 10, 11, 31, 32.
#[test] fn a_menu_opening_and_its_end_leave_the_shelf_queue_alone()
// gate on 30; shelf(1, [30, 31]); started; shoot(1, [wish(10)]); end(1); shoot(2, [wish(20)]);
// release -> Shelf 30 and Shelf 31 are both published, and Menu 20.
#[test] fn ending_the_shelf_generation_leaves_the_menu_alone()
// gate on 10; shoot(1, [wish(10), wish(11)]); started; shelf(1, [shelf_wish(30)]); end_shelf(1);
// release -> Menu 10, Menu 11; no Shelf reply within QUIET; 30 never shot.
#[test] fn a_shelf_shot_in_flight_is_not_published_after_its_generation_ends()
// gate on 30; shelf(1, [30, 31]); started; end_shelf(1); release -> nothing within QUIET;
// one shot; the shelf's link is dropped.
#[test] fn the_askers_have_their_own_links_and_never_shoot_at_once()
// shoot(1, [wish(10)]) and shelf(1, [shelf_wish(30)]) -> opens == 2, max_in_flight == 1.
#[test] fn the_shelf_link_goes_when_its_queue_is_empty()
// shelf(1, [30]); reply; the link's drop is seen; shelf(1, [31]) opens another (opens == 2).
#[test] fn at_most_sixty_four_shelf_wishes_wait()
// gate on 0; shelf(1, 0..100); started; release -> exactly windows 0..64 are shot;
// then shelf(1, [500]) is served: the bound is on what waits.
#[test] fn a_window_already_waiting_is_not_queued_twice()
#[test] fn a_shelf_wish_with_an_empty_box_is_refused()
// within (0, 115) and (170, 0): never shot; the next wish of the batch is.
#[test] fn a_shelf_window_that_closed_is_skipped_and_the_next_runs()
// unlisted [30]; shelf(1, [30, 31]) -> only Shelf 31.
#[test] fn a_hostile_frame_is_one_failed_window_in_either_lane()
// short [10, 30]; shoot(1, [wish(10), wish(11)]) -> only Menu 11;
// shelf(1, [30, 31]) -> only Shelf 31.
#[test] fn a_shelf_batch_without_the_protocol_is_dropped_and_the_next_tries_again()
#[test] fn a_shelf_connection_lost_twice_drops_what_waits()
#[test] fn shutdown_in_the_middle_of_a_shelf_shot_stops_the_worker()
#[test] fn a_shelf_reply_and_a_raw_shot_print_sizes_not_pixels()

// link.rs
#[test] fn asking_the_shelf_starts_the_worker_and_returns_the_generation()
// ask_shelf(..) == 1; is_running(); a second ask does not start another worker.
#[test] fn dropping_the_shelf_changes_the_generation_and_refuses_old_replies()
// takes_shelf(reply of 1) is true; drop_shelf(); it is false; ask_shelf(..) == 2;
// takes_shelf(reply of 2) is true. drop_shelf() with no worker running starts none.
#[test] fn a_worker_that_cannot_start_leaves_the_shelf_without_pictures_once_per_generation()

// island/tests/mission.rs
#[test] fn a_lock_drops_the_shelfs_generation_with_the_menus_pictures()
// two_pictured(); a ShotsLink that took ask_shelf (the Counting spawner pattern of link.rs,
// moved to a pub(crate) test helper if mission.rs cannot reach it);
// drop_all_shots(&mut islands, &mut shots, t) == [PixmapId(1), PixmapId(1)];
// shots.takes_shelf(&reply of generation 1) is false; the Islands queued their End orders.
```

- [ ] **Step 3:** `cargo test -p celestina capture::windows` → the new tests FAIL to compile or fail.
- [ ] **Step 4:** implement, in this order: `RawShot` and the `Shooter` change with `wayland.rs`; the two lanes; `ShotsLink`; the message, `Live` and the two `app.rs` edits. Rewrite the heads of `windows.rs`, `wayland.rs` and `link.rs` to say what is now true (two askers, who cancels what, where the picture is shrunk).
- [ ] **Step 5:** `cargo test -p celestina capture::` and `cargo test -p celestina island::` → PASS, the fifteen existing worker tests among them: `wishes_are_captured_in_order_and_published_one_by_one`, `a_later_batch_of_the_same_opening_follows_on_the_same_link`, `a_new_opening_drops_the_old_queue_and_opens_a_new_link`, `ending_the_opening_publishes_nothing_more_and_drops_the_link`, `ending_an_old_opening_leaves_the_current_one_alone`, `a_failed_window_does_not_stop_the_next`, `a_lost_connection_is_reopened_once_then_the_opening_is_dead`, `an_idle_link_is_pumped_and_dropped_once_it_is_dead`, `an_open_given_up_because_of_a_stop_leaves_the_opening_alive`, `a_connection_that_cannot_open_makes_the_opening_dead`, `without_the_protocol_nothing_is_published_and_the_next_opening_tries_again`, `at_most_sixty_four_windows_are_captured_per_opening`, `shutdown_stops_the_worker_and_join_returns`, `a_window_buffer_must_fit_the_budget`, `a_reply_prints_sizes_not_pixels`; `link.rs`'s two; `wayland.rs`'s `an_identifier_that_is_not_a_window_id_is_ignored`; and `island/tests/mission.rs` whole.
- [ ] **Step 6:** fast checks → pass. Commit `celestina-maintenance: Replace the window-shot worker's single asker with two, the menu and the shelf`.

### Task 5 (`CEL-D-030.5`): niri's shelf event and the remembered tile sizes

**Files:**
- Create: `celestina/src/providers/niri_shelf.rs`, `celestina/src/providers/tile_sizes.rs`
- Modify: `celestina/src/providers/mod.rs:13-14` (two `pub mod` lines), `celestina/src/providers/niri.rs` (head `:11-31`; `spawn` `:618-641`; `StreamNews` `:643-649`; `stream_worker` `:665-712`; `session` `:751-872`; test helpers `:1351-1392`), `celestina/src/message.rs:31` (one variant after `NiriMove`), `celestina/src/app.rs:4337` (one arm)
- Test: the new files' `tests` modules; `niri.rs`'s

**Interfaces:**
- Consumes: `providers::niri::{variant_name, NiriModel, Window}`, `providers::niri_move::MAX_OUTPUT_NAME`.
- Produces:

```rust
// providers/niri_shelf.rs
/// Whether a tile of an output's active workspace covers the strip of the
/// shelf of minimized windows; an event of the author's niri fork.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShelfEvent {
    MinimizeShelfChanged { output: String, covered: bool },
    /// The stream ended after an event was seen (made by the worker): every
    /// strip counts as covered again.
    Lost,
}
/// `Some` for a well-formed `MinimizeShelfChanged` line, else `None`.
#[must_use] pub fn parse_shelf_event(line: &str) -> Option<ShelfEvent>;

// providers/niri.rs
pub enum StreamNews { Model(NiriModel), Move(MoveEvent), Shelf(ShelfEvent) }
/// What a session had in flight when it ended.
#[derive(Debug, Default)] struct InFlight { moving: bool, shelf: bool }   // replaces `moving: &mut bool`

// message.rs
/// The occupancy of the shelf's strip on one output, from the author's niri (CEL-D-030).
Message::NiriShelf(crate::providers::niri_shelf::ShelfEvent)

// providers/tile_sizes.rs
/// How many windows' sizes are remembered.
pub const MAX_REMEMBERED: usize = 1024;
/// The last tile size the niri model had for each window, kept after the
/// window leaves the model (a minimized window is not in it).
#[derive(Debug, Default)]
pub struct TileSizes { /* private */ }
impl TileSizes {
    /// Records every window of `model` whose tile size has two positive sides.
    /// An empty model (the stream lost) changes nothing.
    pub fn record(&mut self, model: &NiriModel);
    /// The last size recorded for `window`, in whole logical px.
    #[must_use] pub fn get(&self, window: u64) -> Option<(i32, i32)>;
    /// Forgets `window`: it is neither in the model nor minimized any more.
    pub fn forget(&mut self, window: u64);
    #[must_use] pub fn len(&self) -> usize;
    #[must_use] pub fn is_empty(&self) -> bool;
}
```

Wire format (the fork's, exact): `{"MinimizeShelfChanged":{"output":"DP-1","covered":true}}`. `parse_shelf_event` follows `parse_move_event` (`niri_move.rs:58-95`): the outer key first through `variant_name`, then the line as a `serde_json::Value` and the fields by hand; extra fields are accepted; a missing field, a wrong type, an empty `output` or one longer than `MAX_OUTPUT_NAME` chars gives `None`.

In `session`, the `Ok(None)` branch tries `parse_move_event`, then `parse_shelf_event`: a shelf event is published at once as `StreamNews::Shelf`, not coalesced and not logged, and sets `in_flight.shelf`; only then the skip log runs. `stream_worker` publishes, when a session ends: `Move(MoveEvent::Lost)` if `moving`, then `Shelf(ShelfEvent::Lost)` if `shelf`, then the empty model. `spawn` maps `StreamNews::Shelf` to `Message::NiriShelf`. The test helper `run_session_news` keeps its four results (the flag is `in_flight.moving`); a new `run_session_flight(path) -> (Vec<StreamNews>, InFlight)` serves the new tests; `run_session` skips `Shelf` as it skips `Move`.

`TileSizes::record`: past `MAX_REMEMBERED`, it removes windows that are not in `model`, lowest id first (niri's ids grow, so the lowest is the oldest), until the bound holds.

The `App` arm is exactly `Message::NiriShelf(_) => {}`. **`CEL-D-031` replaces its body** with the shelf's reaction to the event, **owns a `TileSizes`**, calls `record(&model)` in the `Message::Niri` arm before the model is stored, and calls `forget` for a window that left both the model and Melibea's list.

- [ ] **Step 1: failing tests.**

```rust
// niri_shelf.rs
#[test] fn the_line_decodes()
// r#"{"MinimizeShelfChanged":{"output":"DP-1","covered":true}}"# ->
// Some(ShelfEvent::MinimizeShelfChanged { output: "DP-1".to_owned(), covered: true }); and covered false.
#[test] fn extra_fields_are_accepted()
#[test] fn only_this_name_is_read()          // a move line, "WindowsChanged", "MinimizeShelf" -> None
#[test] fn hostile_lines_are_refused()
// missing "covered"; "covered":"yes"; "output":7; "output":""; an output of 5 MiB;
// {"MinimizeShelfChanged":null}; two outer keys; a truncated line -> all None, no panic.

// niri.rs, beside a_session_publishes_move_events_in_order_and_does_not_log_them
#[test] fn a_session_publishes_shelf_events_at_once_and_does_not_log_them()
// lines: covered true for DP-1, covered false for DP-2 -> two StreamNews::Shelf in order,
// SkipLog empty, in_flight.shelf true.
#[test] fn a_hostile_shelf_line_is_skipped_like_an_unknown_event()
// {"MinimizeShelfChanged":{"output":7}} -> nothing published, SkipLog has the name once.
#[test] fn a_stream_that_ends_after_a_shelf_event_publishes_lost()
// through stream_worker with a sink that stops it after the empty model, as
// a_session_that_ends_mid_move_publishes_lost does: Shelf(Lost) comes before the empty model,
// and after Move(Lost) when both were in flight.

// tile_sizes.rs (models built with Window { id, tile_size, ..Default::default() })
#[test] fn a_size_outlives_its_window()          // record {7: (1256, 1360)}; record a model without 7; get(7) is kept
#[test] fn a_new_size_replaces_the_old()
#[test] fn a_size_without_area_is_not_recorded() // (0, 0), (0, 500), (-3, 10): get is None, or the earlier size stays
#[test] fn the_empty_model_of_a_lost_stream_forgets_nothing()
#[test] fn the_memory_is_bounded_and_drops_the_oldest_absent_window()
// record ids 1..=1024 then a model of ids 2000..=2009 only -> len() == 1024, get(1) is None,
// get(11) is Some, get(2005) is Some.
#[test] fn forgetting_a_window_removes_it()
```

- [ ] **Step 2:** `cargo test -p celestina providers::` → FAIL.
- [ ] **Step 3:** implement; update the `//!` head of `niri.rs` (the stream paragraph names the shelf event beside the move events).
- [ ] **Step 4:** `cargo test -p celestina providers::` → PASS, with `unknown_events_are_skipped_not_fatal`, `a_session_skips_unknown_events_and_flushes_the_last_burst`, `a_session_publishes_move_events_in_order_and_does_not_log_them`, `a_hostile_move_line_is_skipped_like_an_unknown_event` and `a_session_that_ends_mid_move_publishes_lost` unchanged. Fast checks → pass.
- [ ] **Step 5:** commit `celestina-maintenance: Add niri's shelf event and the remembered tile sizes to the providers`.

### Task 6 (`CEL-D-030.6`): the drop-anchor actions, written by hand

**Files:** Modify `celestina/src/providers/niri.rs` (head `:28-31`; `NiriRequest` `:216-243`; `spawn` `:634-640`; `request_worker`, `perform` `:918-945`; tests `:1196-1239`); `celestina/src/app.rs` and `celestina/src/energy/mod.rs` only where the compiler names a use of `NiriRequest` after a move.

**Interfaces:**
- Consumes: `celestina_shell::melibea::BubbleAnchor` (`melibea.rs:160-190`; `BubbleAnchor::new(output, x, y, width, height) -> Option<Self>` refuses an empty or over-long output, a non-finite number and a non-positive size; its `Serialize` writes `output`, `x`, `y`, `width`, `height` in that order).
- Produces:

```rust
/// What the shell may ask the compositor to do.
#[derive(Clone, Debug, PartialEq)]
pub enum NiriRequest {
    FocusWorkspace(u64),
    FocusWindow(u64),
    PowerOffMonitors,
    Quit,
    /// The author's niri fork: a window dropped in the minimize zone of the
    /// anchor's output travels to this rectangle (output-local logical px).
    SetMinimizeDropAnchor { anchor: BubbleAnchor },
    /// The author's niri fork: drops on `output` travel to the configured anchor again.
    ClearMinimizeDropAnchor { output: String },
}
impl NiriRequest {
    /// The typed niri action, or `None` for an action of the fork that niri-ipc 26.4.0 lacks.
    #[must_use] pub fn action(&self) -> Option<Action>;
    /// The fork action's name, or `None` for a typed one.
    #[must_use] pub fn fork_name(&self) -> Option<&'static str>;
    /// The request as the one line niri reads, without the newline.
    /// # Errors
    /// The encoder's failure.
    pub fn line(&self) -> serde_json::Result<String>;
}
/// What the request worker knows about the fork's actions on this compositor.
#[derive(Debug, Default)]
pub struct ForkActions { /* private */ }
impl ForkActions {
    /// The compositor answered that it cannot read a fork action: none is sent again.
    #[must_use] pub fn absent(&self) -> bool;
    /// Records niri's refusal `message` of the fork action `name`; whether to
    /// log it (the first time the fork is found absent, and the first other
    /// refusal of each name).
    pub fn refused(&mut self, name: &'static str, message: &str) -> bool;
}
/// How long a reply line may be.
const MAX_REPLY_BYTES: u64 = 64 * 1024;
/// Writes `line` to the socket at `path` and reads niri's one-line reply.
fn exchange(path: &Path, line: &str) -> io::Result<Reply>;
fn request_worker(path: Option<&Path>, queue: &Receiver<NiriRequest>, shutdown: &AtomicBool);
fn perform(path: Option<&Path>, request: &NiriRequest, fork: &mut ForkActions);
```

The exact lines (the anchor's object is `serde_json::to_string(&anchor)`, which keeps the field order; the output of the clear is `serde_json::to_string(output)`, which escapes it; both are set into the fixed text with `format!`, because `serde_json::Value` sorts keys):

```
{"Action":{"SetMinimizeDropAnchor":{"anchor":{"output":"DP-1","x":20.0,"y":400.0,"width":160.0,"height":108.0}}}}
{"Action":{"ClearMinimizeDropAnchor":{"output":"DP-1"}}}
```

A typed request's line is `serde_json::to_string(&Request::Action(action))`, what `Socket::send` writes today.

How a raw request joins the path: it is a `NiriRequest` like any other, queued by `NiriProvider::request` on the same bounded queue (`REQUEST_QUEUE` 32, refused at once when full) and taken by the same `niri-requests` worker. `spawn` hands that worker the socket path it already reads for the stream (`niri.rs:623`). `perform` builds the line, and `exchange` connects a socket of its own, writes the line and a newline, reads one line of at most `MAX_REPLY_BYTES` and decodes it as `niri_ipc::Reply`; no time-outs, as `Socket::send` has none. `Socket` is no longer used for requests.

What `perform` does with the answer:
- Typed request: today's three `warn` lines, unchanged in text and level.
- Fork action while `fork.absent()`: nothing is sent, nothing is logged.
- Fork action answered `Err(message)`: `fork.refused(name, &message)`; when it returns `true`, one `debug` line (`niri: {name} refused: {bounded message}`). `refused` marks the fork absent exactly when `message` starts with `error parsing request` (the text niri's IPC server puts before every request it cannot decode, `src/ipc/server.rs`).
- Fork action not sent (no socket, a write or read error): one `debug` line each time; a compositor that is gone is already reported by the stream worker.
- Nothing is ever retried: a request is performed once.

- [ ] **Step 1: failing tests** (`fake_niri_requests(name, replies: Vec<&str>) -> (PathBuf, JoinHandle<Vec<String>>)`, a new helper in the shape of `fake_niri_sessions`, `niri.rs:1312`: it accepts one connection per reply, reads one request line, writes the reply and returns the lines it read):

```rust
#[test] fn requests_are_the_typed_niri_actions()
// the existing test, each `.action()` now compared as Some(..); and both fork requests give None.
#[test] fn the_drop_anchor_actions_are_written_by_hand()
// SetMinimizeDropAnchor { anchor: BubbleAnchor::new("DP-1", 20.0, 400.0, 160.0, 108.0) }.line()
// and ClearMinimizeDropAnchor { output: "DP-1".to_owned() }.line() are the two lines above, byte for byte;
// an output named `a"b` is written as "a\"b".
#[test] fn a_typed_request_is_written_as_niri_ipc_writes_it()
// FocusWindow(9).line() == serde_json::to_string(&Request::Action(Action::FocusWindow { id: 9 }));
// perform over a fake that answers {"Ok":"Handled"}: the fake read that line and a newline.
#[test] fn only_an_unreadable_request_marks_the_fork_absent()
// ForkActions: refused("SetMinimizeDropAnchor", "error parsing request: unknown variant ...") -> true,
// absent(); a second call -> false. A fresh one: refused(name, "no such output") -> true, not absent();
// again -> false; the other name -> true.
#[test] fn a_niri_without_the_fork_is_asked_once()
// fake with one reply {"Err":"error parsing request: unknown variant `SetMinimizeDropAnchor`"};
// perform Set, Clear, Set with one ForkActions -> the fake read exactly one line; then a typed
// request against a second fake is still sent.
#[test] fn another_refusal_does_not_mark_the_fork_absent()
// replies {"Err":"no such output"} then {"Ok":"Handled"}: both requests are read.
#[test] fn a_reply_past_the_bound_or_no_socket_is_an_error_not_a_panic()
// exchange against a fake that writes 100 KiB without a newline -> Err; perform with path None -> returns.
```

- [ ] **Step 2:** `cargo test -p celestina providers::niri` → FAIL.
- [ ] **Step 3:** implement; fix the uses of a moved `NiriRequest` the compiler names (`.clone()` at the use, never a new `Copy` wrapper); `request_queue_refuses_the_33rd_pending_request` and `a_stopped_request_worker_refuses_too` (`niri.rs:1191-1215`) and `energy/mod.rs:1171,1207` keep their assertions. Update the `//!` head's "requests" paragraph.
- [ ] **Step 4:** fast checks → pass.
- [ ] **Step 5:** commit `celestina-maintenance: Add the fork's drop-anchor actions to niri's request queue`.

### Task 7 (`CEL-D-030.7`): the nest check, the records

**Files:** Modify `celestina/docs/evidence/2026-11-29-cel-d-030-shelf-seams.md`, `celestina/STATUS.md`, the ledger row.

- [ ] `cargo build --release --locked --bin celestina` in the worktree's `celestina/`, with a private `CARGO_TARGET_DIR` (and the lock binaries and the two examples the smoke needs, as the CEL-D-023 evidence lists them under "Fast checks and builds").
- [ ] Smoke phases of the touched areas, in the background, under `env -i` as the Global Constraints say: `timeout -k 60 2700 sh scripts/smoke.sh --binary <target>/release/celestina --only bar,overview,phone` → `smoke: OK`. (`bar`: the niri provider and the workspaces piece; `overview`: the capture module; `phone`: the corner, which reads the move events through the same stream.)
- [ ] One nest at scale 1.5 with the installed patched niri, driven as the CEL-D-023 evidence describes under "Nest probe" (`dev-session.sh --own-bus --monitor none --once --probe`, the virtual pointer, the colour windows, the host guard). Record each as seen or not seen:
  1. the mini mission control's tiles show their windows' colours on the active and on a hidden workspace (the menu lane after the seam moved);
  2. a `block-out-from` window keeps its icon;
  3. closing and reopening the menu gives fresh pictures;
  4. the shell's log has no title and no pixel, no `shelf` line (nothing asks), and no `MinimizeShelfChanged` skip line when the nest's niri does not send it.
- [ ] Evidence: commands and exits, test counts before and after, the unit's changed lines outside documents (`git diff --numstat origin/main...`), the nest's results and captures (the nest's own colour windows only) under `celestina/docs/evidence/2026-11-29-cel-d-030-shelf-seams/`. Under **Limits**, what no check here can show: `Painter::picture_tilted`, `Anchoring::LeftTall`, the shelf lane against a real compositor, the shelf event and the drop-anchor actions against the fork with `U06` all have no caller or no peer until `CEL-D-031` and `U06`; they are proved by unit tests and stand-ins only. Under **Follow-up**: the decision record for the shelf as a second capturing surface is `CEL-D-031`'s.
- [ ] `STATUS.md`: one line for `CEL-D-030` (the seams are in, nothing visible, the shelf is `CEL-D-031`). No `README.md`, `VALIDATION.md` or decision record change: nothing a person uses changed.
- [ ] `bash scripts/check-architecture-contract.sh` → exit 0, and the documentation and language guards the CEL-D-025 evidence names (`bash scripts/check-documentation-contract.sh`, `python3 scripts/check-language-contract.py`) → exit 0.
- [ ] Commit `celestina-maintenance: Update the evidence and the status of the shelf seams`.

### Task 8 (controller): close

- [ ] `/simplify` on the unit's code diff, in the session, no subagents; fast checks again in both workspaces. `stop-slop` on the evidence and the `STATUS.md` line.
- [ ] Final review `CEL-D-030.R`: `/code-review` at high effort on the whole branch by a model other than the implementers', against this plan and the design's section 7. Ordinary unit off the sensitive paths: at most two rounds, the second reading only the fixes of the first. After the last round, a defect in what the unit set out to do is fixed and checked by the session; anything else goes under `Follow-up` in the evidence. One line in the evidence gives the rounds, the findings fixed and the findings deferred.
- [ ] Delivery note in the session's notes folder, outside the repository: branch, HEAD, checks run, what was not verified, and the section "Interfaces this unit hands to CEL-D-031" with any signature the review changed.
- [ ] Ask the author for the landing. Only on his word, from the canonical checkout: `python3 scripts/land-unit.py unit/celestina/CEL-D-030 --kind maintenance` (no `--smoke`: the unit is not registered as part of a series, so the landing runs the full smoke).

## Model table (heuristic estimate)

A guess from the kind of work, for the author to approve or change before Task 0.

| Task | Model tier | Reasoning | Why |
|---|---|---|---|
| 0, 8 (controller, reads each diff) | most capable | medium | holds the plan, judges diffs against it, runs the close |
| 1 painter | intermediate | medium | geometry is fixed by formula and tests; one short draw loop |
| 2 anchoring | lightest | low | one enum arm and one test |
| 3 bake | intermediate | medium | arithmetic on bytes with every value pinned by a test; one careful refactor of the shared filter |
| 4 capture worker | most capable | high | concurrency: two cancel flags, ordering, a seam that moves under fifteen tests that must not change |
| 5 shelf event, tile sizes | intermediate | medium | follows `niri_move.rs` line for line; a small bounded map |
| 6 drop-anchor actions | intermediate | medium | a transport replaced under existing behaviour; exact wire text |
| 7 nest and records | intermediate | medium | runs the guarded kit, writes evidence |
| `CEL-D-030.R` final review | a model other than the implementers', most capable available | high | the gate |

## Blocks and conditions

- **Opening** needs the documents unit that commits the design and this plan landed, so the ledger row's links resolve.
- **Not blocked by the fork.** Every task builds and tests without `U06`; the design says this unit may land before `U06` is installed. A stock or pre-`U06` niri never sends the shelf event, and nothing sends the drop-anchor actions until `CEL-D-031`.
- **`CEL-D-028`** (another session, in landing on 2026-11-29) touches `sheet/` and `tray/`, none of this unit's code files; the ledger and `STATUS.md` are the only shared files, and the landing resolves those.
- **Not provable in this unit:** anything on screen. The tilted picture, the left-edge surface and the shelf's pictures are first seen in `CEL-D-031`'s nests; the prototype's captures (`/home/toni/CODIGO/previews/2026-11-29-organizador-visual/nest/`) are the only visual record until then.
- **Not verified when this plan was written:** nothing was built or run. The numbers in Task 1's and Task 3's tests were computed by hand from the formulas given; if one is off by a rounding step, the formula wins and the executor corrects the number and says so in the evidence. The text of a stock niri's answer to an unknown action was read in the fork's `src/ipc/server.rs` (`error parsing request`), not observed on a socket. That `serde_json` writes `20.0` for the `f64` 20 is its documented behaviour, not run here.

## Interfaces this unit hands to CEL-D-031

Everything the shelf's plan may call. Fixed names are marked; the rest are this plan's.

```rust
// ── celestina-paint (crate root re-exports) ────────────────────────────────
pub struct Tilt { pub degrees: f32, pub eye: f32, pub scale: f32 }      // Clone, Copy, Debug, PartialEq
impl Tilt {
    pub const FLAT: Tilt;                                               // 0 degrees, eye 520, scale 1
    pub fn project(self, u: f32) -> (f32, f32);                         // (x from the left edge, height factor)
}
pub struct Strip { pub u0: f32, pub u1: f32, pub x0: f32, pub x1: f32, pub s: f32 }
pub fn strip_px(dpr: f32) -> f32;
pub fn tilt_strips(width: f32, pad: f32, tilt: Tilt, dpr: f32) -> Vec<Strip>;
impl Painter {
    pub fn picture_tilted(&mut self, id: PixmapId, rect: Rect, pad: f32, tilt: Tilt);   // FIXED NAME
}
// `rect` is the flat, unscaled box; the pivot is the middle of its left edge.
// `pad` for a baked picture drawn into `rect`: BAKE_BORDER as f32 * rect.w / content_width as f32.
// The same call draws any pixmap under the same projection (the pre-blurred shadow).

// ── celestina-wayland ──────────────────────────────────────────────────────
Anchoring::LeftTall        // left + top + bottom; LayerSpec.size.0 is the width, the height comes
                           // from the configure: read FrameCx::size.1 (surface) or
                           // OutputInfo::logical_size.1 (output); never 0 in a frame.

// ── celestina-shell::thumbnail ─────────────────────────────────────────────
pub const BAKE_BORDER: u32 = 2;
pub fn fit_size(source: (u32, u32), within: (u32, u32)) -> Option<(u32, u32)>;
pub struct BakeStyle { pub backing: [u8; 3], pub hairline: [u8; 4], pub radius: u32 }  // Clone, Copy, Debug, PartialEq, Eq
pub struct Baked { pub width: u32, pub height: u32, pub rgba: Vec<u8> }                // Clone, PartialEq, Eq; Debug: sizes
impl Baked { pub fn content(&self) -> (u32, u32); }
pub fn bake(frame: &Frame<'_>, within: (u32, u32), style: &BakeStyle) -> Result<Baked, ThumbError>;
// Upload with Painter::upload_rgba(&baked.rgba, baked.width, baked.height) (straight RGBA, sides <= 2048).
// The shelf's style: backing = Role::Card, hairline = Role::DividerStrong (a role CEL-D-031 adds in
// its first task; the token exists) with its alpha as a byte,
// radius = round(theme.radius_sm * 1.06 * highest output scale); within = ceil(160 * 1.06 * scale) x
// ceil(108 * 1.06 * scale).

// ── celestina::capture::windows ────────────────────────────────────────────
pub const MAX_SHELF_PENDING: usize = 64;
pub struct ShelfWish { pub window: u64, pub within: (u32, u32), pub style: BakeStyle } // Clone, Copy, Debug, PartialEq, Eq
pub struct ShelfReply { pub generation: u64, pub window: u64, pub picture: Baked }     // Clone, Debug, PartialEq
pub enum Reply { Menu(ShotReply), Shelf(ShelfReply) }
pub struct RawShot { pub spec: BufferSpec, pub bytes: Vec<u8> }
impl ShotsHandle {
    pub fn shelf(&self, generation: u64, wishes: Vec<ShelfWish>) -> Result<(), Gone>;
    pub fn end_shelf(&self, generation: u64);
}
// ── celestina::capture::windows::link ──────────────────────────────────────
impl ShotsLink {
    pub fn ask_shelf(&mut self, wishes: Vec<ShelfWish>, spawner: &dyn Spawner) -> u64;
    pub fn drop_shelf(&mut self);
    pub fn takes_shelf(&self, reply: &ShelfReply) -> bool;
}
// A window with no reply got no picture (closed, blocked, refused, timed out, no protocol): there
// is no failure message; the shelf keeps the box. A lock already calls drop_shelf (drop_all_shots).

// ── celestina::providers ───────────────────────────────────────────────────
pub enum ShelfEvent {                                                   // niri_shelf.rs
    MinimizeShelfChanged { output: String, covered: bool },             // FIXED NAME AND FIELDS
    Lost,
}
pub fn parse_shelf_event(line: &str) -> Option<ShelfEvent>;
pub enum NiriRequest {                                                  // niri.rs; Clone, Debug, PartialEq
    FocusWorkspace(u64), FocusWindow(u64), PowerOffMonitors, Quit,
    SetMinimizeDropAnchor { anchor: celestina_shell::melibea::BubbleAnchor },   // FIXED NAME AND FIELD
    ClearMinimizeDropAnchor { output: String },                                 // FIXED NAME AND FIELD
}
// Sent with the existing App::request(NiriRequest) / NiriProvider::request; the anchor is built with
// BubbleAnchor::new(output, x, y, width, height) (output-local logical px, the flat box).
pub const MAX_REMEMBERED: usize = 1024;                                 // tile_sizes.rs
pub struct TileSizes;                                                   // Debug, Default
impl TileSizes {
    pub fn record(&mut self, model: &NiriModel);
    pub fn get(&self, window: u64) -> Option<(i32, i32)>;
    pub fn forget(&mut self, window: u64);
    pub fn len(&self) -> usize;
    pub fn is_empty(&self) -> bool;
}

// ── celestina::message ─────────────────────────────────────────────────────
Message::ShelfShot(crate::capture::windows::ShelfReply)
Message::NiriShelf(crate::providers::niri_shelf::ShelfEvent)

// ── celestina::app: the three places CEL-D-031 fills ───────────────────────
// 1. `Message::ShelfShot(_) => {}`  -> if self.shots.takes_shelf(&reply) { the shelf takes it }
// 2. `Message::NiriShelf(_) => {}`  -> the shelf's covered state (Lost: every strip covered again)
// 3. it owns a TileSizes, calls record(&model) in the `Message::Niri` arm, and calls
//    self.shots.ask_shelf(..) / self.shots.drop_shelf() as section 8.3 of the design says.
pub(crate) fn drop_all_shots(islands: &mut Islands, shots: &mut ShotsLink, now: Instant) -> Vec<PixmapId>;
```
