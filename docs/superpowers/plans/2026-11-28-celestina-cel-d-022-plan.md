# CEL-D-022 Implementation Plan: a mini mission control on the workspaces piece

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A right click on the workspaces piece opens a capsule menu window with this output's windows as icon and title tiles, one row per workspace that holds a window; a click on a tile focuses that window and closes the menu.

**Architecture:** A new sheet kind, `SheetKind::MissionControl`, opened from the workspaces piece's `Gesture::Context` like any capsule menu (the drop, the travel on the same capsule, the scroll). The pure part is in two places: `island/workspaces.rs` maps the niri model to rows of windows (it already maps workspaces), and `sheet/mission.rs` computes the tiles' widths, the wrapping and the window's size, and builds the view; `MissionBody` holds the tree, cuts the titles and answers the pointer and keyboard. The Island toggles a sheet by piece and kind, so the list and mission control travel into each other on one window. The toolkit gains a stroke width for the focused tile's 1.5 px outline.

**Tech Stack:** Rust; `celestina/crates/celestina-ui` (view, paint); `celestina/src/island/{workspaces,sheets,mod}.rs`; `celestina/src/sheet/{mission (new),body,mod,workspaces}.rs`; `celestina/src/pieces/{mod,workspaces}.rs`; `celestina/src/island/pages/activity.rs`; `celestina/src/copy.rs`.

