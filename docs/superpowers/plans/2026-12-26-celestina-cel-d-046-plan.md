# CEL-D-046 — Minimize dock Implementation Plan

> **For agentic workers:** use superpowers:executing-plans; delegate a chunk with
> superpowers:subagent-driven-development only when it writes real code. Steps use `- [ ]`.

**Goal:** the dragged window docks into its shelf thumbnail, the shelf's blur band goes, and the
shelf hides only when something covers it.

**Architecture:** the shell tells the compositor the column's area (as it already tells the drop
anchor); the fork judges `covered` against it and drives the moved tile to the anchor while the
pointer is in the drop zone; the shell draws the picture in the gap.

**Tech Stack:** Rust; niri fork (`/home/toni/CODIGO/NIRI-MELIBEA`), Celestina shell.

**Spec:** `docs/superpowers/specs/2026-12-26-celestina-minimize-dock-design.md`. Preview:
`/home/toni/CODIGO/docs/planes/2026-12-26-minimizado-preview.html` ("Propuesta", variant A, no
blur). Read both.

## Global Constraints

- One delivery: fork chunks land on the fork's `main`, shell chunks in one Celestina landing.
- Chunks verify with `cargo check -p` and filtered tests only. Full checks once per repository
  at the end. **No smoke, no nest, no captures** unless the author asks.
- Fork: keep the diff against upstream small, no reformatting or new headers on upstream files;
  `cargo +nightly fmt --all`. Its `main` (976f3693, unpushed) is installed and in use with
  `disable-drag-stacking` and the glass insert hint: do not break them, do not run
  `scripts/install.sh`, do not touch `~/.config/niri/`. Commit on a branch in a separate
  worktree; merge to fork `main` only after the final review. Never push.
- Celestina: `AGENTS.md` root and `celestina/AGENTS.md`; worktree
  `CELESTINA.worktrees/celestina-CEL-D-046`; ledger row in
  `celestina/docs/plans/active/2026-11-25-cel-tracks.md`; repository text in English.
- `covered`, areas and anchors are output-local logical px.
- Compile jobs 3.

## Deliveries

| Delivery | Chunks |
|---|---|
| CEL-D-046 (one landing + fork merge) | F1, F2, S1, S2, S3 |

## Review Focus

- Release exactly while the dock animation runs: one picture reaches the gap, none stays behind,
  no full-size close animation flashes (test in F2).
- Pointer leaves and re-enters the zone mid-animation: progress reverses from where it is (F2).
- The shell dies or the output goes while docked: the tile is visible again, never stuck at
  alpha 0 (F2).
- The window of the drag has no picture yet (capture slower than the drag): the gap shows its
  icon, then the picture (S3).
- Six or more windows: the told area grows with the column and is retold, without flapping
  between covered and free (S2).

## Chunk F1: fork — covered against the told area

**Files:** modify `niri-ipc/src/lib.rs`, `src/input/mod.rs`, `src/layout/mod.rs`,
`src/layout/monitor.rs`, `src/layout/shelf_strip.rs`, `src/ipc/client.rs` if the action list
needs it; test `src/layout/shelf_strip.rs`, `src/tests/minimize_shelf.rs`.

**Produces:** wire actions
`{"Action":{"SetMinimizeShelfArea":{"area":{"output":"DP-1","x":20.0,"y":681.0,"width":160.0,"height":108.0}}}}`
(payload `niri_ipc::BubbleAnchor`) and `{"Action":{"ClearMinimizeShelfArea":{"output":"DP-1"}}}`,
handled like `SetMinimizeDropAnchor`/`Clear…`: bookkeeping (no touch cancel, allowed in binding
modes), refused when not well formed or the output is unknown, forgotten with the output.
`Layout::set_minimize_shelf_area(&BubbleAnchor) -> bool`,
`Layout::clear_minimize_shelf_area(&str)`.

- [ ] Test `a_told_area_replaces_the_strip`: with area (20, 681, 160, 108), a tile at x=167 and
      y 100..600 does not cover; at y 700 it does; touching edges do not cover.
- [ ] Test `without_an_area_the_strip_decides`: existing behaviour after `Clear`.
- [ ] Test the two actions' round trip beside `minimize_drop_anchor_actions_round_trip`.
- [ ] Implement: `Monitor::minimize_shelf_covered` takes the area if told, else
      `shelf_strip::strip(width, …)`. The `minimize-shelf` config block still gates the event.
- [ ] `cargo test shelf minimize`; commit `Judge the minimize shelf against the area the shell tells`.

## Chunk F2: fork — dock the moved tile

**Files:** modify `src/layout/mod.rs`, `src/layout/drop_zone.rs` (and `src/layout/tile.rs` only
if alpha 0 needs it); test `drop_zone.rs`, `src/layout/tests.rs`.

