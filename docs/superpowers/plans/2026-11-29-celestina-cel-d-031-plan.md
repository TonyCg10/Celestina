# CEL-D-031 Implementation Plan: the shelf of minimized windows

> Written outside the repository on 2026-11-29 from the design the author approved that day. Not
> approved itself yet: the author approves this plan, its decisions and its model table before
> Task 0. It is committed with the design by the next free `CEL-TRACKS-DOCS` unit as
> `docs/superpowers/plans/2026-11-29-celestina-cel-d-031-plan.md`.
>
> **The id.** `CEL-D-031` is the next free `CEL-D` id after `CEL-D-030` on 2026-11-29
> (`CEL-D-027`, `CEL-D-028` and `CEL-D-029` are other sessions'). The shelf is always the seams'
> unit plus one. If either id is taken when the unit opens, use the next free pair and rename: the
> branch, the worktree, the ledger row, the evidence file and folder, the commit subjects, the
> review name, `VAL-CEL-D-031`, the code comments that cite the unit and every `CEL-D-030` /
> `CEL-D-031` in this file.
>
> **Line anchors.** Every `file:line` below is of `main` at `dfe78085`, read before `CEL-D-030`
> landed. `CEL-D-030` moves lines in `app.rs`, `message.rs`, `providers/` and `capture/windows*`;
> find each site again by the name quoted beside its anchor.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. No reviewer per task: the session reads each diff; `CEL-D-031.R` is the gate.

**Goal:** Minimized windows leave the corner radial and live on a shelf on the left edge of every output: one column of still pictures of the windows, turned 22 degrees in perspective, that hides behind a concave scale while a window covers its strip and comes back when the pointer reaches the corner, a window is dragged or a window is minimized.

**Architecture:** A new product module `celestina/src/shelf/` owns one layer surface per output (`celestina-shelf`, Top, the whole left edge, 250 px wide) and replaces `celestina/src/corner/`, which is deleted in the same unit. The layout (the preview's `slots()`), the per-output state and the picture bookkeeping are pure and tested with an injected `now`; `Shelves` turns the app's news into one `Outcome` (surfaces to redraw, compositor requests, picture wishes, textures to free, a restore) that `App` applies in one place. Pictures come baked from the capture worker of `CEL-D-030` and are uploaded once to the process's one painter, so every output draws the same texture. niri alone minimizes; the shell only tells it where the gap is.

**Tech Stack:** Rust (toolchain pinned by `celestina/rust-toolchain.toml`); `celestina-paint` (`Painter::picture_tilted`, `Tilt`, femtovg 0.27 behind `Backend`), `celestina-wayland` (`Anchoring::LeftTall`, regions), `celestina-ui::{Animated, Motion, Reduced}`, `celestina-shell::{thumbnail, melibea}`; `niri-ipc = "=26.4.0"` unchanged. POSIX sh and Python 3 for the nest scripts. No new dependency.

**Spec:** [the shelf of minimized windows](../specs/2026-11-29-celestina-window-shelf-design.md), sections 2, 8, 9 and 10 (11 and 12 for the calls and what is left to the builder). Approved by the author on 2026-11-29. Approved preview: version 2, choices A1, P1 and F2, <https://claude.ai/artifact/EhVC1JkCinuveLXNmRd8Wj>, source `/home/toni/CODIGO/previews/2026-11-29-organizador-visual/index.html`; its `slots()`, `fall()`, `dims()` and constants are the reference for layout and behaviour. Reference for the perspective and the glass: the prototype's nest captures, `/home/toni/CODIGO/previews/2026-11-29-organizador-visual/nest/spike-shelf-captures.png` (the documents unit copies it under `docs/evidence/`; find it with `rg --files docs | rg spike-shelf-captures`). Throwaway prototype, reference only and never merged: `git -C /home/toni/CODIGO/CELESTINA.worktrees/spike-shelf diff main...spike/shelf -- celestina/src/spike_shelf.rs`; its facts are in the session notes (`organizador/hechos-spike.md`, not committed). The compositor side is the fork's unit `U06` (`NIRI-MELIBEA/docs/plans/U06-minimized-shelf.md`).

**Branch:** `unit/celestina/CEL-D-031`, opened with `scripts/worktree.sh open celestina CEL-D-031`. Kind `milestone`. Size: large; it touches `celestina/scripts/` (a sensitive path) and keeps window content in memory, so the final review counts as security: another model than the implementers', at most three rounds. Executed in a session of its own.

## Global Constraints

- All sizes are logical px; the shell is dark only; no tooltips; no keyboard focus on the shelf (the surface takes no keyboard; the selector `celestina bubbles select` stays the keyboard path).
- Surface: namespace `celestina-shelf`; `Layer::Top`; `Anchoring::LeftTall`; 250 px wide; `exclusive_zone: -1`; `KeyboardInteractivity::None`. Its local coordinates are the output's: it starts at the output's top-left corner.
- Thumbnail: the picture fitted into 160×108 keeping the window's proportion; 8 px corners and a 1 px hairline (both baked by `CEL-D-030`'s `bake`); shadow 0 8 22 px black at 45 % (offset 8 down, sigma 11); turned 22° about its left edge, eye 520 px; icon badge 30 px, 9 px outside the bottom-left corner on both axes; no title.
- Hover: turn 8°, size 1.06, veil `#ffffff14`. Pressed: size 0.96. A window with no picture: a `controlFill` box of its proportion with the icon 28 px in its centre. The gap: the same box, flat, its icon at 45 % opacity and 85 % in the drop zone.
- Column: x 20, gap 18 scaled by the size factor, centred on the middle of the height below the bar, newest on top, order never changes. Five full; falloff by distance from the centre: ≤ 2: size 1, opacity 1, blur 0; ≤ 3: 0.7, 0.6, 1.5 px; ≤ 4: 0.45, 0.25, 4 px; further not drawn. Centre: the middle of the list with five or fewer; else the third from the top, moved one window per wheel step up to the third from the bottom. No scrollbar, no "+N".
- Peek strip 215 px; band 250 px (the compositor fades it from 150 to 250); scale 48 px; drop zone 200 px (the compositor's).
- Motion: `fast` 100, `normal` 200, `slow` 350, `exit` 150 ms, curve `ONE_UI` for what moves and linear for what fades. Show and hide: slide 230 px and fade, `slow`. Place, size, turn, hover size and press: `normal`. Veil: `fast`. Entering and leaving: fade, `exit`. Gap 450 ms; hold 1200 ms. Reduced motion: slides, turns and size changes are instant (`Reduced::spatial`), fades stay.
- Pictures: asked once when a window enters the list, at most 64, kept baked in memory, released when the window leaves the list, the duty goes off or the session locks. Pixels never reach a disk, a log or the bus; no title and no pixel in a log line; every new `Debug` prints sizes only.
- Zero frames at rest in every state (nothing, shown, hidden, peek and still): `request_redraw` only while something animates, `redraw_after_withdrawable` for a deadline.
- `duties.bubbles` off, or Melibea's link not `Live`: no shelf drawn, empty regions, moves ignored, pictures released.
- The shell never minimizes because of a drop. The rectangles sent to the compositor are the flat, unturned boxes in output-local logical px.
- Fixed names, relied on by other plans, never renamed: `celestina-shelf`, `MinimizeShelfChanged { output, covered }`, `SetMinimizeDropAnchor { anchor }`, `ClearMinimizeDropAnchor { output }`, `minimize-shelf { width 250 }`, `falloff-from "left"`, `Painter::picture_tilted`. Everything in "Interfaces this unit hands to CEL-D-031" of the `CEL-D-030` plan is used with its name and signature as that section gives them.
- English everywhere except `celestina/src/copy.rs`. The accessible name stays the existing `copy::bubble_restore` (`"Restaurar {title}"`, "Restore {title}"); this unit adds no product copy. Documents quote a constant with an English gloss.
- `unsafe` stays forbidden outside `crates/celestina-wayland/src/egl.rs` and `crates/celestina-lock-verify/src/pam.rs`. No production `unwrap`, `expect` or `panic!`; no `#[allow]`, TODO, FIXME or HACK. Each new file starts with a `//!` line that says what it is.
- `niri-ipc` stays `=26.4.0`; the fork's text is read and written by `CEL-D-030`'s hand-written code only.
- Never touch `src/lock`, `src/polkit`, `.githooks`, any `AGENTS.md`, `docs/contracts|governance|standards`. `celestina/scripts/` is touched only in Task 7. `celestina-style/` is not touched: its row lands first (see "Before this unit").
- Never run `celestina`, `celestina-lock` or `niri msg` against the live session. Nests only, through `celestina/scripts/dev-session.sh` or `celestina/scripts/smoke.sh`, under the host-wide nest lock (`scripts/nest-run.sh`, `nest_lock_acquire`), `env -i` with a private home and runtime directory, `CELESTINA_DDC=0`, `CELESTINA_BACKLIGHT=0`, fake `wpctl`/`pactl`, a private Cargo target, one nest at a time, bounded by `timeout -k 60 2700`; never `-s KILL`, never `pkill` by name.
- Local commits only, subject `celestina-milestone: <Add|Fix|Update|Replace|Remove> ...` (the ledger registers the prefix `celestina:`). Nothing lands, is pushed, installed or activated without the author's word. No version edit: the landing applies the MINOR. The author's live niri configuration is his to edit.
- Tasks run in order, one writer at a time.

Fast checks, from `celestina/`:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Root guards, from the worktree's root: `bash scripts/check-architecture-contract.sh`, `bash scripts/check-documentation-contract.sh`, `python3 scripts/check-language-contract.py`.

## Decisions taken here (the design and the two other plans left them open; the author may overturn)

1. **Files.** `shelf/layout.rs`, `shelf/scale.rs`, `shelf/state.rs`, `shelf/pictures.rs`, `shelf/shadow.rs`, `shelf/paint.rs`, `shelf/mod.rs`.
2. **Two toolkit additions land here, in Task 1**, because `CEL-D-030` does not give them: `Painter::layer` (group opacity, with or without blur) and `Role::DividerStrong` (the token `dividerStrong` exists in `celestina-style/tokens.toml:91` and in `celestina_tokens`, but `celestina-paint`'s `Role` has only `Divider`; the `CEL-D-030` plan names the role as if it existed). If the author prefers, both move to `CEL-D-030` before it lands and Task 1 goes.
3. **The bar's top is the Island's exclusive zone** on that output (48 px today, `IslandState::exclusive_zone`), not the preview's 40: the column is centred on `(height + bar_top) / 2`. The layout takes `bar_top`; its tests use 40 so the preview's numbers apply as they are.
4. **The gap is flat**, during a drag and during a landing, as design section 2 says of the landing; the preview drew its ghost turned. A box of a listed window with no picture is turned like a picture.
5. **The column fades in `slow`** with its slide, as the design says; the preview's style sheet fades it in `normal`.
6. **The band does not fade.** It is a blur region of the compositor, on or off: it is sent while the strip is covered and the column's opacity is above 0, so it is there from the first frame of a show and goes with the last frame of a hide. The scale, which the shell paints, fades in `normal` as the design says.
7. **A peek opens when the pointer enters the scale's shape** (`in_scale`), as the design says and as `CEL-D-019` decided; the preview used a 58 px square.
8. **A pointer already on the shelf keeps it.** When the reason the column shows ends (the strip becomes covered, a drag ends, a hold runs out) while the last pointer sample is on the surface within 215 px of the edge, the shelf becomes a peek instead of hiding; it hides when the pointer leaves. A sample from before a move started is forgotten, as in the corner.
9. **One landing per output.** A second minimize during a landing takes the gap; the first window's thumbnail shows at once.
10. **The hold runs from the moment the window enters the list** (1200 ms), the gap 450 ms from that moment. Before that moment the gap waits at most 1200 ms from the request or the drop; a window that never enters the list leaves no gap.
11. **Which output holds.** A drop: the move's output. The bind: the output of the focused window when the request was sent. Any other way into the list: the output the shell's niri model still has for the window; when it has none, no shelf holds and the thumbnail fades in where a shelf shows.
12. **The first projection of a live link lands nothing**: its windows fade in.
13. **The wheel's place is forgotten** when the column hides and when a drag or a landing starts (the gap is on top). A positive `vertical` moves the centre one window down the list.
14. **Every drawn thumbnail takes a click**, the faded ones too, as in the preview; a click restores from the thumbnail's flat rectangle at its size then. The hit area is the settled flat rectangle. The gap takes no pointer.
15. **A sliver still gets a box.** `fit` never returns a side under 16 px; a picture of such a window is stretched to it.
16. **Boxes have no shadow** (a 45 % black shadow would show through `controlFill`); their corner radius shrinks with their size factor, as a baked picture's does. The gap has no blur of its own.
17. **The badge needs a theme icon.** A pictured window without one has no badge; a box without one shows the window's initial, as the corner's plate did.
18. **A leaving thumbnail keeps its picture for its fade** (150 ms), ended by the loop's timer whether or not a frame is drawn; a click restore, a lock and the duty going off release at once.
19. **Sixty-four pictures, newest first.** A window is asked once per generation of the worker's shelf lane, whatever came back; a window beyond the 64 is asked when room appears.
20. **The bake's scale** is the highest among the shelves present: each shelf's last frame scale, or `OutputInfo::scale` (the integer one) before its first frame.
21. **The shadow** is one CPU-blurred pixmap per thumbnail size at one texel per logical px, shared by every output, at most 96 kept.
22. **The strip's state is remembered by output name even with no shelf** (the duty off), at most 64 names: the fork sends the values once when the stream starts and then only on change.
23. **Unlock is the lock child's `StatusLine::Unlocked`.** A lock child that ends without it leaves boxes until the windows are minimized again; a lock by another program is not seen (as record 0027 says of the menu).
24. **The configured `anchor` of `minimize-drop-zone`** becomes the first gap's place on an output 1440 px tall with a 48 px bar: `x=20 y=-759 width=160 height=108`. It is used only when the shell set none.
25. **Strip stages of `dev-session.sh`:** `shelf`, `falloff`, `shelf-strength`, `strength`, in that order (Task 7).
26. **Journal lines:** `shelf: surface created`, `shelf: showing` (with a `state` field) and `shelf: nothing to show`, one per change.
27. **Without compositor blur the scale paints `controlFill` and nothing more**, as the corner's code does today; the design says "the opaque glass fallback, as today", and today there is none for the scale.
28. **The veil and a turned box are path fills** of the projected rounded rectangle (`paint::tilted_round_rect`), not textures.
29. **Press recoil runs in `normal`**, as the preview does; the corner used `fast`.
30. **`TileSizes::forget`** is called when a window leaves Melibea's list and the niri model does not hold it.

## Review Focus

Each line names the task whose tests pin it.

1. **An output removed while its shelf peeks or holds a drag.** Its shelf, its move and its remembered strip go; nothing is sent for it afterwards. Task 5 (`a_removed_output_forgets_its_shelf_and_its_move`, `a_peek_without_a_leave_goes_with_its_output`).
2. **Two outputs with different scales.** One bake at the highest scale, one texture drawn by both. Task 4 (`one_bake_is_asked_at_the_highest_scale`), Task 5 (`two_outputs_share_one_picture`).
3. **A window that leaves the list during its landing hold.** No gap and no dead thumbnail stay. Task 3 (`a_window_restored_during_its_landing_leaves_no_gap`).
4. **A move that ends without `Ended`** (`MoveEvent::Lost`, the duty off, the link lost). The gap goes and the drop anchor is cleared. Task 5 (`lost_clears_every_drag_and_the_anchor`, `a_link_that_is_not_live_ends_the_drag`).
5. **No window and 65 or more.** Nothing is drawn and no frame is asked; at most nine are laid out and 64 pictured. Task 2 (`nothing_is_laid_out_for_an_empty_list`, `a_long_list_draws_at_most_nine`), Task 4 (`at_most_sixty_four_pictures_are_asked_newest_first`).
6. **A picture that arrives after its window was restored**, or after a lock. It is dropped, never uploaded. Task 4 (`a_picture_for_a_window_no_longer_listed_is_dropped`, `a_reply_after_a_lock_is_dropped`), Task 6 (the `takes_shelf` guard).
7. **A lock during a drag.** The gap stays, every picture and texture is released at once. Task 5 (`a_lock_during_a_drag_keeps_the_gap_and_frees_the_pictures`).
8. **A window with no icon and no picture.** A box with its initial; never an empty rectangle. Task 3 (`a_window_with_no_picture_and_no_icon_shows_its_initial`).
9. **A 1 px tall or extremely wide window.** A box of at least 16 px, nothing divides by zero. Task 2 (`a_sliver_of_a_window_still_gets_a_box`, `hostile_proportions_are_safe`).
10. **The pointer leaving without a leave event.** A peek ends when the list empties and with its output. Task 3 (`the_list_emptying_closes_a_peek_without_a_leave`), Task 5 (as line 1).
11. **A niri without `U06`.** The shelf stays hidden until the corner is touched and shows boxes. Task 3 (`until_the_first_event_the_strip_counts_as_covered`), Task 5 (`a_compositor_that_never_reports_keeps_the_shelf_hidden_with_boxes`), Task 8 (the second nest).

## Files

| File | Change |
|---|---|
| `celestina/crates/celestina-paint/src/theme.rs` | `Role::DividerStrong` |
| `celestina/crates/celestina-paint/src/painter.rs`, `backend.rs` | `Painter::layer` |
| `celestina/src/shelf/layout.rs` (new) | `fit`, `fall`, `centre`, `slots`: the preview's layout, pure |
| `celestina/src/shelf/scale.rs` (new) | the concave scale's geometry, moved from `corner/geometry.rs` |
| `celestina/src/shelf/state.rs` (new) | `Shelf`: one output's state and motion, pure |
| `celestina/src/shelf/pictures.rs` (new) | `Pictures`: what is asked, kept, uploaded and released |
| `celestina/src/shelf/shadow.rs` (new) | the pre-blurred shadow and its cache |
| `celestina/src/shelf/paint.rs` (new) | painting a `Picture` |
| `celestina/src/shelf/mod.rs` (new) | `NAMESPACE`, `spec`, `Shelves`, `Outcome`, regions |
| `celestina/src/corner/` (four files) | deleted |
| `celestina/src/lib.rs:19` | `pub mod shelf;` replaces `pub mod corner;` |
| `celestina/src/app.rs`, `celestina/src/bubbles/mod.rs` | the wiring; `minimize_action` takes the gap |
| `celestina/scripts/dev-session.kdl`, `dev-session.sh`, `smoke/phone.sh` | the nest profile, the strip stages, the smoke's checks |
| `celestina/docs/decisions/0028-shelf-pictures.md` (new), `0003-no-dock.md`, `0020-phone-and-bubbles.md`, `0027-window-capture.md`, `README.md` | records |
| `celestina/README.md`, `STATUS.md`, `VALIDATION.md`, `docs/handover.md` | manual, status, validation rows |
| `celestina/docs/plans/active/2026-11-25-cel-tracks.md`, `celestina/docs/evidence/2026-11-29-cel-d-031-window-shelf.md` and its folder | ledger row, evidence, captures |

---

### Task 0 (controller): open the unit

- [ ] From the canonical checkout `/home/toni/CODIGO/CELESTINA`: `git worktree list`, `git log --oneline -5` and the ledger. Stop and ask the author unless all three hold: `CEL-D-030` is landed on `main` (its row says `done`), the `celestina-style` row of "Before this unit" is landed, and the documents unit that commits the design and this plan is landed. If a worktree, a branch or a row already claims `CEL-D-031`, rename as the header says.
- [ ] `scripts/worktree.sh open celestina CEL-D-031`; `python3 scripts/agent-context.py celestina` and read what it lists under "Read now".
- [ ] Read `CEL-D-030`'s delivery note in the session notes folder (its section "Interfaces this unit hands to CEL-D-031" with any signature the review changed) and compare it with the "Consumes" blocks below. A difference is resolved in favour of the landed code; say so in the evidence.
- [ ] Add the ledger row after the last `CEL-D` row of `celestina/docs/plans/active/2026-11-25-cel-tracks.md` (columns at line 86): unit `CEL-D-031`, prefix `celestina:`, status `active`, areas `celestina/src/shelf`, `celestina/src/corner` (removed), `celestina/src/app.rs`, `celestina/src/bubbles`, `celestina/crates/celestina-paint`, `celestina/scripts`, `celestina/docs/decisions`; diffstat `pending`; intended change: "Replace the corner of minimized windows with a shelf on the left edge of every output: one column of still pictures of the minimized windows turned in perspective, the newest on top, that hides behind the concave scale while a window covers its strip and comes back when the pointer reaches the corner, a window is dragged or a window is minimized; a click restores from the thumbnail (the author's request of 2026-11-29; visual organizer preview version 2, choices A1, P1 and F2, approved 2026-11-29; design `docs/superpowers/specs/2026-11-29-celestina-window-shelf-design.md`; plan `docs/superpowers/plans/2026-11-29-celestina-cel-d-031-plan.md`)"; evidence link to the stub below; author validation `VAL-CEL-D-031`.
- [ ] Evidence stub `celestina/docs/evidence/2026-11-29-cel-d-031-window-shelf.md` (use the opening day's date in the name if it is another day) with the headings of `2026-11-28-cel-d-019-corner-bubbles.md`: Date, Scope, Environment, Artifact, Preview (the artifact link, version 2, A1 + P1 + F2, approved 2026-11-29), Procedure, Result, Limits, Follow-up.
- [ ] Record in the evidence: the installed niri's `--version` and whether it has `U06` (`~/.local/lib/celestina/niri validate -c` on a file that holds only `minimize-shelf { width 250 }`: accepted or refused); where a `U06` binary is (`$HOME/.cache/melibea-u06-tgt/release/niri` is the `U06` plan's target).
- [ ] Baseline, from `celestina/`: `cargo test --workspace --locked` passes; record the count.
- [ ] Commit: `celestina-milestone: Add the ledger row and the evidence stub of the window shelf`.

### Task 1 (`CEL-D-031.1`): two toolkit seams, a group layer and the strong hairline

**Files:**
- Modify: `celestina/crates/celestina-paint/src/theme.rs:15-60` (`Role`, `Role::ALL`), `:148` (the field beside `divider`), `:229` (`color_of(scheme.divider)`), `:300` (`Theme::color`), tests at `:355-430`
- Modify: `celestina/crates/celestina-paint/src/painter.rs:236-275` (beside `blur_plan`, `blur_nested`), `:871-912` (`blurred`), `backend.rs:388-402` (beside `draw_blur`)
- Test: the two files' `tests` modules (pure functions; no GL context exists in tests)

**Interfaces:**
- Consumes: `celestina_tokens::Scheme::divider_strong` (`celestina-rs/crates/celestina-tokens/src/generated.rs:39`).
- Produces:

```rust
// theme.rs
Role::DividerStrong        // the scheme's `divider_strong` (#ffffff24): the hairline of a thumbnail
pub const ALL: [Role; 24]  // DividerStrong after Divider

// painter.rs
/// Draws `draw` in an offscreen layer of `rect` and back at the current
/// opacity, so what it paints fades as one thing; through a blur of `sigma`
/// logical px when the sigma is worth one. Inside another layer or blur, and
/// when the layer cannot be made, it draws plainly.
pub fn layer(&mut self, rect: Rect, sigma: f32, draw: &mut dyn FnMut(&mut Painter));
/// How a layer's content is drawn back: `None` plainly, `Some` blurred as
/// `blur_plan` says. `None` for a sigma under MIN_BLUR_PX or not finite.
fn layer_filter(sigma_px: f32) -> Option<(u32, f32)>;

// backend.rs
/// Draws the layer's content, unfiltered, over `rect` under the current alpha, clip and transform.
pub(crate) fn draw_layer(&mut self, l: &BlurLayer, rect: Rect);
```

`layer` shares its body with `blurred` through one private function that takes the filter; `blurred` keeps its behaviour exactly (a sigma under `MIN_BLUR_PX` still draws plainly there). A layer without a filter is made at the full `dpr`.

- [ ] **Step 1: failing tests.**

```rust
// theme.rs
#[test] fn the_strong_divider_is_the_tokens_hairline()
// Theme::dark().color(Role::DividerStrong) is white at alpha 0x24 / 255; Role::ALL.len() == 24
// and holds DividerStrong once.
// painter.rs
#[test] fn a_layer_blurs_only_when_the_sigma_is_worth_it()
// layer_filter(0.0), (0.49), (f32::NAN), (-1.0) -> None; layer_filter(0.5) == Some((1, 0.5));
// layer_filter(18.0) == Some(blur_plan(18.0)); blur_nested(1) is still true.
```

- [ ] **Step 2:** `cargo test -p celestina-paint` → FAIL (no variant, no function).
- [ ] **Step 3:** implement; every exhaustive `match` on `Role` the compiler names gains its arm.
- [ ] **Step 4:** the three fast checks → pass.
- [ ] **Step 5:** commit `celestina-milestone: Add a group layer and the strong divider role to the painter`.

### Task 2 (`CEL-D-031.2`): the layout and the scale's geometry, pure

**Files:**
- Create: `celestina/src/shelf/layout.rs`, `celestina/src/shelf/scale.rs`, `celestina/src/shelf/mod.rs` (only the `//!` head and `pub mod layout; pub mod scale;` for now)
- Modify: `celestina/src/lib.rs:19` (add `pub mod shelf;`; `pub mod corner;` stays until Task 6), `celestina/src/corner/geometry.rs` (`REST`, `BAND`, `MIN_SHAPE`, `concave_scale`, `corner_shape`, `in_scale`, `regions` and their tests move out; `quarter_disc` calls the moved `corner_shape`), `celestina/src/corner/mod.rs:28-30,65,518-520` and `corner/state.rs:26,307` (the corner calls the moved functions with its own 220 px height until Task 6 deletes it)
- Test: the two new files' `tests` modules

**Interfaces:**
- Consumes: `celestina_paint::{slices_of_path, Rect, ShapePath, KAPPA}`.
- Produces:

```rust
// shelf/scale.rs — moved, with the surface's height as a parameter (C, the screen's
// bottom-left vertex, is (0, bottom))
pub const REST: f32 = 48.0;
pub const SLICE: f32 = 2.0;                       // was corner::geometry::BAND
pub(crate) fn corner_shape(size: f32, bottom: f32, c1: (f32, f32), c2: (f32, f32)) -> ShapePath;
#[must_use] pub fn concave_scale(side: f32, bottom: f32) -> ShapePath;
#[must_use] pub fn in_scale(x: f32, y: f32, bottom: f32) -> bool;
/// The bands, SLICE px tall, that cover `path`, cut to `bounds` (width, height).
#[must_use] pub fn regions(path: &ShapePath, bounds: (f32, f32)) -> Vec<Rect>;

// shelf/layout.rs
pub const BOX: (f32, f32) = (160.0, 108.0);
pub const GAP: f32 = 18.0;
pub const X0: f32 = 20.0;
pub const FULL: usize = 5;
pub const MIN_SIDE: f32 = 16.0;
/// What a thumbnail is at a distance from the centre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fall { pub size: f32, pub opacity: f32, pub blur: f32 }
/// `None` past distance 4 and for a distance that is not finite.
#[must_use] pub fn fall(distance: f32) -> Option<Fall>;
/// The size of a window of `proportion` (width, height) fitted into BOX, each side
/// rounded half up and at least MIN_SIDE; BOX itself for a proportion with a side
/// that is not finite or not above 0.
#[must_use] pub fn fit(proportion: (f32, f32)) -> (f32, f32);
/// `n - 5`, or 0.
#[must_use] pub fn max_scroll(n: usize) -> usize;
/// The centre's index: (n - 1) / 2 with five or fewer, else scroll + 2.
#[must_use] pub fn centre(n: usize, scroll: usize) -> f32;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key { Window(u64), Gap(u64) }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face { Picture, Box, Gap }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry { pub key: Key, pub proportion: (f32, f32), pub face: Face }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot { pub key: Key, pub face: Face, pub rect: Rect, pub fall: Fall }
/// Where every drawn thumbnail goes. `entries` is newest first, a gap first of all.
/// `scroll` is clamped to `max_scroll` and counts as 0 while an entry is a gap.
#[must_use] pub fn slots(entries: &[Entry], scroll: usize, output: (f32, f32), bar_top: f32) -> Vec<Slot>;
```

`slots`, exactly as the preview's (`index.html:266-281` with `S.pos === 'mid'` and `cap = 0`): for each entry at index `i` with `fall(|i - centre|)` present: `(w, h) = fit(proportion)`, then `tw = round(w · size)`, `th = round(h · size)`; `total = Σ (th + GAP · size)` over the drawn ones (the last one's gap included); `y = round((output.1 + bar_top) / 2 − total / 2)`; each slot's rect is `(X0, round(y), tw, th)` and then `y += th + GAP · size` (the running `y` is not rounded). `round` is half up. A height or `bar_top` that is not finite gives no slots.

- [ ] **Step 1: failing tests.** Proportions of the preview (`index.html:223`, and the dragged terminal's 426×888): `LW (1100, 888)`, `VS (840, 888)`, `ST (1280, 800)`, `SL (560, 888)`, `SI (840, 520)`, `BO (700, 600)`, `KI (426, 888)`. `list(n)` is the first `n` of `[LW, VS, ST, SL, SI, BO, LW, SI, VS]` as `Entry { key: Window(i), face: Picture }`. Output `(1100.0, 960.0)`, `bar_top` 40 unless said.

```rust
// layout.rs
#[test] fn fit_keeps_the_proportion_inside_160_by_108()
// LW (134, 108); VS (102, 108); ST (160, 100); SL (68, 108); SI (160, 99); BO (126, 108); KI (52, 108).
#[test] fn the_falloff_table()
// fall(0.0), (1.5), (2.0) == (1, 1, 0); fall(2.5), (3.0) == (0.7, 0.6, 1.5);
// fall(3.5), (4.0) == (0.45, 0.25, 4.0); fall(4.01), (9.0), (NAN) == None.
#[test] fn the_centre_is_the_middle_up_to_five_then_the_third_from_the_top()
// centre(1, 0) == 0.0; (2, 0) == 0.5; (5, 0) == 2.0; (6, 0) == 2.0; (9, 4) == 6.0;
// max_scroll(5) == 0, (6) == 1, (9) == 4, (0) == 0.
#[test] fn nothing_is_laid_out_for_an_empty_list()
#[test] fn one_window_sits_in_the_middle_below_the_bar()
// rect (20, 437, 134, 108), fall full; with bar_top 48: y == 441.
#[test] fn three_windows()        // y 315, 441, 567; sizes 134x108, 102x108, 160x100
#[test] fn five_windows_are_all_full_size()
// y 194, 320, 446, 564, 690; sizes 134x108, 102x108, 160x100, 68x108, 160x99; every fall full.
#[test] fn the_sixth_window_shrinks_blurs_and_fades()
// y 149, 275, 401, 519, 645, 762; the sixth is (20, 762, 88, 76) with fall (0.7, 0.6, 1.5).
// scroll 1: y 149, 238, 364, 482, 608, 725; the first is 94x76 with that fall, the sixth full.
#[test] fn nine_windows_draw_seven_from_the_top()
// scroll 0: seven slots, y 121, 247, 373, 491, 617, 734, 823; the sixth 88x76 at 0.7,
// the seventh (20, 823, 60, 49) with fall (0.45, 0.25, 4.0); windows 7 and 8 are not drawn.
#[test] fn nine_windows_scrolled_to_the_middle_draw_all_nine()
// scroll 2: y 51, 108, 197, 315, 441, 558, 684, 810, 891; sizes 60x49, 71x76, 160x100, 68x108,
// 160x99, 126x108, 134x108, 112x69, 46x49; size factors 0.45, 0.7, 1, 1, 1, 1, 1, 0.7, 0.45.
#[test] fn a_long_list_draws_at_most_nine()      // 70 entries, every scroll 0..=65: len() <= 9
#[test] fn a_scroll_past_the_end_is_clamped()    // list(9), scroll 99 == scroll 4
#[test] fn a_gap_sits_on_top_and_forgets_the_scroll()
// [Gap KI] + list(3): rects (20, 252, 52, 108), (20, 378, 134, 108), (20, 504, 102, 108),
// (20, 630, 160, 100); the first has key Gap and face Gap.
// [Gap KI] + list(5), scroll 3: y 148, 274, 400, 526, 644, 770; the last is 112x69 at 0.7.
#[test] fn a_sliver_of_a_window_still_gets_a_box()
// fit((8000.0, 10.0)) == (160.0, 16.0); fit((10.0, 8000.0)) == (16.0, 108.0); fit((1.0, 1.0)) == (108.0, 108.0).
#[test] fn hostile_proportions_are_safe()
// fit of (0, 5), (-3, 4), (NAN, 1), (INFINITY, 1) == BOX; slots with a NAN height or bar_top is empty;
// an output 10 px tall still returns slots (nothing panics).

// scale.rs — the corner's tests, rewritten against a bottom of 960
#[test] fn the_scale_tapers_to_the_edges()
// in_scale(1, 959, 960), (10, 950, 960), (0, 960, 960); not (30, 930, 960), (49, 959, 960),
// (-1, 959, 960), (1, 911, 960).
#[test] fn the_shape_is_the_concave_scale()      // concave_scale(48, 960).contains agrees with in_scale at four points
#[test] fn regions_cover_the_scale()             // inside (0..=49, 911..=960); one holds (0.5, 959.5)
#[test] fn non_finite_input_is_safe()            // in_scale(NAN, ..) false; concave_scale(NAN | 0 | -4, 960) empty; a NAN bottom gives an empty shape
```

- [ ] **Step 2:** `cargo test -p celestina shelf::` → FAIL (no module).
- [ ] **Step 3:** implement; move the scale's geometry (move, do not copy: after this step `corner/geometry.rs` defines neither the scale nor the bands).
- [ ] **Step 4:** `cargo test -p celestina shelf:: corner::` → PASS, the corner's remaining tests unchanged in name and assertion; fast checks → pass.
- [ ] **Step 5:** commit `celestina-milestone: Add the shelf's layout and move the scale's geometry to it`.

### Task 3 (`CEL-D-031.3`): one output's state, pure

**Files:**
- Create: `celestina/src/shelf/state.rs`; modify `shelf/mod.rs` (`pub mod state;`)
- Modify: `celestina/src/corner/state.rs:121-128,830-862` and its tests `:1710-1737`: `Face`, `window_face`, `initial`, `title`, `NO_INITIAL` and the two tests `the_icon_comes_from_the_icon_name_else_the_initial`, `hostile_titles_stay_bounded` move to `shelf/state.rs` (`Face` is renamed `Mark`, since `layout::Face` exists); the corner imports them until Task 6
- Test: `shelf/state.rs`'s `tests` module, in the shape of the corner's (`ms(t0, n)`, `motion`, `press`, `release`, `wheel` helpers, a fixed `Instant` base, `const FULL: Reduced = Reduced::Opacity`)

**Interfaces:**
- Consumes: Task 2's `layout` and `scale`; `celestina_ui::{Animated, Motion, Reduced, BTN_LEFT, LINEAR, ONE_UI}`; `celestina_paint::{MotionMs, Rect, Theme}`; `celestina_wayland::InputEvent`; `crate::tray::model::scroll_steps`, `crate::pieces::MAX_WHEEL_STEPS`; `copy::bubble_restore`, `island::pages::activity::truncate_title`.
- Produces:

```rust
pub const PEEK_STRIP: f32 = 215.0;
pub const SLIDE: f32 = 230.0;
pub const GAP_HOLD: Duration = Duration::from_millis(450);
pub const HOLD: Duration = Duration::from_millis(1200);
pub const TURN: f32 = 22.0;
pub const TURN_HOVER: f32 = 8.0;
pub const SIZE_HOVER: f32 = 1.06;

/// What one output's shelf is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode { Nothing, Shown, Hidden, Peek, Drag, Hold }
/// A minimized window as the shelf lists it; lists are newest first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Listed { pub id: u64, pub proportion: (f32, f32), pub pictured: bool }
/// A window on its way in: dragged over this output, or asked to minimize.
#[derive(Clone, Debug, PartialEq)]
pub struct Incoming { pub window: u64, pub proportion: (f32, f32), pub icon: Option<String>, pub in_zone: bool }
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Redraw,
    /// Restore `window_id` from `rect`, its thumbnail's flat rectangle now.
    Restore { window_id: u64, rect: Rect },
}
/// One thumbnail to paint.
#[derive(Clone, Debug, PartialEq)]
pub struct Thumb {
    pub key: Key, pub face: Face,
    pub rect: Rect,        // flat, before the turn and the hover size
    pub turn: f32,         // degrees
    pub size: f32,         // hover and press factor, about the middle of the left edge
    pub factor: f32,       // the falloff's size factor it is going to
    pub alpha: f32, pub blur: f32,
    pub veil: f32,         // 0..=1
    pub icon_alpha: f32,   // the gap's icon: 0.45, 0.85; 1 otherwise
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    pub scale_alpha: f32, pub scale_size: f32,
    pub slide: f32,        // px the column is to the left of its place, 0..=230
    pub fade: f32,         // the column's opacity
    pub thumbs: Vec<Thumb>,   // top to bottom; empty while fade is 0
}
impl Picture { #[must_use] pub fn is_empty(&self) -> bool; }

/// One output's shelf. Every method takes the list as it is now, newest first,
/// empty unless the link is live and the duty on.
#[derive(Debug)]
pub struct Shelf { /* private */ }
impl Shelf {
    /// Nothing to show; the strip counts as covered.
    #[must_use] pub fn new(output: (f32, f32), bar_top: f32) -> Shelf;
    pub fn set_output(&mut self, output: (f32, f32), bar_top: f32, list: &[Listed]) -> bool;
    pub fn set_list(&mut self, list: &[Listed], now: Instant, reduced: Reduced) -> bool;
    pub fn set_covered(&mut self, covered: bool, list: &[Listed], now: Instant, reduced: Reduced) -> bool;
    /// A move over this output (`Some`), or over another one, ended or lost (`None`).
    pub fn set_drag(&mut self, drag: Option<Incoming>, list: &[Listed], now: Instant, reduced: Reduced) -> bool;
    /// A window is on its way into the list here: the dragged one niri minimized, or the bind's.
    pub fn land(&mut self, window: Incoming, list: &[Listed], now: Instant, reduced: Reduced) -> bool;
    /// The request that announced `window` was refused.
    pub fn cancel_landing(&mut self, window: u64, list: &[Listed], now: Instant, reduced: Reduced) -> bool;
    pub fn pointer(&mut self, ev: &InputEvent, list: &[Listed], now: Instant, reduced: Reduced) -> Vec<Effect>;
    /// A frame at `now`: deadlines that passed take effect, faded-out tracks go.
    pub fn tick(&mut self, list: &[Listed], now: Instant, reduced: Reduced) -> bool;
    /// How long the next deadline (gap, hold, a pending landing) still waits.
    #[must_use] pub fn due(&self, now: Instant) -> Option<Duration>;
    #[must_use] pub fn picture(&self, now: Instant) -> Picture;
    #[must_use] pub fn mode(&self) -> Mode;
    #[must_use] pub fn covered(&self) -> bool;
    /// The gap's flat rectangle where it is going, while there is one.
    #[must_use] pub fn gap_rect(&self) -> Option<Rect>;
    /// The flat rectangles, where they are going, of the thumbnails that take the pointer.
    #[must_use] pub fn hit_rects(&self) -> Vec<Rect>;
    #[must_use] pub fn is_animating(&self, now: Instant) -> bool;
    /// "Restaurar {title}" for a listed window; `None` for the gap.
    #[must_use] pub fn label(&self, key: Key, windows: &[Window]) -> Option<String>;
}
/// What a window's badge or box shows: its theme icon, else (a box only) its initial.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mark { Icon(String), Initial(String) }
pub(crate) fn window_mark(window: &Window) -> Mark;      // was window_face
pub(crate) fn initial(window: &Window) -> String;        // moved
pub(crate) fn title(window: &Window) -> String;          // moved
```

Rules the signatures do not fix:

- **Mode**, in this order: no list, no drag and no landing → `Nothing`; a drag → `Drag`; a landing or a hold in force → `Hold`; the strip free → `Shown`; a peek → `Peek`; else `Hidden`. The column shows in `Shown`, `Peek`, `Drag` and `Hold`; the scale shows in `Hidden`.
- **Covered** starts true. **Peek** opens on a `PointerMotion` inside `in_scale` while `Hidden`; it ends on `PointerLeave`, on a motion with `x > PEEK_STRIP`, and when the list empties. Decision 8 is one rule, the corner's `lapse`: whenever a drag ends, a hold runs out or the strip becomes covered, `peek = the last pointer sample has x <= PEEK_STRIP`; a new drag forgets the sample.
- **Entries for the layout:** the list, each window `Face::Picture` or `Face::Box` by `pictured`; a drag, or a landing whose window is not listed yet, puts `Entry { key: Gap(window), face: Gap }` first; a landing whose window is listed draws that window's entry as the gap (same place, `Key::Gap`) until its gap time passes. A dragged window that is already listed is not doubled.
- **Landing.** `land` sets a landing that waits `HOLD` for its window and a hold of `HOLD`, and forgets the scroll. When `set_list` first holds the window: the gap's deadline is `now + GAP_HOLD` and the hold's `now + HOLD`. At the gap's deadline the gap's track becomes the window's at the same rectangle with turn 0, which animates to `TURN` in `normal`; no fade. A drag that ends by `land` keeps its gap's track. A landing whose window leaves the list, or never enters it by its deadline, is dropped. A second `land` replaces the first (Decision 9).
- **Tracks**, one per `Key` drawn: `y`, `w`, `h`, `turn`, `size` (spatial, `ONE_UI`, `normal`), `alpha`, `blur`, `icon_alpha` (linear, `normal`, never reduced), `veil` (linear, `fast`). A track that appears starts at its target with alpha 0 and fades in `exit`; one whose slot is no longer drawn, or whose window left the list, fades out in `exit` where it is and is dropped by `tick` once at 0; a window restored by a click is dropped at once. While the column is fully hidden (fade 0 and going to 0) tracks are set, not animated.
- **Column:** `slide` 0 or `SLIDE` (`slow`, `ONE_UI`, spatial), `fade` 1 or 0 (`slow`, linear). **Scale:** opacity (`normal`, linear), size 0.4 to 1 about C (`slow`, `ONE_UI`), as the corner's.
- **Hover and press:** the topmost window thumbnail whose settled flat rectangle holds the point, while the column shows; hover turns to `TURN_HOVER`, size `SIZE_HOVER`, veil 1; a left press arms it and its size goes to `Theme::press_scale` (0.96); a left release on the armed one gives `Effect::Restore` with its flat rectangle at `now`; a release elsewhere disarms.
- **Wheel:** only while the column shows, with no drag and no landing, more than `FULL` windows and `x <= PEEK_STRIP`; `scroll_steps(vertical.round() as i32, &mut rest)`, at most `MAX_WHEEL_STEPS` per event, clamped to `0..=max_scroll(n)`.
- A `Targets` snapshot as the corner's decides whether a call changed anything (the `bool` and `Effect::Redraw`).

- [ ] **Step 1: failing tests** (output `(1100, 960)`, bar 40, so Task 2's numbers apply; windows as `Listed { id, proportion: LW.., pictured: true }` unless said):

```rust
#[test] fn until_the_first_event_the_strip_counts_as_covered()
// new + one window: mode Hidden, covered(); settled: scale_alpha 1, no thumbs.
#[test] fn nothing_shows_without_windows_or_a_drag()
// mode Nothing, picture(..).is_empty(), a motion in the scale changes nothing, due() is None.
#[test] fn a_free_strip_shows_the_column_and_a_covered_one_the_scale()
// set_covered(false): Shown; at +350 ms slide 0, fade 1, one thumb at (20, 437, 134, 108), turn 22, size 1;
// set_covered(true): Hidden; at +350 ms no thumbs, slide 230, scale_alpha 1, scale_size 1.
#[test] fn show_and_hide_take_350_ms()             // at +175 ms 0 < slide < 230 and 0 < fade < 1
#[test] fn motion_in_the_scale_peeks_and_leaving_215_px_hides()
// Hidden; motion (4, 956): Peek; motion (215, 500): Peek; motion (216, 500): Hidden; again in, PointerLeave: Hidden.
#[test] fn the_list_emptying_closes_a_peek_without_a_leave()
// Peek; set_list(&[]): Nothing; set_list(one window): Hidden, not Peek.
#[test] fn a_pointer_on_the_shelf_keeps_it_as_a_peek_when_its_strip_is_covered()
// Shown, motion on a thumbnail, set_covered(true): Peek; PointerLeave: Hidden.
#[test] fn hover_turns_to_8_degrees_and_grows_in_200_ms()
// at +200 ms turn 8, size 1.06; veil 1 at +100 ms; leaving it: back to 22 and 1.
#[test] fn a_press_shrinks_to_0_96()
#[test] fn a_click_restores_with_the_flat_rect_and_the_thumbnail_leaves_at_once()
// three windows, press + release on the second: [Redraw, Restore { window_id, rect: (20, 441, 102, 108) }];
// the next picture has no thumb for it at any alpha.
#[test] fn a_press_on_one_thumbnail_released_on_another_restores_nothing()
#[test] fn a_faded_thumbnail_restores_from_its_small_rect()
// nine windows, scroll 0, click the seventh: rect (20, 823, 60, 49).
#[test] fn the_gap_takes_no_pointer()                 // hit_rects() has no rect of the gap; a click on it does nothing
#[test] fn the_wheel_moves_the_centre_between_the_third_from_each_end()
// nine windows: four notches down reach scroll 4, a fifth changes nothing; up to 0 and no further.
#[test] fn the_wheel_is_ignored_with_five_windows_outside_215_px_during_a_drag_and_while_hidden()
#[test] fn one_notch_is_one_step_and_a_flick_at_most_four()
#[test] fn a_slot_that_comes_into_view_fades_in_and_one_that_leaves_fades_out_in_150_ms()
#[test] fn a_thumbnail_changes_place_and_size_in_200_ms()
// six windows, one notch: the first thumb's h is between 108 and 76 at +100 ms and 76 at +200 ms.
#[test] fn a_window_that_leaves_the_list_fades_out_where_it_was()
#[test] fn a_drag_shows_the_column_with_a_flat_gap_on_top()
// Hidden with three windows; set_drag(Some(KI, in_zone false)): Drag; settled gap (20, 252, 52, 108),
// turn 0, icon_alpha 0.45; gap_rect() == that rect; in_zone true: 0.85 at +200 ms.
#[test] fn a_drag_over_an_empty_shelf_shows_the_gap_alone()    // gap (20, 437, 52, 108)
#[test] fn a_drag_that_ends_hides_a_covered_shelf_and_forgets_an_old_pointer_sample()
#[test] fn a_dropped_window_lands_on_the_gap_then_turns()
// drag, land, set_list with the window: until +450 ms a Gap at (20, 252, 52, 108); then a Window thumb
// at that rect with turn 0 and alpha 1, turn 22 at +650 ms; mode Hold until +1200 ms, then Hidden.
#[test] fn a_bind_minimize_shows_a_hidden_shelf_for_the_landing()
// Hidden; land(..): Hold, gap_rect() is Some at once (before any frame); due() <= 1200 ms.
#[test] fn a_landing_whose_window_never_comes_goes_after_1200_ms()
#[test] fn a_refused_minimize_takes_its_gap_back()            // cancel_landing: Hidden, gap_rect() None
#[test] fn a_window_restored_during_its_landing_leaves_no_gap()
// land, listed, then set_list without it at +200 ms: no Gap and no thumb of it in any later picture;
// with an empty list: Nothing.
#[test] fn a_second_minimize_during_a_landing_takes_over_the_gap()
#[test] fn a_window_already_listed_when_its_drag_starts_is_not_doubled()
#[test] fn the_scroll_is_forgotten_by_a_drag_a_landing_and_a_hide()
#[test] fn reduced_motion_is_instant_but_fades_stay()
// Reduced::Spatial: slide, turn, size and place are final in the first picture; fade and alpha are not.
#[test] fn at_rest_nothing_animates_and_nothing_is_due()      // Nothing, Hidden, Shown, Peek, each settled
#[test] fn a_window_with_no_picture_shows_a_box_and_its_picture_replaces_it()
// pictured false: Face::Box; set_list with pictured true and another proportion: Face::Picture and the
// rect moves to the new fit in 200 ms.
#[test] fn a_window_with_no_picture_and_no_icon_shows_its_initial()
// window_mark of a window with no icon_name: Mark::Initial("K") for the title "kitty"; "?" with neither
// a title nor an app id.
#[test] fn labels_name_the_window_and_the_gap_has_none()
#[test] fn an_output_that_changes_size_moves_the_column()     // set_output((1100, 1440), 48): one window at y 681
#[test] fn the_icon_comes_from_the_icon_name_else_the_initial()   // moved
#[test] fn hostile_titles_stay_bounded()                           // moved
```

- [ ] **Step 2:** `cargo test -p celestina shelf::state` → FAIL.
- [ ] **Step 3:** implement, reusing the corner's proven shapes: `Animated` per property, `Motion::duration(&ladder)`, the `Targets` snapshot, `sample(ev)`, deadlines read by `tick` and `due`.
- [ ] **Step 4:** `cargo test -p celestina shelf:: corner::` → PASS; fast checks → pass.
- [ ] **Step 5:** commit `celestina-milestone: Add the shelf's state`.

### Task 4 (`CEL-D-031.4`): the pictures and the shadow

**Files:**
- Create: `celestina/src/shelf/pictures.rs`, `celestina/src/shelf/shadow.rs`; modify `shelf/mod.rs`
- Test: the two files' `tests` modules

**Interfaces:**
- Consumes (from `CEL-D-030`, names as its interfaces section gives them): `capture::windows::{ShelfWish, ShelfReply, MAX_SHELF_PENDING}`, `celestina_shell::thumbnail::{Baked, BakeStyle, BAKE_BORDER}`, `providers::tile_sizes::TileSizes`, `Painter::upload_rgba`, `Painter::release_pixmap`; Task 1's `Role::DividerStrong`; `Role::Card`, `Theme::radius_sm`.
- Produces:

```rust
// shelf/pictures.rs
pub const MAX_PICTURES: usize = 64;
/// How the shelf's pictures are finished at output scale `scale`: backing Role::Card,
/// hairline Role::DividerStrong with its alpha as a byte, radius round(radius_sm · 1.06 · scale).
#[must_use] pub fn bake_style(theme: &Theme, scale: f64) -> BakeStyle;
/// The box a picture must fit at `scale`, in device px: ceil(160 · 1.06 · scale) by
/// ceil(108 · 1.06 · scale). `scale` is used clamped to 1..=4; 1 when not finite.
#[must_use] pub fn within(scale: f64) -> (u32, u32);
/// What the shelf holds of each window's picture. `Debug` prints ids and sizes.
#[derive(Default)]
pub struct Pictures { /* private */ }
/// What became free and when to look again.
#[derive(Debug, Default, PartialEq)]
pub struct Settled { pub freed: Vec<PixmapId>, pub due: Option<Instant> }
impl Pictures {
    /// The list changed (`listed` newest first): the windows to ask now. A window is
    /// asked once per generation; asked plus kept never exceed MAX_PICTURES; a window
    /// that left the list keeps its picture until `now + fade`.
    pub fn sync(&mut self, listed: &[u64], now: Instant, fade: Duration) -> Vec<u64>;
    /// A reply the link took. False, and nothing kept, when its window is not listed.
    pub fn take(&mut self, reply: ShelfReply) -> bool;
    /// Uploads what waits; a failed upload leaves the box and is logged once (sizes only).
    pub fn upload(&mut self, painter: &mut Painter);
    /// The texture and the picture's own size (content, without the border), once uploaded.
    #[must_use] pub fn get(&self, window: u64) -> Option<(PixmapId, (u32, u32))>;
    /// Whether a picture arrived for `window`, uploaded or not: its proportion is known.
    #[must_use] pub fn content(&self, window: u64) -> Option<(u32, u32)>;
    /// The window's picture goes now (a click restored it).
    pub fn release(&mut self, window: u64);
    /// Pictures whose fade ended are freed.
    pub fn settle(&mut self, now: Instant) -> Settled;
    /// A lock, or the duty going off: everything goes and a new generation may ask again.
    pub fn clear(&mut self) -> Vec<PixmapId>;
    #[must_use] pub fn len(&self) -> usize;
    #[must_use] pub fn is_empty(&self) -> bool;
}
/// The proportion the shelf uses for `window`: its picture's, else the last tile size, else 160 by 108.
#[must_use] pub fn proportion(window: u64, pictures: &Pictures, sizes: &TileSizes) -> (f32, f32);

// shelf/shadow.rs
pub const OFFSET: f32 = 8.0;
pub const SIGMA: f32 = 11.0;
pub const REACH: u32 = 33;          // 3 sigma: the transparent margin on every side, texels
pub const OPACITY: f32 = 0.45;
pub const MAX_SHADOWS: usize = 96;
/// The shadow of a rounded box of `size` logical px (one texel per px): straight RGBA,
/// black, (w + 2 REACH) by (h + 2 REACH). `None` for a zero side or one above 512.
#[must_use] pub fn shadow(size: (u32, u32), radius: u32) -> Option<Baked>;
/// The uploaded shadows by box size.
#[derive(Debug, Default)]
pub struct Shadows { /* private */ }
impl Shadows {
    /// The shadow's texture for a box of `size`, made and uploaded on first use;
    /// when MAX_SHADOWS are kept the cache is emptied first (its textures released).
    pub fn get(&mut self, size: (u32, u32), radius: u32, painter: &mut Painter) -> Option<PixmapId>;
    pub fn clear(&mut self) -> Vec<PixmapId>;
}
```

`shadow` is a filled rounded rectangle at alpha `OPACITY` blurred by three box passes per axis whose widths approximate `SIGMA` (the usual three-box approximation of a Gaussian); alpha only, colour 0. `Baked` is reused as the plain "width, height, RGBA" carrier; its `content()` is not used for a shadow.

How several outputs share one picture: `Painter` is "the one painter of the process" (`painter.rs:277`, `App::painter`), so a `PixmapId` is valid in every surface's frame. A reply is kept as bytes until the first frame of any shelf calls `Pictures::upload`; the bytes are dropped once uploaded.

- [ ] **Step 1: failing tests.**

```rust
// pictures.rs (replies built as ShelfReply { generation: 1, window, picture: a 174x119 Baked of zeros })
#[test] fn one_bake_is_asked_at_the_highest_scale()
// within(1.0) == (170, 115); within(1.5) == (255, 172); within(2.5) == (424, 287); within(NAN) == (170, 115);
// within(9.0) == within(4.0). bake_style(&Theme::dark(), 1.5) == BakeStyle { backing: [11, 12, 16],
// hairline: [255, 255, 255, 36], radius: 13 }; radius 8 at 1.0 and 21 at 2.5.
#[test] fn a_window_that_enters_the_list_is_asked_once()
// sync([7]) == [7]; sync([7]) == []; sync([8, 7]) == [8]; after take(7) and a list without then with 7: not asked again.
#[test] fn at_most_sixty_four_pictures_are_asked_newest_first()
// sync(ids 100 down to 1) == the first 64 of them; a second sync asks nothing; after one of them
// leaves and its fade passes (settle), the next sync asks exactly the 65th.
#[test] fn a_reply_is_kept_until_the_painter_takes_it()       // take: true; content(7) == Some((170, 115)); get(7) None before upload
#[test] fn a_picture_for_a_window_no_longer_listed_is_dropped()   // sync([7]); sync([]); take(7) == false; len() == 0
#[test] fn a_reply_after_a_lock_is_dropped()                  // sync([7]); clear(); take(7) == false
#[test] fn a_window_that_leaves_keeps_its_picture_for_the_fade_then_frees_it()
// settle(t0 + 100 ms) frees nothing and is due at t0 + 150 ms; settle(t0 + 150 ms) frees it; due None.
#[test] fn a_click_restore_frees_the_picture_at_once()        // release(7); the next settle frees it at any time
#[test] fn a_lock_frees_everything_and_the_next_list_asks_again()   // clear(); sync([7]) == [7]
#[test] fn a_picture_gives_its_own_proportion()
// proportion: (160, 108) with nothing known; the TileSizes entry (1256, 1360) when recorded;
// the picture's content (170, 96) once it arrived.
#[test] fn pictures_print_sizes_not_pixels()
// shadow.rs
#[test] fn the_shadow_is_dark_under_the_box_and_gone_at_its_reach()
// shadow((160, 108), 8): 226 x 174; alpha at the centre within 3 of 115; 0 at (0, 0);
// at the middle of the box's left edge between 40 and 75.
#[test] fn the_shadow_is_symmetric()                 // left/right and top/bottom mirror within 1
#[test] fn a_tiny_or_hostile_size_is_safe()          // (1, 1) is Some; (0, 5), (5, 0), (513, 5) are None; radius 999 is clamped
```

- [ ] **Step 2:** `cargo test -p celestina shelf::pictures shelf::shadow` → FAIL.
- [ ] **Step 3:** implement.
- [ ] **Step 4:** PASS; fast checks → pass.
- [ ] **Step 5:** commit `celestina-milestone: Add the shelf's pictures and its shadow`.

### Task 5 (`CEL-D-031.5`): the surfaces, the regions and the painting

**Files:**
- Create: `celestina/src/shelf/paint.rs`; modify `celestina/src/shelf/mod.rs` (`NAMESPACE`, `spec`, `Regions`, `Shelves`, `Outcome`, `Cx`)
- Test: `shelf/mod.rs`'s and `shelf/paint.rs`'s `tests` modules, built as `corner/mod.rs:588-745` builds its outputs, bubbles and surfaces

**Interfaces:**
- Consumes: Tasks 1 to 4; from `CEL-D-030`: `Painter::picture_tilted(id, rect, pad, tilt)`, `Tilt { degrees, eye, scale }`, `Tilt::project`, `Anchoring::LeftTall`, `providers::niri_shelf::ShelfEvent`, `providers::niri::NiriRequest::{SetMinimizeDropAnchor, ClearMinimizeDropAnchor}`, `capture::windows::{ShelfWish, ShelfReply}`, `TileSizes`; existing: `bubbles::{Bubbles, Link, is_theme_name, window_output}`, `providers::niri_move::MoveEvent`, `celestina_shell::melibea::BubbleAnchor`.
- Produces:

```rust
// shelf/mod.rs
pub const NAMESPACE: &str = "celestina-shelf";
pub const WIDTH: u32 = 250;
/// LayerSpec { namespace: NAMESPACE, layer: Top, anchor: LeftTall, size: (WIDTH, 0), exclusive_zone: -1, keyboard: None }
#[must_use] pub fn spec(output: OutputId) -> LayerSpec;
/// What the app's news comes with.
pub struct Cx<'a> {
    pub bubbles: &'a Bubbles, pub model: Option<&'a NiriModel>, pub sizes: &'a TileSizes,
    pub theme: &'a Theme, pub now: Instant, pub reduced: Reduced,
}
/// What the app must do after a call.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    pub redraw: Vec<SurfaceId>,
    pub requests: Vec<NiriRequest>,          // drop anchors, in order
    pub wishes: Vec<ShelfWish>,              // pictures to ask
    pub freed: Vec<PixmapId>,                // textures to release
    pub restore: Option<(u64, String, Rect)>,   // window, output name, flat rect in the output
    pub due: Option<Instant>,                // when to settle again
    pub drop_generation: bool,               // the duty went off: ShotsLink::drop_shelf
}
#[derive(Debug, Default)]
pub struct Shelves { /* private */ }
impl Shelves {
    #[must_use] pub fn owns(&self, surface: SurfaceId) -> bool;
    #[must_use] pub fn has_output(&self, output: OutputId) -> bool;
    pub fn add(&mut self, info: &OutputInfo, bar_top: f32, surface: SurfaceId);
    pub fn output_changed(&mut self, info: &OutputInfo, bar_top: f32, cx: &Cx<'_>) -> Outcome;
    /// The output went, its surface with it.
    pub fn remove_output(&mut self, output: OutputId) -> Outcome;
    /// The duty went off: the surfaces to destroy.
    pub fn take_all(&mut self) -> (Vec<SurfaceId>, Outcome);
    /// The projection, the duty, the theme or reduced motion changed.
    pub fn sync(&mut self, on: bool, cx: &Cx<'_>) -> Outcome;
    pub fn moved(&mut self, event: &MoveEvent, cx: &Cx<'_>) -> Outcome;
    pub fn model_changed(&mut self, cx: &Cx<'_>) -> Outcome;
    /// Fed always, with or without shelves.
    pub fn strip(&mut self, event: &ShelfEvent, cx: &Cx<'_>) -> Outcome;
    /// The minimize bind: the gap of the focused window's output, and that shelf starts its landing.
    pub fn minimizing(&mut self, cx: &Cx<'_>) -> (Option<BubbleAnchor>, Outcome);
    pub fn minimize_refused(&mut self, cx: &Cx<'_>) -> Outcome;
    pub fn input(&mut self, surface: SurfaceId, ev: &InputEvent, cx: &Cx<'_>) -> Outcome;
    pub fn shot(&mut self, reply: ShelfReply, cx: &Cx<'_>) -> Outcome;
    pub fn locked(&mut self) -> Outcome;
    pub fn unlocked(&mut self, cx: &Cx<'_>) -> Outcome;
    pub fn settle(&mut self, now: Instant) -> Outcome;
    pub fn frame(&mut self, cx: &mut FrameCx<'_>, painter: &mut Painter, bubbles: &Bubbles, reduced: Reduced);
}

// shelf/paint.rs
/// The outline of `rect` rounded by `radius` as `tilt` projects it about the middle of its
/// left edge: what a turned box and the hover veil fill.
#[must_use] pub fn tilted_round_rect(rect: Rect, radius: f32, tilt: Tilt) -> ShapePath;
/// The hover veil at full strength: #ffffff14.
pub const VEIL: Color = Color(255, 255, 255, 0.078);
/// What a frame paints with: the theme's colours, Melibea's windows (for the marks), the
/// pictures, the shadows and the output scale. Private to the module.
pub(super) struct Look<'a> { /* .. */ }
pub(super) fn paint(painter: &mut Painter, picture: &Picture, height: f32, look: &mut Look<'_>);
```

`Shelves` owns one `Pictures` and one `Shadows` for every output; `take_all` and `remove_output` of the last shelf release the shadows too.

`Shelves` rules:

- **The list** each shelf gets: Melibea's windows reversed (it is oldest first, `corner/state.rs:171`), empty unless the duty is on and `bubbles.has_windows()`, each with `pictures::proportion` and `pictured = pictures.content(id).is_some()`.
- **`sync`:** on a link that is not live or a duty that is off, every drag and landing ends, the drop anchor is cleared and the pictures go (`Pictures::clear`, `drop_generation`). On a live list: `Pictures::sync(ids, now, exit)` gives the windows to ask; each becomes `ShelfWish { window, within: within(scale), style: bake_style(theme, scale) }` with `scale` of Decision 20. A window new to a list that was already live lands (Decision 11) on the shelf of the move that just ended minimized, else of the bind's pending landing, else of `bubbles::window_output(model, id)`; `land` is called before `set_list` in the same call. The first live projection lands nothing.
- **`moved`:** as `Corners::moved` (`corner/mod.rs:269-316`): `Started`/`Changed` put the drag on the named output's shelf and take it from every other; the `Incoming` has the proportion from `sizes` and the icon from the model, kept from an earlier event when the coalesced model does not hold the window yet (`model_changed` fills it later). `Ended { minimized: true }` calls `land` on the move's shelf; `Ended { minimized: false }` and `Lost` end the drag. Ignored while the duty is off or the link is not live.
- **The drop anchor:** after every call, while a move is on a shelf, compare `(output name, gap_rect())` with the pair last sent: a new output or rectangle pushes `SetMinimizeDropAnchor { anchor: BubbleAnchor::new(output, x, y, w, h) }` (after `ClearMinimizeDropAnchor` of the old output when the output changed); a move that ends for any reason pushes `ClearMinimizeDropAnchor { output }`. Nothing is sent for an output that is gone.
- **`strip`:** `MinimizeShelfChanged` records the value by output name (at most 64 names; a new name past that is dropped) and gives it to that output's shelf if there is one; `add` gives a new shelf the recorded value; `Lost` clears the record and covers every shelf.
- **`minimizing`:** `None` unless the duty is on, the link is live, the model names `focused_workspace_window`, `bubbles::window_output` names its output and that output has a shelf. Then that shelf `land`s the window (proportion from `sizes`, icon from the model) and its `gap_rect()` is the anchor.
- **`input`:** the shelf's `pointer`; a `Restore` becomes `restore` with the output's name and the rect unchanged (surface coordinates are the output's) and calls `Pictures::release`.
- **`shot`:** `Pictures::take`; when it was taken, every shelf gets the new list (the window is now pictured, its proportion its picture's).
- **`locked`:** `Pictures::clear` (every texture into `freed`), every shelf gets the list with nothing pictured; drags and landings stay. **`unlocked`:** as `sync` with the duty in force: the listed windows are asked again.
- **`settle`:** `Pictures::settle`; its `due` goes into the outcome.
- **`remove_output`:** forgets the shelf, a move over it, the pair last sent and the recorded strip of its name; no request.
- **Journal:** `shelf: surface created` in `add`; in `frame`, when the picture's emptiness or the mode changed: `shelf: nothing to show`, or `shelf: showing` with the fields `output` and `state` (`shown`, `hidden`, `peek`, `drag`, `hold`). At `info`, never per frame, no title.

Regions, a pure function `regions_for(picture: &Picture, shelf: &Shelf, size: (f32, f32)) -> Regions` tested on its own, sent only when they differ from the pair last sent:

| Mode | Input | Blur |
|---|---|---|
| `Nothing` | empty | empty |
| `Shown` | `shelf.hit_rects()` | empty |
| `Hidden` | `regions(&concave_scale(REST, height), size)` | the same bands while `scale_alpha > 0`; plus the band while the column still fades out over a covered strip |
| `Peek` | `(0, 0, 215, height)` | the band `(0, 0, 250, height)` |
| `Drag`, `Hold` | `shelf.hit_rects()` | the band if the strip is covered, else empty |

The band is in the blur region exactly while `shelf.covered() && picture.fade > 0` (Decision 6).

`frame`, in order: `shelf.tick`; `Pictures::upload(painter)`; `picture = shelf.picture(cx.now)`; record `cx.scale`; the journal line; `painter.begin(cx.size, dpr, cx.blur_available)`; `paint`; `painter.end()`; regions when due; `request_redraw` while `is_animating`; `redraw_after_withdrawable(wait)` for `shelf.due(now)`, else `withdraw_redraw()`.

`paint`, exactly:

1. The scale, if `scale_alpha > 0`: `push_state`, `scale_about(0, height, scale_size)`, `opacity(scale_alpha)`, `fill_path(&concave_scale(REST, height), ControlFill)`, `pop_state`. Nothing else with or without compositor blur. The band is the compositor's: the shell paints nothing for it, with or without blur.
2. Each thumb, top to bottom, with `alpha = picture.fade · thumb.alpha`; skipped at 0. `push_state`; `translate(-picture.slide, 0)`; `opacity(alpha)`. Its **body** paints, in this order: the shadow (pictures only), the face, the veil, the mark. When `alpha < 1` or `thumb.blur > 0` the body runs inside `painter.layer(around, thumb.blur, body)`, else directly; `around` is the flat rect grown by the hover size, `REACH` on every side, `OFFSET` below, 9 px left and below for the badge, and `3 · blur`. So a far thumbnail is one blurred layer drawn back at its opacity; a full-size thumbnail that enters, leaves or rides the column's fade is one unblurred layer drawn back at its opacity; a thumbnail at rest at full size uses no layer. Nothing nests: the shadow is a pixmap, not a blur.
3. `tilt = Tilt { degrees: thumb.turn, eye: 520.0, scale: thumb.size }` for every part of one thumbnail.
4. **Shadow:** `Shadows::get((rect.w, rect.h) of the thumb's settled size, radius, painter)`, drawn with `picture_tilted(id, rect moved down by OFFSET, REACH as f32, tilt)`.
5. **Face:** `Picture`: `picture_tilted(pixmap, rect, BAKE_BORDER as f32 · rect.w / content.0 as f32, tilt)`; when the texture is not there yet, the box. `Box`: `fill_path(&tilted_round_rect(rect, radius_sm · factor, tilt), ControlFill)`. `Gap`: `fill_rounded(rect, radius_sm · factor, ControlFill)`, flat.
6. **Veil:** when `thumb.veil > 0` on a picture: `fill_path(&tilted_round_rect(rect, radius_sm · factor, tilt), VEIL at alpha · veil)`.
7. **Mark:** a picture's badge, only for `Mark::Icon`: side `round(30 · max(factor, 0.6))`, in the square `(-9, rect.h / 2 + 9 − side, side, side)` under `translate(rect.x, rect.y + rect.h / 2)` and `scale(k · cos · s, k · s)`, with `k = thumb.size`, `cos` the turn's cosine and `s = tilt.project((side / 2 − 9) · k).1` (the prototype's affine squeeze: 9 px from the axis the error is under 1 %). A box's or the gap's mark: the icon 28 · factor px, or the initial set as the corner's plate set it (`corner/mod.rs:546-562`), centred, squeezed the same way about the box's centre, at `thumb.icon_alpha`. Icons are rasterised at 30 or 28 px and scaled down, never per animated size (the corner's `icon` helper, `corner/mod.rs:568-586`, moved).

- [ ] **Step 1: failing tests.**

```rust
// mod.rs
#[test] fn the_spec_is_the_designs()               // NAMESPACE, Top, LeftTall, (250, 0), -1, KeyboardInteractivity::None
#[test] fn regions_follow_the_table()              // one case per row above, and the band only over a covered strip
#[test] fn regions_are_sent_only_when_they_change()
#[test] fn a_restore_carries_the_output_name_and_the_flat_rect()
#[test] fn a_move_shows_only_the_named_output_and_sets_its_anchor()
// DP-1 and HDMI-A-1; Started on DP-1: requests == [Set { DP-1, the gap's rect }]; Changed on HDMI-A-1:
// [Clear { DP-1 }, Set { HDMI-A-1, .. }]; Ended: [Clear { HDMI-A-1 }]; both shelves leave Drag.
#[test] fn the_anchor_follows_the_gap_and_is_not_sent_twice()
// a window restored by the bind during the move changes the gap's rect: one new Set; a Changed with nothing new: none.
#[test] fn lost_clears_every_drag_and_the_anchor()
#[test] fn a_link_that_is_not_live_ends_the_drag()
#[test] fn an_unknown_output_is_ignored()          // a move and a strip event for "DP-9": nothing drawn, no request
#[test] fn a_removed_output_forgets_its_shelf_and_its_move()
// DP-1 in Drag: remove_output: no request, has_output false; a later Ended sends nothing.
#[test] fn a_peek_without_a_leave_goes_with_its_output()
#[test] fn the_duty_off_draws_nothing_and_frees_everything()   // sync(false): drop_generation, freed holds every texture
#[test] fn an_event_before_its_shelf_exists_is_kept_for_it()
// strip(DP-1 false) with no shelf; add DP-1; sync with one window: mode Shown.
#[test] fn a_compositor_that_never_reports_keeps_the_shelf_hidden_with_boxes()
// no strip event, no reply: mode Hidden; after a motion in the scale: Peek and every thumb is Face::Box.
#[test] fn a_lost_stream_covers_every_strip_again()
#[test] fn a_bind_minimize_gives_the_gap_of_the_focused_windows_output()
// the model's focused window 7 on DP-1 (tile 1256x1360), an empty list, height 1440, bar 48:
// anchor == BubbleAnchor::new("DP-1", 20.0, 681.0, 100.0, 108.0); DP-1 is in Hold, the other output is not.
#[test] fn no_focused_window_or_output_gives_no_gap()
#[test] fn a_refused_minimize_takes_the_gap_back()
#[test] fn a_window_that_enters_the_list_holds_the_shelf_of_its_output()
#[test] fn the_first_projection_lands_nothing()
#[test] fn a_new_window_is_asked_at_the_highest_scale_of_the_outputs()   // scales 1.0 and 1.5: within (255, 172)
#[test] fn two_outputs_share_one_picture()         // one reply: both shelves list the window as pictured
#[test] fn a_lock_during_a_drag_keeps_the_gap_and_frees_the_pictures()
// Drag on DP-1 with two pictured windows; locked(): freed has two ids, mode still Drag, gap_rect() unchanged;
// unlocked(): wishes for both.
#[test] fn the_gap_takes_its_icon_and_proportion_from_the_model()
#[test] fn a_later_model_gives_the_gap_its_icon()
#[test] fn nothing_moves_at_rest()
// paint.rs
#[test] fn a_flat_tilted_round_rect_is_the_round_rect()      // Tilt::FLAT: contains the centre, not the corner's very vertex
#[test] fn a_turned_round_rect_ends_at_the_projected_far_edge()
// rect (20, 400, 160, 108) at 22 degrees: contains (150, 454), not (156, 454); not (150, 403).
#[test] fn the_layer_rule()
// the pure helper that picks: (alpha 1, blur 0) -> direct; (0.5, 0) and (1, 1.5) and (0.25, 4) -> layer.
```

- [ ] **Step 2:** `cargo test -p celestina shelf::` → FAIL.
- [ ] **Step 3:** implement. Nothing in `app.rs` yet: the module compiles unused by the app until Task 6 (no `#[allow]`: every item is `pub` or used by the module's tests).
- [ ] **Step 4:** PASS; fast checks → pass.
- [ ] **Step 5:** commit `celestina-milestone: Add the shelf surface of minimized windows`.

### Task 6 (`CEL-D-031.6`): the wiring, the minimize bind and the removal of the corner

**Files:**
- Modify: `celestina/src/app.rs` at every site below; `celestina/src/bubbles/mod.rs:1-12` (head), `:215-222` (`minimize_action`) and its test; `celestina/src/lib.rs:19`
- Delete: `celestina/src/corner/mod.rs`, `state.rs`, `geometry.rs`, `carousel.rs` (the radial, the arc and the carousel go with their tests; nothing of them is kept behind a flag)
- Test: `bubbles`' `tests` module; the shelf's tests stay green; a source check below

**Interfaces:**
- Consumes: Task 5's `Shelves`, `Outcome`, `Cx`, `spec`; from `CEL-D-030`: `ShotsLink::{ask_shelf, drop_shelf, takes_shelf}`, `capture::windows::Live::new(sender)`, `drop_all_shots`, `Message::{ShelfShot, NiriShelf}`, `TileSizes`; existing `App::request`, `App::restore_window`, `App::settle_window_shots`, `App::arm_shot_timer`, `Islands`.
- Produces:

```rust
// bubbles/mod.rs
/// The action `bubbles minimize` asks for: the focused window. Reduced motion asks for no
/// animation; otherwise the window travels to `gap`, the shelf's gap on its output, when
/// there is one; failing both, no hint.
#[must_use] pub fn minimize_action(reduced_motion: bool, gap: Option<BubbleAnchor>) -> BubbleAction;

// app.rs
/// The Island's exclusive zone on `output`: where the bar ends. 0 with no Island.
impl Islands { pub fn bar_top(&self, output: OutputId) -> f32; }
/// Carries out what the shelves asked for.
fn apply_shelf(&mut self, outcome: shelf::Outcome, ctl: &mut RuntimeCtl<'_>);
fn shelf_cx(&self) -> shelf::Cx<'_>;     // if the borrow checker refuses it, a free function over the fields
```

`apply_shelf`, in order: `outcome.drop_generation` → `self.shots.drop_shelf()`; `freed` → `self.dead_textures.extend(..)` and `self.free_dead_textures()`; `requests` → `self.request(..)` each; `wishes`, when not empty → `self.shots.ask_shelf(wishes, &capture::windows::Live::new(sender.clone()))` (no sender: one `debug` line, the boxes stay); `restore` → `self.restore_window(id, &output, Some(rect))`; `due` → `self.arm_shot_timer(due)`; `redraw` → `Self::redraw_surfaces(ctl, ..)`.

Sites in `app.rs` (anchor, then the name to find it by):

| Anchor | Today | Becomes |
|---|---|---|
| `:45` | `corner::{self, Corners}` | `shelf::{self, Shelves}`, `providers::tile_sizes::TileSizes` |
| `:720-722`, `:848` | field `corners: Corners` | `shelves: Shelves` (doc: "one per output while the bubbles duty is on (CEL-D-031)"); new field `tile_sizes: TileSizes` |
| `:1133-1154` `apply_phone_and_bubbles` | `sync_corners(..)` | `sync_shelves(..)` |
| `:1156-1177` `sync_corners` | creates `corner::spec`, `take_all` | `sync_shelves`: `ctl.create_layer_surface(shelf::spec(info.id))` → `shelves.add(&info, self.islands.bar_top(info.id), surface)` (error line "no shelf on this output"); off: `take_all`, destroy each surface, `apply_shelf` |
| `:1179-1190` `corners_follow` | `corners.sync` | `shelves_follow`: `apply_shelf(self.shelves.sync(on, &cx), ctl)` |
| `:1406-1420` `bubbles_news` | `corners_follow` | before `bubbles::reduce`, keep the old ids; after it, `tile_sizes.forget(id)` for each id that left the list and that `self.model` does not hold; then `shelves_follow` |
| `:1426-1436` `Verb::BubblesMinimize` | `minimize_action(reduced)` | `let (gap, outcome) = self.shelves.minimizing(&cx)`; apply; `handle.request(bubbles::minimize_action(reduced, gap))`; on `Err`, apply `self.shelves.minimize_refused(&cx)`. `bubbles_and_phone_verb` takes `&mut self` and `ctl` |
| `:3121-3134` `drop_window_shots` | (after `CEL-D-030`: `drop_all_shots(..)`) | also `apply_shelf(self.shelves.locked(), ctl)`: the shelf's textures are freed in the same call as the menu's |
| `:3066-3076` `settle_window_shots` | Islands only | also `apply_shelf(self.shelves.settle(Instant::now()), ..)`; it needs `ctl`, or the outcome's `freed` and `due` are applied there and nothing else can be in it |
| `:3656` output added | `sync_corners` | `sync_shelves` (after `output_added`, so the Island and its zone exist) |
| `:3677` output changed | `corners.output_changed` | `apply_shelf(self.shelves.output_changed(&info, bar_top, &cx), ctl)` |
| `:3754` output removed | `corners.remove_output` | `apply_shelf(self.shelves.remove_output(output), ctl)` |
| `:3904-3916` frame | `corners.frame` | `shelves.frame` (warning text "the shelf's frame is skipped") |
| `:4005-4022` input | `corners.input` | `apply_shelf(self.shelves.input(surface, &ev, &cx), ctl)`; the event never reaches the Island |
| `:4089-4116` `Message::Niri` | `corners.model_changed` | `self.tile_sizes.record(&model)` before `self.model = Some(model)`; then `apply_shelf(self.shelves.model_changed(&cx), ctl)` |
| `:4140-4146` `Message::Appearance` | `corners_follow`, `with_plates` | `shelves_follow` (its `sync` redraws every shelf that shows something when the theme or the text scale changed) |
| `:4237-4252` `Message::Lock` | drops on any status line | after the drop, when the line is `StatusLine::Unlocked`: `apply_shelf(self.shelves.unlocked(&cx), ctl)` |
| `Message::ShelfShot(_) => {}` (left by `CEL-D-030`) | | `if self.shots.takes_shelf(&reply) { apply_shelf(self.shelves.shot(reply, &cx), ctl) }` |
| `Message::NiriShelf(_) => {}` (left by `CEL-D-030`) | | `apply_shelf(self.shelves.strip(&event, &cx), ctl)`, with the duty on or off |
| `:4337-4346` `Message::NiriMove` | `corners.moved` | `apply_shelf(self.shelves.moved(&event, &cx), ctl)` |

`restore_window` (`:1458-1483`) does not change: it already filters the rectangle with `bubbles::anchor_allowed`.

- [ ] **Step 1: failing tests** in `bubbles/mod.rs`, replacing the existing test of `minimize_action`:

```rust
#[test] fn the_minimize_bind_carries_the_gap_unless_motion_is_reduced()
// (false, None) -> MinimizeFocused { transition: None };
// (false, Some(anchor)) -> MinimizeFocused { transition: Some(WindowTransition::Anchored { anchor }) };
// (true, Some(anchor)) and (true, None) -> MinimizeFocused { transition: Some(WindowTransition::Disabled) }.
```

- [ ] **Step 2:** `cargo test -p celestina bubbles::` → FAIL (arity).
- [ ] **Step 3:** implement the table; delete `src/corner/`; replace `pub mod corner;`; rewrite the `//!` heads that name the corner (`bubbles/mod.rs:1-12`, `providers/niri_move.rs` if it does, `shelf/mod.rs`).
- [ ] **Step 4:** `rg -n -i 'corner::|Corners|celestina-corner|corner:' celestina/src` → no line (the word "corner" stays where it means a screen or shape corner). `cargo test --workspace --locked` → PASS; the two other fast checks → pass.
- [ ] **Step 5:** record in the evidence the list of removed tests (the corner's 20 in `mod.rs`, 10 in `carousel.rs`, the radial's in `geometry.rs` and `state.rs`) and the moved ones.
- [ ] **Step 6:** commit `celestina-milestone: Replace the corner of minimized windows with the shelf`.

### Task 7 (`CEL-D-031.7`): the nest profile and the smoke (sensitive path)

**Files:** Modify `celestina/scripts/dev-session.kdl:142-165`, `celestina/scripts/dev-session.sh:288-374`, `celestina/scripts/smoke/phone.sh` (head `:4-11`, `:26-31`, `:66-75`, `:152-173`, `:229-237`); the Rust tests that read the scripts as text (`celestina/tests/duty_files.rs`, `celestina/tests/lock_scripts.rs`) only if they fail.

- [ ] **Step 1:** `dev-session.kdl`: the corner's rule, its comment and the zone's comment are replaced by

```kdl
// The shelf of minimized windows (`celestina-shelf`, CEL-D-031): while its
// column shows over a window its only background is a band of the
// compositor's blur, no tint and no grain, 250 px wide, full up to 150 px from
// the left edge and gone at 250 (`falloff-from "left"`, the fork's U06). The
// shell only sends the region. `dev-session.sh` drops what a niri without
// these words refuses, and says so.
layer-rule {
    match namespace="^celestina-shelf$"
    background-effect {
        xray false
        noise 0.0
        saturation 1.0
        falloff-from "left"
        falloff-inner 150
        falloff-outer 250
    }
}

// With this block the fork tells the shell, per output, whether a window
// covers the 250 px strip along the left edge (U06).
minimize-shelf {
    width 250
}

// The fork reports an interactive move to the shell only when this zone
// exists. `anchor` is used only when the shell set no rectangle for the
// output: the shelf's first gap on an output 1440 px tall.
minimize-drop-zone {
    corner "bottom-left"
    radius 200
    anchor x=20 y=-759 width=160 height=108
}
```

- [ ] **Step 2:** `dev-session.sh`, the strip (`:288-374`). The marker becomes `shelf = 'match namespace="^celestina-shelf$"'`. `strip_rule`'s pattern also takes a quoted word as the value: `[ \t]+(?:[0-9.]+|"[a-z-]+")`. The stages, tried in this order while the binary still refuses the profile:
  1. `shelf` (new, for a niri without `U06`): inside the shelf's rule the line `falloff-from`; the whole top-level `minimize-shelf { … }` block (the same regular expression as the drop zone's, with its name). Message: `>> this niri has no minimize shelf (U06): the shelf stays hidden until the corner is touched, its blur is a quarter disc at the corner and a dropped window lands at the configured anchor`.
  2. `falloff` (today's `corner`, for a niri without M13): inside the shelf's rule `falloff-inner` and `falloff-outer`; the top-level `minimize-drop-zone` block. Message: `>> this niri has no blur falloff or drop zone; the shelf's blur has a hard edge and no drag is reported`.
  3. `shelf-strength` (today's `corner-strength`): inside the shelf's rule `noise` and `saturation`. Message: `>> this niri still refused the profile: the shelf's strength lines` / `   were dropped, its glass keeps the global one`.
  4. `strength`: unchanged.
  The loop is `for stage in shelf falloff shelf-strength strength`; the head comment (`:288-298`) is rewritten to say this. Without Python the profile is refused as today.
- [ ] **Step 3:** `smoke/phone.sh`: every `corner` becomes the shelf's: the journal lines `shelf: surface created`, `shelf: showing`, `shelf: nothing to show`; the markers `smoke-shelf-not-created`, `smoke-shelf-layers-failed`; the namespace `celestina-shelf` in layer `Top`; the messages and the head comment (`celestina-shelf`, CEL-D-031). The three runs and their budgets do not change: the metrics run must still draw no frame at rest with the fake's one window (the shelf shows it, as a box, or its scale), and the absent run must log `shelf: nothing to show` and never `shelf: showing`.
- [ ] **Step 4:** build once for the smoke, with a private target: `CARGO_TARGET_DIR=$HOME/.cache/cel-d-031-tgt cargo build --release --locked` in the worktree's `celestina/` (the binaries and examples the CEL-D-023 evidence lists under "Fast checks and builds").
- [ ] **Step 5:** the profile against three binaries, each with `"$niri" validate -c` on a profile generated by a `--once` run of the smoke below (never the live session): the `U06` fork accepts it whole (no `>>` line); a fork without `U06` (the installed one if Task 0 found it without) prints the `shelf` line only; `/usr/bin/niri`, if it is a stock niri, prints the `shelf`, `falloff` and strength lines. A binary that is not there is recorded "not run".
- [ ] **Step 6:** smoke phases of the touched areas, one run at a time, in the background, under `env -i` as the Global Constraints say:
  `CELESTINA_NEST_NIRI=<the U06 binary> timeout -k 60 2700 sh celestina/scripts/smoke.sh --binary $HOME/.cache/cel-d-031-tgt/release/celestina --only phone,cutover,bar,overview` → `smoke: OK`; then the same with the binary without `U06` → `smoke: OK` and the `shelf` strip line. (`phone`: the shelf; `cutover`: every duty on over this profile; `bar`: the niri provider; `overview`: the capture worker both askers share.) Record both in the evidence with each niri's `--version`.
- [ ] **Step 7:** `cargo test --workspace --locked` → PASS (the script-reading tests). Commit `celestina-milestone: Update the nest profile, its strip stages and the smoke for the shelf`.

### Task 8 (`CEL-D-031.8`): the nest check and the captures

**Files:** Create `celestina/docs/evidence/2026-11-29-cel-d-031-window-shelf/` (PNG captures and the contact sheet); modify the evidence record.

The kit is the corner's, copied into the session's scratchpad and adapted there, never run from its original place: `~/.config/Claude/side-session-notes/local_122707a3-e1d1-44e4-8fc6-17e694de0308/cel-d-019/nest-kit/` (`run.sh`: the host-wide lock through `nest_lock_acquire`, `env -i`, the guard's variables; `guard.sh`: refuses to act outside a nest; `vptr.py`: the virtual pointer; `dragwin.py`: a GTK 4 window dragged by its header bar). The prototype's `~/.cache/spike-shelf/kit/` gives the light page (`light.html`), the text window (`text.txt`), the fakes of `wpctl`/`pactl` (`fakes/`) and the contact sheet script (`sheet.py`).

The shelf needs real minimized windows: the pictures and the travel are the nest niri's. Run the real Melibea daemon inside the nest (built from `/home/toni/CODIGO/MELIBEA` into a private target, its socket in the nest's private runtime directory; read its `README` for the invocation). If it cannot run under `env -i` in one attempt, write a stand-in that mirrors the nest niri's minimized windows from `niri msg --json event-stream` under the guard, and record which was used.

The exact command, once per nest (the adapted `run.sh` holds the lock and ends with `celestina quit` inside the nest, never a signal):

```sh
timeout -k 60 2700 env -i CEL_NEST_HOST_WAYLAND="$WAYLAND_DISPLAY" CEL_NEST_HOST_NIRI="${NIRI_SOCKET:-}" \
  CEL_NEST_HOST_BUS="${DBUS_SESSION_BUS_ADDRESS:-}" HOME="$nest_home" USER="$USER" LANG=C.UTF-8 \
  XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR" WAYLAND_DISPLAY="$WAYLAND_DISPLAY" PATH="$kit/fakes:/usr/local/bin:/usr/bin:/bin" \
  CELESTINA_DDC=0 CELESTINA_BACKLIGHT=0 CELESTINA_SMOKE_FAKE="$kit/fakes" CELESTINA_NEST_NIRI="$niri" \
  DBUS_SYSTEM_BUS_ADDRESS=unix:path=/nonexistent CEL_K="$kit" CEL_SHOTS="$shots" CEL_NIRI="$niri" \
  sh celestina/scripts/dev-session.sh --own-bus --monitor none --scale 1.5 --binary "$kit/wrap.sh" \
  --once "$work/run" --probe "$kit/probe-shelf.sh" -- --exit-after 600
```

- [ ] **Nest A, the `U06` fork, scale 1.5.** Windows: kitty with dark text, a browser on the kit's light page, the kit's colour windows, nine in all. Captures with `grim` on the nest's display only, into `docs/evidence/2026-11-29-cel-d-031-window-shelf/`:
  1. `shown-wall.png`: three windows minimized, the strip free, over the wallpaper.
  2. `hidden-scale.png`: a window over the strip, the scale in the corner.
  3. `peek-dark.png` and `peek-light.png`: the pointer in the corner, the column and its band over the dark terminal and over the light page.
  4. `hover.png`: the pointer on a thumbnail (8°, 1.06, the veil).
  5. `nine-falloff.png`: nine minimized, wheel two steps: five full, two at 70 %, two at 45 %.
  6. `drag-gap.png`: a window dragged by `vptr.py` and `dragwin.py`, in the zone, the gap on top.
  7. `drop-travel.png` and `drop-landed.png`: mid travel after the release, and one second later.
  8. `bind-landing.png`: `celestina bubbles minimize` inside the nest with the shelf hidden: the shelf out with the gap, mid travel.
  9. `restore.png`: mid travel after a click on a thumbnail.
  For each, write seen or not seen. Measure in `shown-wall.png`: the first thumbnail's left edge 20 px from the output's edge, its far edge at 133 of 160 px (`Tilt::project`), the gaps 18 px.
- [ ] Read in the nest's journal: `MinimizeShelfChanged` reaches the shell (the `state` field of `shelf: showing` goes `shown` → `hidden` → `peek`); no `SetMinimizeDropAnchor refused` line; no title and no pixel in any line; the shell's frame counter is still at rest in `shown`, `hidden` and a settled peek (`celestina --metrics`, as the phone smoke reads it).
- [ ] **Nest B, a niri without `U06`** (Task 0's finding; "not run" if none is there), same windows: capture `no-u06-hidden.png` (the scale; the journal never says `state=shown`) and `no-u06-peek.png` (boxes with icons, no picture). This is design section 9.
- [ ] **Nest C, scale 1.0, the `U06` fork:** `shown-wall-1x.png` and `peek-dark-1x.png`.
- [ ] Contact sheet `contact-sheet.png` with the kit's `sheet.py`, beside the prototype's `spike-shelf-captures.png`; write in the evidence, per row, where the two differ (the turn, the shadow, the badge, the band, the falloff).
- [ ] No leftover process or runtime directory; the windows' pictures are the nest's own test windows only.
- [ ] Commit `celestina-milestone: Add the nest captures of the shelf`.

### Task 9 (`CEL-D-031.9`): the records

**Files:** Create `celestina/docs/decisions/0028-shelf-pictures.md`. Modify `celestina/docs/decisions/0003-no-dock.md`, `0020-phone-and-bubbles.md:108-116`, `0027-window-capture.md` (head), `celestina/docs/decisions/README.md` (rows 0003, 0020, 0027, new 0028), `celestina/README.md:17-21,150-175,214,309-337`, `celestina/STATUS.md:98-102`, `celestina/VALIDATION.md` (`VAL-CEL-D-019` at `:2238`, new section), `celestina/docs/handover.md:36`, the evidence record, the ledger row.

- [ ] **Record 0028**, status `proposed` (the author sets `accepted`; if 0028 is taken, the next free number), with the sections of 0027. Text to write:
  - **Title:** "The shelf keeps one still picture of each minimized window".
  - **Amends:** record 0027, Decision 1, last sentence ("No other surface captures a window"), for the shelf only; record 0027's "Revisit when" named this case.
  - **Context:** the author's request of 2026-11-29; the fork's `U06` serves a minimized window once per capture session; the design and plan links; the evidence link.
  - **Decision:** (1) the shelf of minimized windows is the second surface that captures windows; the mini mission control and the desktop overview do not change, and the mini mission control still shows no minimized window. (2) One picture per window, asked when the window enters Melibea's list, at the shell's start for windows already minimized, and after the shell's own lock ends; never refreshed. (3) The same worker and bounds as 0027 (one thread, one window at a time, 400 ms, 128 MiB, hostile numbers checked first); the shelf's requests never cancel the menu's and wait behind them; at most 64 pictures, the rest stay boxes. (4) The picture is baked on the worker to at most 170×115 px times the highest output scale, opaque over the `card` colour, and kept in memory as one texture; the captured frame is dropped at once. (5) Released when the window leaves the list (within 150 ms, the leaving fade), when `duties.bubbles` goes off, when Melibea's link is lost and when the session locks; a reply that arrives after any of these is dropped. (6) Pixels never reach a disk, a log or the bus; `Debug` prints sizes; no title is logged. (7) A refused, failed or late capture leaves a plain box with the icon. (8) The compositor's `block-out-from` and lock refusals are the only permission list.
  - **Consequences:** the shell now holds the last content of every minimized window for as long as it stays minimized, minutes or hours, where 0027 held pictures only while a menu was open; a lock by another program does not release them (the compositor covers the screen and refuses new captures); a lock child that ends without reporting the unlock leaves boxes; the picture is the last buffer the client committed and may be one frame newer than what was seen; a later output of a higher scale shows it a little soft. What `U06` newly exposes in the compositor (any unrestricted client can read a minimized window's last content) is the fork's, recorded there.
  - **Revisit when:** a picture shows a window it should not; a third surface asks for window pictures; memory use with many 4K outputs is seen to matter.
- [ ] **Record 0003:** the status line gains "· **Amended:** 2026-11-28, 2026-11-29"; the third consequence reads "The shelf of minimized windows never gains launching, pinning, grouping or reordering without a new discussion (amendments of 2026-11-28 and 2026-11-29)"; a new last section **Amendment (2026-11-29): the shelf of minimized windows**: "CEL-D-031, the author's request of 2026-11-29, with version 2 of the visual organizer preview approved that day (design link). The shelf replaces the corner of minimized windows. It is on an edge of the screen, the left one, and is still not a dock: it shows native minimized state only, every output shows the same list, a click restores a window and does nothing else. It has no launcher, no favourites, no running-application list and no groups; a click never puts other windows away. The Decision is kept as written." The 2026-11-28 section stays as history.
- [ ] **Records 0020 and 0027:** 0020 gains one paragraph under its 2026-11-28 amendment ("since CEL-D-031 the shelf replaces the corner; the rectangle a restore carries is the thumbnail's flat rectangle, and a minimize asked through the shell carries the gap's"); 0027's head gains `**Amended by:** [0028](0028-shelf-pictures.md), for the shelf only`. The index rows follow.
- [ ] **`README.md`:** the user contract's bullet (`:150-175`) is rewritten for the shelf (where it is, what a thumbnail is, hidden and shown, the corner peek, click, wheel, drag and drop, the bind's landing, no keyboard, boxes without a picture); the tree row (`:214`) becomes `src/shelf/`; the section `### The corner in niri's configuration` becomes `### The shelf in niri's configuration`, links updated, with the three blocks of Task 7 Step 1 exactly (without the nest's comments) and this text: the three blocks need the fork with `U06`; the layer rule makes the band the compositor's blur alone, full to 150 px and gone at 250; `minimize-shelf` makes niri tell the shell whether a window covers the strip, without it the shelf stays hidden until the corner is touched; with the zone niri reports a move and minimizes a window released inside it, and `anchor` is used only while the shell is not running; the old `celestina-corner` rule is removed. These are the lines the author pastes into his live configuration.
- [ ] **`VALIDATION.md`:** under `VAL-CEL-D-019` add `- **Note:** since CEL-D-031 the shelf of minimized windows replaces the corner; this procedure is superseded by `VAL-CEL-D-031``. New section `## VAL-CEL-D-031 — Minimized windows live on the shelf`, status pending. **Requires:** the fork with `U06` installed and running (a new login after the install); the `celestina-shelf` layer rule, the `minimize-shelf` block and the `minimize-drop-zone` block of the README in the live niri configuration (the author's edits); the deployed shell after the landing; Melibea running and `duties.bubbles` on; three outputs; nine windows, among them a browser and a game; a mouse with a wheel. Steps, each with its pass condition:
  1. Three outputs: with windows minimized, each output shows the same column on its left edge, centred below the bar, the newest on top; an output whose strip a window covers shows the scale instead.
  2. Drop on each output: dragging a window shows the shelf there with a gap on top; released in the corner it travels to the gap and its picture turns into place; released outside nothing new happens.
  3. Restore on each output: a click on a thumbnail brings its window back, travelling from the thumbnail.
  4. The bind with a hidden shelf: the shelf comes out, the window lands in the gap, the shelf hides again after about a second.
  5. Peek: over a tiled window that covers the strip, the pointer in the corner brings the column out over the window on its band; it stays while the pointer is within the strip and hides when it leaves; a click beside a thumbnail does not reach the window.
  6. The look over light and over dark windows: the band has no edge, no tint; the thumbnails separate from the text behind them (the author accepted on 2026-11-29 that the two farthest are hard to see over white).
  7. A browser and a game minimized: each shows its last picture; a window blocked by `block-out-from` shows a box with its icon.
  8. Nine windows: five full, two smaller and two faint; the wheel brings the others to the centre; the order never changes.
  9. Lock and unlock with minimized windows: after the unlock the pictures come back; nothing of a window shows on the lock screen.
  10. Hover and press: the thumbnail straightens and grows, then shrinks under the press.
  11. Fullscreen: over a fullscreen window the shelf neither shows nor takes the pointer.
  12. `duties.bubbles` off and on again; reduced motion on: nothing slides or turns, fades stay.
  13. Idle cost: with the shelf shown and still, hidden, and peeked and still, `celestina --metrics` reports no frame.
- [ ] **`STATUS.md`:** the `CEL-D-019` line is replaced by one for `CEL-D-031` (the shelf replaces the corner; needs the fork's `U06` and the three niri blocks; validation `VAL-CEL-D-031`; evidence link), inside the preflight byte budget. **`docs/handover.md:36`:** the corner becomes the shelf (CEL-D-031), the README anchor and `VAL-CEL-D-031`.
- [ ] **Evidence:** the preview link and approval date; commands and exits; test counts before and after; the removed and moved tests; both smoke runs; the three nests with each capture seen or not seen and the comparison with the prototype's contact sheet; the unit's changed lines outside documents. **Limits**, what no check here shows: a real pointer and a real drag by a person, three outputs, a game and a Chromium-family browser, a lock with the real lock child, a suspended (M12) window, an output shorter than 950 px with nine windows (the far thumbnails reach under the bar), AT-SPI (no tree reads the labels). **Follow-up:** whatever the review deferred.
- [ ] `stop-slop` on every document this task wrote. The three root guards → exit 0.
- [ ] Commit `celestina-milestone: Add the shelf's decision record, manual and validation rows`.

### Task 10 (controller): close

- [ ] `/simplify` on the unit's code diff, in the session, no subagents; the fast checks again. `stop-slop` on the evidence, the records and the README section if `/simplify` or later edits touched them.
- [ ] Final review `CEL-D-031.R`: `/code-review` at high effort on the whole branch by a model other than the implementers', against this plan, the design's sections 2, 8, 9 and 10, the preview and the nest captures. It counts as security (window content in memory; `celestina/scripts/`): at most three rounds, each later round reading only the fixes of the one before. What it must read for security: every path that frees a picture or a texture (leave, click, lock, duty off, link lost, output removed, a late reply), that no log line or `Debug` carries a title or a pixel, and the strip stages of `dev-session.sh`. After the last round, a defect in what the unit set out to do is fixed and checked by the session with no further reviewer; anything else goes under `Follow-up` in the evidence. One line in the evidence gives the rounds, the findings fixed and the findings deferred.
- [ ] Check the landing conditions of "Blocks and conditions" and report each to the author as met or not met.
- [ ] Ask the author for the landing. Only on his word, from the canonical checkout: `python3 scripts/land-unit.py unit/celestina/CEL-D-031 --kind milestone` (no `--smoke`: the landing runs the full smoke). Nothing is pushed, installed or activated beyond what the landing does.

## Model table (heuristic estimate)

A guess from the kind of work, for the author to approve or change before Task 0.

| Task | Model tier | Reasoning | Why |
|---|---|---|---|
| 0, 10 (controller, reads each diff) | most capable | medium | holds the plan, judges each diff against it and the preview, runs the close |
| 1 toolkit seams | intermediate | medium | one enum arm with its matches; a layer that shares `blurred`'s body without changing it |
| 2 layout, scale geometry | intermediate | medium | every number is pinned by a test; one careful move out of the corner |
| 3 state | most capable | high | many modes, deadlines and motions that interact; the bugs here are the ones a person meets |
| 4 pictures, shadow | intermediate | medium | bounded bookkeeping with each rule tested; the release paths are read again by the review |
| 5 surfaces and painting | most capable | medium | draw order and layering cannot be unit-tested; anchors and outputs have many edges |
| 6 wiring and removal | intermediate | medium | a site table to follow; the compiler names what is left |
| 7 scripts and smoke | intermediate | medium | sensitive path, small diff, three binaries to try |
| 8 nest and captures | intermediate | medium | adapts an existing kit, reads pictures |
| 9 records | lightest | low | the text is written above; guards check the rest |
| `CEL-D-031.R` final review | a model other than the implementers', most capable available | high | the gate; security |

## Before this unit: the celestina-style row

A light unit with no plan of its own, landed before `CEL-D-031` opens, as `STYLE-CORNER-1` was (`855ccaf9`, a row of the standing plan `STYLE-T1`, `celestina-style/docs/plans/active/2026-11-25-shell-track-icons.md`). Documents only; no preview of its own (the shelf's is the approval); the session reads the diff, no independent round.

- **Unit:** `STYLE-SHELF-1`. Worktree `scripts/worktree.sh open celestina-style STYLE-SHELF-1`. Kind `maintenance`. Landing, on the author's word: `python3 scripts/land-unit.py unit/celestina-style/STYLE-SHELF-1 --kind maintenance`.
- **Subject:** `celestina-style-maintenance: Update the named exception of the design contract from the corner of minimized windows to the band of the shelf: blur-only glass with no tint, for that surface alone (approved by the author on 2026-11-29)`.
- **The plan file:** the Authorization bullet gains "; on 2026-11-29 the author widened it by one more row, `STYLE-SHELF-1`, which rewrites that exception for the shelf of minimized windows"; the scope list gains "- `STYLE-SHELF-1`: the named exception of `DESIGN.md` rewritten for the band of the shell's shelf of minimized windows. It changes no code, token or glyph."; the ledger gains the row `| STYLE-SHELF-1 | `celestina-style:` | active | `celestina-style/DESIGN.md` | pending | Update the named exception of the design contract from the corner of minimized windows to the band of the shelf: blur-only glass with no tint, for that surface alone (approved by the author on 2026-11-29) | [evidence](../../evidence/2026-11-29-shelf-glass-exception.md) | None |`.
- **Evidence:** `celestina-style/docs/evidence/2026-11-29-shelf-glass-exception.md`, with the headings of `2026-11-28-corner-glass-exception.md`: the three root guards and their exits; Limits: no surface draws the exception until `CEL-D-031`; the design file's path is written as code, not as a link.
- **`celestina-style/DESIGN.md:252-266`**, the whole paragraph, replaced by:

> **Named exception: the shelf of minimized windows.** The shell's surface of
> minimized windows, along the left edge of every output (namespace
> `celestina-shelf`), is the one place where glass is blur only. While its
> column of window thumbnails shows over a window, its only background is a
> band 250 logical px wide and as tall as the output, with no tint, no grain,
> no outline and no lit edge: the compositor's blur alone, full up to 150 px
> from the edge and fading to nothing at 250; the compositor owns that fade.
> Over a free strip there is no band, and where the compositor cannot blur the
> band paints nothing. The resting scale in the bottom-left corner uses the
> ordinary control plate (`controlFill`) over the blur, as it did for the
> corner of minimized windows, and is nearly invisible over light windows; the
> author saw that and accepted it on 2026-11-28. The exception covers this
> surface alone: every other glass surface keeps the recipe above. The author
> approved it on 2026-11-29 with version 2 of the visual organizer preview; it
> replaces the exception of 2026-11-28 for the corner's radial. The surface's
> design is
> `docs/superpowers/specs/2026-11-29-celestina-window-shelf-design.md`.

  The sentence in section 2 (`DESIGN.md:84-85`, "One surface has a named exception (§5.3).") stays.

## Blocks and conditions

- **Opening** needs, landed on `main`: the documents unit (the design and this plan), the `celestina-style` row above, and `CEL-D-030`.
- **Landing** only after the fork with `U06` is installed (the author runs its `scripts/install.sh`; it counts from his next login) and his live niri configuration carries the `celestina-shelf` layer rule, the `minimize-shelf` block and the new `anchor` (the three blocks of the README task; the old `celestina-corner` rule removed). Both are the author's edits. Landing earlier is mechanically possible but deploys a shell whose shelf never shows by itself, with boxes for pictures and a hard quarter disc for a band.
- **A niri without `U06` must still run the shell** (design section 9): the strip stage keeps its profile valid, the shell asks the drop-anchor actions once and stops (`CEL-D-030`'s `ForkActions`), never gets a strip event and never a picture of a minimized window. Proved by `until_the_first_event_the_strip_counts_as_covered`, `a_compositor_that_never_reports_keeps_the_shelf_hidden_with_boxes`, the second smoke run of Task 7 and nest B of Task 8.
- **Buildable and testable before `U06` is installed:** every task; the nests and the first smoke run use `CELESTINA_NEST_NIRI` pointing at a `U06` build. If no `U06` build exists when Task 7 starts, stop and ask the author: the captures of Task 8 cannot be taken.
- **Other sessions:** `CEL-D-027` and `CEL-D-029` are theirs; the ledger and `STATUS.md` are the only shared files, and the landing resolves those.
- **Not provable by an agent in any nest:** a person's pointer and drag, three outputs, touch, a game, the real lock child, appearance over the author's own windows. They are `VAL-CEL-D-031`.
- **Not verified when this plan was written:** nothing was built or run. The layout numbers of Task 2 were computed by hand from the preview's `slots()`; if one is off by a rounding step the preview's formula wins and the executor corrects the number and says so in the evidence. `CEL-D-030` and `U06` did not exist as code: their names come from their plans. That `Painter::layer` can share `blurred`'s offscreen pair without a filter was read in `backend.rs:388-426`, not run. That the real Melibea daemon runs in a nest under `env -i` was not tried. The shadow's alpha values in Task 4 are estimates of a three-box blur; the ranges are wide on purpose.
