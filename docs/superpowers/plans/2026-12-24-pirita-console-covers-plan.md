# Pirita Console, Glyphs, Covers and Footer Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan chunk by chunk. There is no reviewer per chunk: the session reads each diff, and the final review is the only gate. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** a console mode that fits any window, pad glyphs for the device in use, SteamGridDB covers with `"Cambiar portada"`, and footer labels that end in `"…"`, in one delivery.

**Architecture:** `console/view.rs` derives `ConsoleMetrics` from the window size. The pad reader reports its vendor, and the hints follow the last device touched. `pirita-io` talks to SteamGridDB through the host `curl`, with the key on stdin. A Pirita worker fills covers in the background, and a dialog lets the person choose. `celestina-app` gains `controls::footer_button`.

**Tech Stack:** Rust, evdev 0.13.2 (`Device::input_id`), host `curl`, `serde_json`, `celestina-image`, the `celestina-app` portal chooser (`cx.choose_open`).

**Spec:** [`docs/superpowers/specs/2026-12-24-pirita-console-covers-design.md`](../specs/2026-12-24-pirita-console-covers-design.md) (D1–D5). Look reference: [`docs/evidence/2026-12-24-pirita-console-covers-preview.md`](../../evidence/2026-12-24-pirita-console-covers-preview.md), approved 2026-12-24.

**Before:** FIT-2 ([plan](2026-12-24-app-fit-2-plan.md)), whose `testing::fit` and Pirita page changes this builds on. **After:** nothing.

## Global Constraints

- Repo `/home/toni/CODIGO/CELESTINA`. One delivery, one session, one worktree. If FIT-2 has landed, open it with `scripts/worktree.sh open suite PIR-4`; if not, stack it with `--from unit/suite/FIT-2` (`docs/standards/traps.md`, stacked units). Never edit the canonical checkout.
- Ledger: one row in TRK-1, id `PIR-4`, prefix `suite:` (the footer touches Turmalina and Fluorita too), born `active`, evidence `docs/evidence/2026-12-DD-pir-4.md`. Commit subjects start `suite-maintenance:`. The landing: `python3 scripts/land-unit.py unit/suite/PIR-4 --kind maintenance --summary "..."`. The session lands it if the author has asked by then; otherwise it gives the author the command.
- Compile rules as in FIT-2: chunks run `cargo check -p` and filtered tests. The battery, `/simplify` and the final review run once. `CARGO_BUILD_JOBS=3`.
- **The API key:** never ask for it, never print it, never put it in argv, a URL, a log, an error's `Display`, a test fixture or a commit. Fixtures use the literal `test-key`. No test reaches the network.
- No smoke, nest or screenshots unless the author asks. Never run Pirita against the real session; never inject input; never kill niri by name; no `git stash`.
- Values (spec), verbatim: `k = max(0.72, min(1, H/1440, W/2560·1.25))`; `M = round(clamp(W·0.0375, 40, 96))`; top bar `round(clamp(H·0.033, 24, 48))`; title ≥ 63, hints ≥ 17; art ≥ 300 tall and text column ≥ 900k. Sony vendor `0x054c`. Glyph 52 px, key chip 44 px. Requests: 15 s, 1 MiB JSON, 8 MiB image, 1 request/s, `dimensions=600x900&types=static&nsfw=false&humor=false&epilepsy=false`; missing memory 30 days; fade 200 ms.
- Copy only in `pirita/src/copy.rs` (product copy, Spanish), verbatim from spec D3.
- No new `unsafe`, no production `unwrap`/`expect`/`panic!`, no `#[allow]`. New files get a header comment. Each new dependency line justifies itself. Crate size cap: `python3 scripts/check-crate-size.py`. If `pirita` is near it, the worker's IO stays in `pirita-io`.
- Subagent prompts follow FIT-2's rules (caveman opener; checks only; say what was not verified; no landing contract, ledger, plans or stash; no `effort`).

## Review Focus

