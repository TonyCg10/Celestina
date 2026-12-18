# Calcita in Rust Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan chunk by chunk. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Calcita (the suite's PDF reader) written in Rust on `celestina-app` and `hayro`, in the approved look, landed once beside the Qt build; then, on the author's word, made the installed `calcita` with Qt removed.

**Architecture:** One branch `unit/calcita/CAL-RUST-1` holds a new pure crate `celestina-rs/crates/calcita-render` (hayro: open, tiles, text, outline, links, reading filter), additions to `calcita-core` (`view_copy`, synthesised appearances), and the app `calcita/rust/` (binary `calcita-rust`) with one window per document on Fluorita's second windows. `CAL-RUST-2` switches and removes Qt.

**Tech Stack:** Rust (toolchain of `calcita/rust-toolchain.toml` copied from `grafita/`), `celestina-app`, `celestina-app-kit`, `celestina-ui`, `celestina-paint`, `celestina-wayland`, `celestina-core` (activation, URI codec, `atomic_file`, `pathkey`), `celestina-settings`, `calcita-core`, `lopdf` (already in `calcita-core`), new dependency `hayro` 0.10 (author approval).

**Spec:** [`docs/superpowers/specs/2026-12-18-calcita-rust-design.md`](../specs/2026-12-18-calcita-rust-design.md). Look: <https://claude.ai/artifact/D6nGFEpcvy7xQPCNditPSF> (A, S2, E2); sources `/home/toni/CODIGO/docs/planes/2026-12-18-calcita-preview-artefactos/` (`build.py`, `src/`). Probe: `/home/toni/CODIGO/docs/informes-spikes/informe-spike-pdf-2026-10-16.md` (addendum), code `/home/toni/CODIGO/spikes/pdf-spike` (`src/main.rs` hayro calls, `gen/make_extra.py` encrypted and JBIG2 generators, `gen/make_pdfs.py`): read, never copy blindly. Precedents: [`2026-12-18-grafita-rust-plan.md`](2026-12-18-grafita-rust-plan.md), [Fluorita's plan](2026-12-18-fluorita-rust-plan.md).

## Global Constraints

