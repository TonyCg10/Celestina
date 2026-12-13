# Hematita in Rust Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Hematita (the suite's resource monitor) written in Rust on `celestina-app`, validated by the author beside the Qt build, then replacing it.

**Architecture:** The pure logic of today's `hematita/src/` moves first to a new crate `celestina-rs/crates/hematita-engine`, which the Qt build then uses. The toolkit gains a virtual list with list keys (LIST), a filled path and the glyph accent roles (AREA), and the treemap and usage-list controls (USAGE). A second Cargo package `hematita/rust/` (own workspace and lockfile, on the shell's target, binary `hematita-rust`) then builds the window section by section on `hematita-core` and `hematita-engine`. The Qt build stays installed until validation passes.

**Tech Stack:** Rust (toolchain pinned by `celestina/rust-toolchain.toml`), `celestina-app` (`App`, `View`, `controls`, `modal`, `Notice`, `scroll_area`, `ScrollState`), `celestina-ui` (`UiEvent`, `Interaction`, `DrawShape`), `celestina-paint` (`ShapePath`, `Painter::fill_path`, `Role`, `IconKey::desktop_icon`), `hematita-core` (readings, `usage::layout::squarify`), `hematita-engine` (new), `celestina_core::activation`, `celestina-settings`, `rustix`, `zbus` 5, `siderita-ops`.

**Spec:** [`docs/superpowers/specs/2026-12-13-hematita-rust-design.md`](../specs/2026-12-13-hematita-rust-design.md) (approved 2026-12-13). Look reference: the preview approved 2026-12-13, version 2 (page and sources outside the repository in `/home/toni/CODIGO/docs/planes/2026-12-13-hematita-preview-artefactos/`; its screenshots in [`docs/evidence/2026-12-13-hematita-preview/`](../../evidence/2026-12-13-hematita-preview/) after unit D). Precedent: [`2026-12-11-cuprita-rust-plan.md`](2026-12-11-cuprita-rust-plan.md).

## Global Constraints

- Repo `/home/toni/CODIGO/CELESTINA`. One session worktree per unit: `scripts/worktree.sh open suite HEM-RUST-<unit>` run inside the repo; never edit the canonical checkout. Run `python3 scripts/agent-context.py PATH` and `code-map PATH` before touching an area, then `rg`. Landings are run by the author only: `python3 scripts/land-unit.py unit/suite/HEM-RUST-<unit> --kind maintenance`; sessions never land or push.
- Ledger: one row per unit in TRK-1 (`docs/plans/active/2026-11-25-cel-tracks-docs.md`), id `HEM-RUST-<unit>`, prefix `suite:`, born `active`, linking its evidence `docs/evidence/2026-12-DD-hem-rust-<unit>.md`. Commit subjects start `suite-maintenance:`. Unit D is a `CEL-TRACKS-DOCS-NN` row (next free number; 37 on 2026-12-13).
- The root `AGENTS.md` is 2 bytes under its budget: add nothing to it without removing as much.
- No new `unsafe`. No production `unwrap`, `expect`, `panic!`; no `#[allow]` to hide debt. Every new source file starts with a header comment (the pre-commit hook checks it). Every dependency justified in a manifest comment.
- Product copy is Spanish, in `hematita/rust/src/copy.rs` (head `language-contract: product-copy`), taken from the Qt build's `qsTr()` strings unless the preview changed them; everything else English. Spanish in docs only as a quoted literal in a code span.
- No token change. A missing value is a named constant marked "token candidate".
- Compile rules (root `AGENTS.md`): while working `cargo check -p <crate>` and `cargo test -p <crate> <filter>` only; `CARGO_BUILD_JOBS=3`; at most two sessions compiling at once. Code finished: `cargo fmt`, then `python3 scripts/session-checks.py <project>` once (again only after a fix from it or the review); the evidence states the last `run N`. Subagents run only `cargo check`/filtered tests. No release build unless the unit's proof needs the artifact.
- Never run `celestina`, `hematita-rust`, the gallery or any app (even `--help`) against the real session. Nests only through `scripts/nest-run.sh` / `celestina/scripts/dev-session.sh --own-bus`; never two smokes at once; measure and hand over for landing only with load under 8.
- Visible change: the approved preview is the reference; evidence puts nest screenshots (scale 1 and 1.5) beside the preview's boards. A visible difference nobody decided is a defect.
- Strangler: the Qt build stays the installed `hematita`, the desktop entry and Siderita's `«Abrir en»` target until the author passes V. S and Q each need the author's go-ahead.
- Review: `/simplify` on the code in-session (no subagents) and `stop-slop` on docs before review. Rounds are caps: 2 per unit, 3 for E, H3 and H5 (signals, unit actions, deletion). Final review `HEM-RUST-<unit>.R` by a model other than the implementer, high reasoning, with `/code-review`.
- Subagent and subsession prompts start with "Responde en modo caveman: frases cortas, sin relleno"; they say what they did not do or could not verify. Do not set `effort` on subagents.

## Review Focus

