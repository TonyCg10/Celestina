# Design coherence: design

Date 2026-12-26. Approved by the author 2026-12-26. Repo `CODIGO/CELESTINA` (move this file to `docs/superpowers/specs/` with the first code).
Evidence: `CODIGO/docs/estudios/2026-12-26-auditoria-diseno-tokens-layout.md` (file and line per finding).

## Intent

The suite looks like one product. Every Cuprita setting reaches every surface. No app keeps its own version of a shared convention.

## Goals
- Density and roundness are user settings, live, like the material ones.
- Text wraps or elides; nothing overflows at any text size or density.
- One shared component per role; apps stop drawing their own.
- A landing guard rejects new loose literals.

## Non-goals
- Font choice, light theme.
- Editing every token (`CODIGO/docs/planes/2026-12-20-cuprita-todos-los-tokens.md` stays a later program).
- Theming third-party (GTK) apps (author).
- New features in any app.

## Anti-goals
- A global scale factor that also grows icons, borders and fixed widths.
- An app looking different from the approved previews after "cleanup".

## Approaches (density)
| Option | Trade-off | Verdict |
|---|---|---|
| A. Every metric read from the runtime `Theme` | ~1,312 `spacing::` uses in 185 files to change; `Theme` must reach places that lack it | **Chosen by the author** |
| B. Scale at layout time | cheap; also scales icons, borders, fixed widths; cannot match the table | rejected |
| C. Global mutable tokens | same churn, hidden state, harder tests | rejected |

`Theme` (`celestina/crates/celestina-paint/src/theme.rs`) already carries `spacing`, `row_height`, `top_bar`, `radius_*`; about 492 reads exist.

## Approved previews
- Density, radius, selection, slider, delete: https://claude.ai/artifact/WuDEiMBF3zuLsrUoUx36TE (`CODIGO/docs/planes/2026-12-26-diseno-preview/index.html`)
- Shared pieces: https://claude.ai/artifact/EmXd3X5obh8ggtSvi4j3zg (`.../piezas.html`); author picked: unsaved dialog A, search in the top bar.

## Settings (author)

Density, three steps, default normal:

| Metric | Compact | Normal | Roomy |
|---|---|---|---|
| spacing xs..xxxl | 2 6 8 12 16 18 24 | 4 8 12 16 20 24 32 | 6 12 16 20 24 32 40 |
| window row | 32 | 40 | 48 |
| control / button / field | 24 / 30 / 30 | 28 / 36 / 34 | 34 / 42 / 40 |
| title band | 40 | 48 | 56 |
| window margin / plate padding | 8 / 6 | 12 / 8 | 16 / 10 |

Roundness, one setting, factor k: straight 0.3, soft 0.65, current 1.0 (default).
window 32k; plate 20k; row = max(3, plate − plate padding); field 10k; button pill at k=1 else 14k; other radius tokens × k. Switches and chips stay capsules.

It replaces the separate window / plate / row radius controls. Density replaces the window-margin and plate-padding controls. No view reads them, but Cuprita uses both to link radii (`cuprita/src/material/mod.rs`: plate = window − inset, row = plate − padding): remove the link, the unlinked mode, the knobs and their tests; ignore old keys in `appearance.toml`. Plate is 20k, not derived from the window margin.

