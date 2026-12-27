# Design coherence: implementation plan (COH-1)

Date 2026-12-26. Approved by the author 2026-12-26, model table and the lock change of H1 included. Repo `/home/toni/CODIGO/CELESTINA`. Base when written: main `9e68ebf7`.

- Spec, approved: `docs/superpowers/specs/2026-12-26-coherencia-diseno-design.md` ("Spec").
- Audit, file and line per finding: `/home/toni/CODIGO/docs/estudios/2026-12-26-auditoria-diseno-tokens-layout.md` ("Audit"). Its lines are from `9e68ebf7`; after a merge, find them by symbol.
- Approved previews: `/home/toni/CODIGO/docs/planes/2026-12-26-diseno-preview/{src,piezas,ajustes}.html`. They are the visual reference. Choice for selection: B, accent wash. The rest: A.
- With the first code commit, this plan and the spec move to `docs/superpowers/plans/` and `docs/superpowers/specs/`.

## 1. Unit

| Field | Value |
|---|---|
| Unit | `COH-1`, suite; row in `docs/plans/active/2026-11-25-cel-tracks-docs.md`, status `active`, evidence linked |
| Worktree | `scripts/worktree.sh open suite COH-1` → `/home/toni/CODIGO/CELESTINA.worktrees/suite-COH-1`, branch `unit/suite/COH-1` |
| Chunk commit | `suite-maintenance: <imperative verb> …`; check with `echo <path> \| python3 scripts/commit_scope.py --check "<subject>"` |
| Tier | critical (lock, `scripts/`), at most 3 review rounds |
| Versions | none change (suite maintenance) |

### Delivery → chunks

One delivery, one code landing.

| Delivery | Chunks |
|---|---|
| COH-1 | A1–A2 engine · B1–B3 metrics, settings, theme · C1–C3 components · D1–D2 Cuprita and reach · E0–E4 first apps · F1–F7 other apps · G1–G4 shell · H1 lock · H2 greeter · I1–I2 portals · J1 guard · K1 barita · J2 guard on, `DESIGN.md` |

### Order and parallel groups

`A1 → A2 → B1 → B2 → B3 → C1 → C2 → C3 → D1 → D2`, in sequence. Then:

| Group | May run together | Why it is safe |
|---|---|---|
| P1 | E0→E3, E1, E2, E4 | one app folder each |
| P2 | F1, F2, F3, F4, F5, F6, F7 | one app folder each |
| P3 | G1→G2→G3→G4, H1, H2 | G in sequence (shared shell files); H1 owns `celestina/src/lock/` and `celestina/crates/celestina-lock*` and the one new file in `celestina-tokens`; H2 owns the greeter crate |
| P4 | I1, I2, J1 | I1 after E2 (siderita), I2 after F7 (selenita), J1 only `scripts/` |
| last | K1, then J2 | K1 needs BAR-5 on main; J2 needs every chunk |

- At most **two** subagents compile at once, `jobs = 3`. Each parallel subagent has its own worktree and branch cut from the unit branch; the session cherry-picks the result.
- Shared files (`celestina/crates/**`, `celestina-rs/crates/celestina-{tokens,settings}`, `celestina-style/`, `docs/`) belong to the session after C3. An app chunk that needs a toolkit change stops and reports it.

### Models

Heuristic estimate, not a measurement.

| Chunk | Model | Reasoning | Why |
|---|---|---|---|
| A1 | Opus 5.5 | medium | layout measure and cache, every surface depends on it |
| A2, B1, B2, B3 | Sonnet 5.5 | medium | determined by tables below |
| C1, C2, C3 | Sonnet 5.5 | medium | components with tests |
| D1, D2 | Sonnet 5.5 | medium | normal implementation |
| E0 | Haiku 5.5 | medium | mechanical move, supervised |
| E1–E4 | Sonnet 5.5 | medium | many files, no open design |
| F1–F7 | Sonnet 5.5 | medium | same; the `spacing::X` → `cx.theme.spacing.x` rename pass inside each may go to Haiku 5.5, supervised |
| G1–G4 | Sonnet 5.5 | medium | large but determined |
| H1 | Opus 5.5 | high | lock, sensitive |
| H2, I1, J1, J2, K1 | Sonnet 5.5 | medium | normal |
| I2 | Sonnet 5.5 | high | screen-share consent |
| Final review | Opus 5.5 for Sonnet and Haiku chunks; Sonnet 5.5 for A1 and H1 | high | never the implementer's model; one round, two scopes |

## 2. Rules for every chunk

1. Per chunk: `cargo check -p <crate>` and `cargo test -p <crate> <filter>`. No clippy, full tests, smoke, nest or captures. No landing, no reviewer.
2. **Normal density with roundness 1.0 keeps today's pixels.** Only a rule of §3 may change them. A layout test whose number changes at Normal is a defect unless the chunk says so.
3. Metrics come from `cx.theme` (`theme.spacing.md`, `theme.metrics.*`), never from `celestina_tokens::spacing::*`, `radius::*` or the density-bound `size::*` / `control::*`. Icons, fixed widths, hairlines and switches keep their constants.
4. Text: paths and file names cut in the middle, other single lines at the end, prose wraps. No width estimated from a letter count. Delete `GLYPH_EM`, `GLYPH_SHARE`, `chip_width`, `note_height` and their kind.
5. Crate cap 20,000 lines per package, tests included. Tight now: pirita 19,976, celestina-app 19,910, berilo 19,790, siderita 19,709. A chunk on one of them ends **at or below** its starting count. Run `python3 scripts/check-crate-size.py` at the end of each chunk.
6. A new crate goes in `docs/projects.toml` `production_inputs` of each project that links it, unless a listed parent folder covers it.
7. Spanish product copy: only in `copy.rs`/`words.rs` files, exact as here. In docs, only as a quoted literal in a code span.
8. Every new source file starts with a header comment. The root `AGENTS.md` is at its byte budget: do not grow it.
9. Traps that apply (`docs/standards/traps.md`): a node with no definite size; taffy panics when a parent keeps only absolute children; a plate over window content must be `frosted`; no closure may borrow the painter inside a frame.

### Long branch: how it follows main

