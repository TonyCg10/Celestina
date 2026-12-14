# Evidence: the treemap and usage list controls (HEM-RUST-USAGE)

- **Date:** 2026-12-13
- **Scope:** unit USAGE of the [Hematita-in-Rust plan](../superpowers/plans/2026-12-13-hematita-rust-plan.md), design section 5.4: `celestina_app::controls::{treemap, Tile, Tone, usage_list, UsageRow}` and the gallery's `usage` section.
- **Environment:** worktree `suite-HEM-RUST-USAGE`; the gallery ran only in nested niri (`celestina/scripts/dev-session.sh --own-bus --monitor none`, scales 1.5 and 1, debug build); nothing against the live session.
- **Artifact:** not applicable; no production input changes (toolkit and example only).
- **Model and reasoning:** implementer Sonnet 5.5, medium; final review `HEM-RUST-USAGE.R` by Opus 5.5, high, with `/code-review` (see "Review").
- **session-checks:** `run 2` in this worktree, exit 0: run 1 with the code finished (150 s workspace tests), run 2 after the review's fixes. The test text "Empty folder" replaced a Spanish literal afterwards (commit hook); filtered tests rerun.

## Procedure

```sh
export CARGO_BUILD_JOBS=3
cargo test -p celestina-app --lib -- treemap usage_list
cargo build -p celestina-app --example gallery
# nest passes at scale 1.5 and 1: wrapper runs the gallery, widens the column, shoots the screen
celestina/scripts/dev-session.sh --own-bus --monitor none --scale 1.5 --binary WRAPPER --once PREFIX -- GALLERY OUT.png --page usage --exit-after 20
python3 scripts/session-checks.py celestina
```

## Result

All commands exit 0. What changed, the deviations, the tests and the screenshots follow.

### What changed

- `controls/treemap.rs`: `Tone` (six rank tones in `Tone::PALETTE` order, plus `Neutral` on `Role::TextLo`), `Tile`, `treemap`. A Card panel (`radius::MD`, padding `spacing::SM`) holds absolutely placed tiles; tile geometry follows `CelestinaTreemap.qml` (layout spans the field plus one gap, each tile gives the gap back). Fill is the tone at `opacity::USAGE_TILE`; the cursor tile and marked tiles sit on `SurfaceSelected`, a marked tile has an accent hairline, a dimmed one `UNAVAILABLE_CONTENT`, the remainder a plain `ControlFill` plate that takes no pointer. Hover and press draw `RowHover`/`RowPressed` over the fill.
- `controls/usage_list.rs`: `UsageRow`, `usage_list` on `celestina_app::list`: icon (a check when marked), name over a share bar in the tone, size over share and detail, uniform `spacing::ROW_HEIGHT` rows, the cursor row on `SurfaceSelected`, the given text centred when empty.
- Gallery: section `usage` ("Treemap and usage list", last in `SECTIONS`, length 18) with a treemap laid out by `hematita_core::usage::layout::squarify` over a fixed folder, and the same entries as a list; click and arrow keys move the cursors. `hematita-core` is a dev-dependency of `celestina-app` (example only).
- Ledger row `HEM-RUST-USAGE` in TRK-1, born `active`.

### Deviations from the plan's interfaces (for the landing session to confirm)

- `treemap(key, tiles, cursor, size, cx: &ViewCx)` and `usage_list(key, state, rows, size: (width, height), empty, cx)`. The plan's signatures have no `cx` (needed for the scaled type sizes and the pointer state of a tile) and `usage_list` takes `viewport_height` only; a view has no text measure, so names and details are cut with an ellipsis against a known width, which needs the panel's width. H5 passes both.
- The cursor ring is the tree's own focus ring: only the cursor tile is focusable (the first real tile when there is no cursor or it is on the remainder; the map is one Tab stop), so the product moves the focus with `AppCx::focus` when the cursor moves. The control draws no ring itself.
- Text is cut with an estimate of 0.62 type sizes per char (no measure in views); a run of capitals can overflow a little.

### Tests