Metrics outside the table (builder's call): Normal keeps today's pixels everywhere. Row heights scale (floating 30/36/44, large 44/52/60), as do control heights and card gaps. Icons, fixed widths and switches do not. Duplicated tokens merge only when their values match; different values stay as two named roles.

Builder's call: bar and island capsule geometry stays fixed (tied to compositor struts); density applies to sheets, menus, cards, lists.

## Rules (go into `celestina-style/DESIGN.md`)

Author:
1. Selected = accent: wash 15% plus 3 px leading bar. Replaces the white `surfaceSelected` rule. Accent means **on or selected**, nothing else.
2. Slider knob turns dark on a light accent. Muted slider: fill white 30%, knob light.
3. Irreversible delete/forget always asks. `Cancelar` left, action right in danger with its verb, focus on `Cancelar`.
4. Verbs: `Borrar` (user's things), `Olvidar` (devices, networks), `Quitar` (from a list).
5. Unsaved changes: `Descartar` apart on the left in danger; `Cancelar`, `Guardar` (main) on the right.
6. Search lives in the top bar; Ctrl+F focuses it.

Builder's calls (author may veto):
- Segments: wash, no bar. Tiles, thumbnails, keys: wash plus 2 px accent outline.
- `Detener` (never `Parar`); `Actualizar` reloads data; `Comprobar` checks for updates; `Recargar` only for web pages.
- `Esc` = `Cancelar`; unsaved dialog focuses `Guardar`.
- Hover and pressed derive from the chosen accent (mix toward black/white), not from deltas of the default blue; hover differs from rest by ≥ 1.15:1.
- Focus ring and links follow the accent.
- Lists of user objects get a context menu.
- "Active" indicators carry the wash too, so they read with a white accent.
- Cuprita's "Selected" strength slider goes and its key is ignored; the wash is fixed at 15%. Hover strength stays.
- Context menus only repeat actions a row already has.

## Parts

1. **Engine** (`celestina-ui`): wrap to available width; end and middle elision; `grid` (enable the `taffy` feature) for tiles, forms and column lists, flexbox for rows, bars and dialogs; `View` builders `align`, `justify`, `wrap`, `min_width`, `margin`, `spacer`. Replace per-letter width estimates.
2. **Theme**: density and roundness in `celestina-settings` → `look.rs` → `Theme`; all metrics read from it. Merge duplicated tokens (`controlHeight` 38/28, row height, title band, inset).
3. **Components** (`celestina-app`, `app-kit`): dialog; list row; page frame and top bar; empty/loading/error state; banner; chip; notice; segmented; buttons by role. Existing app copies are deleted.
4. **Settings reach**: accent → focus, links, folder colour, capture region selector; row radius in menus; "danger on icon only" in the shell; add `celestina-nm-secret`, `celestina-access-prompt`, `celestina-overview`, `pirita-centre` to the niri material rule; missing plates (grafita and fluorita drop zones, berilo sidebar and cards, pirita cards).
5. **Lock**: follows text size, weight, accent, density, roundness. It does not read `appearance.toml`: the shell passes one bounded value at spawn (author approved, plan chunk H1). Any failure falls back to defaults and never blocks unlocking. Sensitive path: security smoke phases run at landing.
6. **Greeter**: builder's call: shared components only, keeps its fixed theme (runs as another user).
7. **Portals**: file chooser honours `choices`, `current_filter`, `current_file`; dialogs placed over the parent (xdg-foreign). Builder's call: no input blocking of the parent, which would need a Melibea change and a second landing; "open with" uses the parent; strip the mnemonic underscore; Selenita gets its own output chooser for screen sharing and replaces the `slurp` fallback and the retired default command in `selenita-engine/src/picker.rs`.
8. **Per-app cleanup**: berilo, siderita, pirita, turmalina first; then the rest and the shell; `barita` last, after `BAR-5` lands.
9. **Guard**: landing check rejecting numeric literals in margin, size, radius and colour calls; an inline allow comment with a reason for real geometry. Zero baseline. Calls only; local `const`s are migrated where they copy a token or density must move them. `DESIGN.md` updated in the same landing.

## Constraints
- One program, one delivery, one code landing. Risk: a long branch across ~200 files while other work lands; the plan must say how it rebases.
- No smoke, nests or captures except the lock security phases; the author validates on screen (VAL rows per app and setting).
- At most two sessions compiling, cargo jobs 3.
- Visible copy Spanish, repo text English.

## Verification
Engine and theme unit tests per density and roundness; contrast guard over every accent swatch; layout tests at minimum window size with the largest text and roomy density.

## Previews approved after the spec
https://claude.ai/artifact/AeY3VRgjrPCDZQKrjxwYvu (`.../ajustes.html`): density and roundness live in Cuprita > `Apariencia` (card `FORMA Y ESPACIO`), the `FORMAS` card leaves `Material`; output chooser shows thumbnails placed as the monitors are, none preselected, focus on `Cancelar`, `Esc` cancels.
