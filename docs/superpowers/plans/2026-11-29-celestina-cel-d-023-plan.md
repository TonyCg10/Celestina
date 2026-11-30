# CEL-D-023 · window thumbnails in the mini mission control — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development. Steps use
> `- [ ]`. No per-task reviewer: the session reads each diff; `CEL-D-023.R` is the gate.

**Goal:** each tile of the mini mission control (`CEL-D-022`) shows a still picture of its window,
taken when the menu opens; without one the tile looks as it does today.

**Architecture:** one worker thread (in the shape of `capture/worker.rs`) opens a Wayland
connection per menu opening and captures one window at a time through `ext-image-copy-capture`,
shrinking each frame off the loop. The Island decides what to ask and owns the textures; the menu
body only draws them.

**Tech stack:** Rust, `wayland-protocols` 0.32.13 (`client`, `staging`, already a dependency),
`celestina-ui`/`celestina-paint`, `celestina-shell::thumbnail`. No new dependency.

**Spec:** [`2026-11-29-celestina-window-thumbnails-design.md`](../specs/2026-11-29-celestina-window-thumbnails-design.md), §2, §3, §6, §7. Approved by
the author on 2026-11-29. Read `AGENTS.md`, `celestina/AGENTS.md`,
`docs/standards/{language,verification,rust-cpp-qt-qml}.md` and
`python3 scripts/agent-context.py celestina` first.

**Approval:** the author approved this plan, its model table and local commits on the unit branch
and on the documents branch on 2026-11-29. Push and landing are not approved.

| Task | Model (heuristic estimate) |
|---|---|
| controller, reads each diff | Opus 5.5, medium |
| .1, .2, .5, .6 | Sonnet 5.5, medium |
| .3, .4 | Opus 5.5, medium |
| .R | Fable 5.2, high |

**Base:** Celestina `main` `94c74693` (celestina 1.46.0). Compositor with `U05`:
`~/.local/lib/celestina/niri`, built from NIRI-MELIBEA `616541b1`; `dev-session.sh` uses it.

## Global constraints

- Repository text is English; this unit adds no product copy.
- Worktree: `scripts/worktree.sh open celestina CEL-D-023` from the canonical checkout. Never edit
  `/home/toni/CODIGO/CELESTINA` itself.
- Local commits `celestina-milestone: <Imperative subject>` on the unit branch. No push, no
  `scripts/land-unit.py`, no production script, no version edit, no live-session command
  (`celestina`, `niri msg`) from any tool shell.
- Nests only, one at a time: `celestina/scripts/dev-session.sh --own-bus --once PREFIX --probe
  SCRIPT` under `env -i` with a private home, `CELESTINA_DDC=0`, `CELESTINA_BACKLIGHT=0`, fake
  `wpctl`/`pactl`, no system bus, a guard in the probe that aborts on the host's display, socket or
  bus; `timeout -k 60 2700`; never `-s KILL`, never `pkill` by name.
- Pixels: memory only. No pixel, mean colour or window title in a log line; `Debug` prints sizes.
- `unsafe` stays forbidden; frames are read with positioned reads, never mapped.
- Toolkit crates know nothing of the menu; `celestina-shell` knows nothing of Wayland.
- Do not touch `src/lock`, `scripts/` or any other sensitive path of `verification.md`.
- Visible change: preview <https://claude.ai/artifact/Xqhs647wiC754pPhD4Dfz2>, variant M1 with
  thumbnails, approved 2026-11-28.
- Values: 400 ms per window; at most 64 windows per opening; frame plus read-back ≤ 128 MiB;
  picture longer side ≤ 640; tile picture height 64; radius `theme.radius_sm`; hover
  `Role::ControlFill` over the picture (white 10 % in dark); focus outline `Role::Accent` 1.5.

## Review focus

1. The menu closes or travels to the list while a frame is pending: worker stops within one poll,
   no reply is drawn, textures are freed once the window is gone (Tasks 2, 4).
2. The screen locks with the menu open: textures freed at once, even with no frame callback, and no
   new request in that opening (Tasks 4, 5).
