# LIQ-2 · Liquid glass: plates everywhere, shell liquid apart, blur steps

Follow-up to LIQ-1 (`f53f2d21`). Spec: `docs/superpowers/specs/2026-12-20-liquid-glass-material-design.md`; this plan changes it where it says so ("Spec changes"). Approved preview: `/home/toni/CODIGO/previews/2026-12-18-vidrio-liquido/index.html` v30 (template `template.html`), section 0e. Approved by the author on 2026-12-20: plates for every grey content panel, no fill under the tray menu's card, shell liquid set apart from the windows', liquid blur in eight fixed steps up to near opaque.

Size: one delivery, four chunks, one landing. Not a security path: no smoke, no nest, no screenshots.

## What the author saw (2026-12-20 recording, LIQ-1 installed)

- Siderita's side panel and Hematita's content panels are a grey translucent `Role::Card` fill with the wallpaper sharp through it. Only boxes marked `View::glass_plate()` become plates; LIQ-1 marked four shared pieces (app-kit `nav`, `controls::layout::card`, `usage_list`, `treemap`). 25 app sites still paint `Role::Card` unmarked.
- The tray menu's card in the shell (an app's menu opened under its row) sits on a grey `Role::ControlFill` box.
- In Cuprita's `Material` page, scrolling makes the chosen segment's marker of the weight control stay put for a moment, then slide to the control.
- The liquid blur knob tops out at 150 % of one pass: barely stronger. The author wants up to near opaque, in steps.
- The author wants more blur on the shell (bar, Island, menus, notices) than on app windows, whose content already sits on plates.

## Spec changes

- Plates: "Plates (sidebar, cards: content inside a window)" now means every content panel that sits straight on a window's liquid. A box inside a plate keeps its own fill (control tracks, fields, chips): plates never stack.
- Floating surfaces stay liquid only. The tray menu's card loses its fill: rows on the liquid.
- "Everything configurable": the compositor's liquid values (blur passes and offset, saturation, brightness, refraction reach/band/thin, knee on/off/start/ceiling) exist twice, windows and shell. Rim, ink, text, plates, shapes and colours stay common.
- Cuprita `Material`: a first card `"LÍQUIDO"` with a segmented control `"Ventanas"` / `"Shell"`; the `"VIDRIO"`, `"REFRACCIÓN"` and `"CONTRASTE"` cards edit the chosen one. The liquid blur is a segmented control of eight steps, labelled `"1"`…`"7"`, `"Opaco"`.

The session updates the spec's table and Cuprita paragraph in its branch with these lines.

## Models (heuristic estimate)

| Chunk | Model | Reasoning | Why |
|---|---|---|---|
| Session `"LIQ-2 · Celestina: placas y líquido del shell"` | Sonnet 5.5 | medium | follow-up fixes on known code, not a sensitive path |
| 1 slide under a carried scroll | Sonnet subagent | high | tree motion logic, easy to break other slides |
| 2 plates sweep + tray card fill | Sonnet subagent | medium | mechanical with one rule per site |
| 3 shell liquid in settings + KDL | Sonnet subagent | medium | one struct, keys, writer, tests |
| 4 Cuprita card and blur steps | Sonnet subagent | medium | one section on existing controls |
| LIQ-2.R review | Opus 5.5 | high | other than the implementers; 2 rounds |

Fable not used. Raise reasoning before model. Evidence records model, reasoning, rounds and defects per chunk.

## Global constraints

- `CARGO_BUILD_JOBS=3`; at most two sessions compiling. Load < 8 before a battery.
- Chunk = one commit, checked only by `cargo check -p <crate>` and `cargo test -p <crate> <filter>`. Battery, `/simplify`, review and landing once, at the end.
- No new dependency. No material value as a literal in a paint or layout path.
- New source files start with a one- or two-line header. Comments only for what code does not say.
- Subagent briefs: the chunk text copied from here, files, rules, commands; "do not read the landing contract or the ledger, do not write plans, do not run clippy, the battery or smoke".

## LIQ-2 · Celestina

Repo `/home/toni/CODIGO/CELESTINA`. Worktree `scripts/worktree.sh open suite LIQ-2` (branch `unit/suite/LIQ-2`). Before each area: `python3 scripts/agent-context.py PATH` and `code-map PATH`, then `rg`.

