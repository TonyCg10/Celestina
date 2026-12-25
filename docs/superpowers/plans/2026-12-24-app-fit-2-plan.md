# App Fit 2 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan chunk by chunk. There is no reviewer per chunk: the session reads each diff, and the final review is the only gate. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** fix FIT-2's five faults and PIR-3's 0 px scroll area in their shared pieces, and add a layout check over every page and dialog of every app, in one delivery.

**Architecture:** `celestina-ui` stops sliding on size changes. `celestina-app-kit` owns `GridLayout` (with a maximum), the corner inset of the bars, a scroll area that cannot collapse and `page::band`. `celestina-app` clamps dialog content and ships the `testing::fit` checker. The apps move onto these pieces, and each gains `every_page_fits`.

**Tech Stack:** Rust, taffy 0.15 flex layout, `celestina-ui` keyed views, `celestina-app` `test-support` feature.

**Spec:** [`docs/superpowers/specs/2026-12-24-app-fit-2-design.md`](../specs/2026-12-24-app-fit-2-design.md) (D1–D8). Look reference: [`docs/evidence/2026-12-24-app-fit-2-preview.md`](../../evidence/2026-12-24-app-fit-2-preview.md), approved 2026-12-24.

**Before:** FIT-1 (on `main`). **After:** PIR-4 ([plan](2026-12-24-pirita-console-covers-plan.md)), stacked on this one because both edit `pirita/src/app`.

## Global Constraints

- Repo `/home/toni/CODIGO/CELESTINA`. One delivery, one session, one worktree. Open it with `scripts/worktree.sh open suite FIT-2` (branch `unit/suite/FIT-2`). Never edit the canonical checkout. Run `python3 scripts/agent-context.py PATH` and `code-map PATH` before an area, then `rg`.
- Ledger: one row in TRK-1 (`docs/plans/active/2026-11-25-cel-tracks-docs.md`), id `FIT-2`, prefix `suite:`, born `active`, evidence `docs/evidence/2026-12-DD-fit-2.md`. Commit subjects start `suite-maintenance:`. The landing: `python3 scripts/land-unit.py unit/suite/FIT-2 --kind maintenance --summary "..."`. The session lands it if the author has asked by then; otherwise it gives the author the command.
- Compile rules (root `AGENTS.md`): a chunk is a commit checked with `cargo check -p <crate>` and `cargo test -p <crate> <filter>` only. `cargo fmt` and `session-checks.py` run once with every chunk done; then `/simplify`, then the final review. `CARGO_BUILD_JOBS=3`.
- No smoke, nest or screenshots unless the author asks (rule of 2026-12-17). Never run an app, the gallery or the shell against the real session. Never open Berilo. Never kill niri by name. No `git stash`.
- Values (spec), verbatim: `corner_inset(r) = max(16, round(r·(1 − 1/√2) + 8))` → 16/17/20/22 at r 0/32/40/48. Grids: Pirita min 160, max 220, gap 12, row gap 16, cover 2:3. Fluorita 170/240/8/square. Siderita 104/144/0/104÷132, tile 72 and glyph 54 × width÷104. Cuprita 176/260/8/16:9, full content width. Dialogs: Berilo welcome `XWide` (540), space `Wide` (440), package `Sheet`. Check sizes 720×600, 1280×720, 1920×1080, 2560×1440; radii 0, 32, 48.
- Defects (`docs/standards/verification.md`): every fault's test is written first and seen failing. The evidence's `Result` carries one `Class` line per fault, copied from the spec's defects table.
- No new `unsafe`, no production `unwrap`/`expect`/`panic!`, no `#[allow]`. Every new file has a header comment. A refactor deletes the old path in the same chunk. Crate size cap: `python3 scripts/check-crate-size.py`.
- Subagent prompts start with "Responde en modo caveman: frases cortas, sin relleno". Subagents run only `cargo check -p` and filtered tests. They say what they did not do or could not verify, never read the landing contract or the ledger, write no plans, and never use `git stash`. Do not set `effort` on subagents.

## Review Focus

