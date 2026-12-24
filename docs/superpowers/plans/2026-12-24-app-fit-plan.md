# App Fit Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan chunk by chunk (no reviewer per chunk: the session reads each diff, and the final review is the only gate). Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** the Rust app windows get the window type ladder, roomy capsule buttons, one section-label geometry, one title rule, one full-height side list, pages that fill large windows, and the fixes the author approved, while the shell stays as it is, in one delivery.

**Architecture:** `celestina-paint` gains a window theme (`Theme::for_window`) with its own ladder, text weights, label tracking and control metrics; the app host builds it, the shell keeps `Theme::with_material`. `celestina-app` controls read their metrics from the theme and gain `section` and `RowState`. `celestina-app-kit` gains `page` (cards, welcome, graph height), a shared bar title and a dynamic side list with groups and a footer. Each app moves onto them and deletes its own copy.

**Tech Stack:** Rust (toolchains pinned per project), `celestina-tokens` generator (`celestina-style/scripts/gen-tokens.py`), cosmic-text 0.19 (`Attrs::letter_spacing`, em), taffy layout, `celestina-ui` views.

**Spec:** [`docs/superpowers/specs/2026-12-24-app-fit-design.md`](../specs/2026-12-24-app-fit-design.md) (D1–D9). Look reference: [`docs/evidence/2026-12-24-app-fit-preview.md`](../../evidence/2026-12-24-app-fit-preview.md), approved 2026-12-24.

**Before:** nothing. **After:** the SteamGridDB covers unit of Pirita.

## Global Constraints

- Repo `/home/toni/CODIGO/CELESTINA`. One delivery, one session, one worktree: `/home/toni/CODIGO/CELESTINA.worktrees/suite-FIT-1` (branch `unit/suite/FIT-1`, already open; it holds this plan, the spec and the preview evidence, uncommitted). Never edit the canonical checkout. Run `python3 scripts/agent-context.py PATH` and `code-map PATH` before an area, then `rg`.
- Ledger: one row in TRK-1 (`docs/plans/active/2026-11-25-cel-tracks-docs.md`), id `FIT-1`, prefix `suite:`, born `active`, evidence `docs/evidence/2026-12-DD-fit-1.md`. Commit subjects start `suite-maintenance:`. The landing is the author's: `python3 scripts/land-unit.py unit/suite/FIT-1 --kind maintenance --summary "..."`; the session never lands or pushes.
- Deliveries rule (root `AGENTS.md`, "Compile rules"): a chunk is a commit checked only with `cargo check -p <crate>` and `cargo test -p <crate> <filter>`. `cargo fmt` + `session-checks.py` for each project in "Battery" once, with every chunk done; `/simplify`; final review; no landing by the session. `CARGO_BUILD_JOBS=3`.
- No smoke, nest or screenshots unless the author asks (rule of 2026-12-17). The evidence lists what was not seen on screen.
- The shell (`celestina/src`), `celestina-lock`, `celestina-greeter`, polkit and keyring prompts render exactly as today. Only `Theme::for_window` carries new values. The test `shell_theme_is_unchanged` pins it.
- Values (spec D1), verbatim: window ladder mini 11, caption 12, rowSecondary 13, body 14, rowTitle 16, title 20, headerCollapsed 22, headerExpanded 30, display 34; weights body 500, title 600, label 650; label tracking 0.05 em; window capsule 36 high, padding 18, label = body; `sectionLabelInset` 16, `sectionLabelGapBelow` 8, `sectionGap` 24; `navGroupLabelAbove` 16, `navGroupLabelBelow` 4; `contentColumnMax` 760, `contentColumnsFrom` 1180, `contentColumnGap` 24; `sidebarWidth` 232; `welcomeWidth` 560, `welcomeWidthWide` 640, `welcomeWideFrom` 1600, `welcomeTopRatio` 0.22; `graphHeightRatio` 0.28, `graphHeightMin` 200, `graphHeightMax` 360.
- No new `unsafe`; no production `unwrap`, `expect`, `panic!`; no `#[allow]`. Every new source file starts with a header comment. Product copy only in each app's `copy.rs` (head `language-contract: product-copy`); the toolkit holds no product words. A refactor deletes the old path in the same chunk.
- Never run any app, the gallery or the shell against the real session. Never open Berilo. Never kill niri by name. No `git stash`.
- Crate size cap: `python3 scripts/check-crate-size.py`. `celestina-app` and `celestina-app-kit` are near it; put new kit code in `page.rs` and the nav entries in `nav.rs` only if under the cap, else in a new module of the kit.
- Subagent prompts start with "Responde en modo caveman: frases cortas, sin relleno"; they say what they did not do or could not verify; they run only `cargo check -p` and filtered tests; they read neither the landing contract nor the ledger and write no plans. Do not set `effort` on subagents.