- The key file is edited while a batch runs: the next batch reads the new key, and a `Rejected` state clears when the mtime changes. Test: `new_key_file_clears_rejected` (PIR-4.4).
- A program is renamed after a search found nothing: the 30-day memory is keyed by program id, so it is not searched again until the 30 days pass. That is the spec's call 2, and the test pins it: `missing_memory_is_per_program` (PIR-4.4).
- Two pads, a DualSense and a generic one, alternate presses: the bar follows the last one, with one fade per change. Test: `hints_follow_the_last_pad` (PIR-4.2).
- A program name with `/`, `?`, `#` or spaces, such as `"Half-Life 2: Episode One / Two"`, is one encoded path segment. Test: `search_term_is_one_segment` (PIR-4.3).
- A grid whose image is a 9000×9000 PNG under 8 MiB: `celestina-image` refuses it, the program keeps its placeholder, and no retry storm follows (it counts as a miss for this run, not for 30 days). Test: `oversized_image_is_refused_once` (PIR-4.4).

## Delivery → chunks

| Delivery | Chunks | Landings |
|---|---|---|
| PIR-4 · Pirita console, glyphs, covers, footer | PIR-4.1 console layout and section 5; PIR-4.2 pad vendor, glyphs and hints; PIR-4.3 SteamGridDB IO and `cover_origin`; PIR-4.4 the cover worker and `"Cambiar portada"`; PIR-4.5 `footer_button` in three apps; PIR-4.6 the library filter menu button below 800 px | 1 |

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| PIR-4.1 | Sonnet 5.5 | medium | arithmetic layout with tests at three sizes |
| PIR-4.2 | Sonnet 5.5 | medium | a reader signature change, icons, a fade |
| PIR-4.3 | Sonnet 5.5 | high | hostile input, a secret kept out of argv, bounded IO |
| PIR-4.4 | Sonnet 5.5 | high | a background worker with state, persistence, a dialog with six states |
| PIR-4.5 | Sonnet 5.5 | medium | one control, three call sites |
| PIR-4.6 | Sonnet 5.5 | medium | a defect fix with one test and an existing menu mechanism |
| PIR-4.R | Opus 5.5 | high | `/code-review` (different model), with the key handling read first |

The session runs in Sonnet 5.5 at medium and delegates every chunk. The evidence records model, reasoning, review rounds (cap 2) and defects.

## Battery (once, every chunk done)

`cargo fmt`, then `python3 scripts/session-checks.py` for `pirita`, `celestina-rs`, `celestina`, `turmalina`, `fluorita` and `celestina-style`, plus `bash scripts/check-architecture-contract.sh`.

---

## Chunk PIR-4.1: console layout and section 5

**Files:** `pirita/src/console/{view.rs,tests.rs}`, `pirita/src/copy.rs` (drop `CONSOLE_PAD_NOTE`), `pirita/src/app/tests.rs`.

**Interfaces (produced, `pirita::console::view`):** `pub struct ConsoleMetrics { pub k: f32, pub margin: f32, pub top: f32, pub cards: bool, pub art: Option<(f32, f32)> }` and `pub fn metrics(size: (f32, f32)) -> ConsoleMetrics`.

- [ ] **Step 1: Failing tests.** `metrics_at_2560_are_today` (k 1, margin 96, top 48, cards true, art `(480, 720)`). `metrics_floor_at_0_72` (1280×800: k 0.72, margin 48). `console_pieces_never_overlap` (at 1280×800, 1899×1068 and 2560×1440, the rects of the tile row, title, meta, actions, cards when shown, art when shown, and hints are pairwise disjoint and inside the window). `cards_drop_and_meta_takes_played_time` (at 1280×800 there is no card node, and the meta line contains `copy::NEVER_PLAYED` or the played time). `every_icon_pirita_asks_for_exists` (scan `pirita/src/**/*.rs` for `view::icon(` and `button_with_icon(` string names, and check each one against `../celestina-style/icons/<name>.svg`). Also add the console view and the game centre to FIT-2's `every_page_fits`.
- [ ] **Step 2:** Implement spec D1 and D5. `"Gestionar"` uses `view-grid`.
- [ ] **Step 3:** `cargo check -p pirita`, then `cargo test -p pirita console`, `cargo test -p pirita every_icon`, `cargo test -p pirita every_page_fits`. Commit `suite-maintenance: Fit Pirita's console mode to any window`.