- Repo `/home/toni/CODIGO/CELESTINA`. One session, one worktree `scripts/worktree.sh open calcita CAL-RUST-1` (the design session's worktree continues); never edit the canonical checkout. `python3 scripts/agent-context.py PATH` and `code-map PATH` before an area, then `rg`.
- Ledger: one row in TRK-1 (`docs/plans/active/2026-11-25-cel-tracks-docs.md`), id `CAL-RUST-1`, prefix `calcita:`, born `active`, evidence link `docs/evidence/2026-12-DD-cal-rust-1.md` before landing; columns as the `GRA-RUST-1` row. Subjects `calcita-maintenance:` (or the prefix `docs/projects.toml` asks). Landing is the author's: `python3 scripts/land-unit.py unit/calcita/CAL-RUST-1 --kind maintenance`; the session never lands or pushes.
- Deliveries (`docs/standards/verification.md`, "Deliveries"): a chunk is a commit checked only with `cargo check -p <crate>` (or `--manifest-path`) and filtered tests. Battery, `/simplify`, review, landing: once, all chunks done. Any extra landing: ask the author first.
- **No smoke, no nest, no screenshots, nothing in the background** (author, 2026-12-17). Evidence says no smoke ran and lists what nobody saw on screen.
- Machine: `CARGO_BUILD_JOBS=3`; at most two sessions compiling (ask the coordinator before the first build); hand over only with load < 8. Never kill a process found by looking up a parent pid.
- Never run `calcita`, `calcita-rust` or any app (even `--help`) against the real session. No release build. Tests open only fixtures and generated PDFs (never the author's files).
- No `unsafe`. No production `unwrap`/`expect`/`panic!`, no `#[allow]`. New source files start with a 1–2 line header; comments say only what the code does not. Every dependency justified in a manifest comment.
- Copy Spanish in `calcita/rust/src/copy.rs` (head `language-contract: product-copy`), from the Qt strings and `calcita-core` `message_es` unless the spec changed them. Spanish in docs only as quoted code-span literals.
- No token change: missing values are named constants marked `"token candidate"` (top bar 48, edit row 44, search card 360, outline card 260, page gap 12, tile 1024, paper `#fbf7ee`).
- **Toolkit is not mine.** Calcita writes no `celestina/crates/*`. It consumes Fluorita's pieces ([spec](../specs/2026-12-18-fluorita-rust-design.md), "Shared pieces"; plan chunk 2), on `main` before chunk 6: **pointer area** (`view::pointer_area(key, PointerSpec { cursor, drag_cursor, buttons, wheel, focusable })`; `UiEvent::Pointer(Key, PointerEvent { phase, pos (node-local logical px), button, mods, clicks })`; phases `Enter, Move, Press, Drag, Release, Cancel, Leave, Wheel { dx, dy, notches }`; a press captures the pointer until release) and **second windows with controls** (`SecondWindowSpec.input = WindowInput::Controls`, `App::window_event`, `close_window`, `raise_window`, `set_window_title`, `window_close_requested`). If either is not on `main` when chunk 6 or 11 starts, stop and ask the coordinator; do not stub in the toolkit. Calcita's use: one `pointer_area` over the pages canvas (Press/Drag/Release for selection, move, resize, ink; `clicks` for word and line; `Wheel` with `mods` for zoom; `Move` for link hover); the cursor comes from `cursor_regions: Vec<(Rect, CursorShape)>` (the host picks on each motion: `Text` over glyph lines, `Pointer` over links, `Crosshair` while drawing); every phase carries `mods`; a captured drag reports node-local `pos` past the edge, negative included, which the selection autoscroll uses.
- Strangler: Qt stays the installed `calcita`; Siderita untouched.
- Landing facts (BLD-2, `main` 5f3197b8): `calcita` carries `frozen = "2026-12-18"` in `docs/projects.toml` until the switch; `calcita/rust/scripts` or the package verification takes the dependent form of `cuprita/scripts/verify-production.sh`; `production_inputs` lists every `celestina/crates/*` the package links plus `celestina-rs/crates/calcita-render`, `calcita-core`; the ledger row is `active` with its evidence link before landing.
- Root `AGENTS.md` at its budget: add nothing without removing as much.
- Subagent prompts start `"Responde en modo caveman: frases cortas, sin relleno"`; carry the chunk text, files, these constraints and commands; say not to read `docs/contracts/landing.md`, the ledger, the root `AGENTS.md` whole, or write plans; they run only `cargo check` and filtered tests and report what they did not verify. No `effort` on subagents.

## Review Focus

- A scanned PDF (JBIG2, 300 dpi A4), a 300-page file, a 4× zoom: the loop thread never renders; memory stays under the two LRU bounds (`tiles_are_bounded`, `a_300_page_open_is_cheap`).
- Search and selection on `outline.pdf`, `rotated.pdf`, a Type3 and a CID fixture: hit rects land on the glyphs (`hits_land_on_rotated_pages`, `copy_text_follows_reading_order`).
- Dark reading: matrix equals the shader rows on black, white, a colour; images included; tiles cached unfiltered (`reading_matrix_matches_the_shader`, `toggle_keeps_the_raster`).
- Edit then save: the original's bytes a prefix, the page rendered from the edit set equals the page rendered from the saved file (`the_screen_equals_the_saved_file`); Multiply highlight inside `/Group` stays readable (`multiply_group_highlight_shows_the_text`).
- A password PDF: wrong then right; the error never leaks the password; a dead worker restarts once (`wrong_password_keeps_the_dialog`, `a_dead_worker_restarts_once`).
- A second `Open` of an open path raises its window; closing a window with unsaved edits asks (`the_second_open_raises`, `closing_with_changes_asks`).
- Siderita and the Qt Calcita after the `calcita-core` additions: same test counts.

## Deliveries → chunks

| Delivery | Chunks | Landings |
|---|---|---|
| CAL-RUST-1 · render crate + app ready for validation | 1 render core; 2 text layer; 3 outline, links; 4 `calcita-core` view copy; 5 package and guards; 6 pages canvas; 7 bar, empty window, recents, drop; 8 search, selection, outline card, links; 9 edit mode and saving; 10 forms and notes; 11 document windows; 12 docs and run script | 1 (after Fluorita on `main`; chunks 1–4, 5, 7 may start before) |
| CAL-RUST-2 · switch and Qt removal (author's word) | 13 switch; 14 removal | 1 |

Chunks 6, 8, 9, 10 build the document view as `document_view(&DocState, &ViewCx) -> View`, host-free and tested on the bench in the main window; chunk 11 hangs it in second windows. Only chunks 6, 8–10 need the pointer area and chunk 11 the window API; both come from Fluorita.

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| Session CAL-RUST-1 | Opus 5.5 | medium | canvas, edits on screen, window ordering |
| 1 render core | Sonnet 5.5 (subagent) | high | hayro API at 0.10, tiling, limits |
| 2 text layer | Opus (session) | high | glyph runs to rects, rotation, reading order |
| 3 outline, links | Sonnet 5.5 (subagent) | medium | object walking, spike has 25 lines |
| 4 view copy | Sonnet 5.5 (subagent) | high | appearance synthesis, `/Group` strip, save equality |
| 5 package, guards | Sonnet 5.5 (subagent) | medium | Grafita pattern |
| 6 pages canvas | Opus (session) | high | tiles, glide, pointer contract |
| 7 bar, empty window | Sonnet 5.5 (subagent) | medium | views over the base |
| 8 search, selection, links | Opus (session) | medium | text model against the canvas |
| 9 edit and saving | Opus (session) | high | edit set on screen, atomic landing |
| 10 forms, notes | Sonnet 5.5 (subagent) | high | focus, Tab order, editor over page |
| 11 document windows | Opus (session) | medium | per-window state, activation, closing |
| 12 docs | Sonnet (session) | medium | text |
| `.R` review | Sonnet 5.5 for 2, 6, 8, 9, 11; Opus 5.5 for the rest | high | a model other than the implementer; `/code-review` |
| Session CAL-RUST-2 | Sonnet 5.5 | medium | moves and removals |

Raise reasoning before model. Evidence records model, reasoning, rounds and defects per chunk.

---

## Delivery CAL-RUST-1

### Chunk 1: render core

**Files:** new `celestina-rs/crates/calcita-render/{Cargo.toml,src/lib.rs,src/document.rs,src/tiles.rs,src/error.rs,tests/render.rs}`; `celestina-rs/Cargo.toml` members; `celestina-rs/Cargo.lock`; fixtures `calcita/tests/fixtures/{encrypted-rc4.pdf,encrypted-aesv2.pdf,encrypted-userpw.pdf,jbig2-mmr.pdf,scan-like.pdf,highlight-group-multiply.pdf}` generated by `/home/toni/CODIGO/spikes/pdf-spike/gen/make_extra.py` and `highlight_variants.py` (copy the scripts into `calcita/scripts/make-fixture-pdf.py` as functions; the PDFs are small).

**Interfaces (produced):**
- `Document::open(bytes: Arc<[u8]>, password: &str) -> Result<Document, OpenError>`; `OpenError::{PasswordRequired, WrongPassword, Damaged(String)}`.
- `Document::page_count()`, `page_size(i) -> (f32, f32)` (points, `/Rotate` and `/CropBox` applied), `render(&self, page: usize, scale: f32, region: PxRect, limits: &Limits) -> Result<Raster, RenderError>` (straight RGBA8, paper-white background composited, region in device px of the scaled page, each side ≤ 1024); `Limits { max_page_pt: f32 = 14_400.0, jbig2_memory: usize = 256 MiB }`; `Raster { px: (u32, u32), rgba: Vec<u8> }`.
- Uses `hayro::{render_into, RenderCache, InterpreterSettings, RenderSettings}` with the region as a translation (`render_into`), one `RenderCache` per document; a warning sink counting warnings.

- [ ] Failing tests: `every_fixture_opens_and_renders` (all fixtures; page sizes match `rotated.pdf` 90/180/270), `encrypted_needs_a_password_then_opens`, `wrong_password_is_named`, `a_region_equals_the_crop_of_the_whole_page`, `jbig2_and_scan_fixtures_draw_ink` (dark pixel share > 1 %), `an_oversized_page_is_clamped`, `damaged_bytes_are_refused_without_panic` (truncated, random).
- [ ] Implement; `cargo check -p calcita-render`, `cargo test -p calcita-render` (in `celestina-rs/`). `cargo tree -p calcita-render -e normal` lists no crate with `unsafe` features on (`hayro` default features only). Commit `calcita-maintenance: Add the PDF render crate over hayro`.

### Chunk 2: text layer

**Files:** `celestina-rs/crates/calcita-render/src/{text.rs,search.rs}`, `tests/text.rs`.

**Interfaces (produced):** `Document::page_text(i) -> Arc<PageText>`; `PageText { chars: Vec<Char { ch: char, rect: Rect, line: u32 }>, lines: Vec<Range<usize>> }` in view points (top-left origin, rotation applied; `calcita_core::annot::coords` is the one conversion, not duplicated: the render crate depends on `calcita-core` for it or takes `PageBox`); `PageText::select(from: Point, to: Point) -> Range<usize>`, `word_at(Point)`, `line_at(Point)`, `rects(range) -> Vec<Rect>` (one per line), `text(range) -> String` (lines joined by `"\n"`, a normal-leading wrap by a space), `find(&str) -> Vec<Range<usize>>` (case-insensitive, substring); built from `hayro_interpret` glyph runs (`Glyph::as_unicode`, char code fallback), ligatures expanded to their chars sharing one rect.

- [ ] Failing tests (fixtures and `groff-ms-long`, `outline`, `rotated`): `text_of_a_known_line_matches`, `hits_land_on_rotated_pages`, `copy_text_follows_reading_order`, `a_ligature_is_found_as_letters`, `select_between_two_points_covers_the_lines`, `word_and_line_pick_by_point`, `a_font_without_unicode_gives_char_codes_not_a_panic`, `find_is_case_insensitive`.
- [ ] Implement; checks; commit `calcita-maintenance: Add the text layer to the PDF render crate`.

### Chunk 3: outline, links

**Files:** `celestina-rs/crates/calcita-render/src/{outline.rs,links.rs}`, `tests/outline.rs`.

**Interfaces (produced):** `Document::outline() -> Vec<OutlineItem { title: String, depth: u8, page: Option<usize> }>` (flat, depth ≤ 16, ≤ 5 000 items, cycle-safe); `Document::links(page) -> Vec<Link { rect: Rect, target: LinkTarget }>`, `LinkTarget::{Page { page: usize, at: Option<Point> }, External(String)}` for `/Dest` arrays, named destinations (names tree and `/Dests`) and `/A` GoTo and URI; only the URL schemes `http`, `https`, `mailto` are returned as `External` (others dropped).

- [ ] Failing tests: `outline_fixture_lists_its_bookmarks_in_order`, `depth_comes_from_nesting`, `an_outline_cycle_terminates`, `links_resolve_named_destinations`, `external_schemes_are_filtered`, `a_link_on_a_rotated_page_has_its_view_rect`.
- [ ] Implement; checks; commit `calcita-maintenance: Add the outline and links to the PDF render crate`.

### Chunk 4: `calcita-core` view copy

**Files:** `celestina-rs/crates/calcita-core/src/annot/{view.rs,synth.rs,mod.rs}`, `tests/annot_view.rs`, `Cargo.toml` (no new dependency).

**Interfaces (produced):** `annot::view_copy(original_bytes_or_path, edits: Option<&EditSet>) -> Result<Vec<u8>, AnnotError>`: the document hayro renders = original (+ the edit set applied as `write::apply_to_bytes` does) + appearances synthesised for foreign Highlight, StrikeOut, Underline, Ink, Square, Circle, Text, FreeText without `/AP` (colour `/C`, `/CA`; Square and Circle with `/BS`; Text as the note glyph) + `form::stamped_view`'s widget stamping for fields without appearance + `/Group` removed from the `/AP /N` of a Highlight whose appearance sets `/BM /Multiply` (Call 1). Never saved; `write::apply*` unchanged.

- [ ] Characterise: `cargo test -p calcita-core` count.
- [ ] Failing tests: `annotations_without_ap_get_one`, `a_foreign_ap_is_untouched`, `multiply_group_highlight_shows_the_text` (render with `calcita-render` dev-dependency: dark share under the yellow equals the no-group fixture), `the_screen_equals_the_saved_file` (render of `view_copy(Some(edits))` equals render of the saved file at 1.5), `widgets_without_appearance_are_stamped`, `encrypted_is_refused_for_edits_only`.
- [ ] Implement; checks; same test count for the old tests. Commit `calcita-maintenance: Let Calcita draw foreign annotations and edits from one in-memory copy`.

### Chunk 5: package and guards

**Files:** `calcita/rust/{Cargo.toml,Cargo.lock,rust-toolchain.toml}`, `src/{lib.rs,main.rs,app.rs,copy.rs,args.rs,activation.rs,tests.rs}`, `calcita/rust/org.celestina.CalcitaRust.desktop` (`MimeType=application/pdf;` omitted until the switch); `docs/projects.toml` (calcita `source_roots` + `calcita/rust/src`, `celestina-rs/crates/calcita-render`; `commit_roots` + `celestina-rs/crates/calcita-render/`; prefix entry for `calcita-render`; `production_inputs` as above); `scripts/session-checks.py` (calcita checks also `--manifest-path rust/Cargo.toml`) and its test; `scripts/check-lock-alignment.py` `PAIRS` + `("celestina/Cargo.lock", "calcita/rust/Cargo.lock")` and its test; `scripts/activation_contract.py` if it flags the app id; `scripts/language-baseline.tsv` only if the guard asks.

**Interfaces (produced):** `struct Calcita: App`; main window options 480×420 (the empty page); `Args { common: CommonArgs, paths: Vec<PathBuf> }`; activation name `org.celestina.CalcitaRust`.

- [ ] Prove the layout first: `bash scripts/check-architecture-contract.sh`, `python3 scripts/check-lock-alignment.py`, `python3 scripts/check-smoke-paths.py`. A refusal that is not mechanical stops the delivery with the alternative for the author.
- [ ] Failing tests: `paths_on_the_command_line_open_documents`, `a_second_launch_hands_its_paths_over`, `the_desktop_entry_names_the_app_id`, `every_icon_control_has_a_label`.
- [ ] Implement the empty main window shell; `cargo check --manifest-path calcita/rust/Cargo.toml`, filtered tests. Commit `calcita-maintenance: Add the Rust package of Calcita`.

### Chunk 6: pages canvas

**Files:** `calcita/rust/src/{canvas.rs,worker.rs,tiles.rs,reading.rs,doc.rs}`; needs the pointer area.

**Input:** the canvas is one `pointer_area`; its `Wheel` (with `mods`) and `Drag` feed zoom and pan, tests send synthetic `PointerEvent`s.

**Rules:** `DocState { path, pages: Vec<PageGeom>, zoom: ZoomMode, offset: (f32, f32), page: usize, dark: bool, … }`; one worker thread per document owning `calcita_render::Document` (receives `Request { gen, page, scale, region }`, answers `Message::Tile`; newest first, stale generation dropped, 2 s watchdog per tile, restart once, password kept in memory); CPU LRU 96 MB, GPU LRU 64 MB (`ImageCx::upload`/`release`, tiles ≤ 1024 so the 2048 bound holds); `canvas(&DocState, &ViewCx) -> View` = paper boxes at 12 px gaps, tile `image` nodes at integer px, glide on the 2-D offset (`celestina_ui::Glide`), `Ctrl`+wheel zoom about the pointer on the ladder, fit modes with the margin and re-fit on resize, current page at one third, restore and record `calcita-core::reading`; reading filter and 200 ms cross-fade (two `image` nodes by alpha, one frame cost counted).

- [ ] Failing tests (bench, fixed-advance measure, synthetic `PointerEvent`s): `only_visible_tiles_are_requested`, `a_stale_tile_is_dropped`, `tiles_are_bounded`, `fit_width_and_fit_page_follow_the_window`, `zoom_steps_walk_the_ladder`, `ctrl_wheel_keeps_the_point_under_the_pointer`, `the_current_page_is_the_one_at_a_third`, `the_page_field_grammar_moves_the_view`, `the_reading_position_is_restored`, `reading_matrix_matches_the_shader`, `toggle_keeps_the_raster`, `reduced_motion_toggles_at_once`, `a_dead_worker_restarts_once`, `a_300_page_open_is_cheap`.
- [ ] Implement; `cargo check --manifest-path calcita/rust/Cargo.toml`, filtered tests. Commit `calcita-maintenance: Add the pages canvas of Calcita`.

### Chunk 7: bar, empty window, recents, drop

**Files:** `calcita/rust/src/{bar.rs,empty.rs,recents.rs,open.rs}`; spec §Windows is the checklist.

- [ ] Failing tests: `the_bar_has_the_named_controls_in_order`, `the_name_and_fit_hide_under_760`, `the_page_field_takes_the_grammar`, `toggles_follow_their_state`, `the_empty_page_lists_recents_up_to_six`, `a_recent_opens_at_its_page`, `the_row_menu_forgets_a_recent`, `a_dropped_pdf_opens_and_a_non_pdf_gives_the_notice`, `the_chooser_filters_pdf`, `a_dismissed_chooser_does_nothing`.
- [ ] Implement; checks; commit `calcita-maintenance: Add Calcita's bar, empty window and recents`.

### Chunk 8: search, selection, outline card, links

**Files:** `calcita/rust/src/{search.rs,selection.rs,outline.rs,links.rs}`; needs the pointer area (selection drag, link hover).

**Rules:** search worker streams hits (page order) from `PageText::find` in 2 ms slices per tick; card S2 with tally, `Enter`/`Shift+Enter`, `F3`/`Shift+F3` through `calcita_core::search::next_hit`, current hit scrolled into view; selection overlay and `Ctrl+C` through `AppCx::copy`; outline card on the base list with the page-following row; link hover cursor and click: internal scrolls, external asks (capsule) and opens through `xdg-open` on a worker.

- [ ] Failing tests: `ctrl_f_opens_the_card_without_moving_the_pages`, `hits_are_marked_and_the_current_is_in_view`, `enter_walks_round_the_ends`, `no_hit_marks_the_field`, `escape_closes_the_card`, `drag_selects_and_ctrl_c_copies`, `double_and_triple_click_pick_word_and_line`, `the_outline_row_follows_the_page`, `an_outline_click_goes_to_its_page`, `an_internal_link_scrolls`, `an_external_link_asks_first`, `a_non_web_scheme_is_never_offered`.
- [ ] Implement; checks; commit `calcita-maintenance: Add Calcita's search, selection, outline and links`.

### Chunk 9: edit mode and saving

**Files:** `calcita/rust/src/{edit.rs,tools.rs,save.rs,hidden.rs}`; `save.rs` carries `calcita/src/saving.rs` logic (copy while Qt builds, delete at chunk 14).

**Rules:** `Ctrl+E` toggles; edit set over `calcita_core::annot::edit::{Base, EditSet}` (read on a worker, lopdf; refused for `/Encrypt` and unparseable files with the core's text); the worker renders `view_copy(Some(&edits))` after each edit, invalidating that page's tiles; tools Seleccionar (pick, drag-move with a frame ghost, four handles resize, recolour, delete), Texto (click makes a box, editor card, `SetText`), Resaltar (selection line boxes → `edit::highlight`), Dibujar (live stroke overlay → `edit::ink`); swatches and three sizes; undo/redo/delete; E2 row and `"Guardar"` menu; `"Guardar ambas"`/`"Guardar solo la editada"` through `write::apply` + `atomic_file` + Trash exactly as `saving.rs`; on-disk change check on activation and before saving; `"Listo"` and window close ask `"Cambios sin guardar"` (modal: `"Descartar"`, `"Guardar solo la editada"`, `"Guardar ambas"`); reading mode off while editing.

- [ ] Failing tests: `edit_mode_refuses_encrypted_and_unparseable`, `a_click_with_texto_adds_a_box_and_opens_the_card`, `highlight_takes_the_selection_boxes`, `ink_commits_one_edit_on_release`, `drag_moves_with_a_ghost_and_commits_once`, `undo_redo_delete_follow_the_edit_set`, `the_page_is_rerendered_after_an_edit`, `save_both_lands_beside_and_moves_the_window`, `save_only_edited_trashes_the_original`, `a_changed_file_refuses_the_save`, `leaving_with_changes_asks`, `the_row_scrolls_when_narrow`.
- [ ] Implement; checks; commit `calcita-maintenance: Add Calcita's annotation editing and saving`.

### Chunk 10: forms and notes

**Files:** `calcita/rust/src/{forms.rs,note.rs}`.

**Rules:** widgets from `calcita_core::annot::form`; in edit mode a click on a text field or checkbox places a field control (single line) or the editor (multi-line) at the widget's rect scaled with the page; `Edit::Fill`; Tab/Shift+Tab in form order across pages (scrolls the field into view); Space toggles; Escape returns; read-only kinds show `ReadOnly::message_es` as a notice; refused characters show the core's text; notes: the text-box card editor wraps at the box width and commits on Escape or an outside click.

- [ ] Failing tests: `a_click_on_a_text_field_edits_it`, `tab_follows_the_form_order_across_pages`, `space_toggles_a_checkbox`, `a_multi_line_field_uses_the_editor`, `a_signature_says_why_it_is_not_filled`, `a_radio_is_shown_and_refused`, `fill_joins_the_undo_stack`, `a_note_wraps_at_the_box_width`, `a_character_outside_winansi_is_refused_with_the_text`.
- [ ] Implement; checks; commit `calcita-maintenance: Add Calcita's form filling and notes`.

### Chunk 11: document windows

**Files:** `calcita/rust/src/{windows.rs,password.rs,errors.rs}`, `app.rs`; needs Fluorita's window API on `main` (integrate `main` first).

**Rules:** `HashMap<WindowId, DocState>`; `open(path)`: reuse and `raise_window` when the path (pathkey) is open, else `open_window(SecondWindowSpec { size 900×760, min 480×320, input: Controls, .. })`, the password modal on `PasswordRequired`, the error card on `Damaged`; `window_view(id)` = `document_view`; `window_event`, `window_close_requested` (unsaved question), `window_closed` (record reading, free worker); `set_window_title(name)`; activation `Open` and drops route here; the main window stays the empty page and recents; recents touched on open and on close.

- [ ] Failing tests: `a_document_opens_in_a_window_of_its_own`, `the_second_open_raises`, `a_password_document_asks_then_opens`, `a_wrong_password_keeps_the_dialog`, `an_unreadable_file_shows_the_card`, `closing_with_changes_asks`, `closing_a_window_frees_its_worker`, `the_main_window_is_not_a_document`, `recents_record_page_zoom_and_mode_on_close`.
- [ ] Implement; checks; commit `calcita-maintenance: Open every PDF in a window of its own in the Rust Calcita`.

### Chunk 12: docs and run script

**Files:** `calcita/VALIDATION.md` rows `VAL-CAL-RUST-1` (open: chooser, drop, second launch, one window per document, password PDF, encrypted read-only), `-2` (reading: a real long PDF, zoom, fit, page field, restore position), `-3` (search, selection and copy into another app, outline, links), `-4` (dark reading and its look), `-5` (annotations: other programs' highlights, notes, drawings shown; edit, save both, save only edited), `-6` (a real form: fill and save; read in another viewer), `-7` (a scan, a CJK or exotic-font PDF: what renders); `calcita/STATUS.md`; `calcita/AGENTS.md` (the Rust build: `calcita-render` over hayro, no QtPdf; QtPdf rule holds for the Qt build until the switch); new `calcita/scripts/run-rust.sh` (release build of `calcita/rust`, installs `calcita-rust` and its desktop entry into `~/.local`, as `calcita/scripts/deploy-production.sh` does for Qt; the author runs it).

- [ ] Commit `calcita-maintenance: Add the validation rows and run script of Calcita in Rust`.

### Delivery CAL-RUST-1, once every chunk is done

- [ ] Integrate `main` (Fluorita on it); `cargo fmt`; `python3 scripts/session-checks.py calcita` and `... celestina` (run 1; more than 2 runs explained). Load < 8.
- [ ] `/simplify` (session, no subagents); `stop-slop` on docs; review `CAL-RUST-1.R` with `/code-review`, cap 2 rounds; evidence: models per chunk, rounds, defects, probe numbers re-run on the fixtures, **no smoke, no nest, no screenshots**, unseen on screen (the whole window set, page look, dark mode, text layer on real PDFs, portal chooser, drop, scale 1.5, a scan's feel); landing command. The author validates with `calcita-rust` installed by `calcita/scripts/run-rust.sh` beside the Qt build.

---

## Delivery CAL-RUST-2 (only on the author's word)

### Chunk 13: switch

**Files:** `git mv calcita/rust/* calcita/` over the removed Qt files (14 first if paths collide); package and binary `calcita`, app id and activation name `org.celestina.Calcita`; `calcita/org.celestina.Calcita.desktop` keeps `MimeType=application/pdf;`; `docs/projects.toml` (`kind`, `toolchains = ["rust"]`, `source_roots`, `production_inputs`, drop `frozen`); `calcita/scripts/*-production.sh`; `session-checks.py`, `check-lock-alignment.py`, `activation_contract.py`.

- [ ] Commit `calcita-maintenance: Make the Rust build the installed Calcita`.

### Chunk 14: Qt removal

**Files:** delete `calcita/{qml,cpp,build.rs}` and the Qt `src/`, `scripts/{smoke.sh,qml-tests.sh}`, `calcita/tests/qml`; drop `cxx`, `cxx-qt*`, QtPdf from run-time dependencies; remove `run-rust.sh`; `calcita/AGENTS.md`, `README.md`, `STATUS.md` rewritten; `celestina-rs/crates/calcita-core` keeps `lopdf` and drops nothing else.

- [ ] Commit `calcita-maintenance: Remove the Qt build of Calcita`.
- [ ] `cargo fmt`; `session-checks.py calcita`; `/simplify`; review `CAL-RUST-2.R` (cap 2); evidence (rollback: last Qt release artifact path; no smoke); landing command.

## Self-review (done)

- Spec coverage: Windows → 5, 7, 11; Pages canvas → 6; Text, search, selection, links, outline → 2, 3, 8; Annotations and forms → 4, 9, 10; Errors and passwords → 1, 11; docs → 12; switch → 13–14.
- Interfaces: `Document`, `PageText`, `OutlineItem`, `Link`, `view_copy`, `DocState`, `document_view` defined in 1–6 and used in 8–11.
- Landings: two, the second on the author's word; no smoke or nest anywhere; toolkit gaps (pointer area, window API) stop the session instead of being stubbed.