3. A window resizes between constraints and capture: one retry, then the icon (Task 3).
4. A window appears, or changes tile width, while the menu is open: captured once, never again; the
   same picture is cropped to the new shape (Task 4).
5. The output is unplugged with the menu open: textures freed, opening ended (Task 5).

## Files

| File | Change |
|---|---|
| `celestina/crates/celestina-paint/src/painter.rs` | `Painter::picture`, `cover_placement` |
| `celestina/crates/celestina-ui/src/{view,paint,reconcile,tree}.rs` | `ViewKind::Picture`, `View::at_once` |
| `celestina-rs/crates/celestina-shell/src/thumbnail.rs` | `cover_side` |
| `celestina/src/capture/storage.rs` (new) | the memfd/pool/buffer moved out of `worker.rs` |
| `celestina/src/capture/windows.rs` (new) | rules, `Shooter` seam, worker |
| `celestina/src/capture/windows/wayland.rs` (new) | the protocol client |
| `celestina/src/capture/{mod,worker}.rs` | module wiring, storage moved; header text |
| `celestina/src/sheet/{mission,body,mod,motion}.rs` | drawing, body queries, settle |
| `celestina/src/island/mission_shots.rs` (new), `island/mod.rs`, `island/tests/mission.rs` | lifecycle |
| `celestina/src/{app,message}.rs` | wiring, lock, output removal |

Each new file starts with a `//!` line saying what it is. Tasks run in order; no two writers at once.

Fast checks, from `celestina/` (and the same three in `celestina-rs/` for Task 2):

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

## Task 1 (`CEL-D-023.1`): the toolkit draws a covering, rounded picture

**Produces:**
- `Painter::picture(&mut self, id: PixmapId, rect: Rect, radius: f32, size: (u32, u32))`
- `pub(crate) fn cover_placement(rect: Rect, size: (u32, u32)) -> Rect`: scale
  `max(rect.w / w, rect.h / h)`, origin `rect`'s top left; a zero side returns `rect`.
- `ViewKind::Picture { id: PixmapId, size: (u32, u32), radius: f32 }` and
  `view::picture(key: Key, id: PixmapId, size: (u32, u32), radius: f32) -> View`
- `View::at_once(self) -> View`: the node enters at its full opacity and, when removed, leaves
  with no fade. Field `at_once: bool` on `View` and on the tree's slot.

- [ ] Failing tests:

```rust
// celestina-paint
#[test] fn a_wide_picture_covers_from_the_top_left()
// rect (10,20,80,64), size (640,320) -> (10,20,128,64)
#[test] fn a_tall_picture_covers_from_the_top_left()
// rect (0,0,80,64), size (100,400) -> (0,0,80,320)
#[test] fn a_picture_without_a_size_fills_the_rect()   // size (0,5) -> rect
// celestina-ui
#[test] fn a_node_added_at_once_is_opaque_on_its_first_frame()   // opacity 1.0 at insert time
#[test] fn a_node_added_at_once_leaves_without_a_fade()          // opacity 0.0 as soon as removed
#[test] fn a_picture_is_a_new_node_kind_that_measures_nothing()  // a changed id asks no relayout
```

- [ ] Implement: `picture` calls `backend.fill_image(rect, radius, image, cover_placement(..), WHITE)`;
  a released id draws nothing (as `draw_pixmap`). Add the `Picture` arm everywhere `ViewKind` is
  matched (`measure_changed`: `false`; the kind-name helper in `island/pages/mod.rs`).
- [ ] Fast checks pass; commit.

## Task 2 (`CEL-D-023.2`): rules and worker queue, no Wayland

**Produces:**

