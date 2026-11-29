# CEL-D-020 Implementation Plan: bar hit cells and the 32 px pill

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every pixel of a zone capsule answers one piece: each piece's hit cell covers the capsule's whole height and half the gap on each side (the end pieces also the capsule's end padding), and the hover and open pill is 32 px tall with today's horizontal extent.

**Architecture:** A piece's node stays its pill: what is painted, what the open pill, the drop and the menu placement measure. The cell is a second rect the painted tree hits instead of the node's own (`Tree::set_hit_rect`, beside `set_extent` and `set_plate`). The bar computes the cells each frame from the capsule's painted extent and its pieces' painted pills (`bar::cells::cells`), so they follow every slide. The capsule centres its pieces and gives each root a 32 px height; only the session piece, the tray chevron and the tray's inner gap change width.

**Tech Stack:** Rust; `celestina/crates/celestina-ui` (tree, input); `celestina/src/bar` (view, new `cells.rs`); `celestina/src/island/bar_tree.rs`; `celestina/src/pieces` (`conn_glyph`, `session`, `tray`).

**Spec:** `docs/superpowers/specs/2026-11-28-celestina-bar-and-workspaces-design.md` §5 and §9. Approved preview: the bar and workspaces preview, version 1, hit cells H1 and the 32 px pill, approved by the author on 2026-11-28 (private artifact; source `cel-d/preview-approved/src25.html` in the sessions' notes, function `capsule`). Where the two differ, the spec wins; the differences found are under "Deviations".

**Branch:** `unit/celestina/CEL-D-020`, opened with `scripts/worktree.sh open celestina CEL-D-020` from `main` (celestina 1.42.0 or later). Kind `milestone`. Size: small, executed in the session that runs it. Depends on nothing; `CEL-D-021` and `CEL-D-022` wait for it.

## Global Constraints

- "Each piece answers over the capsule's whole 40 px height and over its own width plus half of the gap on each side. The first and the last piece also take the capsule's end padding. Cells touch: no pixel inside a zone capsule is dead."
- Today's numbers stay: `CAPSULE_H` 40, `CAPSULE_PADDING` 16, the capsule gap `theme.spacing.sm` (8). Half a gap is 4 px.
- **Pill:** "The hover and open pill is 32 px tall, centred in the capsule, with the 12 px radius it has today." Name it `pub const PILL_H: f32 = 32.0` in `celestina/src/island/state.rs` beside `CAPSULE_H`; the pill's top is `capsule.y + 4`. Radius `theme.radius_md` (12), as today.
- **Lone icon pieces** (network, bluetooth, clipboard, power profile, notifications, session, the tray chevron): pill 28 wide, cell 36. Name `pub const LONE_W: f32 = ICON + 2.0 * HIT_PAD` (28) in `pieces/conn_glyph.rs`. Icons keep their sizes (session glyph 16, chevron glyph 18).
- **Tray icons:** pill 32 x 32, icon 24, `GAP` inside the tray row 2 → 4 ("2 px further apart than today"), so two neighbouring tray icons have 36 px cells.
- **Pieces with text or their own drawing** (system load, volume, brightness, phone, media, battery, workspaces): pill as wide as the piece today, cell 4 px wider on each side. No change to these pieces.
- "Nothing else moves. Menu placement (`CEL-D-017`), the drop and the open pill measure the pill's horizontal extent, which is today's piece." `BarTree::pill_of` stays the node's painted rect; only its height becomes 32.
- Gestures, the Island capsule, the space between capsules (a press there is still a press outside) and an absent piece taking no room stay as they are.
- A cell is a rect: the capsule's rounded corners are inside the capsule's rect, as today's capsule hit test already is.
- No `unwrap`/`expect` in production; English only; product copy only in `celestina/src/copy.rs` (this unit adds none); never touch `src/lock`, `src/polkit`, `celestina/scripts/`, `.githooks`, any `AGENTS.md` or `docs/contracts|governance|standards`.
- Nested runs only through the guarded kit (`nest_guard`), `env -i`, `--own-bus`, `CELESTINA_DDC=0`, `CELESTINA_BACKLIGHT=0`, fake `wpctl`/`pactl`, a private Cargo target under `~/.cache`, one nest at a time, `timeout -k 60 2700` (never `-s KILL`, never `pkill` by name). Never run a `celestina` binary or `niri msg` from the agent's own shell.
- Checks from `celestina/`: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`.

## Deviations from the spec, decided here (author may overturn)

1. **Cell boundaries are midpoints.** The boundary between two neighbours is the middle of the space between their pills; the first cell starts at the capsule's left edge and the last ends at its right edge. With today's spacing this gives exactly the spec's 36 px and "+4 each side" cells. Two cases differ by 2 px and only appear when a tray app is shown, which the author's layout never does: a tray icon next to another piece takes 4 px (half the capsule gap) on that side, so its cell is 38; the chevron next to a shown tray icon has 4 + 28 + 2 = 34.
2. **The capsule narrows by 2 px in the author's layout, it does not grow.** The session piece gains 2 (26 → 28) and the chevron loses 4 (32 → 28); each gap between shown tray icons gains 2. The preview's H1 does the same (its chevron cell is 36 where today's slot is 32 + 8).
3. **The chevron's attention dot** keeps its offset from the box's top-right corner: `DOT_AT` (21, 2) becomes (17, 2).

## Review Focus

1. **A press in a former gap while a menu is open** (between network and bluetooth, at the capsule's end padding, on its top or bottom 4 px): it lands on the nearest piece and never counts as a press outside, so the menu switches or stays instead of closing. Test in Task 2.
2. **A tray app hidden or shown mid-frame:** while the icons slide, the cells follow the painted pills and still touch; no dead pixel appears in the middle of the slide. Test in Task 2.
3. **A piece that leaves the bar or a layout change:** no hit rect is left on a key the bar no longer holds, and a stale cell never steals a neighbour's press. Test in Task 2.
4. **The menu opens where it did:** the anchor's pill has the node's x and width; only its y (capsule.y + 4) and height (32) change. Test in Task 2; the D-017 geometry tests stay as they are.
5. **The space between two capsules and the Island capsule** still answer nothing on the bar: a press there with a menu open closes it, as today. Test in Task 2.

---

### Before Task 1 (controller)

- [ ] `scripts/worktree.sh open celestina CEL-D-020` from the canonical checkout.
- [ ] Add the ledger row after `CEL-D-019`'s in `celestina/docs/plans/active/2026-11-25-cel-tracks.md`, changing nothing else: `| CEL-D-020 | \`celestina:\` | active | \`celestina/src/bar\`, \`celestina/src/island\`, \`celestina/src/pieces\`, \`celestina/crates/celestina-ui\` | pending | Replace each bar piece's hit area with a cell over the capsule's whole height and half the gap on each side, with a 32 px hover and open pill (the author's request of 2026-11-28; bar and workspaces preview version 1, H1 and the 32 px pill, approved 2026-11-28; [design](../../../../docs/superpowers/specs/2026-11-28-celestina-bar-and-workspaces-design.md), [plan](../../../../docs/superpowers/plans/2026-11-28-celestina-cel-d-020-plan.md)) | [evidence](../../evidence/2026-11-28-cel-d-020-hit-cells.md) | VAL-CEL-D-020 |`
- [ ] Evidence stub `celestina/docs/evidence/2026-11-28-cel-d-020-hit-cells.md` with Date, Scope, Environment, Artifact, Preview (the line from "Spec" above, with the approval date) and the sections Procedure, Result, Limits.
- [ ] Baseline: from `celestina/`, `cargo test --workspace --locked` passes before any edit.
- [ ] Commit: `celestina-maintenance: Add the CEL-D-020 ledger row and evidence stub`.

### Task 1: a node that answers in a rect of its own

**Files:**
- Modify: `celestina/crates/celestina-ui/src/tree.rs` (field `hit_rects: Vec<(Key, Rect)>`, `set_hit_rect`, `hit_rect_of`; cleared where `extents` is)
- Modify: `celestina/crates/celestina-ui/src/input.rs` (`hit`, tests)

**Interfaces:**
- Produces:
  - `pub fn Tree::set_hit_rect(&mut self, key: Key, rect: Option<Rect>)`: the node keyed `key` answers the pointer in `rect` (painted surface coordinates, no slide added) instead of its own rect; `None` gives it back. Doc it as `set_extent`'s sibling.
  - `pub fn Tree::hit_rect_of(&self, key: Key) -> Option<Rect>`.
- In `hit`, the `contains` test uses `tree.hit_rect_of(slot.key).unwrap_or(rect)`; every other check (interactive, opacity, the ancestors' clip) is unchanged, and the clip handed to the children is still built from the node's own `rect`. Paint, highlight fills and the focus ring never read the hit rect.

- [ ] **Step 1: Write the failing tests** in `input.rs`'s tests, on a tree built as `the_last_child_wins_the_hit_test_and_non_interactive_is_skipped` builds one (a root row with two interactive 10 x 10 children `a` at x 0 and `b` at x 20):

```rust
#[test] fn a_hit_rect_widens_where_a_node_answers()
// set_hit_rect(a, Some(r(0, 0, 15, 10))): a pointer motion at (12, 5) hovers `a`; at (16, 5) nothing;
// set_hit_rect(a, None): (12, 5) hovers nothing; hit_rect_of(a) == None

#[test] fn the_hover_fill_stays_on_the_node_rect()
// with the hit rect above and the pointer at (12, 5): tree.box_roles(a) == (Some(Role::ControlHover), None),
// and tree.rect(a) is still (0, 0, 10, 10)

#[test] fn a_hit_rect_never_reaches_past_an_ancestors_clip()
// the root clipped to (0, 0, 30, 10); set_hit_rect(a, Some(r(-10, 0, 25, 10))): (-5, 5) hovers nothing, (12, 5) hovers `a`

#[test] fn a_hit_rect_follows_the_painted_hit_mode()
// tree.set_hit_painted(true): the hit rect is used as given (no slide added), as in the default mode
```

- [ ] **Step 2: Run them and see them fail.** From `celestina/`: `CARGO_TARGET_DIR=~/.cache/cel-d-020-tgt cargo test -p celestina-ui --locked hit_rect`. Expected: FAIL (no method `set_hit_rect`).
- [ ] **Step 3: Implement** the field, the two methods and the one-line change in `hit`.
- [ ] **Step 4: Run** `cargo test -p celestina-ui --locked`. Expected: PASS.
- [ ] **Step 5: Commit:** `celestina-maintenance: Add a hit rect a tree node answers the pointer in`.

### Task 2: the bar's cells and the 32 px pill

**Files:**
- Create: `celestina/src/bar/cells.rs` (`//!` head, `cells`, tests)
- Modify: `celestina/src/bar/mod.rs` (`pub mod cells;`)
- Modify: `celestina/src/bar/view.rs` (`capsule` centres and sizes its pieces; `ZoneViews::cells`; tests)
- Modify: `celestina/src/island/state.rs` (`PILL_H`)
- Modify: `celestina/src/island/bar_tree.rs` (drop the local `PILL_H` 28 for `state::PILL_H`; `sync_cells`; `paint` and `pointer` call it; tests)
- Modify: `celestina/src/pieces/conn_glyph.rs` (`LONE_W`), `celestina/src/pieces/session.rs` (width 28, glyph centred), `celestina/src/pieces/tray.rs` (`GAP` 4, chevron 28 x 32, `DOT_AT` (17, 2), tests)
- Modify tests that pin today's sizes: `celestina/src/pieces/tray.rs` (the chevron's `size` assertion near :570 becomes 28 x 32), `celestina/src/island/tests/tray_overflow.rs` (`(chevron.w, chevron.h)` near :266 becomes (28, 32)), and any other the run reports (say which in the commit body)
- Test: `bar/cells.rs`, `bar/view.rs`, `island/bar_tree.rs`, `island/tests/window.rs`

**Interfaces:**
- Consumes: `Tree::set_hit_rect` from Task 1.
- Produces:
  - `pub fn bar::cells::cells(capsule: Rect, pills: &[Rect]) -> Vec<Rect>`: one cell per pill, in order. Cell `i` spans `y = capsule.y`, `h = capsule.h`; its left edge is `capsule.x` for the first pill, else the midpoint of the previous pill's right edge and this pill's left edge; its right edge is the capsule's right edge for the last pill, else the midpoint with the next pill. Edges are clamped into the capsule and a cell's width is never negative. A non-finite pill gets an empty cell (width 0) at the previous cell's right edge and is skipped when its neighbours take their midpoints; a non-finite capsule gives every pill an empty cell. Never panics; every value is finite.
  - `ZoneViews::cells(&self, zone: usize) -> &[Key]`: the keys of the zone's hit nodes, left to right: for each piece view, its root when it is interactive, else the topmost interactive nodes under it, in order (the tray's chevron and icons). Filled by `Zones::build_with`, next to `own`.
  - `pub const PILL_H: f32 = 32.0` in `island/state.rs`; `pub const LONE_W: f32 = 28.0` (as `ICON + 2.0 * HIT_PAD`) in `pieces/conn_glyph.rs`.
  - `BarTree::sync_cells(&mut self, now: Instant)` (private): for each zone with a painted extent, the pills of its cell keys (`pill_in`, painted), their `cells`, and `tree.set_hit_rect` for each key; the keys set at the last sync that are not set now are cleared (a `celled: Vec<Key>` field, as `held` is kept). Called first thing in `paint` and in `pointer`, so a press between two frames uses the cells of that moment.
- `capsule` (in `bar/view.rs`) becomes `centred(view::row(..))` with the same height, padding, gap and haze, and gives every piece root `.height(PILL_H)`. Pieces build their views as they do today.

- [ ] **Step 1: Write the failing tests.**

In `bar/cells.rs` (helper `r(x, y, w, h)`; capsule `r(1000, 8, 132, 40)` holding three 28 px pills at x 1016, 1052, 1088, y 12, h 32):

```rust
#[test] fn lone_icons_get_36_px_cells_and_the_ends_take_the_padding()
// cells: (1000, 8, 48, 40), (1048, 8, 36, 40), (1084, 8, 48, 40)

#[test] fn cells_touch_and_cover_the_capsule()
// for the case above and for a capsule with pills of widths 28, 60, 32, 32 spaced 8, 8, 4:
// cells[0].x == capsule.x, last right edge == capsule right edge, each right edge == the next x, every h == 40

#[test] fn a_wide_piece_gets_4_px_on_each_side()
// pills 28, 60, 28 spaced 8: the middle cell is 68 wide

#[test] fn tray_icons_4_px_apart_get_36_px_cells()
// pills 32, 32, 32 spaced 4, the capsule padding 16: the middle cell is 36 wide

#[test] fn one_piece_takes_the_whole_capsule()

#[test] fn overlapping_pills_still_give_ordered_finite_cells()
// pills sliding over each other (second.x < first right edge): widths >= 0, x never decreases, all finite

#[test] fn non_finite_input_never_panics()
// a NaN pill in the middle: its cell has w 0, the other two still touch each other's midpoint;
// a NaN capsule: every cell has w 0 and finite fields; no pills: empty
```

In `bar/view.rs`:

```rust
#[test] fn a_capsule_centres_its_pieces_at_the_pill_height()
// build_with the `fake` resolver: the start capsule's style align_items is CENTER and each child's height is PILL_H

#[test] fn the_cells_are_the_topmost_interactive_nodes_in_order()
// a resolver where "a" is an interactive row, "b" a plain row holding interactive "b1" and "b2" (each with an interactive child "deep"):
// cells(0) == [a, b1, b2]; a zone with no capsule has no cells
```

In `island/bar_tree.rs` (the existing `with_cx`, `only`, `built`, `lay`, `tray_bar`, `hide_apps` helpers):

```rust
#[test] fn every_point_of_a_capsule_hovers_a_piece()
// only(&["notifications"], &["brightness", "session"]); for each zone's rect, every whole x from rect.x to rect.x + rect.w - 1
// at y = rect.y + 0.5, rect.y + 20, rect.y + rect.h - 0.5: bar.pointer(&PointerMotion { x, y }, ..) gives on_piece == true
// and hovered_key().is_some()

#[test] fn the_gap_is_split_at_its_middle()
// between brightness and session: 0.5 px left of the gap's middle hovers "brightness", 0.5 px right hovers "session"

#[test] fn the_pill_is_32_tall_and_keeps_its_width()
// for "bell", "brightness", "session": pill_of(key).h == 32 and y == zone_rect.y + 4;
// bell and session are 28 wide; brightness is 2 * 5 + 18 + 4 + 7 * chars(copy::osd_percent(70)) wide, as today (fake measure: 7 px per char)

#[test] fn the_hover_fill_is_the_pill_not_the_cell()
// pointer 2 px left of the session pill: hovered_key == session, box_roles(session) == (Some(ControlHover), None),
// node_rect(session).w == 28

#[test] fn the_cells_follow_a_tray_slide()
// tray_bar with three rows, hide_apps(["app2"]): at +0, +60, +175, +400 ms every whole x of the tray's capsule hovers a node

#[test] fn a_piece_that_leaves_takes_its_cell_with_it()
// set_layout without "session", update, paint or pointer: tree.hit_rect_of(session key) == None,
// and a point where the session cell was now hovers the new last piece

#[test] fn the_space_between_capsules_answers_nothing()
// a point between the start and end capsules: on_piece == false, hovered_key() == None
```

In `island/tests/window.rs`:

```rust
#[test] fn a_press_in_a_former_gap_keeps_the_menu_open()
// open brightness's menu, then press and release 1 px into the old 8 px gap on the next piece's side:
// the menu is not closing (sheets.is_open()), and the piece the press landed on was asked (its own menu opens or switches)

#[test] fn the_menu_opens_from_the_pills_extent()
// for an end-capsule piece: island.sheet_anchor(now).pill has x and w equal to the bar's node_rect(piece) x and w, h == 32
```

- [ ] **Step 2: Run them and see them fail.** `CARGO_TARGET_DIR=~/.cache/cel-d-020-tgt cargo test -p celestina --locked bar::cells bar::view bar_tree window`. Expected: FAIL (no `bar::cells`, no `ZoneViews::cells`, pills 40 tall).
- [ ] **Step 3: Implement** `cells`, `ZoneViews::cells`, the capsule change, `PILL_H`, `sync_cells` and the three pieces' sizes. `conn_glyph::tap` does not change; the session piece sets `.width(conn_glyph::LONE_W)` and centres its glyph on the main axis (as `chevron` does with `justify_content`). The chevron box is `LONE_W` x `ICON_SIZE + 2.0 * HIT_PAD` (rename `CHEVRON_BOX` to the two values it now holds).
- [ ] **Step 4: Run** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked`. Expected: all pass. A test elsewhere that pinned a 40 px pill or a 32 px chevron gets the new value; list each in the commit body. The `sheet/geometry.rs` tests use 28 x 28 pieces at y 14 as plain rects and read only their x and width: they stay unchanged.
- [ ] **Step 5: Commit:** `celestina-maintenance: Replace the bar pieces' hit areas with touching cells and draw their pill 32 px tall`.

### Task 3: nest shots, smoke, validation and evidence

**Files:**
- Modify: `celestina/VALIDATION.md`, the evidence record
- Create: shots under `celestina/docs/evidence/2026-11-28-cel-d-020-hit-cells/`

- [ ] **Smoke** from `celestina/`: build in the private target (`cargo build --release --locked --bin celestina`, `-p celestina-lock -p celestina-lock-verify`, `--example fake-mpris-player`, `--offline --example fake_system_bus`), then `timeout -k 60 2700 sh scripts/smoke.sh --binary ~/.cache/cel-d-020-tgt/release/celestina --only bar,osd,notify`. Expected: `smoke: OK (only: ...)`.
- [ ] **Nest shots** through the kit (copy `cel-d/kit-recovered/` from the sessions' notes to `~/.cache/cel-d-020-nest/`, point `R` at this worktree's `celestina/`), with the author's `bar` layout (copy the `bar` table of his `shell.json`, nothing else): both capsules at rest at scales 1.0 and 1.5; the pointer on a lone icon, on a text piece and in a former gap (the pill shows on the nearest piece); a menu open on volume with the pointer in a former gap. Crop each at 4x and set them beside the preview's H1 with the 32 px pill. Read every crop.
- [ ] **`VAL-CEL-D-020`** at the end of `VALIDATION.md`, `## VAL-CEL-D-020 — Every pixel of a capsule answers`: status pending; requires the deployed shell after the landing and the author's layout. Procedure: (1) hover along each capsule from end to end, at its top, middle and bottom; (2) open a menu, then click in the space between two icons, at a capsule's end and at its top edge; (3) open a menu and click between two capsules; (4) open the menus of the first, a middle and the last piece of the end capsule. Pass: a pill shows under the pointer everywhere in a capsule, 32 px tall and as wide as before; a click in a former gap acts on the nearest piece and never closes the menu as a click outside; a click between capsules closes it; every menu opens where it did; the icons sit where they did (the session and the chevron within 2 px).
- [ ] A `**Note:**` on `VAL-CEL-D-014`: since `CEL-D-020` the pill is 32 px tall and shows anywhere in the piece's cell.
- [ ] **Guards** from the repository root: `bash scripts/check-architecture-contract.sh`, `bash scripts/check-documentation-contract.sh`, `python3 scripts/check-language-contract.py`.
- [ ] Fill the evidence (commands, exits, the shots, the three deviations and what was not run: a real pointer on the live session, touch); commit `celestina-maintenance: Add the CEL-D-020 evidence and VAL-CEL-D-020`. Show the author the bar shot.

## After the tasks

- [ ] `/simplify` in the session, without subagents; `stop-slop` on the evidence and `VALIDATION.md` text.
- [ ] Final review `CEL-D-020.R`: Opus, high reasoning, `/code-review` on `origin/main...unit/celestina/CEL-D-020`, against this plan, the spec and the preview. At most 2 rounds; the second reads only the fixes.
- [ ] Landing only with the author's word: `python3 scripts/land-unit.py unit/celestina/CEL-D-020 --kind milestone --smoke bar,osd,notify --summary "Replace each bar piece's hit area with a cell over the capsule's whole height and half the gap on each side, with a 32 px hover and open pill (the author's request of 2026-11-28; bar and workspaces preview version 1, H1 and the 32 px pill, approved 2026-11-28)"`. If it is the last unit of the series left to land, leave `--smoke` out so the full smoke runs.

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Why |
|---|---|---|---|
| Before Task 1 | this session | n/a | Ledger row and stub |
| Task 1 | Haiku | low | One field, two accessors and one line in the hit test, with the tests given |
| Task 2 | Sonnet | medium | A pure function with pinned values, one per-frame sync and three pieces' sizes |
| Task 3 | Sonnet | medium | Guarded nest shots, smoke and documents from the known kit |
| `/simplify` | this session | n/a | In session, no subagents |
| Final review | Opus | high | `/code-review`, a different model from the implementers; at most 2 rounds |