`tiles_draw_at_their_rects_scaled_to_the_size`, `the_cursor_tile_draws_the_focus_ring`, `a_marked_tile_draws_the_mark`, `a_dimmed_tile_is_drawn_faded`, `a_tile_too_small_for_its_label_hides_it`, `a_click_on_a_tile_reports_its_key`, `the_remainder_takes_no_pointer_and_is_plain`, `tones_map_to_the_accent_roles_and_neutral_to_the_muted_text` (treemap); `a_row_draws_the_share_bar_in_its_tone`, `an_empty_list_shows_the_given_text`, `a_marked_row_shows_the_mark`, `the_palette_order_is_blue_violet_cyan_green_amber_coral`, `the_cursor_row_sits_on_the_selected_fill_and_a_click_reports_the_row`, `a_share_that_is_not_a_number_or_beyond_the_range_is_clamped_and_a_sliver_reads_under_one` (usage list); `with_no_cursor_or_one_on_the_remainder_the_first_real_tile_is_the_tab_stop`, `a_rect_that_is_not_finite_is_placed_at_the_origin` (treemap). `cargo test -p celestina-app --lib -- treemap usage_list`: 16 passed (the 13 plus the three added after the review).

### Screenshots

[`gallery-usage-scale-1.5.png`](2026-12-13-hem-rust-usage/gallery-usage-scale-1.5.png) and [`gallery-usage-scale-1.png`](2026-12-13-hem-rust-usage/gallery-usage-scale-1.png): the gallery's usage section in the nest (window widened with `set-column-width 100%`). The first screenshot passes were taken with the load above 8 (another session compiling); they show looks, not timings.

### Limits

- Not compared side by side with the preview's analysed-storage board: the real folder, real sizes and the window's layout belong to H5. The look follows `CelestinaTreemap.qml` and `CelestinaUsageList.qml`.
- No pixel test: there is no headless painter; the draw parts are checked on the tree and the look by eye in the nest.
- No keyboard walk of the treemap or the list was driven in the nest; the list keys are LIST's tests and the tile focus is checked on the bench.
- Text scale 1.5 was not run in the nest; type sizes come from `cx.theme.type_scale`, so they scale, but the numbers column (120 px at scale 1, times the scale) is an estimate.

## Review

Round 1 of 2, `HEM-RUST-USAGE.R`: Opus 5.5, high, `/code-review` on the uncommitted diff (subagent; it ran `cargo check` only). Four important defects, seven nits. Fixed here, no second reviewer:

- Important: the gallery's arrows moved the cursor onto the remainder tile, which cannot take the focus, so the focus was lost; they now skip remainders.
- Important: with no cursor (the gallery's start) or the cursor on the remainder, the map had no Tab stop; the first real tile is now the stop (two tests).
- Important: the wheel over the gallery's usage list scrolled the page; it now scrolls the list.
- Important: `Tile::size` was documented as accessible detail but read by nobody; the doc now says the control does not draw it. The tiles still expose no accessible name or role beyond the tree's: no AT-SPI exists in the toolkit yet (not checked here).
- Nits fixed: a non-finite or negative tile `x`/`y` counts as 0; the size text is cut to its column; a share under 0.5 % reads `<1 %` instead of `0 %`; the gallery's viewport used a hand-copied inset and two doc comments were wrong.
- Left: an empty usage list leaves no node keyed `key`, so a focus it held is lost when the list empties (the product re-focuses on refresh); the tile-too-small test does not isolate the width rule from the height rule.

Defects found: 4 important, 7 nits. A second round (reading only the fixes) was not run; the fixes are covered by the three new tests and by `session-checks` run 2. The reviewer did not run tests, the gallery or the nest.

## Landing

- **Base revision:** `7b127e39654c2240844c74017b021422cf9466e5`
- **Tier:** medium (maintenance, 997 lines, 2 zones: celestina/Cargo.lock, celestina/crates/celestina-app)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check cuprita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; artifact digest or set does not match the recorded build
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, full smoke, manifest source_fingerprint sha256:7d140278e351a5d42b5940ac28c2293b45b461182dc0b0290445a6f683595d58, verification_fingerprint sha256:7f0ea1a043f683ea97636bb3f4c23d7cbd2b581627a1cf04a76b3a815cfd2d5d; cuprita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:bf8ea5b66120965f231cc55e2dbe6554847cf247f9d7850b550d892b52cd0833, verification_fingerprint sha256:8db6dff0e1c491492da60a727abb9ccba54003d79ceab9c19876b20b3df055d4
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; cuprita: deploy-production.sh, status-production.sh