```rust
// celestina-shell/src/thumbnail.rs
/// The `max_side` that shrinks a `window` just enough to cover `tile` (device px):
/// ceil(longer side * min(1, max(tile.w / w, tile.h / h))), at most PREVIEW_MAX_SIDE, at least 1.
/// In u64 integers (cross-multiply to pick the larger ratio), so an exact result is not rounded up.
pub fn cover_side(window: (u32, u32), tile: (u32, u32)) -> u32;

// celestina/src/capture/windows.rs
pub const SHOT_TIMEOUT: Duration = Duration::from_millis(400);
pub const MAX_SHOTS: usize = 64;                       // per opening
pub struct ShotWish { pub window: u64, pub tile: (u32, u32) }          // Copy, Eq, Debug
pub struct ShotReply { pub opening: u64, pub window: u64, pub picture: Thumb }  // Clone, PartialEq, Debug
pub enum ShotError { Unavailable, NotListed, Stopped, TimedOut, Refused, Failed }  // thiserror
pub trait Shooter: Send + 'static {
    type Link;
    /// A connection for one opening; `None` without the protocol (one debug line).
    fn open(&mut self, stop: &dyn Fn() -> bool) -> Option<Self::Link>;
    fn shoot(&mut self, link: &mut Self::Link, wish: &ShotWish, deadline: Instant,
             stop: &dyn Fn() -> bool) -> Result<Thumb, ShotError>;
}
pub struct ShotsHandle;  // Clone
impl ShotsHandle {
    /// Makes `opening` the current one and queues `wishes` behind its earlier ones.
    pub fn shoot(&self, opening: u64, wishes: Vec<ShotWish>) -> Result<(), Gone>;
    /// Ends `opening` if it is still current.
    pub fn end(&self, opening: u64);
}
pub fn spawn(shooter: impl Shooter, publish: impl FnMut(ShotReply) -> bool + Send + 'static,
             shutdown: &Arc<AtomicBool>) -> io::Result<(ShotsHandle, Worker)>;
pub trait Spawner { fn spawn(&self, shutdown: &Arc<AtomicBool>) -> io::Result<(ShotsHandle, Worker)>; }
```

The current opening is an `Arc<AtomicU64>` (0: none) the handle writes and the worker reads;
`stop()` is "shutdown or no longer current". One thread, so at most one capture in the process. It
holds a `Link` only while its opening is current and checks that every `POLL`. A failed wish is a
`debug` line and the next one runs. A superseded opening's queue is dropped.

- [ ] Failing tests (fake `Shooter` recording calls, channel for replies, bounded `recv_timeout`):

```rust
#[test] fn cover_side_shrinks_to_cover_the_tile()
// (3840,2160),(177,96) -> 177; (1000,3000),(96,96) -> 288; (50,40),(96,96) -> 50;
// (8000,100),(96,96) -> 640; (0,0),(96,96) -> 1
#[test] fn wishes_are_captured_in_order_and_published_one_by_one()
#[test] fn a_later_batch_of_the_same_opening_follows_on_the_same_link()   // open() called once
#[test] fn a_new_opening_drops_the_old_queue_and_opens_a_new_link()
#[test] fn ending_the_opening_publishes_nothing_more_and_drops_the_link() // also mid-shoot
#[test] fn ending_an_old_opening_leaves_the_current_one_alone()
#[test] fn a_failed_window_does_not_stop_the_next()
#[test] fn without_the_protocol_nothing_is_published_and_the_next_opening_tries_again()
#[test] fn at_most_sixty_four_windows_are_captured_per_opening()
#[test] fn shutdown_stops_the_worker_and_join_returns()
#[test] fn a_reply_prints_sizes_not_pixels()
```

- [ ] Implement; fast checks in both workspaces; commit.

## Task 3 (`CEL-D-023.3`): the protocol client

**Consumes:** Task 2's `Shooter`; `energy::wire::{Link, Wire, POLL, SYNC_TIMEOUT}`;
`capture::{check_buffer, fits_budget, BufferSpec}`; `thumbnail::{crop_scale, cover_side}`.