## Review Focus

- Text scale `"larger"` (1.3) on the window ladder: title 26, a row of 40 grows with its text; nav items and buttons do not clip (`row_grows_with_larger_text`, FIT-1.2).
- A window resized across 1180 px of content: the page goes from one column to two without losing focus or the scroll position of the focused section (`cards_keep_order_across_the_split`, FIT-1.3).
- A nav whose titles overflow 216 px (`"Juegos Secundario de prueba"`): ellipsis, no wrap, badge still visible (`long_item_title_elides_and_keeps_badge`, FIT-1.3).
- The rail (window under 720): no group labels, footer becomes its icon button with a label, items keep Ctrl+n (`rail_hides_groups_and_keeps_shortcuts`, FIT-1.3).
- The shell's own buttons and section labels, polkit's prompt above all: unchanged sizes (`shell_theme_is_unchanged`, FIT-1.1; `shell_button_is_32_high`, FIT-1.2).

## Delivery → chunks

| Delivery | Chunks | Landings |
|---|---|---|
| FIT-1 · app fit across the suite | FIT-1.1 tokens and window theme; FIT-1.2 controls; FIT-1.3 kit page, bar title, nav; FIT-1.4 Cuprita, Magnetita, Hematita, Turmalina; FIT-1.5 Pirita; FIT-1.6 Fluorita, Grafita, Calcita, Siderita; FIT-1.7 DESIGN.md, gallery, Berilo and Selenita checks | 1 |

One delivery: FIT-1.2 and FIT-1.3 change signatures every app calls (`row`, `side_list`, the column helpers), so the toolkit cannot land without its callers. Total landings: 1.

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| FIT-1.1 | Sonnet 5.5 | high | text weights and tracking in the painter; the generator; the shell pin |
| FIT-1.2 | Sonnet 5.5 | medium | metrics from the theme; `RowState` with the compiler as checklist, each caller classified |
| FIT-1.3 | Sonnet 5.5 | high | new layout module and a dynamic nav API that two apps replace theirs with |
| FIT-1.4 | Sonnet 5.5 | medium | call sites, deleting two column helpers |
| FIT-1.5 | Sonnet 5.5 | medium | copy, the nav swap, covers, rows |
| FIT-1.6 | Sonnet 5.5 | medium | call sites; Siderita's bar is the largest edit |
| FIT-1.7 | Sonnet 5.5 | medium | docs and gallery |
| FIT-1.R | Opus 5.5 | high | `/code-review`, a different model from the implementers |

The session runs in Sonnet 5.5 at medium reasoning and delegates FIT-1.1 to 1.6 to Sonnet subagents. If a chunk fails twice, the session raises its reasoning before its model. The evidence records model, reasoning, review rounds (cap 2) and defects.

## Battery (once, every chunk done)

`cargo fmt` in each touched workspace, then `python3 scripts/session-checks.py <p>` for `celestina-style`, `celestina-rs`, `celestina`, `cuprita`, `magnetita`, `hematita`, `turmalina`, `pirita`, `fluorita`, `grafita`, `calcita`, `siderita`, `berilo`, `selenita`. Also `bash scripts/check-architecture-contract.sh`. The evidence records each project's last `run N`.

---

## Chunk FIT-1.1: tokens and window theme

**Files:** Modify `celestina-style/tokens.toml` (D1 keys), regenerate `celestina-rs/crates/celestina-tokens/src/generated.rs` with `python3 celestina-style/scripts/gen-tokens.py`; modify `celestina/crates/celestina-paint/src/theme.rs`, `text.rs` and their tests; `celestina/crates/celestina-app/src/host.rs` (`themed()` → `Theme::for_window`).