- A process that exits, or whose PID is reused by another user's process, between the confirm dialog opening and the user pressing Terminar/Matar: nothing is signalled and the row says why (E gate, H3 test `a_pid_reused_after_the_dialog_opened_is_refused`).
- A process list of 1,500 rows refreshing every second while the user holds Down or has scrolled to the middle: the cursor stays on the same PID, the scroll does not jump, the frame builds only the visible rows (LIST test `a_refresh_keeps_the_offset_and_cursor`, H3 test `a_refresh_keeps_the_cursor_on_the_same_pid`).
- Supr pressed in Almacenamiento with the focus in the search field, in the crumbs, or with nothing marked: nothing is trashed; Shift+Supr never deletes without the permanent-deletion dialog (H5 tests `delete_in_the_search_field_edits_text`, `shift_delete_always_opens_the_dialog`).
- A source that disappears mid-session (a hwmon chip unbound, a disk unplugged, the system bus restarting, `/proc/<pid>` gone): its row shows the unavailable reason and the others keep updating; never a panic, never a frozen window (H2 `an_unplugged_disk_reads_unavailable`, H4 `a_vanished_chip_reads_unavailable`, `a_bus_that_drops_shows_the_error_line`).
- The window at 640×420 and at 2560 wide, and text scale 1.5: the side list folds to the rail under 720, columns elide rather than overlap, the treemap keeps its 42/58 split and no tile label overflows (H1 `width_under_720_shows_the_rail`, H5 `a_tile_too_small_for_its_label_hides_it`; nest screenshots at both sizes).

---

## Unit overview and order

| Unit | Delivers | Waits for | Tier |
|---|---|---|---|
| D | design and plan in the repo, preview screenshots | author approval | docs |
| E | `hematita-engine`; the Qt build on it | D | critical (Qt production inputs move) |
| LIST | row arithmetic in `celestina-ui`, `UiEvent::Key`, `celestina-app::list` | D | critical (shell input) |
| AREA | `DrawShape::Area`, six glyph accent roles, monotone curve, glide measurement | D | small |
| USAGE | `treemap` and `usage_list` controls | LIST, AREA | small |
| H1 | `hematita/rust/` window, navigation, hand-off, appearance, fake mode, smoke phase, session checks | E | critical (scripts) |
| H2 | Rendimiento | H1, AREA | small |
| H3 | Procesos, Aplicaciones | H1, LIST | small |
| H4 | Sensores, Servicios | H3 | small |
| H5 | Almacenamiento | H4, USAGE | small |
| V | validation rows of the Rust build | H2–H5 | docs |
| S | the switch (installed `hematita`, desktop entry, `org.celestina.Hematita`) | V passed, author's go-ahead | critical |
| Q | removal of the Qt code | S validated, author's go-ahead | critical |

USAGE waits for AREA as well as LIST (its tones are AREA's roles; the design's table said LIST only, and D corrects that line). E and LIST run at the same time (disjoint files); AREA starts when one of them finishes (two compiling sessions at most). LIST and AREA both touch `celestina-ui` in different files and land one after the other. H2 and H3 may run side by side once H1, AREA and LIST have landed; H4 and H5 are sequential after H3. A stacked unit is rebuilt by cherry-pick onto `main` after its dependency lands.

## Model table (heuristic estimate)

| Unit | Model | Reasoning | Reason |
|---|---|---|---|
| D | Sonnet 5.5 | medium | copies docs, fixes links |
| E | Opus 5.5 | medium | moves the signal gate, pkexec and deletion paths; daily Qt app must not change |
| LIST | Sonnet 5.5 | high | shell input path and an API every list will use |
| AREA | Sonnet 5.5 | medium | small draw part and a pure function; the measurement is scripted |
| USAGE | Sonnet 5.5 | medium | port of two QML controls with a bench |
| H1 | Opus 5.5 | medium | sets the package layout, guards, scripts and every pattern H2–H5 copy |
| H2 | Sonnet 5.5 | medium | graphs over AREA's pieces |
| H3 | Sonnet 5.5 | high | signal UI over the engine gate, two lists |
| H4 | Sonnet 5.5 | medium | cards and the unit actions over the engine |
| H5 | Opus 5.5 | medium | trash and permanent deletion, the largest section |
| V | Sonnet 5.5 | medium | docs |
| S | Opus 5.5 | medium | install, desktop entry, activation name, rollback |
| Q | Sonnet 5.5 | medium | mechanical removal |
| `.R` reviews | the other model family of the implementer | high | `/code-review` |

The estimate is heuristic. Per the author's rule, raise the reasoning before raising the model; each unit's evidence records model, reasoning, rounds and defects found.

---

## Unit D: design and plan into the repository