## Chunk PIR-4.2: pad vendor, glyphs and hints

**Files:** `pirita/src/pad/{devices.rs,mod.rs,map.rs}`; `pirita/src/console/view.rs` `hints`; `pirita/src/run/centre.rs` `hints`; `pirita/src/app/mod.rs` (`last_input`); `celestina-style/icons/pad-*.svg`, `celestina-style/icons/LICENSE-kenney.txt`; `celestina-style/README.md` (the vendored sets row). Semantic icons resolve by file name from the icon folders (`celestina-paint/src/icon.rs` `semantic_path`), so no list registers them. Check that the style deploy installs every `*.svg` in the folder.

**Interfaces:**
- Produces `pub enum PadKind { Sony, Generic }`, `pub fn kind_of(vendor: u16) -> PadKind`, `pad::spawn(post: impl Fn(PadKind, PadEvent) -> bool + Send + 'static) -> PadHandle`, and `pub enum InputDevice { Keys, Pad(PadKind) }`.
- Glyph source: Kenney Input Prompts 1.5a. The 10 SVGs and `License.txt` are already in `/home/toni/CODIGO/previews/2026-12-24-pir-4/pad/`. If that folder is gone, download the pack from `https://kenney.nl/assets/input-prompts`; the file names are in spec D2.