**Interfaces (produced, `celestina_paint`):**
- `Theme::for_window(m: &MaterialStyle) -> Theme`; `Theme::with_material` unchanged in output.
- `pub struct TextWeights { pub body: u16, pub title: u16, pub label: u16, pub label_tracking_em: f32 }`, field `Theme::weights`.
- `pub struct ControlMetrics { pub capsule_height: f32, pub button_padding: f32, pub button_text: f32 }`, field `Theme::control` (`button_text` follows the text scale with the ladder).
- `Weight::Label`: Geist at `weights.label` with `letter_spacing(weights.label_tracking_em)`; `Semibold` at `weights.title`; `Regular` at `weights.body`.

- [ ] **Step 1: Failing tests** (`theme.rs` tests): `shell_theme_is_unchanged` (`with_material(&MaterialStyle::default())`: type 10/11/12/13/15/17/20/30/34, weights 500/500/500, tracking 0.0, capsule 32, padding 14, `button_text` 12); `window_theme_has_the_window_ladder` (11/12/13/14/16/20/22/30/34, weights 500/600/650, tracking 0.05, capsule 36, padding 18, `button_text` 14); `window_ladder_follows_text_scale` (larger ⇒ body 18, title 26). `text.rs` test: `label_weight_sets_tracking` (the `Attrs` of a `Weight::Label` style carry `letter_spacing_opt == Some(LetterSpacing(0.05))` and weight 650 under the window weights).
- [ ] **Step 2:** Add the D1 keys with one-line comments; run the generator; if it rejects a nested `[type.window]`, use `[typeWindow]` (spec D1).
- [ ] **Step 3:** Implement. Pass `TextWeights` where `text_weight` reaches `attrs_for` today (`rg -n 'text_weight' celestina/crates`). Every exhaustive `match` on `Weight` gets an explicit arm.
- [ ] **Step 4:** `cargo check -p celestina-paint -p celestina-app -p celestina`, `cargo test -p celestina-paint theme`, `cargo test -p celestina-paint text`. Commit `suite-maintenance: Give app windows their own type ladder and text weights`.

## Chunk FIT-1.2: controls

**Files:** Modify `celestina/crates/celestina-app/src/controls/{button.rs,layout.rs,mod.rs}`, `button/tests.rs`, `layout/tests.rs`; every caller of `row` (`rg -n '\brow\(' --type rust -g '!target'`, about 35 files across the apps and `celestina/src`).

**Interfaces:**
- Consumes: `Theme::control`, `Weight::Label` (FIT-1.1).
- Produces (`celestina_app::controls`): `pub enum RowState { Control, Static, Disabled }`; `row(key: Key, children: Vec<View>, state: RowState, cx: &ViewCx<'_>) -> View`; `section(key: Key, label: &str, card: View, cx: &ViewCx<'_>) -> View` (label then card, `sectionGap` top margin unless it is the first child, which the caller marks by `controls::first_section(key, label, card, cx)`); `section_label` unchanged signature, new look.

- [ ] **Step 1: Failing tests:** `window_capsule_is_36_with_18_padding` (bench with window theme: node height 36, padding left/right 18, label size 14); `shell_button_is_32_high` (shell theme: 32, 14, 12); `cancel_has_a_plate_at_rest` (Cancel's rest ink alpha > 0, equals Normal's); `section_label_sits_at_the_row_text` (label padding-left 16, padding-bottom 8, `Weight::Label`); `section_spaces_24_from_the_previous` ; `static_row_is_full_ink_and_not_focusable` (opacity 1, not interactive, not focusable); `disabled_row_is_dimmed` (opacity `DISABLED_CONTENT`); `row_grows_with_larger_text` (text scale 1.3: row height ≥ its two text lines, never clipped).
- [ ] **Step 2:** Implement. Classify every `row(.., false, ..)` caller: a row that holds a live control or is information is `Static`; one whose action is off is `Disabled`. List the classification in the commit body (one line per caller).
- [ ] **Step 3:** `cargo check` for `celestina-app` and each caller's crate; `cargo test -p celestina-app button`, `cargo test -p celestina-app layout`. Commit `suite-maintenance: Size capsule buttons and section labels from the window theme`.

## Chunk FIT-1.3: kit page, bar title and nav

**Files:** Create `celestina/crates/celestina-app-kit/src/page.rs` and `page/tests.rs`; modify `topbar.rs`, `nav.rs` (and its tests), `lib.rs`.