Ledger: one row in TRK-1 (`docs/plans/active/2026-11-25-cel-tracks-docs.md`), id `LIQ-2`, prefix `suite:`, evidence `docs/evidence/2026-12-DD-liq-2.md`. The session reads `docs/contracts/landing.md` only when it lands. Kind `maintenance` (LIQ-1 and ANIM-1 did the same: the tool refuses a suite milestone).

### Chunk 1: a sliding node keeps its place under a carried scroll

**Files:** `celestina/crates/celestina-ui/src/layout.rs` (the move pass around the `let (moved, own) = if slot.carries` block and its `stack.extend`), its `tests` module.

Cause: in a tree that swaps by fading (`all_jump`), every node under a `carries()` scroll column jumps and hands `(0, 0)` to its children. A `slides()` node below them (the segmented control's selected marker, `controls/segmented.rs::selected_plate`) then measures the whole scroll as its own move and slides from where it was drawn.

- [ ] Test first, next to the existing carries test (`scrolled(offset, carries)`): all-jump tree, carried column, a plain box, a `slides().at_once()` child; scroll by 60; the child's drawn offset is 0 at once.
- [ ] Fix: carry the displacement through jumping nodes that sit under a carrying ancestor (stack entries carry a `carried` flag; a jumping node under it passes its own `moved`, not `(0, 0)`). Outside a carried subtree nothing changes.
- [ ] Existing slide tests still pass: a marker moved to another row still slides; a tab swap still jumps.

Commands: `cargo check -p celestina-ui`, `cargo test -p celestina-ui layout`, `cargo test -p celestina-app segmented`.

### Chunk 2: every grey content panel becomes a plate

Rule per site: a `Role::Card` box that sits straight on the window's liquid (a panel, a column, a list's body, a drop zone) gets `.glass_plate()` and the window's plate radius (`cx.theme.radius_lg`). A box inside a plate, a frosted card over the window (`frosted()`), a control's track (`controls/segmented.rs`) and test code stay as they are. When unsure, read the parent chain up to the window.

Sites (`rg -n '\.fill\(Role::Card' -g '*.rs'`, LIQ-1 main):

| App | Sites |
|---|---|
| Siderita | `siderita/src/window/side.rs:336` (side panel), `window/info.rs:141`, `window/card.rs:266`, `parts/src/phone.rs:229`, `parts/src/quicklook/text.rs:131` |
| Hematita | `hematita/src/storage/locations.rs:91`, `storage/browse.rs:115`, `storage/analysis.rs:358`, `:606`, `:657`, `services/mod.rs:721`, `processes/table.rs:996`, `performance/mod.rs:651`, `:752` |
| Calcita | `calcita/src/errors.rs:90`, `edit.rs:713`, `open.rs:112`, `canvas.rs:380`, `tools.rs:445`, `note.rs:74`, `links.rs:231`, `:292`, `forms.rs:350`, `bar.rs:197` |
| Magnetita | `magnetita/src/app.rs:652`, `devices/view.rs:91`, `:508` |
| Grafita, Fluorita | `grafita/src/drop.rs:34`, `fluorita/src/drop.rs:39` |

- [ ] Each site decided by the rule; the evidence lists the ones left as fill and why.
- [ ] Shell: `celestina/src/sheet/tray_overflow.rs::card_box` drops `.fill(Role::ControlFill)`; the box keeps its size and radius (the pane is painted in it).
- [ ] Tests: one per app touched that builds its main view and asserts `Tree::plates` holds the panel (pattern: `celestina/crates/celestina-ui/tests/plates.rs`); the overflow test that the card box has no fill.

Commands per crate touched: `cargo check -p <crate>`, `cargo test -p <crate> plate`.

### Chunk 3: the shell's liquid apart from the windows'

**Files:** `celestina-rs/crates/celestina-settings/src/material.rs`, `src/niri_material.rs`, `tests/material.rs`; `celestina-style/tokens.toml` only if a new default is needed (none expected).

