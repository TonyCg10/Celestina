# CEL-D-036 Now Bar menu Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The `"Medios"` menu becomes a card whose background is the cover, with the transport on a veil and the waves as progress.

**Architecture:** The cover source decodes a second, larger buffer. A new `Shade` node paints gradients. `island/pages/media.rs` builds one card used by the sheet (full bleed, no subtitle) and by the Island page.

**Tech Stack:** As `CEL-D-035`.

**Spec:** `docs/superpowers/specs/2026-11-30-celestina-now-bar-design.md` (read "Menu", "Waves", "Title marquee").

## Global Constraints

- As `docs/superpowers/plans/2026-11-30-celestina-cel-d-035-plan.md`, "Global Constraints", with unit `CEL-D-036`, worktree stacked on `unit/celestina/CEL-D-035` (`--from`) if that is not on `main` yet, its own ledger row, evidence `…-cel-d-036-now-bar-menu.md`, `VAL-CEL-D-036`, target `~/.cache/cel-d-036-tgt`, nest `~/.cache/cel-d-036-nest`. Not sensitive: up to 2 review rounds. Do not edit `celestina/scripts/`.

## Review Focus

- A cover that is tiny, very wide or very tall: centre crop, no stretch, no panic (Task 1 test).
- A white cover: title, times and `"Más"` stay readable (Task 4 nest capture).
- Long player name, title and artist: one clipped line each, nothing under `"Más"` (Task 3 test).
- Unknown length or position: empty clocks, progress at 0, no division by zero (Task 3 test).
- Six players on a short surface: only rows that fit are built, the window scrolls as today (Task 3 test).

---

### Task 1: The larger cover

**Files:** `celestina/src/media/{cover.rs,covers.rs}`, `src/island/mod.rs`, `src/island/pages/media.rs` (state field)

**Interfaces:**
- Produces: `cover::BACKDROP_SIZE: (u32, u32) = (630, 408)`; `Cover { width, height, rgba, backdrop: Pixels }` with `pub struct Pixels { pub width: u32, pub height: u32, pub rgba: Vec<u8> }`; `load` decodes both after one `precheck` (`Mode::Fill`). `MediaState.backdrop: Option<PixmapId>`; `Island.covers` keeps both ids and releases both.

- [ ] Failing tests: `load` of a 32 × 32, a 2000 × 100 and a 100 × 2000 PNG fixture gives exactly 128 × 128 and 630 × 408; both textures upload once per art and are released with the player; the module comment of `cover.rs` states both sizes.
- [ ] Run `cargo test -p celestina --lib -- media` → fail; implement; pass.
- [ ] Commit `celestina-maintenance: Decode a larger cover for the media menu`.

### Task 2: The shade node

**Files:** `celestina/crates/celestina-ui/src/{view.rs,paint.rs,layout.rs}`

**Interfaces:**
- Consumes: `Painter::fill_gradient` (`CEL-D-035` Task 1).
- Produces: `pub enum ShadeAxis { Down, Diagonal }`; `ViewKind::Shade { axis: ShadeAxis, stops: Vec<(f32, Role, f32)>, radius: f32 }` (offset, role, alpha multiplied into the role's colour); `view::shade(key, axis, stops, radius) -> View`. At most 8 stops; fewer than 2 paint nothing.

- [ ] Failing tests: the node measures nothing and takes its view's size; a pure function `shade_stops(theme, &stops) -> Vec<(f32, Color)>` gives the veil's alphas `[0.45, 0.10, 0.15, 0.72, 0.80]` from `MediaScrim` (alpha 0.80) with multipliers `[0.5625, 0.125, 0.1875, 0.9, 1.0]`.
- [ ] fail → implement → `cargo test -p celestina-ui` pass.
- [ ] Commit `celestina-maintenance: Add the gradient shade node`.

### Task 3: The card, the sheet and the page

**Files:** `celestina/src/island/pages/media.rs`, `src/island/{page_sheets.rs,view.rs}`

**Interfaces:**
- Produces:
  - `media::CARD_H: f32 = 272.0`, `media::SHEET_W: f32 = 420.0`.
  - `fn card(theme, shown: &PlayerView, state: &MediaState, width: f32, radius: f32) -> View`, children keyed `media-backdrop` (or `media-placeholder` + `media-cover-icon`), `media-veil`, `media-chip`, `media-title` (marquee), `media-artist`, `media-transport` (`prev_key`, `play_key`, `next_key`), `media-progress` (`media-elapsed`, `media-progress-waves` = `Progress { fraction }`, `media-length`), at the spec table's rects.
  - `pub fn sheet(theme, cx: &PageCx<'_>, more: View) -> Option<(View, (f32, f32))>`: `None` without a shown player; else root keyed `page-sheet`, 420 × (272, plus 8 + rows + 16 when two or more players), card at 0,0 with radius 0, `more` (keyed `sheet_more_key()`, `Role::Scrim` fill) at right 12 top 12.
  - `page_sheets.rs`: for `PageId::MEDIA`, `page_content_size` and `page_sheet_view` use `sheet` when it returns `Some`, else today's path.
  - `Media::view` (Island page) = `card` at `cx.content_width()`, radius `md`, then the chooser; `wants` follows.
  - `header`, `progress`, `transport`, `button`, `COVER_SIZE`, `TRANSPORT_*`, `TRACK_H` are deleted.
  - `action_for`, `button_name`, `player_key`, `rows_fit` keep their signatures.

- [ ] Failing tests: every rect of the spec table at width 420; the same keys give the same `IslandAction` as today; `"Más"` opens the overflow from the sheet; no subtitle row with a shown player, subtitle and note without one; placeholder without a cover; unknown times; the chip carries the `scrim` fill; long strings never reach under `"Más"` (chip max width = card − 12 − 12 − `"Más"` width − 8); rows that do not fit are not built.
- [ ] `cargo test -p celestina --lib` → fail; implement; pass.
- [ ] Commit `celestina-maintenance: Replace the media menu with the cover card`.

### Task 4: Nest check, cost, documents

- [ ] Smoke phase `media` unchanged and passing: `smoke.sh --binary … --only media`.
- [ ] Nest captures at scale 1.0 and 1.5: open, drop in motion, close, switch from another menu, white cover, no cover, two players, `"Más"` menu, Island page via `island open media`; compare with the preview. The window has no subtitle: check the drop and the travel between menus frame by frame.
- [ ] Cost: 60 s with the menu open and playing, same figures as `CEL-D-035` Task 6; same gate.
- [ ] `README.md`, `STATUS.md`, `VALIDATION.md`, ledger, evidence; architecture guard.
- [ ] Commit `celestina-maintenance: Add the evidence and validation of the media menu`.

### Review and landing

- `/simplify`, then `CEL-D-036.R`: `/code-review` high, other model.
- Last unit of the series: full smoke at landing. Only with the author's direct permission: `python3 scripts/land-unit.py unit/celestina/CEL-D-036 --kind milestone --summary "Replace the media menu with a card whose background is the cover, with waves as its progress (the author's request of 2026-11-30; Now Bar preview version 5)"`.