**Interfaces:**
- Consumes: FIT-1.1 tokens, FIT-1.2 `section`.
- Produces (`celestina_app_kit`):
  - `page::content_start(window_width: f32) -> f32` = `nav::width(nav::mode(w)) + spacing::LG`.
  - `page::cards(prefix: &str, content_width: f32, sections: Vec<(View, usize)>) -> View`.
  - `page::welcome(theme: &Theme, prefix: &str, window: (f32, f32), title: &str, lead: &str, actions: Vec<View>, below: Option<View>) -> View`.
  - `page::graph_height(width: f32) -> f32`.
  - `topbar::title(theme: &Theme, prefix: &str, title: &str, trailing: Option<View>) -> View` (the old private `heading`, public; `top_bar`/`title_bar` call it).
  - `nav::NavEntry<'a> { Item { icon: &'static str, title: &'a str, badge: u32 }, Group(&'a str) }`; `nav::side_list_entries(theme: &Theme, prefix: &str, entries: &[NavEntry<'_>], current: usize, window_width: f32, footer: Option<View>) -> View` (`current` indexes items only); `nav::item_index_of(prefix, entries, key) -> Option<usize>`; `side_list`/`side_list_with_badges` wrap it. `nav::group_label(theme, key, text) -> View` public for Siderita.

- [ ] **Step 1: Failing tests:** `one_column_below_1180` (content 1179: one column, width ≤ 760, x = content start); `two_columns_from_1180` (2320: two columns of 760, gap 24, total 1544); `cards_keep_order_across_the_split` (sections A3,B2,C8 ⇒ left [A,B], right [C]; ties go left); `welcome_is_560_at_22_percent` (window 1200×900 ⇒ width 560, top 0.22×body height, centred); `welcome_widens_from_1600` (640); `graph_height_clamps` (500→200, 1000→280, 2000→360); `bar_title_is_left_after_the_list` (title x = 232 + 16 in list mode, size 20, Semibold, not upper-cased); `groups_are_skipped_by_keys_and_shortcuts`; `long_item_title_elides_and_keeps_badge`; `footer_sits_inside_the_card_at_its_foot`; `rail_hides_groups_and_keeps_shortcuts`; `nav_card_is_full_height` (plate height = body height − window margin).
- [ ] **Step 2:** Implement. The two-column split: prefix sums of row counts, choose the index minimising |left − right|, ties left. Item titles elide with `celestina_ui::fit_end`.
- [ ] **Step 3:** `cargo check -p celestina-app-kit -p celestina-app`, `cargo test -p celestina-app-kit page`, `cargo test -p celestina-app-kit nav`, `cargo test -p celestina-app-kit topbar`, `python3 scripts/check-crate-size.py`. Commit `suite-maintenance: Add page kinds, the shared bar title and nav groups to the app kit`.

## Chunk FIT-1.4: Cuprita, Magnetita, Hematita, Turmalina

**Files:** `cuprita/src/{app.rs,column.rs (delete),tests.rs}`; `magnetita/src/{app.rs,section.rs,copy.rs,tests.rs}`; `hematita/src/performance/mod.rs` (graph and detail) and tests; `turmalina/src/{app.rs,side.rs,pages/empty.rs,copy.rs,tests.rs}`.

**Interfaces:** consumes FIT-1.2 and FIT-1.3 as named above.

- [ ] **Step 1: Failing tests:** Cuprita `page_starts_at_the_title_line` and the existing column tests rewritten onto `page::cards` (two columns at 2560); Magnetita `service_state_is_in_the_bar` (bar `status_line` text = `copy::SERVICE_UNAVAILABLE`, no bottom pill node), `nav_is_full_height`; Hematita `graph_is_bounded` (2000 px wide ⇒ 360 high), `details_are_rows_in_two_columns`; Turmalina `title_is_the_section` (bar title ≠ app name), `add_device_is_the_nav_footer`, `unavailable_uses_welcome`.
- [ ] **Step 2:** Implement, deleting `cuprita/src/column.rs` and `magnetita/src/app.rs` `column_width` and every use.
- [ ] **Step 3:** `cargo check` and filtered tests per crate (`page`, `bar`, `graph`, `nav`). Commit `suite-maintenance: Move Cuprita, Magnetita, Hematita and Turmalina onto the shared page kinds`.

## Chunk FIT-1.5: Pirita