- [ ] **Step 1: Failing tests.** `sony_vendor_is_sony` (`kind_of(0x054c) == Sony`, `kind_of(0x045e) == Generic`). `hints_show_sony_glyphs` (with `Pad(Sony)`, the hint row's icon names are `pad-dpad-lr`, `pad-cross`, `pad-options`, `pad-circle` in that order, with the labels Mover, Jugar, Opciones, Salir del modo consola). `hints_show_generic_glyphs` (`pad-south`/`-mark`, `pad-menu`, `pad-east`/`-mark`). `hints_show_keys` (`Keys`: today's chips; no `CONSOLE_PAD_NOTE`). `hints_follow_the_last_pad` (Sony, then Generic, then a key: three changes, each starting one 200 ms fade). `centre_hints_use_the_glyphs` (Mover, Elegir, Seguir jugando). `pad_icons_exist` (each `pad-*` name resolves).
- [ ] **Step 2:** Copy the glyphs. White fills become the plain file. Each red path goes to a `-mark` file, drawn over the plain one tinted `Role::Accent`. Add `LICENSE-kenney.txt` (the pack's `License.txt`, plus a first line naming the pack and its version).
- [ ] **Step 3:** Implement spec D2.
- [ ] **Step 4:** `cargo check -p pirita`, then `cargo test -p pirita pad` and `cargo test -p pirita hints`. Commit `suite-maintenance: Show the glyphs of the pad in use in Pirita's console hints`.

## Chunk PIR-4.3: SteamGridDB IO and cover origin

**Files:** create `celestina-rs/crates/pirita-io/src/steamgriddb.rs` and `tests/fixtures/steamgriddb/*.json` (recorded shapes, written from the API documentation, with the key `test-key`); modify `pirita-io/src/{lib.rs,paths.rs}` (`Dirs::steamgriddb`), `pirita-io/Cargo.toml` (`serde_json` with its justification); `celestina-rs/crates/pirita-core/src/program.rs` (`cover_origin`, `CoverOrigin`) and its tests.

**Interfaces (produced, `pirita_io::steamgriddb`):**
- `pub struct ApiKey(String)`, with a `Debug` that prints `ApiKey(…)`; `pub fn read_key(path: &Path) -> Option<ApiKey>` (4 KiB cap; empty means `None`).
- `pub struct GameHit { pub id: u64, pub name: String }`; `pub struct Grid { pub id: u64, pub url: String, pub thumb: String, pub score: i64 }`.
- `pub fn search(curl: &Path, key: &ApiKey, term: &str) -> Result<Vec<GameHit>, SgdbError>`; `pub fn grids(curl: &Path, key: &ApiKey, game: u64) -> Result<Vec<Grid>, SgdbError>` (sorted by score, descending, stable).
- `pub enum SgdbError { NoKey, Rejected, Offline, NotFound, TooLarge, Malformed(String), Io(..) }`. Its `Display` never includes the key.
- `pub fn curl_config(key: &ApiKey) -> String` (what goes on stdin) and `pub fn curl_args(url: &str) -> Vec<OsString>` (what goes in argv), split out so they can be tested; `pub fn search_term(name: &str) -> String` (spec D3 clean-up).
- `pirita_core::program::CoverOrigin { Imported, SteamGridDb { grid: u64 }, Chosen }`; `Program.cover_origin: Option<CoverOrigin>`.

- [ ] **Step 1: Failing tests.** `key_is_never_in_argv` (`curl_args(..)` contains no `test-key`; `curl_config` contains `Authorization: Bearer test-key`). `read_key_caps_and_trims` (a 5 KiB file gives `None`; a `api_key = ""` file gives `None`). `search_term_is_one_segment` (`"Half-Life 2: Episode One / Two"` encodes to one segment with `%2F`, `%3A` and `%20`). `search_term_is_cleaned` (`"Victoria 3 Launcher"` → `"Victoria 3"`; `"Foo (x64)™"` → `"Foo"`). `parses_search_fixture`, `parses_grids_fixture_sorted_by_score`. `rejects_non_steamgriddb_image_hosts` (`http://…` and `https://evil.example/…` are refused before any curl call). `status_401_is_rejected`, `resolve_failure_is_offline` (with a fake curl: an executable script the test writes to a temp dir, printing a canned body and status). `old_catalogue_loads_without_cover_origin` (a catalogue without the field round-trips, and the field is not written when `None`).
- [ ] **Step 2:** Implement spec D3 IO. Confirm the endpoint paths and JSON fields against the SteamGridDB API v2 documentation first. If they differ from the spec, follow the documentation and note it in the commit body.
- [ ] **Step 3:** `cargo check -p pirita-io -p pirita-core -p pirita`, then `cargo test -p pirita-io steamgriddb` and `cargo test -p pirita-core program`. Commit `suite-maintenance: Add SteamGridDB search and grids to Pirita's IO`.

## Chunk PIR-4.4: the cover worker and `"Cambiar portada"`

**Files:** create `pirita/src/app/cover_fetch.rs` (the worker: queue, pacing, memory) and `pirita/src/app/cover_dialog.rs`; modify `pirita/src/app/{mod.rs,program.rs,library.rs,covers.rs,state.rs,tests.rs}`, `pirita/src/copy.rs`.

**Interfaces:**
- Consumes PIR-4.3's API.
- Produces `pub enum CoverJob { Auto(ProgramId), Search { program: ProgramId, term: String } }` and `pub enum CoverResult { Found { program, path, grid }, Choices { program, grids: Vec<Grid> }, Missing(ProgramId), Failed { program: ProgramId, error: SgdbError } }`. They are posted through the app's existing `Delivery<Message>`. Also `pub fn missing_recently(memory: &Missing, id: &ProgramId, today: Date) -> bool`.

- [ ] **Step 1: Failing tests** (with a fake IO behind a trait the worker takes, never the network). `auto_fills_programs_without_cover` (three programs, one with a cover and one `Chosen`: exactly one search). `paces_one_per_second` (with the fake clock, five jobs take ≥ 4 s). `chosen_is_never_replaced`. `missing_memory_lasts_30_days` and `missing_memory_is_per_program`. `rejected_stops_until_mtime_changes` and `new_key_file_clears_rejected`. `offline_keeps_the_queue`. `oversized_image_is_refused_once`. `cover_arrives_without_moving_the_name` (the tile's name rect is the same before and after the cover is set; the cover node fades in over 200 ms). Dialog: `dialog_is_xwide_with_the_name_prefilled`; `dialog_states_show_their_copy` (Searching, NoKey, Offline, NotFound, Rejected each show the spec's copy; `"Elegir archivo…"` enabled in all of them); `use_this_is_disabled_until_a_choice`; `remove_cover_marks_chosen`; `choose_file_copies_and_marks_chosen` (fake chooser result; the file is copied under `Dirs.art`, not linked). Add the dialog in every state to `every_page_fits`.
- [ ] **Step 2:** Implement spec D3 (worker, persistence, arrival fade, dialog). Wire `"Más acciones"` → `"Cambiar portada"`, and pressing the program page's cover, to open it.
- [ ] **Step 3:** `cargo check -p pirita`, then `cargo test -p pirita cover`, `cargo test -p pirita every_page_fits`, and `python3 scripts/check-crate-size.py`. Commit `suite-maintenance: Fetch Pirita's covers from SteamGridDB and let the person change them`.

## Chunk PIR-4.5: footer ellipsis

**Files:** `celestina/crates/celestina-app/src/controls/{button.rs,mod.rs}` and `button/tests.rs`; `pirita/src/app/nav.rs`; Turmalina's and Fluorita's nav footers (`rg -n 'footer' turmalina/src fluorita/src`).

**Interfaces (produced):** `celestina_app::controls::button_within(key: Key, icon: Option<&'static str>, label: &str, kind: ButtonKind, enabled: bool, max_width: f32, cx: &ViewCx<'_>) -> View` and `controls::footer_button(key: Key, icon: &'static str, label: &str, cx: &ViewCx<'_>) -> View`.

- [ ] **Step 1: Failing tests.** `footer_label_elides_at_larger_text` (text scale 1.3, label `"Añadir carpeta de música…"`: the visible text ends with `…`, the capsule's accessible name is the whole label, and the capsule width ≤ `nav::footer_room()`). `short_footer_label_is_whole`. `capped_button_elides` (`button_within` at max 120 with `"Buscar versiones nuevas"`: ends in `…`, width ≤ 120). Per app, `nav_footer_elides` (Pirita `"Añadir programa"`, Turmalina `"Añadir dispositivo"`, Fluorita `"Añadir carpeta…"`, all at 1.3).
- [ ] **Step 2:** Implement spec D4, fix `capsule`'s doc comment, and move every app that cuts a button label with `ellipsize` itself onto `button_within`.
- [ ] **Step 3:** `cargo check -p celestina-app -p pirita -p turmalina -p fluorita`, then the filtered tests. Commit `suite-maintenance: End footer labels that do not fit with an ellipsis`.

## Chunk PIR-4.6: the library filter below 800 px (added 2026-12-24)

**Why:** FIT-2 (`19337efa`) dropped the segmented filter from the bar when the area is under `FILTER_MIN_AREA` (800 px), and nothing replaced it: at 720 px wide the library could not be filtered. The author chose, among three variants, a filter button beside the search field that opens a menu (2026-12-24).

**Files:** `pirita/src/app/{library.rs,mod.rs,tests.rs}`, `pirita/src/copy.rs`.

- [ ] **Step 1:** failing test `filter_stays_reachable_below_800` (no button at 1400 px; at 900 px the button named `copy::FILTER` exists and its menu offers the three filters; choosing one sets the filter).
- [ ] **Step 2:** the button and the menu through `open_menu` / `Pick::Filter`, with the active filter marked.
- [ ] **Step 3:** `cargo test -p pirita filter_stays` and `every_page_fits`. Commit.

## Closing (session)

- [ ] Ledger row. Evidence (model, reasoning, rounds, defects with `Class` lines, battery runs, "sin smoke ni nido: nada de esto se ha visto en pantalla"). `VALIDATION.md` rows:
  - console mode at three window sizes (maximized, half width, 1280×800);
  - the DualSense glyphs with the author's pad, and a generic pad if there is one;
  - the bar switching between keys and pad;
  - the covers filling in with the author's key in `~/.config/pirita/steamgriddb.toml`;
  - `"Cambiar portada"` search, own file and remove;
  - no-key and offline behaviour;
  - footer labels at `"Muy grande"` in Pirita, Turmalina and Fluorita;
  - the library filter menu button below 800 px.
- [ ] Battery once; `/simplify`; `PIR-4.R` with `/code-review` on Opus 5.5 high, reading the key handling first; at most 2 rounds.
- [ ] Land, or give the author the `land-unit.py` command.