**Produces:** `capture/storage.rs` with `pub(super) struct Storage { file, pool, buffer }`,
`Storage::create(&BufferSpec, &wl_shm::WlShm, &QueueHandle<S>) -> io::Result<Storage>` (generic
over the dispatch state), `release(self)`; moved from `worker.rs`, which then uses it.
`windows/wayland.rs`: `pub struct WaylandShooter` implementing `Shooter`; `windows::Live`
implementing `Spawner` over it, publishing `Message::WindowShot` (Task 5 adds the variant; this
task adds it to `message.rs` with an empty app arm).
`pub fn check_window_buffer(width: u32, height: u32) -> Option<BufferSpec>` in `windows.rs`:
`check_buffer(0, w, h, w * 4)` and `fits_budget(&[], bytes)`.

Binding imports: `wayland_protocols::ext::{foreign_toplevel_list::v1::client,
image_capture_source::v1::client, image_copy_capture::v1::client}`; the throwaway client
the throwaway client of the spike (`spike/client/src/main.rs` in a session notes folder outside the repository, not committed) showed them working (`event_created_child!` for the
list's `toplevel` event). Do not copy its mapping or file writes.

Per opening: bind `wl_shm`, `ext_foreign_toplevel_list_v1`, the toplevel source manager and the
copy capture manager, two syncs; handles with their `identifier` parsed as the niri id, at most
4096, `closed` ones dropped. Per window: find the handle (one more sync if unlisted) → source →
session (`Options::empty()`, no cursor) → destroy source → wait for `done` with `buffer_size` and
`shm_format` Argb8888 → `check_window_buffer` → storage → frame, `attach_buffer`, `damage_buffer`
whole, `capture` → wait `ready`/`failed`/`stopped`. `ready` with a transform other than normal is
`Failed`. `failed(buffer_constraints)`: destroy frame and storage, sync, retry once with the
latest constraints. On `ready`: `stop()` check, `read_exact_at`, `stop()` check, destroy frame,
session, storage, then `crop_scale(frame, whole, cover_side(..))`. Every exit path destroys what
it made. Events carry the window's serial as user data; stale ones are ignored. The link's drop
destroys handles, list and managers and flushes.

- [ ] Failing tests:

```rust
#[test] fn a_window_buffer_must_fit_the_budget()
// Some for (3840,2160) and (5120,2880); None for (7680,4320), (0,10), (8193,10)
#[test] fn an_identifier_that_is_not_a_window_id_is_ignored()  // "abc", "", "-1", "42" -> only 42
```

  Protocol behaviour is proved in the nest (Task 6), as `capture/worker.rs`'s is.
- [ ] Implement; fast checks (the existing capture tests still pass); commit.

## Task 4 (`CEL-D-023.4`): the menu draws pictures and the Island runs their life

**Consumes:** Tasks 1 and 2.

**Produces:**

```rust
// sheet/mission.rs
pub struct Shot { pub id: PixmapId, pub size: (u32, u32) }            // Copy, PartialEq, Debug
pub type Shots = HashMap<u64, Shot>;                                  // by window id
pub fn shot_key(window: u64) -> Key;        // Key::indexed("mc-shot", window)
pub fn shot_over_key(window: u64) -> Key;   // Key::indexed("mc-shot-over", window)
pub fn mission_view(theme, rows, count, layout, titles, hovered, shots: &Shots) -> View;
impl MissionBody {
    pub fn opening(&self) -> u64;           // process-unique from 1, set in `new`
    pub fn set_shot(&mut self, window: u64, shot: Shot, now: Instant) -> bool; // false: no tile
    pub fn clear_shots(&mut self, now: Instant);
    /// Tiles in shown order with their picture box in device px: ceil(width*dpr), ceil(64*dpr).
    pub fn wishes(&self, dpr: f32) -> Vec<ShotWish>;
}
// sheet/motion.rs
pub fn landed(&self, now: Instant) -> bool;   // not flying and not held
// sheet/mod.rs
pub fn mission_landed(&self, now) -> Option<&MissionBody>;   // open, not closing, motion landed
pub fn mission_openings(&self, now) -> Vec<u64>;             // open, old and leaving bodies still shown
pub fn mission_bodies_mut(&mut self) -> impl Iterator<Item = &mut MissionBody>;  // all of those
// island/mission_shots.rs
pub trait ShotTextures {                       // implemented for Painter; a fake in tests
    fn upload(&mut self, picture: &Thumb) -> Option<PixmapId>;
    fn release(&mut self, id: PixmapId);
}
pub enum ShotOrder { Shoot { opening: u64, wishes: Vec<ShotWish> }, End { opening: u64 } }
impl Island {
    fn sync_window_shots(&mut self, textures: &mut dyn ShotTextures, now: Instant);
    pub fn take_shot_orders(&mut self) -> Vec<ShotOrder>;
    /// Takes `reply` if its opening is this Island's open menu; true asks for a frame.
    pub fn window_shot(&mut self, reply: ShotReply) -> bool;
    pub fn wants_shot(&self, opening: u64) -> bool;
    /// Lock or output removal: forgets every picture, ends and blocks the opening, and
    /// returns the textures for the caller to free.
    pub fn drop_window_shots(&mut self, now: Instant) -> Vec<PixmapId>;
}
```

Drawing: a tile with a shot keeps its picture box and icon and adds, both `absolute(0, 0)`, sized
`width × 64` and `at_once`: the `picture` node (radius `radius_sm`), then a box (radius
`radius_sm`) with fill `ControlFill` when hovered and the 1.5 `Accent` stroke when focused. The
caption does not change. A tile without a shot is today's view, node for node.

`sync_window_shots` runs in `Island::frame` between `refit_sheets` and `layout`:
1. current = the open, not closing mission body's opening. A tracked opening that differs gets
   `End` and its pending pictures are dropped.
2. pending pictures of the current opening: `upload` (`painter.upload_rgba`), `set_shot`; a
   refused upload leaves the icon.
3. textures whose opening is not in `mission_openings(now)` are released. Pictures of a menu
   still closing or travelling away stay drawn until then.
4. if `mission_landed` and the opening is not blocked: wishes for windows not yet asked (at most
   64 per opening) as one `Shoot`.

- [ ] Failing tests (`island/tests/mission.rs`, helpers already there; `sheet/mission.rs`):

```rust
#[test] fn a_tile_with_a_picture_draws_it_under_the_outline()  // child order icon, shot, over
#[test] fn hover_lightens_over_the_picture_and_focus_strokes_it()
#[test] fn a_tile_without_a_picture_is_unchanged()             // view == today's
#[test] fn nothing_is_asked_while_the_menu_is_still_moving()
#[test] fn the_landed_menu_asks_every_tile_in_order_once()     // 101, 102, 301; second frame: none
#[test] fn the_tile_box_is_asked_in_device_pixels()            // dpr 1.5: height 96
#[test] fn a_window_that_appears_is_asked_once()
#[test] fn a_title_focus_or_size_change_asks_nothing()
#[test] fn a_reply_of_another_opening_is_dropped()
#[test] fn closing_ends_the_opening_and_keeps_pictures_while_shown()
#[test] fn the_textures_are_released_when_the_menu_is_gone()
#[test] fn travelling_to_the_list_ends_it_and_travelling_back_is_a_new_opening()
#[test] fn dropping_the_shots_returns_the_textures_and_asks_nothing_more()
#[test] fn reduced_motion_asks_on_the_first_frame()
```

- [ ] Implement; fast checks; commit.

## Task 5 (`CEL-D-023.5`): app wiring

**Consumes:** Tasks 3 and 4.

- `App`: `shots: Option<(ShotsHandle, Worker, Arc<AtomicBool>)>`, spawned at the first `Shoot`
  through `windows::Live` (a failed spawn is one `warn` and no pictures), stopped and joined with
  the other workers; `dead_textures: Vec<PixmapId>`, freed at the next frame when the painter is
  busy.
- After `island.frame(..)`: carry out `take_shot_orders()`.
- `Message::WindowShot(reply)`: the island that `wants_shot(reply.opening)` takes it and redraws;
  otherwise dropped.
- Lock: in the `Message::Lock` arm, a `LockMessage::Worker { event: Event::Line(_), .. }` (any
  status line of our lock child) drops the shots of every island, frees the textures now (not at a
  frame: a locked surface may get none), carries out the `End` orders and redraws. `src/lock` is
  not edited.
- `OutputEvent::Removed`: the same for that output's islands before `remove_output`.

- [ ] Failing tests in `app.rs`'s test module, over `Islands`:

```rust
#[test] fn a_lock_status_line_drops_every_islands_pictures()
#[test] fn removing_an_output_returns_its_textures_and_ends_its_opening()
#[test] fn a_reply_goes_only_to_the_island_that_waits_for_it()
```

  If an app method needs a runtime context to test, test the free function it delegates to.
- [ ] Implement; fast checks; commit.

## Task 6 (`CEL-D-023.6`): nest check, documents, ledger

- [ ] `cargo build --release --locked` in the worktree's `celestina/`.
- [ ] Smoke phases of the touched areas, in the background:
  `timeout -k 60 2700 sh scripts/smoke.sh --binary PATH --only bar,overview` → both pass.
- [ ] Nest probe (reuse the safe driver of `CEL-D-022`'s evidence: real pointer, GTK colour
  windows), at scale 1.5 and 1.0. Captures of the nest go to `docs/evidence/` (they show only the
  nest's own colour windows). Record each as seen or not seen:
  1. tiles of the active and of a hidden workspace show their window's colour; focus outline and
     hover lie above the picture; compare beside the approved preview;
  2. a `block-out-from` window (both values) and a closed-while-open window keep the icon;
  3. a window opened with the menu up gets a picture; a resized one keeps its crop;
  4. close, reopen: fresh pictures; travel to the list and back;
  5. a second launch under a stock niri (`CELESTINA_NEST_NIRI=/usr/bin/niri`, if installed and
     without the protocol): icons and one debug line;
  6. the shell's log holds no title or pixel, and one `capture` line per failure;
  7. resident memory before, with the menu open, and after closing.
  Not provable here, written as `VALIDATION.md` row `VAL-CEL-D-023`: real session after the next
  login, 4K and two monitors, frozen suspended window, lock with the menu open, opening hitch.
- [ ] Documents: ledger row `CEL-D-023` in `celestina/docs/plans/active/2026-11-25-cel-tracks.md`;
  evidence `celestina/docs/evidence/2026-11-29-cel-d-023-window-thumbnails.md` (commands, exits,
  limits, preview link and approval date); ADR `celestina/docs/decisions/0027-window-capture.md`
  recording that the 2026-10-17 decision against per-window capture is reversed for this menu only,
  indexed in that folder's README; `README.md`, `STATUS.md`, `capture/mod.rs`'s header.
  Run `bash scripts/check-architecture-contract.sh` → exit 0. `stop-slop` on the prose.
- [ ] Spec and this plan go to `docs/superpowers/{specs,plans}/` as
  `2026-11-29-celestina-window-thumbnails-design.md` and
  `2026-11-29-celestina-cel-d-023-plan.md` in a separate documents-only worktree for
  `suite CEL-TRACKS-DOCS-15` (check the number is free), subject `suite-maintenance: …`, row in
  `docs/plans/active/2026-11-25-cel-tracks-docs.md`.
- [ ] Commit.

## After the tasks

1. `/simplify` on the unit's diff, in the session, no subagents; fast checks again.
2. `CEL-D-023.R`: `/code-review` high on the whole branch, a model other than the implementer,
   counted as security (≤ 3 rounds, each later one reads only the fixes).
3. Delivery note `entrega-CEL-D-023.md` in the session's notes folder, outside the repository: branches, HEADs, checks run, what was not
   verified, and what waits for the author: landing `CEL-TRACKS-DOCS-15` and `CEL-D-023`
   (`python3 scripts/land-unit.py <branch> --kind …` only on the author's direct word).

## Known limits (accept or reject at approval)

- Two outputs with menus open at once: the later opening takes the worker; the earlier keeps icons
  for what it had not received.
- A picture of a window that closes or becomes blocked while the menu is open may stay in memory,
  and on a still-listed tile, until the menu closes.
- A lock by a program other than Celestina's does not free the pictures early; the compositor
  covers the screen and refuses new captures.