- Dragging a splitter (Berilo's resizable sidebar) widens the content pane, and under D1's parent rule its children jump. Test: `a_parent_widening_does_not_slide_its_children` (FIT-2.1).
- A section expanding in a fixed-width card still slides the rows below. Test: `height_growth_still_slides_the_rows_below` (FIT-2.1).
- Choosing a segment while the window is being resized: the plate slides to the new segment and does not chase it. Test: `segmented_choice_during_resize_slides_once` (FIT-2.1).
- Cuprita's radius slider dragged from 0 to 48: every frame re-lays out the bar's ends, and nothing slides (the radius changes padding, not the window size). Test: `radius_change_moves_bar_ends_without_sliding` (FIT-2.2).
- Text scale `"Muy grande"` (1.3) with a grid at two columns: cells sit at the max and the name line elides. Test: `grid_at_two_columns_holds_at_max` (FIT-2.2) and Pirita `tile_name_elides` (exists from FIT-1, kept).

## Delivery → chunks

| Delivery | Chunks | Landings |
|---|---|---|
| FIT-2 · fit across the suite, part 2 | FIT-2.1 slide rule; FIT-2.2 kit and app pieces and the checker; FIT-2.3 Pirita; FIT-2.4 Cuprita, Fluorita, Siderita, Berilo; FIT-2.5 `every_page_fits` in every app and DESIGN.md | 1 |

One delivery: FIT-2.2 moves `GridLayout` and changes the bars every app draws, so the toolkit cannot land without its callers.

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| FIT-2.1 | Sonnet 5.5 | high | reconciliation rule with subtle cases (handed slides, carried scroll) |
| FIT-2.2 | Sonnet 5.5 | high | five shared pieces and the checker's geometry |
| FIT-2.3 | Sonnet 5.5 | medium | page moves and one overflow |
| FIT-2.4 | Sonnet 5.5 | medium | call sites |
| FIT-2.5 | Sonnet 5.5 | medium | fixtures per app; the faults it finds are fixed in place |
| FIT-2.R | Opus 5.5 | high | `/code-review`, a different model from the implementers |

The session runs in Sonnet 5.5 at medium and delegates FIT-2.1 to FIT-2.5 to Sonnet subagents. A chunk that fails twice gets higher reasoning before a bigger model. The evidence records model, reasoning, review rounds (cap 2) and defects.

## Battery (once, every chunk done)

`cargo fmt` in each touched workspace, then `python3 scripts/session-checks.py <p>` for `celestina`, `cuprita`, `magnetita`, `hematita`, `turmalina`, `pirita`, `fluorita`, `grafita`, `calcita`, `siderita`, `berilo`, `selenita` and `celestina-style`, plus `bash scripts/check-architecture-contract.sh`. The evidence records each project's last `run N`.

---

## Chunk FIT-2.1: no slide on a size change

**Files:** `celestina/crates/celestina-ui/src/layout.rs` (`start_slides`, `resolve_rects`, its tests), `celestina/crates/celestina-ui/src/tree.rs` (slot fields), `celestina/crates/celestina-app/src/controls/segmented/` tests; `cuprita/src/{cards.rs,network/view.rs,bluetooth/view.rs,appearance/view.rs}`.

**Interfaces:** produces no new public API. `Tree` records `last_available: Option<(f32, f32)>`, and each slot records the width it had at its previous layout.

- [ ] **Step 1: Failing tests** (`layout.rs` tests): `a_resize_with_apply_does_not_slide` (lay out a row of two flex-grow children at 300, apply the same view, lay out at 500: both offsets `(0, 0)`); `a_parent_widening_does_not_slide_its_children` (same window size, the parent's explicit width goes 200 → 320 in the new view: its children's offsets `(0, 0)`); `height_growth_still_slides_the_rows_below` (a fixed-width card whose first row grows 40 → 80 in height: the second row's offset at t0 is `(0, -40)` and eases to 0); `handed_plate_still_slides_in_a_resize_pass` (a `slides()` node moved to a sibling parent in a pass whose size changed: nonzero offset at t0). Segmented tests: `segmented_plate_stays_on_resize` (control at 400 then 600 wide with the same choice: plate offset `(0, 0)`); `segmented_choice_during_resize_slides_once` (choice 0 → 2 and width 400 → 600 in one pass: plate offset at t0 equals the old x − the new x, and it reaches 0 at 200 ms). Run them and see the first, second and fifth fail.
- [ ] **Step 2:** Implement D1 in `start_slides`: `jumps` also holds when the pass is a resize pass, or when the parent's width differs from its previous width. Handed `slides()` nodes keep their slide.
- [ ] **Step 3:** Remove Cuprita's four `.still()` (spec D1 lists them). Cuprita's existing tests stay green.
- [ ] **Step 4:** `cargo check -p celestina-ui -p celestina-app -p cuprita -p celestina`. Then `cargo test -p celestina-ui layout`, `cargo test -p celestina-app segmented`, `cargo test -p cuprita`. Commit `suite-maintenance: Stop slides on a size change`.

## Chunk FIT-2.2: kit and app pieces, and the checker

**Files:** create `celestina/crates/celestina-app-kit/src/grid.rs`; modify `celestina-media/src/grid.rs` (keep the view, drop the struct), `celestina-media` and `celestina-gallery` imports; `celestina-app-kit/src/{topbar.rs,scroll.rs,page.rs,lib.rs}` and the module that reads `WINDOW_MARGIN`; `celestina-app/src/modal.rs`; create `celestina-app/src/controls/testing/fit.rs` (and make `testing` a directory module if it is a file).

**Interfaces (produced):**
- `celestina_app_kit::grid::GridLayout { pub min_cell: f32, pub max_cell: f32, pub gap: f32, pub aspect: f32 }`, with `columns(width) -> usize` and `cell_size(width) -> (f32, f32)` (spec D2).
- `celestina_app_kit::size::corner_inset(radius: f32) -> f32` (put it beside the kit's other window sizes; name the module in the commit).
- `celestina_app_kit::page::band(prefix: &str, content_width: f32, view: View) -> View`.
- `celestina_app::controls::testing::fit::{FIT_SIZES, FIT_RADII, FitFault, check_fit, starts_at_title, dialog}` (spec D7 signatures).

- [ ] **Step 1: Failing tests.**
  - Kit `grid`: `grid_cells_fill_the_row_between_min_and_max` (for every width 400..=3000 step 7 and each of the four spec layouts: `n·w + (n−1)·gap ≥ width − n` unless `w == max_cell`, and `min_cell ≤ w ≤ max_cell`). `grid_at_two_columns_holds_at_max` (Pirita layout at 600: w = 220).
  - `corner_inset_follows_the_radius` (0→16, 32→17, 40→20, 48→22). `bar_ends_clear_the_corner_arc` (a `title_bar` with a trailing icon button at radius 48, 1280 wide: the trailing circle's rect is inside the rounded window rect). `radius_change_moves_bar_ends_without_sliding` (radius 0 → 48 in one apply at the same size: the trailing end moves left 6 and its offset is `(0, 0)`).
  - `scroll_area_in_a_centring_parent_is_as_wide_as_it` (a 600 wide `AlignItems::CENTER` column holding a `scroll_area` of absolute children: area width 600).
  - `band_starts_at_the_content_line` (x = `page::content_start(w)`, width = content width).
  - `celestina-app` `wide_content_stays_in_its_card` (a 500 wide column in a `Base` dialog: the content's right ≤ the card's inner right).
  - Checker self-tests in `fit.rs`: `check_fit_reports_a_box_in_the_corner` (a 40×40 box at (2, 2), r 32: `InCorner`); `check_fit_reports_a_slide` (a view with a flex row: no fault after D1; with a `slides()` child moved by its view between the two layouts, the check reports `Slid`); `check_fit_reports_zero_scroll`; `check_fit_reports_dialog_overflow`; `starts_at_title_reports_a_centred_page`.
- [ ] **Step 2:** Implement: move `GridLayout` and update `fluorita`, `siderita`, `celestina-gallery` and `celestina-media` imports. Fluorita and the gallery get `max_cell` (Fluorita 240; the gallery uses the same value). Siderita's value comes in FIT-2.4. Apply `corner_inset` in the bars. Apply the scroll-area width and `align_self`. Add `band`. Add the `modal_root` content clamp. Add the checker. If check 2 needs a clipped rect the tree cannot give, add `Tree::visible_rect(id) -> Option<Rect>` with a test in `celestina-ui`.
- [ ] **Step 3:** `cargo check -p celestina-app-kit -p celestina-app -p celestina-media -p celestina-gallery -p fluorita -p siderita`. Then `cargo test -p celestina-app-kit grid`, `cargo test -p celestina-app-kit topbar`, `cargo test -p celestina-app-kit scroll`, `cargo test -p celestina-app-kit page`, `cargo test -p celestina-app --features test-support fit`, `cargo test -p celestina-app modal`, and `python3 scripts/check-crate-size.py`. Commit `suite-maintenance: Add grid maxima, corner insets, a non-collapsing scroll area and the layout check`.

## Chunk FIT-2.3: Pirita

**Files:** `pirita/src/app/{mod.rs,ui.rs,runners.rs,components.rs,program.rs,library.rs,tests.rs}`.

- [ ] **Step 1: Failing tests:** `page_is_not_wider_than_the_window` (window 1280×800: the rect of `pirita-pane-column` ends ≤ 1280 − 16, and the bar's trailing end ≤ 1280 − `corner_inset(32)`). `runners_start_at_the_title_line`, `components_start_at_the_title_line`, `program_starts_at_the_title_line` (each via `starts_at_title`). `add_origin_is_in_its_card` (no button under the origins section label; the last row of the origins card ends with `copy::ADD_ORIGIN`). `grid_fills_the_row` (library of 12 programs at 1600: tiles of `GridLayout{160,220,12,..}.cell_size(content).0`, the row's last tile ends at the content's right ± 1).
- [ ] **Step 2:** Implement spec D3 (Pirita part) and D4. Delete the `pane` closure, `COLUMN_WIDTH`, and any `ui::` helper left without a caller.
- [ ] **Step 3:** `cargo check -p pirita`. Then `cargo test -p pirita page`, `cargo test -p pirita runners`, `cargo test -p pirita library`, `cargo test -p pirita program`. Commit `suite-maintenance: Start Pirita's pages at the title line and keep them inside the window`.

## Chunk FIT-2.4: Cuprita, Fluorita, Siderita, Berilo

**Files:** `cuprita/src/appearance/view.rs` and tests; `fluorita/src/gallery.rs` and tests; `siderita/src/window/views.rs` and tests; `berilo/src/ui/{import.rs,space_dialog.rs,settings/packages.rs,window.rs}` and tests.

- [ ] **Step 1: Failing tests:** Cuprita `wallpapers_span_the_content` (at 2560 the wallpaper band's width = content width, more than 760; tiles from `GridLayout{176,260,8,16/9}`). Fluorita `grid_fills_the_row` (cells ≤ 240). Siderita `grid_fills_the_row` and `tile_scales_with_the_cell` (at a cell of 144: tile 100, glyph 75). Berilo `dialogs_fit_their_card` (each of the three dialogs, built through `testing::fit::dialog` at 1280×800, gives no `DialogOverflow`, and its card is 540, 440 and the `Sheet` width).
- [ ] **Step 2:** Implement D2 for the three grids. Cuprita's wallpapers go through `page::band`, and `COLUMNS`, `MIN_TILE_WIDTH` and the 760 cap for them are deleted. Berilo calls `sized(..)` and drops `CARD_WIDTH`, the 388 width and `SHEET_WIDTH`.
- [ ] **Step 3:** `cargo check -p cuprita -p fluorita -p siderita -p berilo`, then the filtered tests by those names. Commit `suite-maintenance: Grow grid cells with the window and size Berilo's dialogs`.

## Chunk FIT-2.5: every page fits, and DESIGN.md

**Files:** each app's tests file (`cuprita/src/tests.rs`, `magnetita/src/tests.rs`, `hematita/src/**/tests.rs`, `turmalina/src/tests.rs`, `pirita/src/app/tests.rs`, `fluorita`, `grafita`, `calcita`, `siderita`, `berilo`, `selenita`). Each app's `Cargo.toml` `[dev-dependencies]` enables `celestina-app` `test-support` if it does not already. `celestina-style/DESIGN.md`.

- [ ] **Step 1:** In each app, write `every_page_fits`. It builds every page its side list reaches and every dialog it opens, with fixture state, across `FIT_SIZES × FIT_RADII`, asserting `check_fit(..).is_empty()` and `starts_at_title` for card and grid pages. Run it per app.
- [ ] **Step 2:** Fix each fault it reports in the page that has it. An edge band that is meant to touch the edge gets exempted by key, with the reason in a comment (spec D7). List every fix and exemption in the commit body, one line each.
- [ ] **Step 3:** DESIGN.md: the two rules and the grids table and corner inset (spec D8). Run `stop-slop` over the new prose.
- [ ] **Step 4:** `cargo check` and `cargo test -p <app> every_page_fits` per app. Commit `suite-maintenance: Check that every page of every app fits its window`.

## Closing (session)

- [ ] Ledger row; evidence file (model, reasoning, rounds, defects with their `Class` lines, battery runs, and "sin smoke ni nido: nada de esto se ha visto en pantalla"); `VALIDATION.md` rows: drag the window with Cuprita's Apariencia open (the plate stays on its segment), radius 48 in Cuprita (no corner content cut, Pirita's ajustes icon inside), the grids of Pirita, Fluorita, Siderita and Cuprita filling the row at two window sizes, Pirita's Runners at the title line, and Berilo's welcome dialog.
- [ ] Battery once; `/simplify` in the session; `FIT-2.R` with `/code-review` on Opus 5.5 high; at most 2 rounds.
- [ ] Land, or give the author the `land-unit.py` command (Global Constraints).