- **Merge `origin/main` into the unit branch** (no rebase of a long shared branch): before each group P1–P4, right after BAR-5 lands, and before the battery. Never with a subagent running.
- Conflicts: in app code keep both intents, then reapply rule 3 to the incoming lines. In landed ledgers, `VALIDATION.md` and version files take main's copy and re-add only this unit's rows. Then `cargo fmt --check` and `cargo check -p` on each crate touched by the merge.
- Code that arrives with old literals is not hunted by hand: J1's script lists it. Run it after each merge once it exists.
- Other sessions: new app work that starts meanwhile should land before the group that touches its app, or wait. The session tells the coordinator which apps are open at each group.
- `land-unit.py` **rebases** the branch, and a rebase drops merge commits and replays old conflicts. So, before the battery and after the last merge: `git tag coh-1-chunks`, `git reset --soft origin/main`, one commit. Check `git diff coh-1-chunks` is empty. Delete the tag after landing. The evidence keeps the chunk list.

## 3. Fixed values

### Density (`Density::{Compact, Normal, Roomy}`, default `Normal`)

| Metric | Compact | Normal | Roomy |
|---|---|---|---|
| spacing xs, sm, md, lg, xl, xxl, xxxl | 2 6 8 12 16 18 24 | 4 8 12 16 20 24 32 | 6 12 16 20 24 32 40 |
| window_row | 32 | 40 | 48 |
| floating_row | 30 | 36 | 44 |
| large_row | 44 | 52 | 60 |
| control | 24 | 28 | 34 |
| button | 30 | 36 | 42 |
| field | 30 | 34 | 40 |
| title_band | 40 | 48 | 56 |
| window_margin | 8 | 12 | 16 |
| plate_padding | 6 | 8 | 10 |

### Roundness (`Roundness::{Straight, Soft, Current}`, k = 0.3, 0.65, 1.0, default `Current`)

| Metric | Formula | k 0.3 | k 0.65 | k 1.0 |
|---|---|---|---|---|
| window | 32k | 9.6 | 20.8 | 32 |
| plate | 20k | 6 | 13 | 20 |
| row (Normal) | max(3, plate − plate_padding) | 3 | 5 | 12 |
| field | 10k | 3 | 6.5 | 10 |
| button | pill if k = 1, else 14k | 4.2 | 9.1 | pill |
| lg, md, sm, xs, input | token × k | | | today's |

Switches and chips are always capsules. Bar and island capsule geometry never changes (compositor struts).

### Selection and accent

| Thing | Treatment |
|---|---|
| Selected row, side-list item, current tab in a list, "active" indicator | accent wash 15 % + 3 px leading bar (`control.selectionIndicatorWidth`) |
| Selected segment | wash, no bar |
| Selected tile, thumbnail, key | wash + 2 px accent outline |
| Accent hover / press | mix toward white or black, whichever moves away from the ink; hover ≥ 1.15:1 against rest |
| Focus ring, links | derive from the accent |
| Slider knob | dark on a light accent, light otherwise; ≥ 3:1 against the fill |
| Muted slider | fill white 30 %, light knob |

### Dialogs and copy