**Spec:** `docs/superpowers/specs/2026-11-28-celestina-bar-and-workspaces-design.md` §7 and §9. Approved preview: the bar and workspaces preview, version 1, mission control M1 with icon and title tiles, approved by the author on 2026-11-28 (private artifact; source `cel-d/preview-approved/src25.html` in the sessions' notes: functions `mcWindow` and `tile`, CSS `.wsrow`, `.tiles`, `.tile`). Where the two differ, the spec wins; the differences found are under "Deviations".

**Branch:** `unit/celestina/CEL-D-022`, opened with `scripts/worktree.sh open celestina CEL-D-022` from `main` **with `CEL-D-020` and `CEL-D-021` landed** (`CEL-D-021` touches only the system load and network pieces and adds `View::still`; nothing here depends on it, but the branch starts after it so the two never conflict). Kind `milestone`. Size: large, executed in a session of its own; at most 2 review rounds.

## Global Constraints

- **Opening:** "A right click anywhere on the workspaces piece opens it as a capsule menu window next to the piece, with the drop. A second right click closes it. With the workspaces list open, the window travels to the new shape, and back with a left click. If no workspace of this output holds a window, the right click does nothing." The workspaces piece's left click, wheel and middle click are unchanged.
- **Subtitle:** "The `view-grid` icon, the workspaces title and the number of windows in caption size, `TextLo`." The title is `copy::WORKSPACES_FALLBACK` through `sheet::subtitle::subtitle` with the workspaces piece's `face()`; the count is the trailing view, `theme.type_scale.caption` (11), regular, tabular, `Role::TextLo`, text `copy::window_count(n)` over every window shown.
- **Rows:** "One per workspace of this output that holds a window, in niri's order. A row has its workspace number in an 18 px column, `TextLo`, then the tiles with 8 px between them, wrapping to a further line when they do not fit. Row padding 8, radius 10, 2 px between rows. The active workspace's row has the `AccentSoft` fill and `AccentSoftBorder` stroke. A named workspace shows its number too." Radius is `theme.radius_button` (10). The number is `idx` as digits, `theme.type_scale.body`, regular, tabular, `TextLo`, in a box 18 wide and 64 tall with the text centred (it lines up with the picture area, as the preview's `line-height: 64px` does). Between the number column and the tiles: 8 px.
- **Tile:** "64 px tall; as wide as 64 times the window's width over its height, rounded, never under 64 and never wider than the row. A window with no size counts as 16 by 10. The picture area is a `ControlFill` box of radius 8 with the 24 px application icon centred. Under it, 4 px lower, the 14 px icon and the title in 11 px, cut with an ellipsis. The focused window's picture area has a 1.5 px `Accent` outline. Hover lightens the picture area to `ControlHover`." The window's size is `Window::tile_size`; "no size" is a width or height of 0 or less. Radius 8 is `theme.radius_sm`. The title line is 14 px tall, icon then 4 px then the text in `theme.type_scale.caption`, regular, `Role::TextHi`. A tile is 64 + 4 + 14 = 82 px tall. Icons: the window's `.desktop` icon (`IconKey::desktop_icon`), else the semantic `app-window` tinted `TextLo`, as the workspaces list draws them.
- **Order:** "Columns from left to right, windows of a column from top to bottom, floating windows last. Each window is its own tile." This is `window_order`, the workspaces list's (moved in Task 2, unchanged).
- **Action:** "A primary click on a tile focuses the window and closes the menu. Rows, numbers and the subtitle take no click." The action is the existing `IslandAction::FocusWindow(id)`. A tile is focusable; Enter or Space on a focused tile does what a click does, and Escape closes, as in the workspaces list.
- **Size:** "As wide as its widest row on one line, between 280 and 520 px. As tall as its content up to the room under the bar; beyond that it scrolls, as other capsule menus do." Body padding as the workspaces list: 4 above the subtitle, 8 on the sides and below, subtitle 40 (`SUBTITLE_H`), 2 px after the subtitle and after every row.
- **Changes while open:** "Windows and workspaces update in place. When the last window goes, the menu closes."
- **Left out:** "Minimized windows, windows of other outputs and empty workspaces." In the fork's niri-ipc a minimized window is a `MinimizedWindow`, not a `Window` (Task 0 confirms it), so it is not in `NiriModel::windows`; a window with no workspace is left out as well.
- **Later:** `CEL-D-023` draws a thumbnail in the picture area; this unit keys it (`picture_key`) and draws nothing else there.
- Product copy only in `celestina/src/copy.rs` (one new function, Task 2); everything else English. No tooltip, no new icon, no new dependency.
- No `unwrap`/`expect`/`panic!` in production; never touch `src/lock`, `src/polkit`, `celestina/scripts/`, `.githooks`, any `AGENTS.md` or `docs/contracts|governance|standards`.
- Nested runs only through the guarded kit (`nest_guard`), `env -i`, `--own-bus`, `CELESTINA_DDC=0`, `CELESTINA_BACKLIGHT=0`, fake `wpctl`/`pactl`, a private Cargo target under `~/.cache`, one nest at a time, `timeout -k 60 2700` (never `-s KILL`, never `pkill` by name). Never run a `celestina` binary or `niri msg` from the agent's own shell.
- Checks from `celestina/`: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`.

## Deviations from the preview and choices the spec leaves open, decided here (author may overturn)

1. **Width.** The preview draws the window 356 px wide whatever it holds; the spec computes it. With the preview's own windows the spec gives 286.
2. **Titles are cut at their end** (`crate::launcher::view::fit_end`, as the approved preview cuts them), after `truncate_title` bounds a hostile one.
3. **Hover lights the picture only.** The tile is the node that takes the click; it is held quiet (`Held { quiet: true, inside: 1.0 }`) so the toolkit draws no fill over the whole tile, and the body draws the picture in `ControlHover` while the pointer is on the tile. No pressed look beyond that (the spec names none).
4. **At most 64 tiles** (`MAX_TILES`), in order; the subtitle's count is still the real total. A session never has that many on one output; the bound only stops a hostile model from building an unbounded view.
5. **No keyboard way to open it.** The spec names only the right click; the bar's pieces have no context-menu key today.

## Review Focus

1. **The list and mission control on one window:** a right click with the list open travels to mission control and a left click travels back, on the same window, never closing and reopening; a right click on mission control closes it; with the list open and no window anywhere, the right click leaves the list as it is. Tests in Task 5.
2. **The last window closing while it is open**, or the output losing its workspaces: the menu closes on its exit motion and no tile keeps a dead id; a window that opens widens or lengthens the window on its resize motion. Tests in Task 5.
3. **Hostile window data:** a 5 MB title, an empty title and app id, `tile_size` (0, 0), (−5, 10), (`i32::MAX`, 1) and (1, `i32::MAX`): finite tiles inside the row, a bounded cut, no panic. Tests in Tasks 2 and 3.
4. **Many windows:** rows wrap inside the 520 px cap, the window stops at the room under the bar and scrolls, and the tiles past `MAX_TILES` are left out. Tests in Tasks 2 and 5.
5. **Focus moves while open:** the 1.5 px outline follows `is_focused` on the next model, and the window keeps its scroll and hover. Tests in Tasks 3 and 5.

---

### Task 0 (controller): open the unit

- [ ] Confirm `CEL-D-020` and `CEL-D-021` are `done` on `origin/main`; if not, stop. Then `scripts/worktree.sh open celestina CEL-D-022` from the canonical checkout.
- [ ] Add the ledger row after `CEL-D-021`'s in `celestina/docs/plans/active/2026-11-25-cel-tracks.md`, changing nothing else: `| CEL-D-022 | \`celestina:\` | active | \`celestina/src/sheet\`, \`celestina/src/island\`, \`celestina/src/pieces\`, \`celestina/src/copy.rs\`, \`celestina/crates/celestina-ui\` | pending | Add a mini mission control to the workspaces piece: a right click opens a menu window with this output's windows as icon and title tiles, one row per workspace, and a click on a tile focuses its window (the author's request of 2026-11-28; bar and workspaces preview version 1, M1, approved 2026-11-28; [design](../../../../docs/superpowers/specs/2026-11-28-celestina-bar-and-workspaces-design.md), [plan](../../../../docs/superpowers/plans/2026-11-28-celestina-cel-d-022-plan.md)) | [evidence](../../evidence/2026-11-28-cel-d-022-mission-control.md) | VAL-CEL-D-022 |`
- [ ] Evidence stub `celestina/docs/evidence/2026-11-28-cel-d-022-mission-control.md` with Date, Scope, Environment, Artifact, Preview (the line from "Spec" above, with the approval date) and the sections Procedure, Result, Limits.
- [ ] Read `/home/toni/CODIGO/NIRI-MELIBEA/src/ipc/server.rs` (where `layout.with_windows` fills the `Window` list) and the `MinimizedWindow` doc in `niri-ipc/src/lib.rs`; record in the evidence whether a minimized window ever reaches the event stream's windows. If it does, Task 2's `mission_rows` also drops the ids `Bubbles::windows` lists (the app passes them in `Shared`); say so in the evidence and in Task 2's commit.
- [ ] Baseline: from `celestina/`, `cargo test --workspace --locked` passes before any edit.
- [ ] Commit: `celestina-maintenance: Add the CEL-D-022 ledger row and evidence stub`.

### Task 1: a box outline of any width

**Files:**
- Modify: `celestina/crates/celestina-ui/src/view.rs` (`ViewKind::Box` gains `stroke_width: f32`; `View::stroke_width`; tests)
- Modify: `celestina/crates/celestina-ui/src/paint.rs` (`STROKE_WIDTH` stays as the default; the box arm and `stroke_edge` take the node's width)
- Modify: every `ViewKind::Box { .. }` pattern the compiler reports without `..` (in `celestina-ui` and `celestina/src`)

**Interfaces:**
- Produces: `ViewKind::Box { fill, stroke, stroke_width: f32, haze, radius }`, 1.0 for every box built today; `pub fn View::stroke_width(mut self, width: f32) -> View`, which sets it on a box when `width` is finite and above 0 and otherwise leaves the view alone; `fn stroke_edge(rect: Rect, radius: f32, width: f32) -> (Rect, f32)`.

- [ ] **Step 1: Write the failing tests.**

```rust
// view.rs
#[test] fn a_box_strokes_one_px_unless_told()
// view::row(k).stroke(Role::Accent): stroke_width == 1.0; .stroke_width(1.5) → 1.5;
// .stroke_width(0.0), (-1.0), (f32::NAN) leave 1.0; view::text(..).stroke_width(2.0) is unchanged

// paint.rs
#[test] fn a_wider_stroke_still_lies_inside_its_box()
// stroke_edge(r(0, 0, 64, 64), 8.0, 1.5) == (r(0.75, 0.75, 62.5, 62.5), 7.25); with 1.0 it is today's (0.5, 0.5, 63, 63), 7.5
```

- [ ] **Step 2: Run them and see them fail.** From `celestina/`: `CARGO_TARGET_DIR=~/.cache/cel-d-022-tgt cargo test -p celestina-ui --locked stroke`. Expected: FAIL.
- [ ] **Step 3: Implement**, then fix the patterns the build reports.
- [ ] **Step 4: Run** `cargo test --workspace --locked`. Expected: PASS.
- [ ] **Step 5: Commit:** `celestina-maintenance: Add a stroke width to the toolkit's boxes`.

### Task 2: the rows of windows and their layout (pure)

**Files:**
- Modify: `celestina/src/island/workspaces.rs` (move `window_order` and its test here from `sheet/workspaces.rs`; add `window_title`, `MissionWindow`, `MissionRow`, `mission_rows`; tests)
- Modify: `celestina/src/sheet/workspaces.rs` (import `window_order` from its new home; no other change)
- Modify: `celestina/src/island/pages/activity.rs` (`window_row` takes its title from `window_title`, then `truncate_title` as today)
- Create: `celestina/src/sheet/mission.rs` (`//!` head; constants, `tile_width`, `Layout`, `layout`; tests); modify `celestina/src/sheet/mod.rs` (`pub mod mission;`)
- Modify: `celestina/src/copy.rs` (`window_count`, its doc line in English with the meaning, its test)

**Interfaces:**
- Produces, in `island/workspaces.rs`:
  - `pub fn window_order(windows: &[Window], workspace: u64) -> Vec<&Window>` (moved as is).
  - `pub fn window_title(window: &Window) -> &str`: the title when it is not empty, else the app id when it is not empty, else `copy::WINDOW_UNTITLED`.
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub struct MissionWindow { pub id: u64, pub title: String, pub icon: Option<String>, pub focused: bool, pub size: (i32, i32) }` (`title` is `window_title`; `size` is `tile_size`).
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub struct MissionRow { pub id: u64, pub idx: u8, pub active: bool, pub windows: Vec<MissionWindow> }`.
  - `pub fn mission_rows(model: &NiriModel, output: &str) -> Vec<MissionRow>`: `rows_for(model, output)` in its order, each with `window_order` of its id, rows with no window left out, at most `MAX_TILES` windows over all rows (the first ones in that order).
  - `pub const MAX_TILES: usize = 64`.
- Produces, in `sheet/mission.rs` (all logical px):
  - `pub const MIN_W: f32 = 280.0; MAX_W: f32 = 520.0; PICTURE_H: f32 = 64.0; APP_ICON: f32 = 24.0; TITLE_ICON: f32 = 14.0; TITLE_H: f32 = 14.0; CAPTION_GAP: f32 = 4.0; TITLE_GAP: f32 = 4.0; TILE_GAP: f32 = 8.0; TILE_H: f32 = PICTURE_H + CAPTION_GAP + TITLE_H; ROW_PAD: f32 = 8.0; ROW_GAP: f32 = 2.0; NUMBER_W: f32 = 18.0; NUMBER_GAP: f32 = 8.0; PAD: f32 = 8.0; TOP_PAD: f32 = 4.0; UNSIZED: (i32, i32) = (16, 10);`
  - `const ROW_CHROME: f32 = 2.0 * ROW_PAD + NUMBER_W + NUMBER_GAP` (42) and `const ROOM_MAX: f32 = MAX_W - 2.0 * PAD - ROW_CHROME` (462).
  - `pub fn tile_width(size: (i32, i32), room: f32) -> f32`: `UNSIZED` when either side is 0 or less; `round(PICTURE_H * w / h)`, then at least 64, then at most `room` (a room under 64 wins: the tile is never wider than the row); computed in `f64`, and a non-finite result counts as 64 before the `room` cap; `room` below 0 counts as 0.
  - `#[derive(Clone, Debug, PartialEq)] pub struct Layout { pub size: (f32, f32), pub room: f32, pub tiles: Vec<(u64, f32)>, pub lines: Vec<usize> }`: the body's size, the tiles' room in a row, every tile's window id and width in row order, and each row's number of lines.
  - `pub fn layout(rows: &[MissionRow]) -> Layout`: tile widths with `ROOM_MAX`; a row on one line is `ROW_CHROME + Σ widths + TILE_GAP * (n − 1)`; `width = clamp(widest + 2 * PAD, MIN_W, MAX_W)`; `room = width − 2 * PAD − ROW_CHROME`; lines by greedy packing into `room` (a line takes tiles while `Σ widths + TILE_GAP * (k − 1) <= room`, and always at least one); a row is `2 * ROW_PAD + lines * TILE_H + (lines − 1) * TILE_GAP` tall; `height = TOP_PAD + SUBTITLE_H + Σ (row + ROW_GAP) + PAD`.
- Produces, in `copy.rs`: `pub fn window_count(n: usize) -> String`: the singular for one window and the plural with the number otherwise, with the same words `overview_workspace_name` uses for its window counts.

- [ ] **Step 1: Write the failing tests.**

In `island/workspaces.rs` (the module's `w(..)` helper plus a window helper `win(id, ws, pos, title, app_id, size)`):

```rust
#[test] fn mission_rows_keep_this_outputs_workspaces_with_windows_in_niris_order()
// DP-1 workspaces 1 (two windows), 2 (empty), 3 (named "web", one window); HDMI-A-1 workspace 4 (one window);
// a window with workspace_id None: rows for DP-1 are [1, 3] with idx 1 and 3, the named one keeps idx 3;
// row 1's windows follow window_order (column, row, floating last, then id); the active flag is the workspace's

#[test] fn mission_rows_are_bounded()
// 70 windows on one workspace: 64 in the row, the first 64 of window_order

#[test] fn the_title_falls_back_to_the_app_id_then_untitled()
// Some("Claude") → "Claude"; Some("") with app id "kitty" → "kitty"; None and Some("") → copy::WINDOW_UNTITLED
```

The `icons_follow_the_column_order_and_floating_windows_come_last` test of `sheet/workspaces.rs` keeps its assertions on the list; its `window_order` line moves with the function as `window_order_is_columns_then_rows_then_floating`.

In `sheet/mission.rs` (a `row(id, idx, active, sizes: &[(i32, i32)])` helper with window ids `id * 100 + n`):

```rust
#[test] fn tile_width_follows_the_aspect()
// with room 462: (1240, 1000) 79; (600, 1000) 64; (1840, 1000) 118; (1600, 1000) 102; (0, 0) 102; (-5, 10) 102;
// (10000, 100) 462; (i32::MAX, 1) 462; (1, i32::MAX) 64; with room 50: (1600, 1000) 50; room -3: 0

#[test] fn the_previews_four_workspaces_make_a_286_by_452_window()
// rows 1: (1240,1000),(600,1000); 2: (1840,1000); 3: (1220,1000),(600,1000),(600,1000); 5: (1840,1000),(1600,1000):
// size (286, 452), room 228, lines [1, 1, 1, 1], tiles [79, 64, 118, 78, 64, 64, 118, 102] in that order

#[test] fn a_row_wraps_when_its_tiles_do_not_fit()
// one row of seven (1600, 1000): size (520, 242), room 462, lines [2] (four tiles, then three)

#[test] fn a_small_content_keeps_the_minimum_width()
// one row of one (1000, 1000): size (280, 152), lines [1]

#[test] fn no_tile_is_wider_than_its_room()
// rows with (10000, 100), (i32::MAX, 1) and ordinary sizes: every tile width <= room, every value finite

#[test] fn no_rows_is_only_the_chrome()
// layout(&[]): size (280, 52), no tiles
```

In `copy.rs`: `window_count_is_singular_for_one` (1 and 3 give the words `overview_workspace_name` gives after its label for one and three windows).

- [ ] **Step 2: Run them and see them fail.** `cargo test -p celestina --locked island::workspaces sheet::mission copy`. Expected: FAIL (no `mission_rows`, no `sheet::mission`).
- [ ] **Step 3: Implement.** Move `window_order` (no change to its body) and point its two users at it.
- [ ] **Step 4: Run** `cargo test --workspace --locked`. Expected: PASS.
- [ ] **Step 5: Commit:** `celestina-maintenance: Add the rows of windows and the layout of the mission control`.

### Task 3: the mission control view

**Files:**
- Modify: `celestina/src/sheet/mission.rs` (keys, `mission_view`, tests)

**Interfaces:**
- Consumes: Task 1's `View::stroke_width`; Task 2's `MissionRow`, `Layout`, constants; `sheet::subtitle::{subtitle, SUBTITLE_H}`; `pieces::workspaces::face`; `island::view::{centred, text_style}`.
- Produces:
  - Keys: `pub fn list_key() -> Key` (`"mc-list"`), `pub fn row_key(workspace: u64) -> Key` (`("mc-row", id)`), `pub fn number_key(workspace: u64) -> Key` (`("mc-number", id)`), `pub fn tiles_key(workspace: u64) -> Key` (`("mc-tiles", id)`), `pub fn tile_key(window: u64) -> Key` (`("mc-tile", id)`), `pub fn picture_key(window: u64) -> Key` (`("mc-picture", id)`), `pub fn count_key() -> Key` (`"mc-count"`); the app icon `("mc-icon", id)`, the title line `("mc-caption", id)`, its icon `("mc-caption-icon", id)` and its text `("mc-title", id)`.
  - `pub fn mission_view(theme: &Theme, rows: &[MissionRow], layout: &Layout, titles: &[String], hovered: Option<u64>) -> View`: `titles` are the cut titles in `layout.tiles` order (a missing one shows the window's whole title). Structure:
    - column `list_key`, width `layout.size.0`, `padding_sides(TOP_PAD, PAD, PAD)`, gap `ROW_GAP`: the subtitle with the count as its trailing view, then one row per `MissionRow`.
    - row `row_key`: `padding(ROW_PAD)`, gap `NUMBER_GAP`, radius `theme.radius_button`, align start; `fill(AccentSoft).stroke(AccentSoftBorder)` when active; not interactive. Children: the number box (`number_key`, 18 x `PICTURE_H`, text centred both ways) and the tiles row (`tiles_key`, width `layout.room`, gap `TILE_GAP`, `style.flex_wrap = FlexWrap::Wrap`).
    - tile column `tile_key`, width from `layout`, gap `CAPTION_GAP`, `interactive().focusable()`, radius `theme.radius_sm`: the picture box (`picture_key`, tile width x `PICTURE_H`, radius `theme.radius_sm`, fill `ControlHover` when `hovered == Some(id)` else `ControlFill`, the app icon `APP_ICON` centred both ways; when focused `.stroke(Role::Accent).stroke_width(1.5)`), then the caption row (`TITLE_H` tall, gap `TITLE_GAP`, centred: the `TITLE_ICON` icon and the title text).

- [ ] **Step 1: Write the failing tests** (`find(&View, Key) -> Option<&View>` as in `sheet/workspaces.rs`; the preview's four rows from Task 2, workspace 1 active, window 100 focused):

```rust
#[test] fn the_subtitle_counts_the_windows()
// the first child is sheet::subtitle::row_key(): icon "view-grid", text copy::WORKSPACES_FALLBACK,
// trailing text at count_key() == copy::window_count(8), style size caption (11), role TextLo, tabular

#[test] fn a_row_shows_its_number_and_the_active_one_is_marked()
// row 1: ViewKind::Box { fill: Some(AccentSoft), stroke: Some(AccentSoftBorder), radius: radius_button }; row 2 has neither;
// number_key(3) of a workspace named "web" with idx 3 shows "3", role TextLo, width 18; rows and numbers are not interactive

#[test] fn a_tile_is_a_picture_with_its_icon_and_a_titled_caption()
// tile_key(100): interactive and focusable, width 79; picture_key(100): width 79, height 64, fill ControlFill, radius 8;
// the app icon 24; the caption 14 tall, its icon 14, its text caption (11) TextHi; a window with no icon: Semantic("app-window") tinted TextLo

#[test] fn the_focused_picture_has_a_one_and_a_half_px_accent_outline()
// picture_key(100): stroke Some(Accent), stroke_width 1.5; picture_key(101): stroke None

#[test] fn the_hovered_picture_lightens()
// hovered Some(101): picture_key(101) fill ControlHover, every other picture ControlFill

#[test] fn the_laid_out_tree_is_the_layout()
// Tree::new + apply + layout_measured((520.0, 1000.0), 7 px per char, 16 tall): list_key's rect is layout.size;
// each tile's rect width is its layout width and height TILE_H; with the seven-window row of Task 2 the fifth tile's y is
// the first's + TILE_H + TILE_GAP and its x is the first's
```

- [ ] **Step 2: Run them and see them fail.** `cargo test -p celestina --locked sheet::mission`. Expected: FAIL.
- [ ] **Step 3: Implement** `mission_view` and the keys.
- [ ] **Step 4: Run** `cargo test -p celestina --locked sheet`. Expected: PASS.
- [ ] **Step 5: Commit:** `celestina-maintenance: Add the mission control's view of rows and window tiles`.

### Task 4: the mission control body

**Files:**
- Modify: `celestina/src/sheet/mission.rs` (`MissionBody`, tests)
- Modify: `celestina/src/sheet/body.rs` (`SheetBody::Mission`, `BodyOutcome::FocusWindow`, every match arm, `mission_body_mut`)
- Modify: `celestina/src/sheet/mod.rs` (`pub use mission::MissionBody;`, `Sheets::mission_body_mut`)

**Interfaces:**
- Consumes: Tasks 2 and 3; `celestina_ui::{Held, Interaction, Tree}`; `crate::launcher::view::fit_end`; `island::pages::activity::truncate_title`; `sheet::Measure`.
- Produces:
  - `pub struct MissionBody { theme, rows: Vec<MissionRow>, layout: Layout, titles: Vec<String>, hovered: Option<u64>, tree: Tree, input: Interaction }` with a `Debug` that prints the size and the tile ids.
  - `pub fn MissionBody::new(theme: &Theme, reduced: bool, rows: Vec<MissionRow>, now: Instant) -> Self` and `pub fn apply(&mut self, rows: Vec<MissionRow>, now: Instant)`: compute `layout(&rows)`, keep the cut titles of windows whose title did not change (the next `fit` cuts the rest), forget a hovered id no longer shown, apply `mission_view`, and hold every tile quiet (`tree.set_held(tile_key(id), Some(Held { quiet: true, inside: 1.0 }))`). Pointer and focus state stay, as `WorkspacesBody::apply` keeps them.
  - `pub fn size(&self) -> (f32, f32)` (`layout.size`).
  - `fn fit(&mut self, now: Instant, measure: &mut Measure<'_>) -> bool`: each title becomes `fit_end(&truncate_title(title), tile_w − TITLE_ICON − TITLE_GAP, |t| measure(t, &caption_style, None).0)`; when any changed, the view is applied again; returns whether it was.
  - `fn input(&mut self, ev: &InputEvent, now: Instant) -> BodyOutcome`: as `WorkspacesBody::input`; `Click` or `Activate` on a tile gives `BodyOutcome::FocusWindow(id)`; `Escape` gives `Close`; after the events, when the hovered tile (the tree's hovered node mapped to its window) changed, store it, apply the view again and report `Keep { changed: true }`.
  - `BodyOutcome::FocusWindow(u64)`: a tile was chosen; the sheet closes and the Island posts it.
  - `SheetBody::Mission(Box<MissionBody>)`: every `SheetBody` match takes the arm `Workspaces` takes (its size from `body.size()`, its layout, paint, tree, animation, scroll and wheel as the list's), and `SheetBody::sync` calls `body.fit(now, measure)` as it does for `TrayOverflow`.
  - `pub fn Sheets::mission_body_mut(&mut self) -> Option<&mut MissionBody>`, like `workspaces_body_mut`.

- [ ] **Step 1: Write the failing tests** in `sheet/mission.rs` (a body over the preview's rows; a tree laid out with the 7 px per char measure; pointer events at tile centres from `tree.rect`):

```rust
#[test] fn a_tile_click_is_a_window_to_focus()
// press and release on tile 101 → BodyOutcome::FocusWindow(101); on a row's padding, a number or the subtitle → Keep

#[test] fn the_keyboard_reaches_a_tile()
// Tab focuses the first tile; Enter → FocusWindow(100); Escape → Close

#[test] fn hover_lightens_only_the_picture()
// motion over tile 101: Keep { changed: true }; tree.box_roles(tile 101) == (None, None) (held quiet);
// picture 101 is drawn in ControlHover; motion off every tile: every picture back to ControlFill

#[test] fn titles_are_cut_to_their_tile()
// a 40-char title on a 64 px tile, fake measure 7 px per char: the cut measures at most 64 − 18 = 46, keeps its first chars and ends with an ellipsis;
// a 5 MiB title: the cut is bounded (at most truncate_title's graphemes) and nothing panics

#[test] fn applying_new_rows_keeps_the_focus_and_follows_the_size()
// focus tile 100 with Tab, apply rows where window 101 is gone and a window is added on workspace 5:
// the focused key is still tile 100, size() is the new layout's, a hovered 101 is forgotten
```

- [ ] **Step 2: Run them and see them fail.** `cargo test -p celestina --locked sheet::mission`. Expected: FAIL.
- [ ] **Step 3: Implement**, following the compiler through every `SheetBody` match.
- [ ] **Step 4: Run** `cargo test --workspace --locked` and `cargo clippy --workspace --all-targets --locked -- -D warnings`. Expected: PASS.
- [ ] **Step 5: Commit:** `celestina-maintenance: Add the mission control's sheet body`.

### Task 5: the right click, the toggle and the Island's wiring

**Files:**
- Modify: `celestina/src/pieces/mod.rs` (`SheetKind::MissionControl` with a doc line naming `CEL-D-022`)
- Modify: `celestina/src/pieces/workspaces.rs` (module doc, `activate`, tests)
- Modify: `celestina/src/island/sheets.rs` (`sheet_request`, `mission_list`, `open_mission_sheet`, `apply_mission_sheet`, `open_request`, `apply_outcome`)
- Modify: `celestina/src/island/mod.rs` (the `seen` staleness check near :889 and the views' rebuild near :1331 include mission control; `mod mission;` in the tests list)
- Create: `celestina/src/island/tests/mission.rs`

**Interfaces:**
- Consumes: Tasks 2 to 4; `IslandAction::FocusWindow` (the app already maps it to `NiriRequest::FocusWindow`).
- Produces:
  - In the piece's `activate`: `Gesture::Context` asks for `PieceAction::Sheet(SheetKind::MissionControl)` when `cx.model` has a non-empty `mission_rows(model, cx.output)`, else `PieceAction::None`. Primary, the wheel and middle are unchanged.
  - `sheet_request`: the open sheet closes only when the same piece asks for the **same kind** (`self.sheets.piece() == Some(key) && self.sheets.kind() == Some(kind)`); the same piece asking for another kind goes on to open it, which on the same capsule is the travel of `CEL-D-015`. Every other piece asks for one kind, so for them nothing changes. Arm `SheetKind::MissionControl => { self.open_mission_sheet(key, now); return None; }`.
  - `fn mission_list(&self) -> Option<Vec<MissionRow>>`: `mission_rows` of the model for this output; `None` when empty.
  - `fn open_mission_sheet(&mut self, piece: Key, now: Instant) -> bool`: builds `MissionBody::new` and opens it through `open_sheet_at` with `SheetKind::MissionControl`; `false` with no list.
  - `pub(super) fn apply_mission_sheet(&mut self, now: Instant)`: like `apply_workspaces_sheet`: no body open, nothing; no list, the sheet closes (`drop_queue`, `close_sheet`); else `body.apply(rows, now)`.
  - `open_request` and the `seen` check treat `SheetKind::MissionControl` as they treat `SheetKind::Workspaces` (the list is built again when a waiting request opens and when the model changes).
  - `apply_outcome`: `BodyOutcome::FocusWindow(id)` → `drop_queue`, `close_sheet`, `vec![IslandAction::FocusWindow(id)]`.

- [ ] **Step 1: Write the failing tests.**

In `pieces/workspaces.rs`: `everything_else_asks_for_nothing` drops `Gesture::Context` from its list, and

```rust
#[test] fn a_right_click_asks_for_mission_control_only_with_windows()
// model with a window on DP-1's workspace 12: act(key(), Gesture::Context, ..) == PieceAction::Sheet(SheetKind::MissionControl);
// without windows, and with a window only on HDMI-A-1: PieceAction::None; Gesture::Middle is still None
```

In `island/tests/mission.rs` (the Island's `bar_island`, `model`, `bar_rect`, `centre`, `click_at`, `step`, `shown_rect`, `ms` and `fake_measure`; a `with_windows(&mut island)` helper that gives DP-1's workspaces 1 and 3 two and one windows, window 101 focused, and a window on another output):

```rust
#[test] fn a_right_click_on_the_piece_opens_mission_control()
// click_at(workspaces piece centre, BTN_RIGHT) → no action; after step: sheets.kind() == Some(MissionControl),
// sheets.piece() == Some(workspaces key), body_size() == Some(layout(&mission_rows(..)).size), the window opens next to the piece (Edge::Start)

#[test] fn a_second_right_click_closes_it()

#[test] fn a_right_click_with_no_window_does_nothing()
// no windows: no sheet opens; with the list open (left click) and no windows: the list stays, kind Workspaces

#[test] fn the_list_and_mission_control_travel_into_each_other()
// left click (list), right click: kind MissionControl and the window never closed (sheets.is_open() throughout,
// sheets.is_leaving() false); left click: kind Workspaces again; a left click then closes it

#[test] fn a_click_on_a_tile_focuses_its_window_and_closes()
// click on tile 101's centre (shown_rect + body_node_rect(tile_key(101))) → [IslandAction::FocusWindow(101)], the sheet closes

#[test] fn the_subtitle_rows_and_numbers_take_no_click()
// clicks on the subtitle, row 1's number and its padding: no action, still open

#[test] fn windows_update_in_place_and_the_last_one_closes_it()
// a window opens on workspace 3: still open, body_size grows; focus moves to window 102: picture 102 has the outline;
// every window closes: the sheet closes; the output's workspaces vanish: the sheet closes

#[test] fn a_tall_mission_control_scrolls()
// six workspaces of seven (1600, 1000) windows: the window's height is geometry::max_height(size) and sheets.body_overflows(anchor)

#[test] fn the_keyboard_reaches_a_tile()
// with mission control open, Tab then Return → [IslandAction::FocusWindow(first window)]
```

- [ ] **Step 2: Run them and see them fail.** `cargo test -p celestina --locked pieces::workspaces island::tests::mission`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` (also on `+1.100.0` if the repo's earlier plans' toolchain floor still applies: `rg -n "1.100" celestina/rust-toolchain.toml celestina/Cargo.toml`), `cargo test --workspace --locked`. Expected: all pass; every existing workspaces-list test passes unchanged.
- [ ] **Step 5: Commit:** `celestina-milestone: Open a mini mission control from the workspaces piece's right click`.

### Task 6: nest shots, smoke, validation and evidence

**Files:**
- Modify: `celestina/VALIDATION.md`, the evidence record; `celestina/README.md` only if `rg -n -i "workspaces piece|right click" celestina/README.md` finds the piece's gestures described (none did at plan time)
- Create: shots under `celestina/docs/evidence/2026-11-28-cel-d-022-mission-control/`

- [ ] **Smoke** from `celestina/`: build in the private target (`cargo build --release --locked --bin celestina`, `-p celestina-lock -p celestina-lock-verify`, `--example fake-mpris-player`, `--offline --example fake_system_bus`), then `timeout -k 60 2700 sh scripts/smoke.sh --binary ~/.cache/cel-d-022-tgt/release/celestina --only bar,osd,notify`. Expected: `smoke: OK (only: ...)`.
- [ ] **Nest shots** through the kit (copy `cel-d/kit-recovered/` from the sessions' notes to `~/.cache/cel-d-022-nest/`, point `R` at this worktree's `celestina/`), with three or four client windows of different shapes on two workspaces of the nest's output: mission control open at scales 1.0 and 1.5, a hovered tile, the focused tile's outline (crop at 4x), the list and mission control mid-travel, and a crowded case that wraps. Set them beside the preview's M1 with icon tiles. Read every crop. The pointer's right click is driven by the kit's pointer if it has one; otherwise the open state is reached from a test-only path the evidence names, and the right click itself is left to `VAL-CEL-D-022`.
- [ ] **`VAL-CEL-D-022`** at the end of `VALIDATION.md`, `## VAL-CEL-D-022 — A right click on the workspaces piece shows its windows`: status pending; requires the deployed shell after the landing, the `workspaces` piece in the bar and windows on two or more workspaces of one output, one of them floating. Procedure: (1) right-click the piece, read the rows against the output's workspaces and windows; (2) hover a tile, click one on another workspace; (3) open the list with a left click, right-click, left-click, right-click twice; (4) with it open, open and close a window, move the focus with the keyboard, close every window of the output; (5) right-click with no window on the output; (6) open it with so many windows that it scrolls; (7) Tab to a tile and press Enter. Pass: one row per workspace with windows, in niri's order, tiles in column order with the floating ones last, the active row marked and the focused window outlined; only the picture lightens on hover; a click focuses that window, switching workspace, and closes the menu; the list and mission control travel into each other on one window and a second right click closes it; the window updates in place and closes when the last window goes; with no window the right click does nothing; a tall one scrolls; the keyboard reaches a tile.
- [ ] A `**Note:**` on `VAL-CEL-D-005`: since `CEL-D-022` a right click on the piece opens mission control, and the list's left click is unchanged.
- [ ] **Guards** from the repository root: `bash scripts/check-architecture-contract.sh`, `bash scripts/check-documentation-contract.sh`, `python3 scripts/check-language-contract.py`.
- [ ] Fill the evidence (commands, exits, the shots, the Task 0 finding, the deviations and what was not run: a real right click in the live session, real application icons, touch, AT-SPI); commit `celestina-maintenance: Add the CEL-D-022 evidence and VAL-CEL-D-022`. Show the author the shots.

## After the tasks

- [ ] `/simplify` on the code, in the session, without subagents; `stop-slop` on the evidence and `VALIDATION.md` text.
- [ ] Final review `CEL-D-022.R`: Opus, high reasoning, `/code-review` on `origin/main...unit/celestina/CEL-D-022`, against this plan, the spec and the preview. At most 2 rounds; the second reads only the fixes.
- [ ] Landing only with the author's word: `python3 scripts/land-unit.py unit/celestina/CEL-D-022 --kind milestone --smoke bar,osd,notify --summary "Add a mini mission control to the workspaces piece: a right click opens a menu window with this output's windows as icon and title tiles, one row per workspace, and a click on a tile focuses its window (the author's request of 2026-11-28; bar and workspaces preview version 1, M1, approved 2026-11-28)"`. If it is the last unit of the series left to land, leave `--smoke` out so the full smoke runs.

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Why |
|---|---|---|---|
| Task 0 | this session | n/a | Ledger row, stub and one read of the fork |
| Task 1 | Haiku | low | One field and one builder, patterns the compiler lists, tests given |
| Task 2 | Sonnet | medium | Pure mapping and arithmetic with pinned values; one function moved |
| Task 3 | Sonnet | medium | One view with pinned structure and a layout test |
| Task 4 | Sonnet | medium | A body modelled on two existing ones, every `SheetBody` arm |
| Task 5 | Sonnet | medium | Wiring with a toggle rule the plan fixes; Island tests on existing helpers |
| Task 6 | Sonnet | medium | Guarded nest shots, smoke and documents from the known kit |
| `/simplify` | this session | n/a | In session, no subagents |
| Final review | Opus | high | `/code-review`, a different model from the implementers; at most 2 rounds |