**Files:** `pirita/src/copy.rs`, `pirita/src/app/{nav.rs (delete or reduce to entries),mod.rs,library.rs,ui.rs,bottle.rs,deps.rs,tests.rs}`, `pirita/src/console/*` where copy changes; tests asserting copy.

- [ ] **Step 1: Failing tests:** `no_bottle_in_copy` (no `copy` constant or format result contains `"botella"` or `"BOTELLA"`, case-insensitive; `"Bottles"` only in import strings); `import_button_counts_environments` (`"Importar 3 entornos"`, `"Importar 1 entorno"`); `cover_without_art_shows_only_the_glyph` (no text child under `pirita-tile-cover`); `tile_name_elides` (a 40-char name is cut with `…` to the tile width); `folders_row_is_live` (opacity 1, `"Cambiar"` enabled); `deps_action_is_in_the_card` (no button under `pirita-bottle-deps-head`; the summary row ends with `"Instalar"`); `deps_off_says_why` (with `tools_ready = false`, the row's second line is the reason copy and the button is disabled); `nav_uses_the_shared_list` (root key from `nav::root_key("pirita")`, groups `"ENTORNOS"` and the tools group, footer `"Añadir programa"`).
- [ ] **Step 2:** Implement spec D8. Rust identifiers and persisted fields keep `"bottle"`.
- [ ] **Step 3:** `cargo check -p pirita`, `cargo test -p pirita copy`, `cargo test -p pirita library`, `cargo test -p pirita bottle`, `cargo test -p pirita nav`. Commit `suite-maintenance: Name Pirita's prefixes environments and fix its covers and live rows`.

## Chunk FIT-1.6: Fluorita, Grafita, Calcita, Siderita

**Files:** `fluorita/src/{topbar.rs,library*.rs,copy.rs}` (album heading: `rg -n 'album' fluorita/src`); `grafita/src/{topbar.rs, empty view (rg -n 'LEAD' grafita/src), copy.rs}`; `calcita/src/{empty.rs,bar.rs,copy.rs}`; `siderita/src/window/{heading.rs,side.rs,views.rs}` and the path field (`rg -n 'crumb' siderita/src`).

- [ ] **Step 1: Failing tests:** Fluorita `nav_is_the_shared_list_with_counts`, `add_folder_is_the_nav_footer`, `album_heading_is_a_section`; Grafita `welcome_has_title_lead_and_two_actions`; Calcita `open_button_is_not_stretched` (width < block width), `bar_title_is_the_document`; Siderita `title_is_in_the_bar` (no upper-case heading node; bar title `"Inicio"`, status the item count), `sidebar_uses_shared_metrics` (width 232, group label view from `nav::group_label`), `crumbs_start_left`.
- [ ] **Step 2:** Implement spec D5–D7 rows for these apps; delete each app's own title style.
- [ ] **Step 3:** `cargo check` per crate, filtered tests (`nav`, `welcome`, `bar`, `heading`). Commit `suite-maintenance: Move Fluorita, Grafita, Calcita and Siderita onto the shared bar, nav and welcome`.

## Chunk FIT-1.7: DESIGN.md, gallery, Berilo and Selenita

**Files:** `celestina-style/DESIGN.md` (D9); `celestina/crates/celestina-gallery/src/*` (window ladder, capsule states, section, nav entries, page kinds); `berilo/`, `selenita/` only if they fail to compile or test.

- [ ] **Step 1:** Write D9 into DESIGN.md (§5.4 two ladders, §6.2 rows, top bar row, page kinds, Siderita's difference). Run `stop-slop` over the new prose.
- [ ] **Step 2:** Gallery sections; `cargo check -p celestina-gallery`.
- [ ] **Step 3:** `cargo check -p berilo -p selenita`, `cargo test -p berilo ui`, `cargo test -p selenita` filtered to view tests; fix only what the window ladder breaks. Commit `suite-maintenance: Document the window ladder and page kinds`.

## Closing (session)

- [ ] Ledger row, evidence file (model, reasoning, rounds, defects, battery runs, `"sin smoke ni nido: nada de esto se ha visto en pantalla"`), `VALIDATION.md` rows per app for the author's visual check.
- [ ] Battery once; `/simplify` in the session; `FIT-1.R` with `/code-review` on Opus 5.5 high; at most 2 rounds.
- [ ] Hand the branch to the author for `land-unit.py`; never land or push.