- Confirmation: 360 wide, padding `lg`, gap `md`, actions right: `Cancelar`, then danger with its verb. Focus on `Cancelar`. `Esc` = `Cancelar`.
- Unsaved: title `"¿Guardar los cambios?"`, body `"«informe.md» tiene cambios sin guardar."` (real name). `"Descartar"` alone on the left in danger; right `"Cancelar"`, `"Guardar"` (main). Focus `"Guardar"`. `"Esc"` = `"Cancelar"`.
- Verbs: `Borrar` (the person's things), `Olvidar` (devices, networks), `Quitar` (from a list), `Detener` (never `Parar`), `Actualizar` (data), `Comprobar` (updates), `Recargar` (web pages only).
- States: 56 px icon tile, phrase, explanation, at most one action.

## 4. Chunks

### A1 · Text that wraps and elides (`celestina/crates/celestina-ui`)

Files: `src/view.rs`, `layout.rs`, `reconcile.rs`, `paint.rs`, `ellipsis.rs`; new `src/layout/text_tests.rs` or the existing test module.

```rust
pub enum TextFit { Natural, Wrap { max_lines: Option<u16> }, End, Middle }   // Natural = today
impl View {
    pub fn wrap(self) -> View;                 // Text: Wrap { max_lines: None }
    pub fn wrap_lines(self, n: u16) -> View;   // last line ends with an ellipsis
    pub fn elide(self) -> View;                // End, at the laid-out width
    pub fn elide_middle(self) -> View;         // Middle
}
```

- `ViewKind::Text` gains `fit: TextFit`. `view::text` keeps `Natural`; today's `max_width` keeps its meaning.
- The leaf measure must use the available width taffy passes (today `|known, _|` ignores it): width = known, else definite available, else none. Min-content of `End`/`Middle` is 0 and of `Wrap` its longest word, so a flex item can shrink without a manual `min_size`.
- Shaping is cached per (text, style, width, dpr): an unchanged frame shapes nothing.
- The accessible name keeps the full text when the paint is cut.

Tests (measure 7 px per char, 16 px per line):

| Test | Assert |
|---|---|
| `wrapped_text_takes_the_width_it_is_given` | 20 chars with spaces in 70 px → width ≤ 70, height 32 |
| `wrapped_text_in_a_row_pushes_its_sibling_down` | column of wrap text + 10 px box: box y = 32 |
| `end_elision_fits_the_node` | 20 chars in 70 px → shown ≤ 10 chars, ends in `…` |
| `middle_elision_keeps_the_extension` | `informe-muy-largo.md` in 98 px → ends `.md`, contains `…` |
| `max_lines_cuts_the_last_line` | `wrap_lines(2)` over 5 lines → height 32 |
| `natural_text_is_unchanged` | same rect as before for `Natural` |
| `an_unchanged_frame_shapes_nothing` | second layout: 0 measure calls |

Done: `cargo test -p celestina-ui` filtered to `layout`, `ellipsis`, `reconcile`; `cargo check -p celestina-app -p celestina`.

### A2 · Grid and builders (`celestina-ui`, every manifest that names taffy)

- Add `"grid"` to the taffy features of the 25 manifests found by `rg -l "^taffy" -g Cargo.toml`. Run `python3 scripts/check-lock-alignment.py`.

```rust
pub enum Align { Start, Center, End, Stretch }
pub enum Justify { Start, Center, End, Between }
impl View {
    pub fn align(self, a: Align) -> View;      pub fn justify(self, j: Justify) -> View;
    pub fn wrap_items(self) -> View;           // flex-wrap; `wrap` is text
    pub fn min_width(self, px: f32) -> View;   pub fn margin(self, t: f32, r: f32, b: f32, l: f32) -> View;
    pub fn shrink(self, factor: f32) -> View;  pub fn columns(self, tracks: &[Track]) -> View;
}
pub enum Track { Px(f32), Auto, Share(f32), Fill { min: f32 } }   // Fill = repeat(auto-fill, minmax(min, 1fr))
pub fn spacer(key: Key) -> View;   pub fn grid(key: Key) -> View;
```

Use: grid for tiles, forms and column lists; flexbox for rows, bars and dialogs. `GridLayout` in app-kit stays the owner of **virtualized** grids.

Tests: `fill_tracks_take_as_many_columns_as_fit` (min 100, gap 0, 350 wide → 3 columns of 116.67); `form_label_column_fits_the_longest_label` (`Auto`, `Share(1.0)`; 5 and 9 chars → value x = 63 in both rows); `spacer_pushes_to_the_end`; `wrap_items_breaks_the_row` (three 40 px in 100 → third y > 0); `min_width_zero_lets_a_child_shrink`.

### B1 · Metrics (`celestina-style/tokens.toml`, `gen-tokens.py`, `celestina-rs/crates/celestina-tokens`)

Why here: it is already in the lock's dependency closure, so theme, settings and lock share one table without a new dependency.

- `tokens.toml`: `[density.compact|normal|roomy]` and `[roundness]` with the §3 numbers. Generator emits them; `test-gen-tokens.py` checks that `[density.normal]` equals the existing `[spacing]` and `[material.layout]` values.

```rust
// celestina-tokens/src/metrics.rs
pub enum Density { Compact, Normal, Roomy }        pub enum Roundness { Straight, Soft, Current }
// both: Default, ALL: [Self; 3], as_str() -> &'static str, from_name(&str) -> Option<Self>
//   names: "compact" "normal" "roomy" / "straight" "soft" "current"; Roundness::factor() -> f32
pub struct Metrics { pub spacing: SpacingScale, pub window_row: f32, pub floating_row: f32, pub large_row: f32,
    pub control: f32, pub button: f32, pub field: f32, pub title_band: f32, pub window_margin: f32,
    pub plate_padding: f32, pub radius: Radii }
pub struct Radii { pub window: f32, pub plate: f32, pub row: f32, pub field: f32, pub button: Option<f32>, // None = pill
    pub lg: f32, pub md: f32, pub sm: f32, pub xs: f32, pub input: f32 }
impl Metrics { pub fn of(density: Density, roundness: Roundness) -> Metrics; }
```

- Duplicate tokens: merge `spacing.rowHeight`/`material.layout.windowRowHeight` (40), `spacing.topBarHeight`/`titleBandHeight` (48), `radius.inset`/`material.layout.inset` (12). `size.controlHeight` 38 and `material.layout.controlHeight` 28 differ: two named roles, `control.tallHeight` and `control.height`.

Tests: `normal_current_is_today` (each number); `the_density_table` (every cell); `rows_never_go_below_three` (9 combinations); `pill_only_at_current`; `names_round_trip`.

### B2 · Settings (`celestina-rs/crates/celestina-settings`)

Files: `src/appearance.rs`, `material.rs`, `niri_material.rs`, `look.rs`, `lib.rs`, `tests/{appearance,material,look}.rs`.

- `Appearance` gains `density: Density`, `roundness: Roundness`; root keys `density`, `roundness` beside `text_scale`. An unknown **value** of these two falls back to its own default and keeps the other keys (today a malformed key resets the file).
- `Material` loses `shapes` (`window_radius`, `window_inset`, `plate_padding`, `row_radius`), `plates.radius` and `colors.selected_strength`. Old keys in the file are ignored and kept on rewrite, never an error.
- `pub fn render_niri_material(material: &Material, roundness: Roundness) -> String`; same extra argument in `write_niri_material` and `write_niri_material_to`. Radii from `Metrics::of(Density::Normal, roundness).radius`.
- `LAYER_NAMESPACES` adds `nm-secret`, `access-prompt`, `overview`; `pirita-centre` has no `celestina-` prefix: a second alternative in the regex. Strings checked: `celestina/src/nm_secrets/mod.rs:22`, `access/mod.rs:33`, `overview/mod.rs:49`, `pirita/src/run/centre.rs:32`.

Tests: `density_and_roundness_round_trip`; `an_unknown_density_keeps_the_text_scale`; `old_shape_keys_are_ignored_and_kept` (the author's file shape: `window_radius = 32.0`, `row_radius = 12.0`, `selected_strength = 0.101960786`); `the_kdl_follows_roundness` (soft → window 20.8 rounded as today's writer rounds); `the_rule_matches_every_first_party_layer`; golden updated.

### B3 · Theme (`celestina/crates/celestina-paint`, `celestina-app/contract/src/look.rs`, `celestina-app/src/appearance.rs`, `celestina/src/providers/settings.rs`, `celestina/src/app.rs:2347`)

```rust
impl Theme { pub fn with_look(material: &MaterialStyle, density: Density, roundness: Roundness) -> Theme; }
// Theme gains `pub metrics: Metrics`; `spacing`, `row_height`, `top_bar`, `radius_*` are filled from it.
// contract: pub fn theme_of(look: &Look) -> Theme   — the one mapping for apps and shell, text scale included
```

- `MaterialStyle` loses `radius_*`, `inset`, `plate_padding`, `floating_padding`, `control_height`, `*_row_height`, `title_band_height`, `selected_strength`. Readers move to `theme.metrics` (`corner_inset(theme.material.radius_window)` in calcita, grafita, pirita, malaquita, turmalina, berilo).
- `apply()` replaces `shift` with `mix`: hover = accent mixed toward the end that gains contrast, in steps of 2 % until ≥ 1.15:1; press the opposite way with the same bound. `focus` and `AccentLink` derive from the accent and stay ≥ 3:1 and ≥ 4.5:1 on the glass ceiling (mix toward white until they do).
- New roles: `SelectedWash` (accent 15 %), `SelectedBar`, `SliderKnob`, `SliderFillMuted`. `SurfaceSelected` is removed; its users move to `SelectedWash`.
- A density or roundness change rebuilds the theme live, on the path that text scale uses.

Tests: `theme_reads_every_metric` (9 combinations); `hover_is_visible_for_every_swatch` (all Cuprita swatches plus `#f7f8fc` and `#000000`: hover ≥ 1.15:1, ink ≥ 4.5:1); `focus_follows_the_accent`; `knob_contrasts_with_the_fill` ≥ 3:1; `a_density_change_repaints_without_restart`.
Contrast guard: `check-contrast-contract.py` loops over the swatches for wash + text, hover, focus, knob; negative fixture in its test.

### C1 · Controls (`celestina-app/src/controls`, `celestina-app-kit`)

- `celestina-app` is at the cap: move `controls/layout.rs` into `celestina-app/contract/src/layout.rs`, re-exported from `controls`. The public path does not change.
- `button.rs`: height `metrics.button`/`control`, radius `metrics.radius.button`. Roles stay `ButtonKind::{Normal, Main, Cancel, Destructive}`; labels elide.
- `segmented.rs`: wash, no bar. `slider.rs` (`:175-195`) and `celestina-ui/src/slider.rs` (`:240-262`): new knob and muted roles.
- app-kit `nav.rs`, `menu.rs`, `table.rs`, `notice.rs`, `topbar.rs`, `dialog.rs`, `page.rs`: metrics from the theme, selection per §3, `cut_to_width` and `ellipsize` removed once their callers use `.elide()` (E–K remove the callers; delete the functions in J2). `page::welcome` lead wraps (`page.rs:146` already claims it).
- `fit.rs`: `check_fit` also runs `Density::ALL` and text scale 1.3 at the app's minimum size. Signature: `check_fit(build, min_size: (f32, f32)) -> Vec<FitFault>`; each fault names size, density, scale and key.

Tests: `segments_wash_without_bar`; `muted_slider_uses_white_thirty`; `buttons_follow_density` (30/36/42); `menu_rows_follow_roundness`; `welcome_lead_wraps`; `fit_reports_an_overflow_at_roomy` (negative fixture).

### C2 · Shared pieces: new crate `celestina-app-pieces`

Folder `celestina/crates/celestina-app/pieces` (covered by the parent's `production_inputs`; verify). Depends on `celestina-app`. Used by apps and the shell. Amend ADR 0016 (one line: the shell may also use `celestina_app_pieces`) and the table in `docs/standards/architecture.md`.

```rust
pub fn confirm(prefix: &'static str, spec: Confirm<'_>, cx: &ViewCx<'_>) -> View;
pub struct Confirm<'a> { pub title: &'a str, pub body: Option<&'a str>, pub verb: &'a str, pub busy: bool }
pub fn unsaved(prefix: &'static str, name: &str, busy: bool, cx: &ViewCx<'_>) -> View;
pub fn dialog(prefix: &'static str, title: &str, body: View, actions: Actions, cx: &ViewCx<'_>) -> View;
pub struct Actions { pub apart: Option<View>, pub end: Vec<View> }
pub fn confirm_key(prefix: &'static str) -> Key;   // likewise cancel_key, discard_key, save_key
pub struct RowSpec<'a> { pub lead: Lead<'a>, pub title: &'a str, pub detail: Option<&'a str>, pub detail_cut: Cut,
    pub selected: bool, pub enabled: bool, pub trailing: Vec<View> }
pub enum Lead<'a> { None, Icon(&'a str), Badge(&'a str), View(View) }     pub enum Cut { End, Middle, Wrap }
pub fn row(key: Key, spec: RowSpec<'_>, cx: &ViewCx<'_>) -> View;          // window_row, or large_row with a detail
pub fn state(prefix: &'static str, spec: State<'_>, cx: &ViewCx<'_>) -> View;
pub struct State<'a> { pub icon: &'a str, pub busy: bool, pub phrase: &'a str, pub explanation: Option<&'a str>, pub action: Option<View> }
pub fn banner(key: Key, tone: Tone, text: &str, action: Option<View>, cx: &ViewCx<'_>) -> View;
pub fn chip(key: Key, text: &str, tone: Tone, cx: &ViewCx<'_>) -> View;
pub fn hint(key: Key, icon: &str, text: &str, cx: &ViewCx<'_>) -> View;    // wraps, no height maths
pub enum Tone { Plain, Info, Good, Warn, Danger }
pub fn tile_selected(view: View, theme: &Theme) -> View;                   // wash + 2 px outline
```

Initial focus: the host focuses the first focusable node (`modal.rs first_focusable`). `confirm` puts `Cancelar` first, so it is right. `unsaved` puts `Descartar` first in the tree: the host needs `App::modal_focus(&self) -> Option<Key>` (contract, default `None`), used when the modal opens (`celestina-app/src/host.rs:963`).

Tests: `confirm_focuses_cancel`; `unsaved_focuses_save_and_discard_sits_left` (discard x < cancel x < save x); `dialog_is_360_and_fits_at_roomy_130`; `row_details_cut_in_the_middle`; `state_centres_and_wraps`; `selected_row_has_a_3px_bar`; `chip_is_a_capsule_at_straight`.

### C3 · Page frame and search bar (`celestina-app-pieces`)

```rust
pub struct Frame<'a> { pub title: &'a str, pub search: Option<View>, pub trailing: Option<View>, pub nav: Option<View>, pub content: View }
pub fn frame(prefix: &'static str, spec: Frame<'_>, cx: &ViewCx<'_>) -> View;
pub fn search_shortcut(id: u16) -> Shortcut;   // Ctrl+F
```

Title and content start on the same x: title band padding = `window_margin + plate_padding`. The search field lives in the bar and collapses to an icon button when the band is too narrow.
Tests: `title_and_content_share_an_axis` (3 densities); `search_collapses_before_it_overlaps`; `fit` at 720×600.

### D1 · Cuprita (`cuprita`)

- `"src/appearance/view.rs"`, `"copy.rs"`: first card `"FORMA Y ESPACIO"`, rows `"Densidad"` [`"Compacta"`, `"Normal"`, `"Amplia"`] and `"Redondez"` [`"Recta"`, `"Suave"`, `"Actual"`]; second card `"TEXTO Y MOVIMIENTO"` with `"Tamaño del texto"`, `"Reducir el movimiento"`. Match `"ajustes.html"`.
- `src/material/`: remove knobs `PlateRadius`, `WindowRadius`, `Inset`, `PlatePadding`, `RowRadius`, `Selected`; `Group::Shapes`; `keep_concentric`, `link_key`, `linked`; copy at `copy.rs:194-196, 267, 300-306, 375-377`; their tests.
- Appearance worker writes the KDL when roundness changes. Material worker passes the stored roundness. Both writers go through one helper, so neither writes a stale value of the other.
- On load the material worker already calls `sync_compositor` (`material/worker.rs:178`): the new layer names arrive when Cuprita opens. Keep that call with the stored roundness.

Tests: `density_segment_saves_and_previews`; `roundness_writes_the_compositor_file`; `material_save_keeps_the_roundness`; `the_shapes_card_is_gone`.

### D2 · Settings reach and Cuprita clean-up (`cuprita`, `celestina-ui/src/{editor,highlight}.rs`)

- Editor and highlight colours (`editor.rs:81`, `highlight.rs:66,68`) read the theme's accent.
- Cuprita: `material/view.rs:157,372`, `audio/view.rs:149`, `cards.rs:137` use pieces. Duplicate rows in `appearance/view.rs:90` and `bluetooth/view.rs:65` go to `pieces::row`.
- Forget asks: `"network/view.rs:140"`, `"bluetooth/mod.rs:490"`. Example: `"¿Olvidar Galaxy S25 Ultra?"`, `"Habrá que emparejarlo de nuevo."`, `"Olvidar"`.

Tests: `forgetting_a_network_asks_first`, `forgetting_a_device_asks_first` (no backend call before the confirm key); `every_page_fits`.

### Common recipe for E, F, G and K

1. Replace metric constants (rule 3), estimates (rule 4) and local copies of pieces.
2. Apply §3: selection, dialogs, verbs, states, search in the bar with Ctrl+F.
3. Lists of the person's objects: context menu with only the actions the row already has (`AppCx::open_menu_at_pointer`).
4. Test `every_page_fits`: each page and dialog through `check_fit` at the app's minimum size.
5. A test per behaviour change (a new confirmation, a new focus, a new shortcut).
6. Commands: `cargo check -p <app>`; `cargo test -p <app> fit`; filters of touched modules. When J1 exists: `python3 scripts/check-style-literals.py <app>`.

Each table lists what is not the common recipe or is easy to miss.

### E0 · Pirita split

Move `pirita/src/run/` (3,166 lines), `pirita/src/pad/` and the `CENTRE_*`/`centre_*` copy to package `pirita-run` in `pirita/run/`. `pirita` keeps `pub use pirita_run::{run, pad}` paths, so callers do not change. Add it to pirita's workspace, `docs/projects.toml`, and its session checks. No behaviour change; tests move with their code. Done: `cargo test -p pirita-run`, `cargo check -p pirita`, pirita ≤ 17,000 lines.

### E1 · Berilo (net lines ≤ 0; new view code goes in `berilo/settings-ui`)

| Where | Change |
|---|---|
| `src/ui/sheets.rs:373-690`, `src/ui/settings/mod.rs:101-122` | dialogs and rows → pieces |
| `src/ui/home.rs:29,395`, `ui/mod.rs:81`, `ui/window.rs:18,20` | literals → theme (108 of 132 margins are literals) |
| `src/ui/sidebar.rs:174`, cards | add the missing plates; `AccentSoft` selection → wash + bar |
| `src/window.rs:537` | deleting a space asks first |
| `profiles/src/registry.rs:10`, `session-io/src/lib.rs:153` | profile and space colours: one shared list, stored values unchanged |

Tests: `deleting_a_space_asks_first`; `stored_space_colours_still_read`.

### E2 · Siderita (net ≤ 0; new code in `siderita/parts`)

| Where | Change |
|---|---|
| `parts/src/dialogs/mod.rs:326-347`, `dialogs/properties.rs:381-433`, `dialogs/batch.rs:252-272` | own buttons → `ButtonKind`; forms → grid (`Auto`, `Share`) |
| `window/tabs.rs:46-73,83,96`, `window/views.rs:279,292,679`, `bar.rs:163`, `info.rs:101,402`, `picker/window.rs:1381` | 7 px-per-letter estimates → elision; file names in the middle |
| `window/views.rs:47-49,339` | detail columns → grid tracks |
| `parts/src/icon.rs:50-52` | folder colour from the theme's accent, not `DARK` |
| `parts/src/menus.rs:231-236`, `window/side.rs:196`, `window/layout.rs:212` | metrics; side rows keep 34 at Normal (30/34/40) |
| `parts/src/dialogs/open_with.rs:23`, `parts/src/chooser/window.rs:207,490` | rows → pieces |

Tests: `folder_icons_follow_the_accent`; `long_names_keep_their_extension`; `columns_fit_at_roomy`.

### E3 · Pirita (after E0)

| Where | Change |
|---|---|
| `src/app/runners.rs:1054-1075` | deleting a runner asks first |
| `src/app/program.rs:716,958-1054`, `app/ui.rs:38-68,111`, `app/add.rs:496`, `app/mod.rs:1877-1890` | pieces and metrics |
| `src/console/view.rs` (`:377,470` estimates) | follows text scale |
| `pirita-run` centre (`centre.rs:34,599`) | theme from the look; selection wash + outline |
| cards | missing plates |

Tests: `deleting_a_runner_asks_first`; `the_console_follows_the_text_size`; `the_centre_reads_the_look`.

### E4 · Turmalina

`dialogs.rs:256` → pieces; `page.rs:249-270`, `app.rs:1488,1508,1546` → metrics; `pages/keyboard.rs:181` solid blue key → wash + outline; icon-only keys get a `Label`.
Tests: `a_selected_key_has_an_outline`; `icon_keys_have_a_label`.

### F1–F7 · Other apps

| Chunk | App | Specific |
|---|---|---|
| F1 | calcita | `type_scale::*` → theme in `empty.rs`, `outline.rs:174`, `errors.rs:99`, `bar.rs:184`, `search.rs:23,206`, `edit.rs:721`; `GLYPH_EM` in `empty.rs:29`, `bar.rs:28`, `tools.rs:52`, `note.rs:18`; `password.rs:97`, `tools.rs:108-113,540-603`; unsaved dialog moves into the modal layer; cards over the document are opaque |
| F2 | malaquita | `widgets.rs:83-119` duplicates deleted; `history/mod.rs:308-330`, `app.rs:848-902`, `updates/mod.rs:431`; `Comprobar` for updates |
| F3 | fluorita | `edit/src/tools.rs:341-408`, `edit/src/lib.rs:964-1066`, `src/music.rs:31,132-188`, `src/topbar.rs:19-105`, `src/sidebar.rs:124`; plate on the drop zone `src/drop.rs:39`; selected thumbnail outline |
| F4 | magnetita | `devices/view.rs:59-63,680`; forget asks, `settings.rs:214,328,528`; `calls.rs:520`; estimates in `settings,messages,calls,app.rs:575,devices/view.rs:323,671,843,998,devices/picker.rs:472` |
| F5 | grafita | `close.rs:207` → `unsaved`; `banner.rs:30`, `find.rs:22,24`; `start.rs` → state; plate on `drop.rs:34`; `status.rs:77`, `topbar.rs:81` corner inset |
| F6 | hematita | `services/mod.rs:868`, `sensors/mod.rs:395`, `app.rs:213`, `storage/view.rs:214`; dialogs get a title; stopping a process: `Detener`, danger |
| F7 | selenita | `app.rs:72-78,675`, `record/view.rs:153`, `preview/view.rs:226`, `history/view.rs:32,108`; region colour in the engine's `capture/mod.rs:39-40` (`#3e91ffff`) from the accent; deleting a capture asks |

Tests, besides `every_page_fits`: F1 `the_unsaved_dialog_is_modal`; F2 `no_estimated_widths`; F4 `forgetting_a_phone_asks_first`; F5 `unsaved_answers_keep_their_meaning` (each key → today's `Answer`); F6 `every_dialog_has_a_title`; F7 `slurp_gets_the_accent` (accent `#f7f8fc` → `#f7f8fcff`).

### G1–G4 · Shell (`celestina/src`)

Bar and island **capsule** geometry stays: no capsule test may change. Density applies to sheets, menus, cards and lists. The lock guard refuses the word "unlock" in shell sources outside tests.

| Chunk | Scope |
|---|---|
| G1 menus and tray | `tray/menu.rs:204,240`, `island/menu.rs:213`, `session_menu/view.rs:560,623,652` row radius from theme; widths 240/280/300/316 → named shell roles of equal value; "danger on icon only" honoured; own segmented and back control → shared |
| G2 island pages and sheets | `island/pages/clock.rs:117`, `sysmon.rs:43`, `clipboard.rs:443` (delete is danger, after `Cancelar`), `sheet/mission.rs:45,377`, `sheet/workspaces.rs:32,44,353,~400`, sheets 320/360/420 as named roles, `storage/view.rs:39,42`, `peripherals/view.rs:34`, `pieces/media.rs:31-47`; durations in `sheet/drop.rs`, `sheet/motion.rs`, `keymap/state.rs` → motion tokens of equal value |
| G3 cards and overlays | `notifications/island_notice.rs:19-26`, `banners.rs:352-368`, `osd/`, `shelf/paint.rs:25,592`, `wallpaper/surface.rs:1345`, `keymap/view.rs:514`, `launcher/view.rs`, `overview/view.rs` |
| G4 prompts (sensitive) | polkit, keyring, NetworkManager secret and access dialogs → `pieces::dialog`; keyring's own checkbox (`keyring/view.rs:355`) → shared; the accent glyph of the four credential dialogs goes neutral (accent = on or selected). View code only: no change to buffers, zeroize, grabs, timeouts or answers |

Tests: G1 `menus_follow_roundness`, `danger_only_on_the_glyph`; G2 `the_clipboard_delete_is_danger_and_after_cancel`, `capsules_ignore_density` (bar and island sizes equal in 3 densities); G3 `cards_fit_at_roomy_130`; G4 `each_prompt_keeps_its_keys_and_focus` (keys, order and default answer as before), existing prompt tests untouched.

### H1 · Lock (sensitive)

Decision, a change to the letter of the spec: the lock does not read `appearance.toml`. The shell reads it and hands one bounded value at spawn, as it does with `CELESTINA_REDUCED_MOTION`. The lock keeps no file input and no settings parser; `celestina-tokens` is already in `closure.allow`, which does not change.

```rust
// celestina-rs/crates/celestina-tokens/src/lock_look.rs (celestina-lock-proto has no dependencies by design)
pub const LOOK_VARIABLE: &str = "CELESTINA_LOOK";      // must not contain "CELESTINA_LOCK" (guard)
pub const LOOK_LIMIT: usize = 128;
pub struct LockLook { pub text: f32, pub weight: u16, pub accent: [u8; 3], pub density: Density, pub roundness: Roundness }
impl LockLook { pub fn encode(&self) -> String; pub fn decode(raw: &OsStr) -> LockLook; }   // total: never fails
// "1;text=normal;weight=600;accent=f7f8fc;density=normal;roundness=current"
```

- `decode`: over the limit, non-ASCII, or unknown version → all defaults. A bad or missing field → that field's default. `text` is the factor of a known step name (the names and factors of `TextScale`, pinned equal by a test in the shell). Weight clamped 400–700. No panic, no log of the raw value.
- Lock: `launch.rs` reads the variable; `Config::with_look(LockLook)` in `machine.rs`; `view.rs` constants (PANEL_W stays 360; PAD, RECT_H, radii, type sizes) derive from `Metrics`; `paint.rs` gains the weight. Ink on the accent chosen by contrast ≥ 4.5:1. The panel fits 1280×720 at Roomy and 1.3.
- Shell: `lock/supervisor.rs:195-252`: `look: Arc<dyn Fn() -> LockLook>` beside `reduced_motion`; a failed read gives defaults. It uses the last look in memory, so locking never waits for the disk.
- Guards: `tests/guards.rs:512-560` env list gains exactly this name. `docs/` contract that lists the lock's inputs: same line.

Tests: `decode_never_fails` (empty, 10 kB, invalid UTF-8, `1;accent=zz`, duplicates); `a_bad_field_keeps_the_others`; `defaults_draw_todays_lock` (existing pixel or geometry tests unchanged); `the_panel_fits_in_every_look` (3×3×text steps); `spawn_passes_the_look_and_nothing_else`; `a_failed_settings_read_still_locks`; `a_look_never_changes_the_verdict` (state machine run equal with and without).

### H2 · Greeter (`celestina-greeter`)

Shared components and theme metrics at Normal, 1.0; fixed look; reads no user file. `reveal.rs` durations → motion tokens of equal value. `tests/guards.rs` stays untouched. Test: `the_greeter_ignores_the_look`.

### I1 · File and app choosers (`siderita`, `siderita/parts`; after E2)

- `src/picker/service.rs`, `parts/src/pick.rs`: parse `choices` (`a(ssa(ss)s)`), `current_filter` (`(sa(us))`), `current_file` (`ay`). `Request` gains `choices: Vec<Choice>`, `current_filter: Option<Filter>`, `current_file: Option<PathBuf>`. Reply adds `choices` (`a(ss)`) and `current_filter`.

```rust
pub struct Choice { pub id: String, pub label: String, pub options: Vec<(String, String)>, pub selected: String } // no options = check box
pub fn strip_mnemonic(label: &str) -> String;   // "_Abrir" → "Abrir", "__" → "_"
```

- Bounds: 16 choices, 64 options each, 256 chars per label; more is dropped with a log. A `current_filter` not in `filters` is added, as the portal documents.
- `src/chooser/service.rs:163`: use `parent_window`; carry it to `app/choose.rs` `choose_flush` and call `cx.set_window_parent(id, &handle)` as `picker/mod.rs:121-240` does. An empty or foreign handle opens the window without a parent.

Tests: `choices_come_back_with_the_answer`; `the_current_filter_opens_selected`; `the_current_file_sets_folder_and_name`; `mnemonics_go`; `open_with_sets_its_parent`; `too_many_choices_are_bounded`.

### I2 · Output chooser (`selenita`, `selenita-core`, `selenita-engine`; after F7)

- `selenita-core/src/niri.rs`: `Output` gains `make: String`, `model: String`.
- `selenita-engine/src/picker.rs`: `run() -> !` becomes `pub fn answer_request() -> Option<PickRequest>`; remove `FALLBACK_VARIABLE`, `DEFAULT_FALLBACK`, `fall_back`. `main.rs`: a fresh request prints its line; otherwise the chooser window opens. It claims no bus name.
- New `selenita/src/choose/{mod,view,layout}.rs`:

```rust
pub fn placed(outputs: &[Output], area: (f32, f32), gap: f32) -> Vec<Rect>;   // same scale for all, relative positions kept, centred
pub enum Choice { Output(String), Cancelled }
```

- Copy: `"¿Compartir pantalla?"`, `"Una aplicación quiere ver uno de tus monitores."`, `"Cancelar"`, `"Compartir"`. Label: model (`"HP M27h"`) and connector (`"HDMI-A-1"`).
- None preselected; `Compartir` disabled until one is chosen; focus `Cancelar`; `Esc` cancels; arrows move between monitors by position. With one monitor it still asks.
- **Only `Compartir` prints** `Monitor: <name>`, exit 0. Cancel, close, a niri error, no outputs or a lost chosen output: print nothing, exit 1. Never pick by default.
- Thumbnails: `Backend::grab` before the window maps, in a private `$XDG_RUNTIME_DIR/selenita/` folder (0700), deleted on exit. A failed grab shows the icon and does not block.
- `celestina/scripts/smoke/selenita.sh:19-196`: remove the fallback cases; keep the fresh-request ones. Edited, not run. `rg "SELENITA_FALLBACK_CHOOSER|pick-output"` for docs.

Tests: `nothing_is_preselected`; `cancel_close_and_errors_print_nothing`; `only_share_prints_the_line`; `monitors_keep_their_places` (2560×1440 at 0,0 and 1920×1080 at 2560,180); `a_failed_thumbnail_still_offers_the_monitor`; `a_fresh_request_skips_the_window`; `it_fits_with_four_monitors`.

### J1 · Style guard, not wired yet (`scripts/`)

`scripts/check-style-literals.py [project]` and `scripts/test-check-style-literals.py`.

- Refuses in production Rust of UI crates: a numeric literal other than 0 as argument of `padding*`, `gap`, `margin`, `radius`, `size`, `width`, `height`, `min_width`, `max_width`, `LengthPercentage*::length`, `Dimension::length`; `Rgba {…}`, `Color::…` and `#rrggbb` literals; `celestina_tokens::spacing::*`, `radius::*` and density-bound constants.
- Calls only; a local `const` is not checked. Skips `#[cfg(test)]`, `tests/`, `*_tests.rs`, `tests.rs`, the token and paint crates.
- Allow comment on the same or previous line: `// style: allow <reason>`. An empty reason fails.
- No baseline file.

Tests: one positive and one negative fixture per rule; `an_allow_needs_a_reason`; `tests_are_skipped`; `multi_line_calls_are_seen`.

### K1 · Barita (after BAR-5 is on main and merged here)

Start condition: `git merge-base --is-ancestor <BAR-5 landing> HEAD`. BAR-5 touches `barita/src/{blocks,connections,…}` and `celestina-rs/crates/calisto-client`.

`parts/src/widgets.rs`: delete `chip`, `chip_width`, `note_height`, `hint`, `blank`, `line`, `style` copies → pieces (keep `Grid`, `Scroller`). `app.rs:280`, `reviews/sheet.rs:168-206`, `services/card.rs:241`; estimates in `antivirus/rows.rs:27,168`, `antivirus/quarantine.rs:41`, `listeners.rs:256`, `connections/{list,detail}.rs`, `drift.rs:287`; `Detener` as danger.
Tests: `every_page_fits`; `stopping_a_service_is_danger`.
If BAR-5 is not on main when the rest is done: stop, tell the author, wait. Do not land without barita (the guard has no baseline).

### J2 · Guard on, `DESIGN.md`

- Script reports zero over the repo; wire it in `scripts/check-architecture-contract.sh`; add its test where the other guard tests are registered (`REGISTRY_COUPLED_TESTS` only if it reads real repo files).
- Delete `cut_to_width`, `nav::ellipsize` and unused tokens.
- `celestina-style/DESIGN.md`: §3 of this plan into §5.1 (shape), §5.2 (selection, lines ~255, 277, 303, 489, 604), §5.4, §6 (pieces, density, roundness) and §7 (states, accent = on or selected). Dialog, verb and search rules in §6. Remove the statements they replace.
- The landing runs the **canonical checkout's** old scripts: run the new guard by hand before landing and say so in the evidence.

## 5. Review Focus

| # | Failure | Test | Chunk |
|---|---|---|---|
| 1 | A setting value, or its absence, stops the lock from starting or changes a verdict | `decode_never_fails`, `a_failed_settings_read_still_locks`, `a_look_never_changes_the_verdict` | H1 |
| 2 | Screen shared without a choice | `cancel_close_and_errors_print_nothing`, `nothing_is_preselected` | I2 |
| 3 | A shared dialog swaps the meaning of an answer (discard for save) or skips a confirmation | `unsaved_answers_keep_their_meaning`; each `…_asks_first` | F5; D2, E1, E3, F4 |
| 4 | Normal + current no longer draws today's sizes | `normal_current_is_today`, `capsules_ignore_density` | B1, G2 |
| 5 | Text measure cost: shaping on every frame, or a wrap that oscillates | `an_unchanged_frame_shapes_nothing` | A1 |

## 6. Closing, once

1. Merge `origin/main`, then squash (§2). `cargo fmt`.
2. Battery: `python3 scripts/session-checks.py <project>` for celestina, cuprita, hematita, selenita, magnetita, grafita, calcita, pirita, turmalina, barita, malaquita, fluorita, siderita, berilo. `cargo clippy` by hand for the touched `celestina-rs` crates. One at a time; at high load the deadline tests are flaky.
3. By hand: `check-crate-size.py`, `activation_contract.py`, `check-lock-alignment.py`, `check-style-literals.py`, `gen-tokens.py --check`, `check-contrast-contract.py`, `bash scripts/check-architecture-contract.sh`.
4. `/simplify`, in the session, without subagents. `stop-slop` on `DESIGN.md` and the evidence.
5. Evidence `docs/evidence/<date>-coh-1.md`: battery runs, model and effort per chunk, review rounds and defects, "no smoke except the landing's security phases", what is unseen on screen.
6. Final review: `/code-review` high, two scopes (see Models), Review Focus included. Round 2 rereads fixes only; round 3 only for lock, prompts or I2.
7. Landing, from the canonical checkout, only with the author's word:

```bash
cd /home/toni/CODIGO/CELESTINA && python3 scripts/land-unit.py unit/suite/COH-1 --kind maintenance --summary "Unify the suite's design: density, roundness, shared components and a style guard"
```

The landing runs the blocking security phases because lock, prompts and sensitive paths change. Everything else stays without smoke.

### After landing: the author

1. Restart the shell; close and reopen apps. Open Cuprita once (it rewrites `celestina-material.kdl`).
2. Remove the provisional `slurp` chooser. Until then, screen sharing keeps using it:

```bash
rm ~/.config/systemd/user/xdg-desktop-portal-wlr.service.d/selenita-fallback.conf
systemctl --user daemon-reload && systemctl --user restart xdg-desktop-portal-wlr.service
```

## 7. Validation rows (author, on screen)

| Row | Try | Expect |
|---|---|---|
| VAL-COH-1 | Cuprita, `Densidad`, three steps with two apps open | live; nothing cut; icons and switches keep their size |
| VAL-COH-2 | `Redondez`, three steps | windows, plates, rows, menus and the compositor's corner agree |
| VAL-COH-3 | `Normal` + `Actual` | same sizes as before |
| VAL-COH-4 | largest text + `Amplia`, small window, each app | text wraps or elides |
| VAL-COH-5 | white accent, then a dark one | selection, focus, links, knob and hover readable |
| VAL-COH-6 | berilo, siderita, pirita, turmalina | as the previews |
| VAL-COH-7 | calcita, malaquita, fluorita, magnetita, grafita, hematita, selenita | as the previews |
| VAL-COH-8 | barita | as the previews |
| VAL-COH-9 | shell: menus, island, sheets, notifications, launcher | density applies; bar and capsules unchanged |
| VAL-COH-10 | lock with each density, white accent, largest text; wrong password, then right | follows the look; opens as always |
| VAL-COH-11 | delete or forget in each app | asks; focus on `Cancelar` |
| VAL-COH-12 | close grafita and calcita with changes | `Descartar` left; `Guardar` focused |
| VAL-COH-13 | Ctrl+F in each app with search | focuses the bar's field |
| VAL-COH-14 | share the screen from a browser: cancel, `Esc`, then choose | nothing shared until `Compartir`; the right monitor |
| VAL-COH-15 | save dialog with options from a Flatpak app; "open with" | options and filter return; the dialog sits over its parent |
| VAL-COH-16 | greeter, next login | unchanged look |

## 8. To confirm while executing

- The language, header and commit hooks accept the single squashed commit of §2.
- Exit status 1 with no output is read by the installed xdg-desktop-portal-wlr as "cancelled" (read its source or man page before I2), and whether it limits the chooser's time.
- Each app's minimum window size, for `check_fit`: take it from its `WindowOptions::min_size`.
- `gen-tokens.py` accepts new tables; otherwise extend it in B1.