- [ ] `pub struct Liquid { passes, offset, saturation, brightness, refraction: Refraction, contrast: Contrast }` for the shell; `Material` gains `shell: Liquid`. Windows keep `glass` (passes, offset, saturation, brightness and the rim), `refraction`, `contrast`. Shell defaults equal the windows' token defaults.
- [ ] `[material]` keys `shell_liquid_passes`, `shell_liquid_offset`, `shell_liquid_saturation`, `shell_liquid_brightness`, `shell_refraction_reach`, `shell_refraction_band`, `shell_refraction_thin`, `shell_knee`, `shell_knee_start`, `shell_knee_ceiling`; same ranges and clamps as the windows' (knee ceiling ≤ 0.42). A file without them reads the defaults. `reset_shell()`; `reset_all()` resets it.
- [ ] `render_niri_material`: the `window-rule` (and its `popups`) writes the windows' liquid; the `layer-rule` (and its `popups`) the shell's. Plates stay common in both.
- [ ] Tests: round trip of the new keys; an old file without them; the KDL has different `passes`/`offset` in the two rules when they differ; clamps.

Commands: `cargo check -p celestina-settings`, `cargo test -p celestina-settings material`.

### Chunk 4: Cuprita — `"LÍQUIDO"` card and blur steps

**Files:** `cuprita/src/material/{mod.rs,view.rs,tests.rs}`, `cuprita/src/copy.rs`, `cuprita/src/material/worker.rs` only if the write path needs it.

- [ ] First card `"LÍQUIDO"`: one row `"Ajustar el de"` with a segmented control `"Ventanas"` / `"Shell"` (`controls::segmented`, as the weight row) and the note `"Vidrio, refracción y contraste se guardan por separado para las ventanas de las apps y para el shell (barra, isla, menús, avisos). Placas, letra, formas y colores son comunes."`. The target is page state, not saved; it starts at `"Ventanas"`.
- [ ] `"VIDRIO"` (blur, saturation, brightness), `"REFRACCIÓN"` and `"CONTRASTE"` read and write the chosen target. `"Filo de luz"` stays in `"VIDRIO"` and is common. A card's reset resets the chosen target's values of that card; `"Restablecer todo"` resets both.
- [ ] Liquid blur: the strength slider becomes a segmented control of eight steps, labels `"1"`…`"7"`, `"Opaco"`. Each step sets `(passes, offset)`; starting table, tuned by eye after landing:

  | Step | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 (`"Opaco"`) |
  |---|---|---|---|---|---|---|---|---|
  | passes | 1 | 2 | 2 | 3 | 3 | 4 | 5 | 6 |
  | offset | 1.5 | 1.6 | 3.2 | 2.8 | 4.7 | 3.8 | 3.0 | 2.4 |

  Step 1 is today's default. A saved value off the table shows the nearest step (by `offset · 2^passes`). The table is a `const` in `cuprita/src/material/mod.rs` with that comment; values stay inside `range::PASSES` and `range::OFFSET`.
- [ ] Plate blur keeps its slider.
- [ ] Tests: switching target shows the other values; a step writes its pair; nearest step of an odd pair; reset of one card touches one target; reset all touches both.

Commands: `cargo check -p cuprita`, `cargo test -p cuprita material`.

### Delivery end

- [ ] Spec lines changed in the branch ("Spec changes" above); `celestina-style/DESIGN.md` plate rule if it names the four pieces only; `stop-slop` on the changed docs.
- [ ] `cargo fmt`, then `python3 scripts/session-checks.py <project>` for each project touched (celestina, cuprita, siderita, hematita, calcita, magnetita, grafita, fluorita; celestina-rs crates by their own checks). More than 2 runs explained in the evidence.
- [ ] `/simplify` in the session; review LIQ-2.R (Opus 5.5, high, `/code-review`), 2 rounds.
- [ ] Land per `docs/contracts/landing.md`, kind `maintenance`, no smoke. Evidence: models, rounds, defects, battery runs, what nobody saw on screen (all of it: plates per app, the tray card, Cuprita's card, the steps on niri).

### Validation (author)

- VAL-LIQ-2-1: every app's grey panels are plates; the tray menu's card sits on the liquid.
- VAL-LIQ-2-2: `"Shell"` blur up makes the bar, Island and menus frostier, windows unchanged; `"Opaco"` is near opaque.
- VAL-LIQ-2-3: scrolling Cuprita's `Material` page, the weight control's marker moves with the control.