**Files:** Create `docs/superpowers/specs/2026-12-13-hematita-rust-design.md` and `docs/superpowers/plans/2026-12-13-hematita-rust-plan.md` (copies of `/home/toni/CODIGO/docs/planes/2026-12-13-hematita-rust-{design,plan}.md`), `docs/evidence/2026-12-13-hematita-preview.md` and `docs/evidence/2026-12-13-hematita-preview/` (the seven Qt captures from the artefact folder's `qt/` and one screenshot per board of the preview at 1400 px wide). Modify TRK-1 (the D row), `hematita/ROADMAP.md` and `hematita/STATUS.md` (one line each pointing at the plan).

- [ ] **Step 1:** Open the worktree, declare the row `active`.
- [ ] **Step 2:** Copy both documents; turn links into repo-relative links; correct the design's §5.6 line "USAGE waits for LIST" to "LIST, AREA". The preview record names the artefact URL `https://claude.ai/artifact/YBKCirV4CoxcMuPh1eZmRQ` (version 2), its approval on 2026-12-13, and the author's two changes (side list, smooth graph).
- [ ] **Step 3:** `stop-slop` on the added prose; `bash scripts/check-architecture-contract.sh`. Expected: exit 0.
- [ ] **Step 4:** Commit `suite-maintenance: Add the design and plan of Hematita in Rust`; hand the author the landing command.

---

## Unit E: `hematita-engine`

**Files:**
- Create: `celestina-rs/crates/hematita-engine/{Cargo.toml,src/lib.rs}`; move (with `git mv`, then edit) from `hematita/src/`: `sampler.rs`, `kernel_text.rs`, `publish.rs`, `privilege.rs`, `watchdog.rs`, `locations.rs`, `browse.rs`, `analysis_view.rs`, `analysis_session.rs`, `actions.rs` → `storage_actions.rs`, `usage_worker.rs` → `scan.rs`. Create `src/signal.rs` (from `processes.rs`) and `src/units.rs` (from `services.rs`).
- Modify: `celestina-rs/Cargo.toml` (member), `celestina-rs/Cargo.lock`, `hematita/Cargo.toml` (path dep, drop deps only the engine now uses), `hematita/Cargo.lock`, `hematita/src/{main,processes,services,analysis,analysis_workers,resources,sensors}.rs` (imports; Qt seams), `docs/projects.toml` (hematita: `source_roots`, `commit_roots`, `production_inputs` gain `celestina-rs/crates/hematita-engine`; `verification_inputs` gains its `tests`; a `component_commit_scopes` entry `hematita-engine`), `hematita/AGENTS.md` (the two "only in `processes.rs`" / "only in `privilege.rs`" boundary lines name the engine modules instead; ADR 0010's `pkexec` rule now reads "spelled only in `hematita-engine/src/privilege.rs`").

**Interfaces (produced, in `hematita_engine`):**
- `sampler::{subscribe, stop, read_identity, Snapshot, Identity, disk_model_of}`, `publish::*`, `privilege::*`, `kernel_text::*`, `watchdog::*`, `locations::*`, `browse::*`, `analysis_view::*`, `analysis_session::*`: today's public items, same names and behaviour.
- `signal::{Signal, Gated, Refusal, SignalOutcome}`, `signal::gate(latest: &ProcessSnapshot, pid: i32) -> Result<Gated, Refusal>` (in the latest listing; `/proc` start time and owner unchanged; never PID 1 or `std::process::id()`), `signal::send(gated: Gated, signal: Signal) -> SignalOutcome` (blocking; own process through `rustix`, a foreign one through `privilege`). `Signal` is `Terminate | Kill`.
- `units::{Scope, Action, Outcome}`, `units::act(listing: &ServiceSnapshot, name: &str, scope: Scope, action: Action) -> Outcome` (blocking, under the watchdog; only a listed `.service` or `.socket`; system scope through polkit). `Action` is `Start | Stop | Restart`.
- `storage_actions` and `scan` take `sink: impl Fn(AnalysisEvent) + Send + 'static` where they took `CxxQtThread<HematitaAnalysis>`; `AnalysisEvent` is one variant per closure the Qt code queues today. The Qt adapter's sink queues onto the Qt thread.

- [ ] **Step 1: Characterise.** On `main`, run `cargo test --manifest-path hematita/Cargo.toml --locked` (Qt toolchain installed) and `cargo test --manifest-path celestina-rs/Cargo.toml -p hematita-core`; record each test count by module in the evidence. Every one of those tests must exist and pass after the move (moved tests count in the engine).
- [ ] **Step 2:** Create the crate and move the pure modules one at a time, `cargo check -p hematita-engine` after each; tests move with their module.
- [ ] **Step 3: Failing tests** for the two new entry points in `signal.rs` and `units.rs`, ported from `processes.rs`/`services.rs` tests (same names) plus `a_pid_reused_after_the_listing_is_refused` (same PID, different start time → `Refusal::NotTheSameProcess`) and `pid_one_and_self_are_never_gated`.
- [ ] **Step 4:** Implement `signal::{gate,send}` and `units::act` by moving the bodies of `send_signal`, `owned_pid`, `expected_identity`, `still_the_same`, `read_identity_now`, `call_unit`, `ask_manager`, `outcome_of_*`; the Qt objects call them and keep only properties.
- [ ] **Step 5:** Replace `CxxQtThread` in `storage_actions`/`scan` with the sink; the Qt adapter provides it.
- [ ] **Step 6:** `cargo fmt`; `cargo clippy --manifest-path celestina-rs/Cargo.toml -p hematita-engine --all-targets -- -D warnings`; the two test commands of Step 1. Expected: same counts, all pass. The Qt binary is not run against the real session; the landing's `hematita/scripts/verify-production.sh` is the full gate.
- [ ] **Step 7:** `/simplify`, review (cap 3), evidence (counts before/after; what stays unseen: the installed Qt Hematita is the author's to open), commit `suite-maintenance: Move Hematita's pure logic to the hematita-engine crate`; landing command, critical tier.

---

## Unit LIST: virtual lists and list keys

**Files:**
- Create: `celestina/crates/celestina-ui/src/scrolling.rs` (moved from `celestina/src/scrolling.rs`), `celestina/crates/celestina-app/src/list.rs` and `list/tests.rs`, a gallery section in `celestina/crates/celestina-app/examples/gallery.rs`.
- Modify: `celestina/src/scrolling.rs` users (5 imports, `rg -n 'scrolling::' celestina/src`) to import from `celestina_ui::scrolling`; `celestina/crates/celestina-app/src/scroll.rs` (use the shared arithmetic); `celestina/crates/celestina-ui/src/input.rs` (`UiEvent::Key`, `ListKey`, `KeyMods`); every exhaustive `match` on `UiEvent` (`cargo check` lists them); `celestina-app/src/lib.rs`.

**Interfaces (produced):**
- `celestina_ui::scrolling::{reveal, built, built_varied, thumb, THUMB_W, THUMB_INSET, THUMB_RADIUS, THUMB_MIN, THUMB_LINGER}`; `built_varied(offset: f32, tops: &[f32], viewport: f32, margin: usize) -> Range<usize>`, `tops` the prefix sums of the row heights (len = count + 1). Same clamping and non-finite rules as `built`.
- `celestina_ui::{ListKey, KeyMods}`: `enum ListKey { Up, Down, Left, Right, Home, End, PageUp, PageDown, Delete, Backspace }`, `struct KeyMods { pub shift: bool, pub ctrl: bool }`; `UiEvent::Key(Key, ListKey, KeyMods)` with the focused node's key, emitted by `Interaction::key` only when no built-in rule (field editing, slider, Tab, Activate, Escape, segmented) used the key. Alt or Super held → not emitted.
- `celestina_app::list::{ListState, Rows, ListOutcome, list}`: `ListState::new()`, `cursor() -> Option<usize>`, `set_cursor(Option<usize>)`, `scroll_mut() -> &mut ScrollState`, `key(&mut self, key: ListKey, mods: KeyMods, rows: Rows<'_>, viewport: f32) -> ListOutcome`; `enum Rows<'a> { Uniform { count: usize, height: f32 }, Varied(&'a [f32]) }`; `enum ListOutcome { Moved, Unused }` (Left, Right, Delete, Backspace are always `Unused`); `list(key: Key, state: &ListState, rows: Rows<'_>, viewport_height: f32, build_row: impl FnMut(usize) -> View) -> View` builds `built`/`built_varied` rows plus margin 4, with spacers, inside the scroll area. Row keys are the product's.

- [ ] **Step 1: Move** `scrolling.rs` with its tests; shell imports updated; `cargo test -p celestina-ui scrolling` and `cargo check -p celestina`.
- [ ] **Step 2: Failing tests:** `built_varied_covers_the_viewport_plus_margin`, `built_varied_with_no_rows_is_empty` (ui); `arrows_reach_the_product_when_nothing_else_uses_them`, `arrows_in_a_text_field_move_the_caret_and_do_not_reach_the_product`, `arrows_on_a_slider_stay_with_the_slider`, `alt_arrow_is_not_a_list_key` (ui input); `down_moves_the_cursor_and_scrolls_to_show_it`, `page_down_moves_a_viewport`, `home_and_end_reach_the_ends`, `left_right_delete_are_unused`, `a_list_of_10000_builds_under_60_rows`, `a_refresh_keeps_the_offset_and_cursor` (500 rows, cursor 300, rebuilt with the same count) (app `list/tests.rs`, bench style of `controls/testing.rs`).
- [ ] **Step 3:** Implement; the shell's host ignores `UiEvent::Key` (an explicit arm, no wildcard change of meaning).
- [ ] **Step 4:** Gallery section with 10,000 rows. `cargo fmt`; `python3 scripts/session-checks.py celestina`; smoke `--only launcher,appwindow` with a private build and the machine calm (`launcher` is the shell's list user).
- [ ] **Step 5:** `/simplify`, review, evidence, commit `suite-maintenance: Add virtual lists and list keys to the app toolkit`; landing command, critical tier.

---

## Unit AREA: the graph's fill and colours

**Files:** Modify `celestina/crates/celestina-ui/src/view.rs` (`DrawShape::Area`), the painter dispatch of draw parts (`rg -n 'DrawShape::Line' celestina/crates`), `celestina/crates/celestina-paint/src/theme.rs` (six roles), `celestina/crates/celestina-paint/src/shape.rs` (`monotone`); gallery section `"Gráfica"`; `celestina/crates/celestina-app/examples/gallery.rs` flag `--graph-glide on|off`.

**Interfaces (produced):**
- `DrawShape::Area { path: ShapePath }`: the path closed and filled with the part's ink.
- `Role::{GlyphAccentBlue, GlyphAccentViolet, GlyphAccentCyan, GlyphAccentGreen, GlyphAccentAmber, GlyphAccentCoral}` resolving to the scheme's `glyph_accent_*`.
- `celestina_paint::shape::monotone(points: &[(f32, f32)]) -> ShapePath`: an open path through every point, Fritsch–Carlson monotone cubic (`move_to` then `cubic_to`); fewer than 2 points → the single `move_to` or empty; non-finite coordinates count as 0.

- [ ] **Step 1: Failing tests:** `monotone_passes_through_every_sample`, `monotone_never_leaves_the_samples_range` (sample each cubic at 16 t-steps; every y within [min, max] of its two ends), `flat_samples_give_a_flat_line`, `two_points_give_one_straight_cubic`, `non_finite_points_count_as_zero` (paint); `an_area_part_fills_its_closed_path` (ui bench); `glyph_accent_roles_resolve_to_the_scheme` (paint).
- [ ] **Step 2:** Implement. Tangents: secants d_k; m_k = 0 when d_{k-1}·d_k ≤ 0, else the harmonic mean 2/(1/d_{k-1}+1/d_k) for equal spacing (Fritsch–Butland); end tangents = the end secants; control points at x±h/3.
- [ ] **Step 3: Gallery graph:** 60 samples at 1 s from a seeded sequence, the curve in `GlyphAccentBlue` stroke 2, fill at 0.14 alpha, 100% at top. With `--graph-glide on` the graph's x offset glides from one step to 0 after each sample through `ViewCx::glide` (`--m-normal`, standard curve); reduced motion → no glide.
- [ ] **Step 4: Measure** in a nest (load under 8, nothing else compiling): gallery on the graph section, `--exit-after 75`, CPU of the gallery process from `/proc/<pid>/stat` (utime+stime) between second 10 and 70, three runs each with glide off and on. **Threshold: glide kept if its mean is under 1.0 % of one core and at most 0.5 percentage points above the mean without glide.** Write both means, the runs and the verdict ("glide: kept" or "glide: dropped") at the top of the evidence. H2 reads that line.
- [ ] **Step 5:** `cargo fmt`; `python3 scripts/session-checks.py celestina`; nest screenshots of the gallery graph beside the preview's Rendimiento board.
- [ ] **Step 6:** `/simplify`, review, evidence, commit `suite-maintenance: Add filled paths, glyph accent roles and the monotone curve to the toolkit`.

---

## Unit USAGE: treemap and usage list

**Files:** Create `celestina/crates/celestina-app/src/controls/{treemap.rs,treemap/tests.rs,usage_list.rs,usage_list/tests.rs}`; modify `controls/mod.rs`, gallery. Reference: `celestina-style/CelestinaTreemap.qml`, `celestina-style/CelestinaUsageList.qml`, the preview's analysed-storage board.

**Interfaces (produced, in `celestina_app::controls`):**
- `enum Tone { Blue, Violet, Cyan, Green, Amber, Coral, Neutral }` mapped to AREA's roles (`Neutral` → the scheme's muted text role); `Tone::PALETTE: [Tone; 6]` in the usage palette order Blue, Violet, Cyan, Green, Amber, Coral.
- `struct Tile { pub key: Key, pub rect: Rect /* 0..1 of the map */, pub label: String, pub size: String, pub tone: Tone, pub marked: bool, pub dimmed: bool, pub remainder: bool }`; `treemap(key: Key, tiles: &[Tile], cursor: Option<usize>, size: Size) -> View`. Tile fill at the token `usageTile` alpha (0.48), the cursor ring as the focus ring, labels hidden when the tile is too small for them.
- `struct UsageRow { pub key: Key, pub icon: Option<IconKey>, pub name: String, pub detail: String, pub size: String, pub share: f32, pub tone: Tone, pub marked: bool }`; `usage_list(key: Key, state: &ListState, rows: &[UsageRow], viewport_height: f32, empty: &str) -> View` on `list`.

- [ ] **Step 1: Failing tests:** `tiles_draw_at_their_rects_scaled_to_the_size`, `the_cursor_tile_draws_the_focus_ring`, `a_marked_tile_draws_the_mark`, `a_dimmed_tile_is_drawn_faded`, `a_tile_too_small_for_its_label_hides_it`, `a_click_on_a_tile_reports_its_key`; `a_row_draws_the_share_bar_in_its_tone`, `an_empty_list_shows_the_given_text`, `a_marked_row_shows_the_mark`, `the_palette_order_is_blue_violet_cyan_green_amber_coral`.
- [ ] **Step 2:** Implement; geometry comes in (`hematita-core::usage::layout::squarify` stays the only layout; the control does not depend on it).
- [ ] **Step 3:** Gallery sections fed by `squarify` over a fixed list. `cargo fmt`; `python3 scripts/session-checks.py celestina`; nest screenshots beside the preview's analysed-storage board.
- [ ] **Step 4:** `/simplify`, review, evidence, commit `suite-maintenance: Add the treemap and usage list controls`.

---

## Unit H1: the package, the window, navigation, hand-off

**Files:**
- Create: `hematita/rust/{Cargo.toml,Cargo.lock,rust-toolchain.toml}` (own workspace root, package `hematita-rust`, bin `hematita-rust`; path deps on `celestina-app`, `celestina-paint`, `hematita-core`, `hematita-engine`, `celestina-core` with `activation`, `celestina-settings`; each commented), `hematita/rust/src/{lib.rs,main.rs,app.rs,nav.rs,topbar.rs,section.rs,copy.rs,fake.rs,activation.rs,args.rs,worker.rs,tests.rs}` (the shape of `cuprita/src/` at `6e37089f`); `celestina/scripts/smoke/hematita.sh`.
- Modify: `celestina/scripts/smoke.sh` (`phases` gains `hematita` after `cuprita`), `scripts/session-checks.py` (`FAST_CHECKS["hematita"]` = `cargo fmt --manifest-path rust/Cargo.toml --all -- --check`, `cargo clippy --manifest-path rust/Cargo.toml --all-targets --locked -- -D warnings`, `cargo test --manifest-path rust/Cargo.toml --locked`, run from `hematita/`; the docstring says so until S), `scripts/check-lock-alignment.py` (`PAIRS` gains `("celestina/Cargo.lock", "hematita/rust/Cargo.lock")`), `scripts/activation_contract.py` (the name `org.celestina.HematitaRust`, as R1 did for Cuprita), `docs/standards/verification.md` (one sentence beside Cuprita's on `session-checks.py hematita`).

**Interfaces (produced):**
- `struct Hematita` implementing `celestina_app::App` with `type Message = Message`; `enum Section { Performance, Processes, Applications, Sensors, Services, Storage }`, `Section::ALL` in that order, `title(self) -> &'static str` and `glyph(self)` (gauge, view-list, app-window, zap, toolbox, hard-drive); `trait SectionView` as Cuprita's; `enum Message { Snapshot(Arc<Snapshot>), Processes(processes::Msg), Services(services::Msg), Storage(storage::Msg), ... }`; `fn spawn_worker` as Cuprita's.
- One `hematita_engine::sampler::subscribe` whose callback sends `Message::Snapshot`; sections read the newest only.
- `fake::Fake` chosen when `HEMATITA_FAKE=1`: a scripted snapshot sequence built from `celestina-rs/crates/hematita-core/tests/fixtures/` (60 steps, looped), a fake unit listing, and fake signal/unit/storage actions that record their requests and act on nothing.
- Constants: `OPEN_SIZE = (1000.0, 680.0)`, `MIN_SIZE = (640.0, 420.0)` (token candidates). Tokens: `sidebarWidth` 208, `sidebarRailWidth` 56, `sidebarCollapseBelow` 720, `topBarHeight` 48. Shortcuts Ctrl+1…Ctrl+6 only.

- [ ] **Step 1: Prove the layout against the guards** with a manifest and an empty `main.rs`: `bash scripts/check-architecture-contract.sh`, `python3 scripts/check-lock-alignment.py`, the crate-size guard. Expected: pass, or adjust the guard mechanically as R1 did; a non-mechanical refusal stops the unit with the alternative for the author.
- [ ] **Step 2: Failing tests** (`cargo test --manifest-path hematita/rust/Cargo.toml`): `nav_lists_the_six_sections_in_order`, `a_click_on_a_nav_item_selects_its_section`, `ctrl_1_to_6_select_sections`, `width_under_720_shows_the_rail`, `the_top_bar_shows_the_sections_title`, `fake_mode_is_chosen_by_the_environment_variable`, `a_stale_snapshot_is_dropped`, `fake_actions_never_reach_the_engine`.
- [ ] **Step 3:** Implement; sections are placeholders with their title until H2–H5; the window follows `appearance.toml` through the base's follower; single instance under `org.celestina.HematitaRust` (one constant).
- [ ] **Step 4: Smoke phase** `hematita.sh` modelled on `cuprita.sh` (header comment with `smoke-paths: hematita/rust/ celestina-rs/crates/hematita-engine/ celestina/crates/celestina-app/`): builds `hematita/rust/Cargo.toml` beside the binary under test, starts `hematita-rust --log-sections --exit-after 30` with `HEMATITA_FAKE=1`, one window with app id `org.celestina.HematitaRust`, Ctrl+2 and Ctrl+6 change the logged section, a second launch exits 0 at once with no second window.
- [ ] **Step 5:** Nest screenshots (1000 and 700 wide, scale 1 and 1.5) beside the preview's navigation boards. `cargo fmt`; `python3 scripts/session-checks.py hematita` and `... celestina` (scripts changed); smoke `--only hematita`.
- [ ] **Step 6:** `/simplify`, review, evidence (unseen: the real session), commit `suite-maintenance: Add the Rust window of Hematita with navigation and hand-off`; landing command, critical tier.

---

## Unit H2: Rendimiento

**Files:** Create `hematita/rust/src/performance/{mod.rs,graph.rs,cores.rs,tests.rs}`; modify `app.rs`, `copy.rs`.

**Interfaces:** Consumes `publish` (thresholds 80/90, staleness), AREA's `DrawShape::Area`, `Role::GlyphAccent*`, `shape::monotone`. Produces `graph::history(key, samples: &[f32], kind: Kind, size: Size, cx: &ViewCx) -> View` (big graph and sparkline share it), `cores::grid(...)`.

- [ ] **Step 1: Failing tests:** `the_list_shows_cpu_memory_gpu_disks_and_networks_in_order`, `a_click_selects_the_detail`, `the_trace_turns_warning_at_80_and_danger_at_90`, `an_unplugged_disk_reads_unavailable`, `the_core_grid_toggle_shows_one_cell_per_core`, `the_graph_keeps_60_samples`, plus, if AREA's verdict is "glide: kept", `a_new_sample_starts_a_one_step_glide` and `reduced_motion_never_glides`.
- [ ] **Step 2:** Implement per the preview: kind colours CPU blue, memory violet, GPU coral, disks amber, networks green (as the Qt build); fill alpha 0.14, stroke 2; facts below the graph.
- [ ] **Step 3:** Nest screenshots beside the Rendimiento board; idle CPU of `hematita-rust` on this section in fake mode for 60 s (same method as AREA), stated in the evidence against `VAL-H1`'s 1 %. `cargo fmt`; `python3 scripts/session-checks.py hematita`; smoke `--only hematita`.
- [ ] **Step 4:** `/simplify`, review, evidence, commit `suite-maintenance: Add the Rendimiento section to the Rust Hematita`.

---

## Unit H3: Procesos and Aplicaciones

**Files:** Create `hematita/rust/src/processes/{mod.rs,table.rs,tests.rs}`, `hematita/rust/src/applications/{mod.rs,tests.rs}`; modify `app.rs`, `copy.rs`.

**Interfaces:** Consumes `list` (LIST), `signal::{gate,send}` (E) through `spawn_worker`, `IconKey::desktop_icon` with `app-window` fallback, the base's `text_field`, `modal`.

- [ ] **Step 1: Failing tests:** `typing_filters_after_150_ms`, `a_header_click_sorts_and_a_second_reverses`, `a_refresh_keeps_the_cursor_on_the_same_pid`, `terminar_opens_the_confirm_dialog_and_confirm_sends_terminate`, `a_foreign_process_shows_the_owner_line_and_asks_through_privilege`, `a_pid_reused_after_the_dialog_opened_is_refused`, `applications_start_folded`, `right_unfolds_left_folds_space_toggles`, `an_app_without_an_icon_shows_app_window`.
- [ ] **Step 2:** Implement per the preview; keys as the Qt build (`ProcessTable.qml`: Left/Right/Space/Enter); the gate runs again at send time, never only at dialog time.
- [ ] **Step 3:** Nest screenshots beside both boards (fake mode); a 1,500-row fake list held on Down for 5 s, frame time in the evidence. `cargo fmt`; `python3 scripts/session-checks.py hematita`; smoke `--only hematita`.
- [ ] **Step 4:** `/simplify`, review (cap 3), evidence, commit `suite-maintenance: Add the Procesos and Aplicaciones sections to the Rust Hematita`.

---

## Unit H4: Sensores and Servicios

**Files:** Create `hematita/rust/src/sensors/{mod.rs,tests.rs}`, `hematita/rust/src/services/{mod.rs,tests.rs}`; modify `app.rs`, `copy.rs`.

**Interfaces:** Consumes `units::act` (E), `list`, the base's `icon_toggle` and `card`.

- [ ] **Step 1: Failing tests:** `a_card_per_chip_and_a_row_per_channel`, `extremes_and_limit_show_beside_the_value`, `a_vanished_chip_reads_unavailable`; `the_three_scope_toggles_filter`, `search_filters_by_name_and_description`, `start_stop_restart_ask_confirmation_then_act`, `a_bus_that_drops_shows_the_error_line`, `only_listed_units_are_acted_on`.
- [ ] **Step 2:** Implement per the preview.
- [ ] **Step 3:** Nest screenshots beside both boards. `cargo fmt`; `python3 scripts/session-checks.py hematita`; smoke `--only hematita`.
- [ ] **Step 4:** `/simplify`, review (cap 3: unit actions), evidence, commit `suite-maintenance: Add the Sensores and Servicios sections to the Rust Hematita`.

---

## Unit H5: Almacenamiento

**Files:** Create `hematita/rust/src/storage/{mod.rs,locations.rs,browse.rs,analysis.rs,tests.rs}`; modify `app.rs`, `copy.rs`, `args.rs` (a folder argument opens Almacenamiento on it; a second launch with a folder hands it over).

**Interfaces:** Consumes `locations`, `browse`, `analysis_session`, `analysis_view`, `scan`, `storage_actions` (E; the sink sends `Message::Storage`), `treemap`, `usage_list` (USAGE), `squarify`.

- [ ] **Step 1: Failing tests:** `locations_list_with_fill_meters`, `backspace_goes_up_one_folder`, `scan_shows_progress_and_cancel_stops_it`, `the_analysis_splits_42_58`, `duplicate_and_empty_filters`, `space_marks_and_delete_trashes_the_marked`, `delete_in_the_search_field_edits_text`, `shift_delete_always_opens_the_dialog`, `a_folder_argument_opens_storage_on_it`, `a_second_launch_with_a_folder_hands_it_over`.
- [ ] **Step 2:** Implement per the preview; keys as `StoragePage.qml`, `FolderList.qml`, `DuplicateList.qml`.
- [ ] **Step 3:** Nest screenshots beside both storage boards; a scan of a 50,000-file fixture tree in the nest (time and the window staying responsive in the evidence). `cargo fmt`; `python3 scripts/session-checks.py hematita`; smoke `--only hematita`.
- [ ] **Step 4:** `/simplify`, review (cap 3: deletion), evidence, commit `suite-maintenance: Add the Almacenamiento section to the Rust Hematita`.

---

## Unit V: validation rows

**Files:** Modify `hematita/VALIDATION.md`: a section "The Rust build of Hematita" with `VAL-HR-1` (CPU, memory and graphs; idle under 1 %), `VAL-HR-2` (processes, terminate own, foreign through polkit), `VAL-HR-3` (applications), `VAL-HR-4` (sensors), `VAL-HR-5` (services, both buses), `VAL-HR-6` (storage scan, trash, permanent deletion in a temporary folder, folder argument), `VAL-HR-7` (single instance, keyboard and focus), each a numbered list run with `hematita-rust` and its expected result, derived from `VAL-H1`–`VAL-H5`, `VAL-VIS-2`, `VAL-S1`–`VAL-S3`, `VAL-HEM-H1`, `VAL-HEM-H1-B`. Orca steps are marked "not checkable until `A11Y`". Rule at the top: one failed row blocks S. Commit `suite-maintenance: Add the validation rows of the Rust Hematita`.

## Unit S: the switch (author's go-ahead required)

Start only after the author says V passed in full; show him the diff of installed names first. The Rust package moves to `hematita/` (the Qt files to a name Q removes), the activation name becomes `org.celestina.Hematita`, the desktop entry `Exec` and `docs/projects.toml` (`kind = "rust-application"`, `test_target`, `artifact_paths = ["celestina/target/release/hematita"]`, inputs as Cuprita's), the build/verify/deploy/complete/status scripts as Cuprita's, `FAST_CHECKS["hematita"]` and the lock pair lose `rust/`, the smoke phase builds `hematita/Cargo.toml`. One rollback line in the evidence. Siderita's `«Abrir en»` is checked by the author after landing. Commit `suite-maintenance: Make the Rust build the installed Hematita`; critical tier.

## Unit Q: remove the Qt code

After the author validated S. Delete Hematita's Qt sources, `build.rs`, CXX-Qt dependencies, `qml/` (the `celestina-style` symlinks only; shared QML lives while a Qt app remains: `rg` its consumers first), QML tests; update README, STATUS, ROADMAP, AGENTS. Commit `suite-maintenance: Remove the Qt build of Hematita`; critical tier.

---

## Sessions

Each unit runs in its own session (fresh context, brief pointing to this plan and its unit), chunks inside it by subagents, and its `.R` review in the same session with the other model. Order of cards: D; then E and LIST together; AREA when one of them is done; USAGE and H1; H2 and H3; H4; H5; V. S and Q get cards only on the author's go-ahead. The planning session deletes each finished session and its worktree once its branch is on `main`.

## Self-review (done)

- Coverage: design §5.1 → E; §5.2 → LIST; §5.3 → AREA; §5.4 → USAGE; §5.5 window, fake mode, smoke, session checks → H1; sections → H2–H5; §5.6 → overview (USAGE also waits for AREA, corrected in D); §6 risks → E Step 1, LIST tests, AREA Step 4, caps of 3; §7 → V (Orca), S (Siderita); §8 calls → H3 (`desktop_icon`), local pieces in H2/H3/H5.
- Names checked against the code on 2026-12-13: `UiEvent` variants and `Interaction::key` (`celestina-ui/src/input.rs:48,187`), `ScrollState` and `scroll_area` (`celestina-app/src/scroll.rs`), `DrawShape` (`celestina-ui/src/view.rs`), `fill_path`/`cubic_to` (`celestina-paint`), `squarify` (`hematita-core/src/usage/layout.rs:31`), the processes/services functions named in E Step 4, `FAST_CHECKS` and `PAIRS`.
- Left to the sessions: the engine's private split, the fake snapshots' contents, column widths (the Qt build's), the exact `AnalysisEvent` variants (one per queued closure).
