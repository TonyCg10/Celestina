# App fit: sizes, widths and small faults of the Rust app windows — design

- **Date:** 2026-12-24
- **Unit:** `FIT-1` (one delivery, one landing)
- **Look reference:** the preview the author approved on 2026-12-24 with variants 1B, 2A, 3A, 4A, 5A, 6A, P1A and P2A, P3 and the eight fixes of section 7. Record and screenshots: [`docs/evidence/2026-12-24-app-fit-preview.md`](../../evidence/2026-12-24-app-fit-preview.md).
- **Scope chosen by the author (2026-12-24):** the app windows only. The shell, its menus, polkit, the keyring prompt, the lock and the greeter keep today's sizes.

## Intent

On 2026-12-24 the author started using Pirita in place of Bottles and found sizes and details wrong across the suite. A nest audit at 2560×1440 logical confirmed it: content does not grow with the window, type is phone-sized, page titles and side lists differ per app, capsule buttons are cramped, section labels look detached, and several apps have small faults. Every fix lands in the shared toolkit, so the apps agree by construction rather than by convention.

## Goals

1. Card pages (settings, lists, Pirita's environment page) start at the title's line and fill a large window in one or two columns (1B).
2. App windows use a larger type ladder with title and label weights (2A).
3. One page-title rule: in the top bar, left, after the side list (3A).
4. One side list: the shared card, full height, with groups and a footer (4A).
5. Capsule buttons with room: 36 high, 18 padding, 14 type; cancel has a plate at rest (5A).
6. One section-label geometry (6A).
7. The eight faults of section 7 and Pirita's P1–P3.

## Non-goals

- No change to the shell (`celestina/src`), the lock, the greeter, polkit or keyring prompts: their `Theme` keeps today's values, and a test pins them.
- No light scheme. No change to colours or the material.
- No SteamGridDB covers (a later unit; the key file is the author's).
- Berilo's own sidebar (276 px) and chrome. Berilo inherits the window ladder and the buttons through the host, and no session runs it.
- No renaming of Rust identifiers or persisted data in Pirita (`Bottle`, `pirita_core`): only product copy changes.

## Anti-goals

- Two active paths for one rule: a column helper in Cuprita and another in Magnetita, a nav in Pirita and another in the kit. A refactor removes the old path in the same delivery.
- Window-size-dependent type (variant 2B, rejected): type follows the text scale only (DESIGN.md §5.4).
- A row longer than 760 px of text-to-control distance on a maximized window.

## Approaches

| | Approach | Trade-off | Decision |
|---|---|---|---|
| A | A window ladder in `Theme`: the app host builds a window theme (type, weights, tracking, control metrics); the shell builds today's theme | Two ladders to document; shell untouched, no security surface | **Chosen by the author, 2026-12-24** |
| B | Change `[type]` and `[control]` globally | One ladder, but the shell, polkit, lock and greeter change unpreviewed; landing waits for the security smoke phases | Rejected |
| C | Each app passes its own sizes | Copies a rule into ten apps | Rejected (anti-goal) |

## Design

### D1 · Tokens (`celestina-style/tokens.toml`)

Existing keys keep their values (the shell reads them). New keys, each with its one-line comment:

| Table | Key | Value |
|---|---|---|
| `[type.window]` | `mini` `caption` `rowSecondary` `body` `rowTitle` `title` `headerCollapsed` `headerExpanded` `display` | 11, 12, 13, 14, 16, 20, 22, 30, 34 |
| `[type.window]` | `weightBody`, `weightTitle`, `weightLabel` | 500, 600, 650 |
| `[type.window]` | `labelTrackingEm` | 0.05 (0.6 px at 12) |
| `[control]` | `windowCapsuleButtonHeight`, `windowButtonPaddingHorizontal` | 36, 18 |
| `[control]` | `sectionLabelInset`, `sectionLabelGapBelow`, `sectionGap` | 16, 8, 24 |
| `[control]` | `navGroupLabelAbove`, `navGroupLabelBelow` | 16, 4 |
| `[control]` | `contentColumnMax` (changed: Cuprita and Magnetita are its only readers), `contentColumnsFrom`, `contentColumnGap` | 760, 1180, 24 |
| `[control]` | `sidebarWidth` (changed: app-only reader `nav.rs`) | 232 |
| `[control]` | `welcomeWidth`, `welcomeWidthWide`, `welcomeWideFrom`, `welcomeTopRatio` | 560, 640, 1600, 0.22 |
| `[control]` | `graphHeightRatio`, `graphHeightMin`, `graphHeightMax` | 0.28, 200, 360 |

`gen-tokens.py` regenerates `celestina-tokens/src/generated.rs`. If the generator does not nest `[type.window]`, use a flat `[typeWindow]` table; the names above stay.

### D2 · Theme and text (`celestina-paint`)

- `Theme` gains the window ladder as a constructor: `Theme::for_window(style: &MaterialStyle)` beside `with_material`. It sets `type_scale` (and `type_base`) from `[type.window]`, the text weights below and `control: ControlMetrics { capsule_height, button_padding, button_text }`, where `button_text` is the ladder's `body`. `with_material` gives the shell's values: today's ladder, weights 500/500/500, tracking 0, capsule 32/14, `button_text` = `row_secondary`. The text scale multiplies both ladders as today.
- Text weights: today `Weight::Regular` and `Weight::Semibold` both render at `theme.text_weight` (`text.rs`, `Weight::wght`). The approved preview's claim that the code already draws titles at 600 was wrong; 2A's 600 is a real change. Add `TextWeights { body, title, label, label_tracking_em }` to the theme and pass it where `text_weight` is passed now. `Semibold` renders at `title` and `Regular` at `body`. A new `Weight::Label` renders at `label` with `Attrs::letter_spacing(label_tracking_em)` (cosmic-text 0.19, tracking in em). `TextStyle` gains no field: its 247 literals stay.
- `celestina-app/src/host.rs` `themed()` calls `Theme::for_window`. `celestina/src/app.rs` keeps `with_material`.
- Pinning test: `Theme::with_material(&default)` returns today's ladder, weights, tracking 0 and capsule 32/14.

### D3 · Controls (`celestina-app/src/controls`)

- `button.rs`: the capsule reads `cx.theme.control` for height, padding and label size. `ButtonKind::Cancel` gets the `Normal` plate and hairline at rest; its hover and press are `Normal`'s. The icon gap stays `spacing::SM`; the glyph stays 16.
- `layout.rs` `section_label`: `Weight::Label`, size `type_scale.mini` (12 in the window ladder), not upper-cased by the toolkit when the copy already is, padding left `sectionLabelInset`, padding bottom `sectionLabelGapBelow`. A new `section(key, label, card)` returns the label above its card with `sectionGap` above the pair, so pages stop spacing labels by hand. An action belongs in the card (a row's end), never on the label line.
- `layout.rs` `row(key, children, enabled, cx)`: the `bool` becomes `RowState { Control, Static, Disabled }`. `Static` is a row that is not a control but whose content is live (Pirita's `"Carpetas que ven"`, whose `"Cambiar"` acts): full ink, no hover, not focusable. `Disabled` keeps `opacity::DISABLED_CONTENT`. The compiler lists every caller; each one is classified, and none is converted blindly.

### D4 · Page layout (`celestina-app-kit`)

A new module `page.rs` (header comment) owns the three page kinds:

- **Card page:** `page::cards(theme, prefix, content_width, sections: Vec<(View, usize)>) -> View`. Each section is the view from `controls::section` and its row count. The content starts at the content area's left edge (nav width + `spacing::LG`, the same line as the bar title). Below `contentColumnsFrom` of content width: one column, at most `contentColumnMax`. At or above it: two columns of at most `contentColumnMax` each, `contentColumnGap` apart; sections keep their order and split at the index that best halves the summed row counts. Grids (Pirita Biblioteca, Fluorita, Siderita) do not use it: they keep filling the width.
- **Welcome:** `page::welcome(theme, prefix, window, title, lead, actions: Vec<View>, below: Option<View>) -> View`. Block `welcomeWidth` (`welcomeWidthWide` from `welcomeWideFrom` of window width), centred horizontally, its top at `welcomeTopRatio` of the body height. `title` at `type_scale.title`, `lead` at `body`, the actions in one row at their own width (main first), `below` under them (RECIENTES).
- **Graph height:** `page::graph_height(width) -> f32` = clamp(`width × graphHeightRatio`, `graphHeightMin`, `graphHeightMax`).

`cuprita/src/column.rs` and Magnetita's `column_width` (`magnetita/src/app.rs:591`) are deleted in favour of `page::cards`.

### D5 · Top bar (`celestina-app-kit/src/topbar.rs`)

- The title rule: in the 48 px bar, left, after the side list (or `windowMargin + BRAND_INSET` with none), at `type_scale.title` and `Weight::Semibold`, never upper-cased; then an optional `status_line`. The brand name sits above the list at `body`.
- Export `topbar::title(theme, prefix, title, trailing)`: the heading alone, for apps whose bar also carries tools (Grafita's tabs, Calcita's, Fluorita's search, Pirita's actions). Turmalina's, Pirita's, Fluorita's, Grafita's, Calcita's and Siderita's own bars build their title with it, which removes their own title styles.
- Every app has a title. The section's name for apps with a list. Calcita: the document's name, or none when no document is open (brand only). Grafita: its tabs are the title (unchanged). Turmalina: the section (`"Dispositivos"`), never the app's name again.

### D6 · Side list (`celestina-app-kit/src/nav.rs`)

- Width `sidebarWidth` (232; plate 216). The card stays full height for every app, Magnetita included.
- A dynamic entry API beside the `Section` one: `side_list_entries(theme, prefix, entries: &[NavEntry], current: usize, window_width, footer: Option<View>)` with `NavEntry::Item { icon, title, badge }` and `NavEntry::Group(label)`. Item titles elide with an ellipsis. A group label is `Weight::Label` at the item icon's x, `navGroupLabelAbove` above and `navGroupLabelBelow` below. The rail hides group labels. The footer (one capsule button: `"Añadir programa"`, `"Añadir carpeta…"`, `"Añadir dispositivo"`) sits at the foot inside the card. `side_list` (the `Section` path) wraps it. Keyboard order and Ctrl+1…9 count items only.
- Pirita (`pirita/src/app/nav.rs`) and Fluorita move to it, and their own lists are deleted.
- Siderita keeps its own sidebar (collapsible groups, per-item eject and favourites), but takes width, plate, item and group-label metrics from `nav.rs` constants and the group-label view. That difference is recorded in DESIGN.md.

### D7 · Per-app changes

| App | Change |
|---|---|
| Cuprita | `page::cards`; `column.rs` deleted |
| Magnetita | `page::cards`; full-height nav; the service state goes to the bar's `status_line` (`"Servicio no disponible"`), and the bottom-left pill goes; the unavailable page uses `page::welcome` |
| Hematita | Performance graph `page::graph_height`; `"Uso"`, `"Frecuencia"`, `"Núcleos"` (and what follows) in one card of `controls::row`s in two columns |
| Turmalina | Title = section; `"Añadir dispositivo"` as the nav footer; the unavailable page uses `page::welcome` (the preview's 4A text wins over 7.2's `"arriba de la lista"`: the two disagreed; author may override) |
| Pirita | D8 |
| Fluorita | Shared nav with counts and the `"Añadir carpeta…"` footer; the album heading (`"Sounds of Lofi"`) becomes `controls::section` with its tracks in a card |
| Grafita | `page::welcome`: title `"Sin documento"`, lead the current `LEAD`, `"Abrir archivo…"` (main) and `"Documento nuevo"`, RECIENTES below |
| Calcita | `page::welcome` with its current copy; `"Abrir…"` stops stretching; bar title = document name |
| Siderita | Its bar gains brand and title (`"Inicio"` and the item count as `status_line`); the centred upper-case heading (`siderita/src/window/heading.rs`) goes; the path field's crumbs start at the left |
| Berilo, Selenita | Compile and pass their tests with the window ladder; no layout change |

### D8 · Pirita

- **P1A · `"Entornos"`.** In `pirita/src/copy.rs`, every `"botella/botellas/BOTELLAS"` becomes `"entorno/entornos/ENTORNOS"` with Spanish agreement fixed (`"la botella"` → `"el entorno"`). `"Bottles"` stays only where the text speaks of the Bottles app: `FOUND_BOTTLES` becomes `"ENCONTRÉ 3 ENTORNOS EN BOTTLES"` (count formatted), the import button `"Importar 3 entornos"`, `FROM_BOTTLES_NOTE` keeps `"Bottles"`. Tests that assert copy follow.
- **P2A · Covers.** `ui::cover` without art shows only the gamepad glyph centred on the placeholder plate, with no name in it. The name below (`pirita-tile-name`) is one line cut with an ellipsis to the tile width.
- **P3 · Live rows.** The `"Carpetas que ven"` row is `RowState::Static`. Dependencies: the `"Instalar dependencias"` button leaves the label line and becomes the end of the deps summary row (`"Instalar"`). While it cannot act (`!tools_ready || installing`), the row's second line says why (copy in `copy.rs`, for example `Faltan herramientas: winetricks`) and the button is `enabled = false`. An installed dependency row drops its ad hoc `opacity(0.6)` (`deps.rs:236`) for `RowState::Static` plus a check glyph.
- The environment page and the import page use `page::cards` and `controls::section`.

### D9 · DESIGN.md (`celestina-style/DESIGN.md`)

§5.4 gains the window ladder beside the shell's, saying which surface uses which. §6.2's control table gets the window capsule row and the section-label row. `CelestinaTopBar`'s row states the title rule. The Cuprita sidebar row becomes the suite's (232, rail 56, card full height, groups, footer). A new "Page kinds" paragraph covers cards, welcome and graph. It also records Siderita's documented sidebar difference.

## Verification

- Tests per piece: the shell theme pin; the window ladder values; button metrics per theme; `RowState` per kind (opacity, focusable, interactive); `page::cards` at 900/1180/2560 (columns, widths, start x = bar title x); `page::welcome` geometry; `graph_height` clamps; nav entries (groups skipped by keys and shortcuts, ellipsis, footer inside the card, rail hides groups); Pirita copy has no `"botella"` (`rg -i 'botella' pirita/src/copy.rs` empty), cover without art has no text child; the folders row's opacity is 1.
- No nest, smoke or screenshots unless the author asks (rule of 2026-12-17). The evidence says what was not seen on screen: every visual result above.
- The landing rebuilds the shell (its inputs include `celestina/crates` and `tokens.toml`). The shell's behaviour is pinned by the theme test, and `session-checks.py celestina` runs.

## Left to the builder

- The exact split of `page::cards` when the counts tie (prefer the left column).
- Copy wording for P3's reasons, from the real conditions in `pirita/src/app/bottle.rs`.
- Where the gallery shows the window ladder and the new pieces (`celestina-gallery`).

## Calls made in this design (author may override)

1. 4A over 7.2 for `"Añadir dispositivo"` (footer, not top).
2. Grafita's welcome gains the title `"Sin documento"`.
3. Calcita shows no bar title without a document.
4. Siderita keeps its own sidebar on shared metrics.
5. Pirita renames copy only, not identifiers.