**Consumes:** `minimize_drop_anchors` (set by the shell's existing action).

**Produces:** in `drop_zone.rs`:
`pub fn dock_zoom(tile: Size<f64, Logical>, anchor: Rectangle<f64, Logical>) -> f64`
(`min(anchor.w / tile.w, anchor.h / tile.h)`) and `pub fn dock_alpha(p: f64) -> f64`
(1 up to p = 0.6, smoothstep to 0 at p = 1; multiplies the lerp of pull alpha to 1). In
`InteractiveMoveData`: a dock target (bool) and its animation 0→1.

Rules:
- Target is on while `interactive_move_in_drop_zone()` and the output under the pointer has a
  told anchor. A change starts from the current value with `animations.window_movement`.
- Drawn zoom = `lerp(pull zoom, overview_zoom * dock_zoom, p)`; position =
  `lerp(tile_render_location(zoom), centred fit in the anchor, p)`; used by render, render
  elements, the drop travel and the close animation alike.
- `are_animations_ongoing` includes the dock.
- `interactive_move_end_minimizing` with p = 1 starts no visible close animation; with
  0 < p < 1 the travel starts from the docked geometry and alpha. A release that does not
  minimize grows back from the docked geometry, as the pull release does today.
- No anchor told: nothing changes.

- [ ] Unit tests `dock_zoom_fits_the_tile_in_the_anchor` (620×1344 in 160×108 → 108/1344) and
      `dock_alpha_holds_then_fades` (0.6 → 1, 0.8 → 0.5, 1.0 → 0).
- [ ] Layout tests, following the drop zone's: `move_in_the_zone_docks_to_the_told_anchor`,
      `leaving_the_zone_mid_dock_reverses`, `release_docked_minimizes_without_a_travel`,
      `release_mid_dock_travels_from_where_it_is`, `without_an_anchor_the_zone_only_pulls`,
      `clearing_the_anchor_undocks`. All run `verify_invariants`.
- [ ] Implement; `cargo test drop_zone minimiz`; commit
      `Dock a window moved into the minimize drop zone into its anchor`.

## Chunk S1: shell — no blur band

**Files:** modify `celestina/src/shelf/mod.rs` (`regions_for`, its doc, `WIDTH`'s doc).

- [ ] Change `regions_follow_the_table`: `blur` is empty in every mode but `Hidden`, where it is
      the notches.
- [ ] Remove the `strip(WIDTH)` push. `cargo test -p celestina shelf`; commit.

## Chunk S2: shell — tell the area, yield only on overlap

**Files:** modify `celestina/src/providers/niri.rs`, `celestina/src/shelf/{mod,state}.rs`,
`celestina/src/app.rs`, `celestina/src/island/sheets.rs`.

**Produces:**
- `NiriRequest::SetMinimizeShelfArea { area: BubbleAnchor }`,
  `NiriRequest::ClearMinimizeShelfArea { output: String }`, lines as in F1, answered once and
  not retried like the drop anchor actions.
- `Shelf::area(&self) -> Option<Rect>`: union of the settled flat rects of the column's window
  thumbnails (not the gap), computed from the layout whatever the mode; `None` with none.
- `Island::shown_rects(&self, now: Instant, surface_w: f32) -> Vec<Rect>`: where each shown page
  or sheet ends (output-local). `App::menu_outputs` becomes the list of
  `(OutputId, Vec<Rect>)`; `Shelves::menus` yields an output only when a rect overlaps that
  shelf's `area()`; input stays empty under any menu.

- [ ] Tests: `area_is_the_union_of_the_window_thumbnails`,
      `the_area_is_told_once_and_cleared_when_the_list_empties`,
      `a_menu_across_the_screen_leaves_the_column`, `a_menu_over_the_column_hides_it`,
      `under_any_menu_no_thumbnail_takes_the_pointer`, request line tests beside the drop
      anchor's.
- [ ] Implement: `Shelves::finish` follows the area per output as `follow_gap` follows the gap;
      clear on duty off, lost output. `cargo test -p celestina shelf niri island`; commit.

## Chunk S3: shell — the picture in the gap

**Files:** modify `celestina/src/shelf/{mod,state,paint}.rs`.

**Produces:** `Incoming` gains `pictured: bool`. While `in_zone` (or landing) and pictured, the
gap's `Entry.face` is `Face::Picture`; its `Key` stays `Key::Gap`. Outside the zone it stays
`Face::Gap`.

- [ ] Tests: `a_move_asks_for_the_moved_window_s_picture`,
      `in_the_zone_the_gap_shows_the_picture`, `an_unpictured_gap_keeps_its_icon_then_shows`,
      `a_move_that_ends_elsewhere_drops_the_picture`.
- [ ] Implement: the moved window joins the ids given to `Pictures::sync` while the move lasts;
      the badge uses the gap's icon mark. niri already allows capturing a mapped window.
- [ ] `cargo test -p celestina shelf`; commit.

## Close

- [ ] Fork: `cargo +nightly fmt --all --check`, `cargo clippy --all-targets -- -D warnings`,
      `cargo test` once.
- [ ] Celestina: `cargo fmt`, `python3 scripts/session-checks.py celestina` once.
- [ ] `/simplify`, evidence (no smoke, what stays unseen), VALIDATION row for the next free
      `VAL-CEL-D-` id: drag to the corner and out; release docked; widen a window near the shelf;
      open volume and notification menus; no blur beside the column.
- [ ] Final review (`/code-review`, both diffs), then fork merge to `main` and
      `python3 scripts/land-unit.py unit/celestina/CEL-D-046 --kind milestone` from the canonical
      checkout.
- [ ] Hand the author: fork `scripts/install.sh` then next login; shell activation command.

## Models (heuristic)

| Chunk | Model | Effort | Why |
|---|---|---|---|
| Session | Sonnet 5.6 | medium | plan carries the design |
| F1, S1 | the session | medium | few lines |
| F2 | Opus 5.6 subagent | medium | render geometry and layout invariants in compositor code |
| S2, S3 | Sonnet 5.6 | medium | pure state with tests |
| Final review | Opus 5.6 | high | differs from implementer; compositor change |
