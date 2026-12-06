# Suite Identity Implementation Plan

> **Repository copy of 2026-12-06**, added by `CEL-TRACKS-DOCS-33` (see
> [ADR 0014](../../decisions/0014-suite-identity.md)). The original was written in the author's
> workspace. Every path under `/home/toni/CODIGO/`, and every relative path to a `previews/`
> folder (relative to that directory), points into the author's workspace, outside the repository:
> it is not tracked, may move, and is not a link. First-person remarks are the drafting agent's.
> Spanish phrases of the original are paraphrased in English or kept as literals in code spans.
>
> IDN-1 is delivered by this copy and the ADR; its checkboxes below stay as written. The other
> units are not started.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to
> implement one unit of this plan task by task. Each unit below is one execution session. Steps use
> checkbox (`- [ ]`) syntax for tracking.

**Goal:** make the approved identity the suite's real contract (tokens, typeface) and tint the
neutral state fills of the shell and the applications with one tone per output taken from the
wallpaper.

**Architecture:** `tokens.toml` stays the single source and gains the level, hairline and `[tint]`
values. The shell computes the mean colour of each decoded wallpaper on its existing worker, turns
it into a tone with one Rust function in `celestina-tokens`, and publishes the tones to a state file
owned by `celestina-settings`. The shell tints per output at paint time; the Qt applications follow
the file through their Rust adapters and tint with its `default`.

**Tech stack:** Rust (femtovg, cosmic-text, notify), QML/Qt for the present applications, Python
(stdlib) for the token generator and guards, nested niri for visual checks.

**Spec:** [the design](../specs/2026-12-06-suite-identity-design.md) (this plan's design) and
[the direction design](../specs/2026-11-26-suite-identity-direction-design.md) (the approved look; all
level and colour values). Executors read both.

**Checked against the repository** on 2026-12-06 by a read-only builder pass over `main` at
`c050d83d`. Line numbers come from that pass; recheck them before editing. Nothing here was built or
run.

## Global Constraints

- Repository: `/home/toni/CODIGO/CELESTINA` (the repository checkout itself, the one exception to the
  workspace note above), `main` at 1.78.0. Paths are relative to it unless they
  start with `/`.
- **Unit ids and ledgers.** `IDN-1` … `IDN-7` are this plan's labels, not repository ids. The
  repository allows one active plan per checkpoint and one landing commit per unit under one
  registered prefix that covers every path it touches (`docs/governance/change-policy.md`,
  `docs/contracts/landing.md`, `docs/contracts/versioning.md`). So each unit declares its row in the
  ledger its files belong to, with the next free id there: the style plan
  (`celestina-style/docs/plans/active/2026-11-25-shell-track-icons.md`) for style and token work, the
  shell's tracks plan (`celestina/docs/plans/active/2026-11-25-cel-tracks.md`, `CEL-D-nnn` for design,
  `CEL-I-nnn` otherwise) for shell work, the suite's standing documents plan (`TRK-1`) for IDN-1. A
  unit whose files span two ledgers lands as a stacked pair, the way `STYLE-SHELF-1` and `CEL-D-030`
  did (read those two rows and their commits first). The row's "Intended change" names its `IDN-n`.
  The author approved this hosting, and this plan, on 2026-12-06.
- Before editing: `python3 scripts/agent-context.py PATH`, read the ledger, declare the row, work in
  a worktree made with `scripts/worktree.sh`.
- Repository text is English. Spanish appears in repository documents only as a literal inside a
  code span; the author's words are paraphrased in English, never quoted. Product copy is Spanish;
  every message to the author is Spanish.
- No commit, push or landing without the author's direct word. Landing is
  `python3 scripts/land-unit.py <branch> --kind <kind>`; the classifier blocks it, so give the author
  the command.
- `cargo` runs with 3 jobs; at most two sessions compile at once. `celestina-tokens` and
  `celestina-settings` are tested from `celestina-rs/`; `celestina-paint`, `celestina-ui`,
  `celestina-lock`, `celestina-greeter` and `celestina` from `celestina/`.
- **Nests.** Never run `celestina` against the live session: nested niri only, through
  `celestina/scripts/dev-session.sh --own-bus`, one nest at a time. An interactive nest inherits the
  real `XDG_CONFIG_HOME` and `XDG_STATE_HOME` (`dev-session.sh:460-462`). From IDN-5 on, every nest
  run, for the shell and for an application alike, sets `XDG_STATE_HOME` to a scratch directory, or it
  will write the author's real `palette.toml` and tint the author's live session.
- Any visible change needs a faithful preview approved by the author before code. Approved for this
  plan: `/home/toni/CODIGO/previews/2026-12-06-identidad-decisiones/` and the boards of
  `/home/toni/CODIGO/previews/2026-11-26-suite-identity/web/`. A unit that shows something those do not
  cover makes its own board first.
- The accent stays `#3e91ff`. Dark scheme only. Icons stay Lucide.
- Contrast floors: 4.5:1 text, 3:1 meaningful shapes, checked on the painted pair.
- Nothing edits `CelestinaDesignTokens.qml` or `celestina-tokens/src/generated.rs` by hand. Every
  key of `tokens.toml` keeps a one-line `#` comment above it. No colour literal in Rust or QML that
  is not a token.
- Minimum evidence for every unit: `bash scripts/check-architecture-contract.sh` (it runs the radius
  and glass contracts with their arguments; do not call those two scripts bare). Style changes add
  `celestina-style/scripts/verify-production.sh` and the `complete-production.sh` of each affected
  consumer. Evidence files go under the `docs/evidence/` of the row's owner, from its template, and
  the row's author-validation field is filled as the ledger requires.
- Review rounds: 2 per unit (the second only rereads the fixes). `/simplify` on the code and
  `stop-slop` on docs before the review. Final review with `/code-review` on a model other than the
  implementer's.
- Verification is proportional: the narrowest proof that shows the change; no capture matrices.

## Order and dependencies

```
IDN-1 → IDN-2 ─┬→ IDN-3
               ├→ IDN-5 ─┬→ IDN-6 (also needs IDN-4)
               └→ IDN-4 ─┘   └→ IDN-7
```

After IDN-2 lands, IDN-3, IDN-4 and IDN-5 touch disjoint source files, but only two may compile at
once: run IDN-3 and IDN-5 first, then IDN-4. IDN-2 changes how the shell looks before IDN-4 finishes
it, so land IDN-2 and IDN-4 close together. IDN-4 and IDN-6 edit `celestina-ui`, which the Rust
application base (session B) is about to split: whoever lands second rebases.

## Review Focus

1. **No palette file:** every client paints the white washes; nothing waits, loops or panics. Tests:
   IDN-5 T2, IDN-6 T2, IDN-7 T1.
2. **A malformed or huge palette file** (a half-written rename, 10 MB, another program's text): read
   as "no tone". Test: IDN-5 T2.
3. **A wallpaper that is pure grey, black or white:** the tone is defined; no division by zero.
   Test: IDN-5 T1.
4. **An output unplugged, its wallpaper removed, another client holding its background, or the
   wallpaper duty switched off, while a tone is published:** the entry leaves the file; with no entry
   left the file is removed. Test: IDN-5 T3.
5. **`wallpaper_tint = false` written while applications run:** the tint goes on the next change
   event, without a restart. Tests: IDN-5 T2 (`follow_look`), IDN-6 T2.

---

## IDN-1 · Decisions in the repository

Small. Documents only, under the suite's standing documents plan `TRK-1`
(`docs/plans/active/2026-11-25-cel-tracks-docs.md`); prefix `suite`.

**Files**
- Create: `docs/decisions/0014-suite-identity.md`; add its row to `docs/decisions/README.md`
- Create: `docs/superpowers/specs/2026-12-06-suite-identity-design.md`,
  `docs/superpowers/specs/2026-11-26-suite-identity-direction-design.md`,
  `docs/superpowers/plans/2026-12-06-suite-identity.md` (where `docs/README.md:76-90` puts working
  specs and plans)
- Create: `docs/evidence/2026-12-06-suite-identity-previews.md` from the evidence template, with
  `niri-comparacion.png` copied beside it

### Task 1: ADR 0014 and the documents

- [ ] Read `docs/governance/documentation.md`, `docs/governance/change-policy.md`,
  `docs/standards/language.md`, `docs/decisions/README.md` and the `TRK-1` plan's scope. If `TRK-1`
  does not admit an ADR, stop and ask the author where it goes.
- [ ] Write ADR 0014, in English, paraphrasing: sealed decision 2 reopened (Geist for the interface,
  Geist Mono for code only); sealed decision 1 confirmed (accent untouched; the wallpaper tone tints
  neutral state fills only); one tone per output from the mean of its wallpaper; the palette state
  file; the new controls deferred to a second plan; where each unit's ledger row lives.
- [ ] Copy the three documents. Rewrite every quoted Spanish phrase as an English paraphrase or a
  code-span literal, and mark every path under `/home/toni/CODIGO/` as the author's workspace,
  outside the repository.
- [ ] `bash scripts/check-architecture-contract.sh`. Expected: passes, the language guard included.
- [ ] One commit, subject per `change-policy.md` for a `TRK-1` documents row.

---

## IDN-2 · Token base

Large. A style-plan row, with a stacked shell row if the Rust consumers cannot ride it.

**Files**
- Modify: `celestina-style/tokens.toml` (`[ref]`, `[scheme.dark]`, `[haze]`, `[glass]`, `[opacity]`)
- Modify: `celestina-style/scripts/test-gen-tokens.py` (the `RECIPES` table, lines 29-80)
- Regenerate: `celestina-style/CelestinaDesignTokens.qml`, `celestina-rs/crates/celestina-tokens/src/generated.rs`
- Modify: `celestina-style/scripts/check-contrast-contract.py`; create
  `celestina-style/scripts/test-contrast-contract.py`; register it in `docs/projects.toml:160`
  (`verification_inputs`), in `scripts/production_artifact.py:667` if that list names the guard's
  tests, and in `celestina-style/scripts/verify-production.sh`
- Modify: `celestina-style/CelestinaTheme.qml` (`ColorScheme` near 333-336, 406, 448-450, 527, and the
  derivations), `CelestinaSurface.qml`, `GlassSurface.qml`, `GlassCard.qml`, `CelestinaRowHighlight.qml`,
  `gallery/`
- Modify tests: `celestina-style/tests/tst_glasssurface.qml` (174, 200, 214, 262 pin the grain),
  `tests/tst_tokendata.qml:47`, `celestina-rs/crates/celestina-tokens/src/lib.rs:41-49`,
  `celestina/crates/celestina-paint/src/theme.rs:446,491` (`grain_alpha == 0.15`)
- Modify: `celestina-rs/crates/celestina-tokens/src/niri_colours.rs:34-51` (`SEALED`) only for
  `compositorGlassFallback`
- Modify: `celestina-style/DESIGN.md` (header, §1, §2, §5.1, §5.2, §5.3, §7)
- Reference, not to copy blindly: `/home/toni/CODIGO/previews/2026-12-06-identidad-decisiones/proto-identity-worktree.patch`
  (the prototype's token diff; its window is at 0.86, the decision is 0.90)

**Token values** (`#aarrggbb`):

| Key | Value | Note |
|---|---|---|
| new `ref.graphite`, `ref.graphiteLift`, `ref.textMid` | `#101115`, `#1c1e25`, `#bfc5ce` | `ref.night` stays: it is still the ink on accent, danger, warning and success and the target of the `accentPressed` mix |
| `canvas` | `#101115` | recipe `ref.graphite` |
| `compositorGlassTint` | `#e6101115` | window at 0.90 |
| `card` | `#11ffffff` | white 6.7 %, the value seen in the nest; a literal with its comment |
| `glassTint`, `panelTint` | `#cc1c1e25` | floating at 0.80; `[haze].tint` becomes 0.80; `panelTint` becomes a literal and `[opacity].panelTint` is removed |
| `glassTintStrong` | `ref.graphiteLift` at its present alpha | |
| `compositorGlassFallback` | `#f51c1e25` | update `SEALED` and its test in the same commit |
| `controlFill` / `controlHover` / `controlPressed` | `#21ffffff` / `#30ffffff` / `#0fffffff` | 13 / 19 / 6 % |
| `inputFill`, `pillFill` | `#1affffff`, `#21ffffff` | 10 %, 13 % |
| `inputBorder` | `#1fffffff` | the control hairline |
| `contentHover` / `pressedWash` | `#0dffffff` / `#1affffff` | grey 5 / 10 %; recipes become literals |
| new `pieceHover` / `piecePressed` | `#1affffff` / `#38ffffff` | a bar piece, 10 / 22 %, as painted today |
| `textFaint` | `#9ba3af` | recipe `ref.textLo`; the key stays |
| new `textMutedFloating` | `#bfc5ce` | recipe `ref.textMid` |
| new `hairlineWindow` / `hairlineCard` / `hairlineControl` / `hairlineControlHover` / `hairlineFloating` | `#11ffffff` / `#13ffffff` / `#1fffffff` / `#33ffffff` / `#2effffff` | 6.5 / 7.5 / 12 / 20 / 18 % |
| `[haze].grain`, `[glass].canvasNoiseOpacity` | 0 | |

Unchanged on purpose: `divider`, `dividerStrong`, `inputFillFocus`, `surfaceHover`, `surfaceSelected`,
`[shadow]` (IDN-4 decides shadows), `[radius]`, `[size]` and `[control]` (the new controls are a
second plan), `[haze].contentStrength`, `[haze].veilStrength`. `glassHighlight` also stays: its only
use is the tint of the contextual veil (`GlassSurface.qml:85`), not a lit edge; removing it belongs
with the controls plan.

### Task 1: Secondary text on a lighter fill (measure, then maybe a board)

- [ ] In nested niri (the prototype binary in `/home/toni/CODIGO/CELESTINA.worktrees/celestina-PROTO-IDENTITY`,
  runner `/home/toni/CODIGO/previews/2026-11-26-suite-identity/niri/run-app.sh`), capture Cuprita over
  the whitest wallpaper and read, as `contrast.py` does (brightest 0.5 % of the region), the contrast
  of `#9ba3af` on a card row with the hover fill, and of a field's placeholder on the field's fill.
- [ ] If both read 4.5:1 or more: keep two secondary tones, go on.
- [ ] Otherwise stop and show the author a board (the `InvFilas` board is the model): a card row at
  rest, hovered and pressed, and a field with its placeholder, in three columns: today's `#9ba3af`;
  `#bfc5ce` as the only secondary tone (recommended); `#bfc5ce` only on a hovered or pressed row and
  on a control's fill. Apply the author's pick to `textMuted` or to a new `textMutedOnFill` role and record it
  in the row.

### Task 2: The contrast guard composites the real stack

**Interfaces**
- `check-contrast-contract.py` already has `composite(foreground: RGBA, background: RGBA)` on 0..1
  tuples (near line 63) and runs its checks at import. Produces: the checks moved under `main()` so
  the module can be imported (load it with `importlib`, as `test-gen-tokens.py` does for the
  generator), and a declared stack per surface role: window over the hostile extreme, card over
  window, control over card, floating over the hostile extreme.

- [ ] Write `test-contrast-contract.py`, failing first:
  - `card` over `canvas` composites to `#202125` within 1 per channel;
  - `textMuted` on card-on-window-on-white passes 4.5:1 with the window at 0.90 and fails at 0.72;
  - `textMutedFloating` on floating-on-white passes 4.5:1; `textMuted` on the same fails.
- [ ] Refactor and implement. The hostile extremes stay pure black and pure white.
- [ ] Add one `require` for the ghost row: `contentHover` over the composited card against that card,
  floor 1.2:1. Today the guard checks `surfaceHover` there (near line 240), which is a different token.
- [ ] `python3 celestina-style/scripts/test-contrast-contract.py`. Expected: pass. Register the test
  in the three places listed under Files.

### Task 3: Token values, the QML scheme and the components (one task: a parity test couples them)

`test_every_scheme_role_of_celestina_theme_is_a_key` (`test-gen-tokens.py`, near 118) requires the
keys of `[scheme.dark]` to match, in order, the `required property color` list of `ColorScheme` in
`CelestinaTheme.qml`. Adding a role to one without the other fails.

- [ ] Update the pinned tests first: `celestina-tokens/src/lib.rs:41-49` (canvas `16, 17, 21`, the
  new glass tint, control fills, `haze::GRAIN == 0.0`), `theme.rs:446,491`, `tst_tokendata.qml:47`,
  the grain assertions of `tst_glasssurface.qml`. Run `cargo test -p celestina-tokens` from
  `celestina-rs/`. Expected: fail.
- [ ] Edit `tokens.toml` to the table; update `RECIPES`; add the new roles to `ColorScheme` and its
  mapping in `CelestinaTheme.qml`, in the same order.
- [ ] `python3 celestina-style/scripts/gen-tokens.py`, then `--check`, then
  `python3 celestina-style/scripts/test-gen-tokens.py`. Expected: clean.
- [ ] `CelestinaTheme.qml`: `contentHover` and `pressedWash` come straight from the tokens (no accent
  mix); expose the hairline roles and `textMutedFloating`.
- [ ] `CelestinaSurface.qml`, `GlassSurface.qml`, `GlassCard.qml`: a 1 px inner border in the level's
  hairline role; no grain; floating surfaces use `textMutedFloating` for secondary text. Map the
  undrawn roles (`Tonal`, `Elevated`, `Panel`, `badgeFill`) onto levels 1 and 2 and write the mapping
  in `DESIGN.md` §5.2.
- [ ] `python3 celestina-style/scripts/check-contrast-contract.py`. Expected: passes. If the ghost
  row fails at 5 %, set `contentHover` to `#0fffffff` and note it in the row.
- [ ] `python3 scripts/check-sealed-colours.py`; `bash celestina-style/scripts/check-style-contract.sh`.
- [ ] From `celestina-rs/`: `cargo test -p celestina-tokens`. From `celestina/`:
  `cargo test -p celestina-paint` and `cargo build -p celestina -p celestina-lock -p celestina-greeter`.
  Fix `theme.rs` only where a changed key breaks the build.
- [ ] `bash celestina-style/scripts/build-production.sh && bash celestina-style/scripts/verify-production.sh`.
- [ ] The gallery and Cuprita in nested niri over the whitest wallpaper, one capture each. Compare
  with boards `Main` and `InvContenedores`.

### Task 4: `DESIGN.md` and the consumers

- [ ] Rewrite the sections listed under Files (not §5.4 and §9.2: IDN-3 owns those): the four-level
  table, the hairline rule, state as a move between levels, grey content hover, the window corner at
  niri's 14. Run `stop-slop` on the changed prose.
- [ ] `complete-production.sh` of every Qt consumer in `docs/projects.toml`, one at a time.
- [ ] `bash scripts/check-architecture-contract.sh`.

---

## IDN-3 · Geist

Small. Style row plus a stacked shell row.

**Files**
- Create: `celestina-style/fonts/Geist-Variable.ttf`, `celestina-style/fonts/GeistMono-Variable.ttf`
  (renamed on copy: the upstream names carry `[wght]`, and the scripts below do not quote file
  names), and Geist's `OFL.txt` replacing `celestina-style/fonts/LICENSE.txt`
- Delete: `celestina-style/fonts/InterVariable.ttf`
- Modify (style): `fonts.qrc:3`, `CMakeLists.txt:210`, `CelestinaTheme.qml:679-693`,
  `gallery/Gallery.qml:26`, `DESIGN.md` §5.4 and §9.2, `README.md`, `STATUS.md`
- Modify (shell): `celestina/crates/celestina-paint/src/text.rs` (`INTER_FILE` at 24,
  `TextError::InterMissing` at 59-60, 226, 402, tests at 361, 368, 378),
  `celestina/crates/celestina-lock/src/paint.rs:28` (`include_bytes!`) and `:363`,
  `celestina/crates/celestina-ui/src/testing.rs:32`, `celestina/crates/celestina-ui/tests/field.rs:42`,
  `celestina/src/island/pages/mod.rs:260`, `celestina/scripts/deploy-production.sh:37`,
  `celestina/scripts/greeter-rehearsal.sh` (every `InterVariable.ttf`, 559-831),
  `celestina/contrib/greetd/install.sh:68,76`, `celestina/README.md:688,696`,
  `celestina/tests/greeter_scripts.rs:596` (it compares the install command's text)

### Task 1: Get the files and check them (gate)

- [ ] Ask the author before downloading: the two variable TTFs and `OFL.txt` from the
  `vercel/geist-font` release on GitHub; state file names and sizes.
- [ ] `python3 -c "from fontTools.ttLib import TTFont; f=TTFont('celestina-style/fonts/Geist-Variable.ttf'); print(sorted({r.FeatureTag for r in f['GSUB'].table.FeatureList.FeatureRecord})); print([(a.axisTag,a.minValue,a.maxValue) for a in f['fvar'].axes]); print(f['name'].getDebugName(1))"`.
  Expected: `tnum` in the features, a `wght` axis covering 400 and 600, and the family name the tests
  will pin.
- [ ] If `tnum` is missing: stop and tell the author; the bar's figures depend on it.

### Task 2: The shell, the lock and the greeter

**Interfaces**
- Produces: `text.rs` `const FONT_FILE: &str = "Geist-Variable.ttf"` replacing `INTER_FILE`;
  `TextError::FontMissing` replacing `InterMissing`.

- [ ] Change the pinned family name in the tests of `text.rs` and `celestina-lock/src/paint.rs:363`
  and the expected text in `greeter_scripts.rs:596`. From `celestina/`:
  `cargo test -p celestina-paint -p celestina-lock` and `cargo test -p celestina --test greeter_scripts`.
  Expected: fail.
- [ ] Rename and repoint everything listed under Files (shell). Expected: the same commands pass,
  and `cargo test -p celestina-ui`.
- [ ] One nested-niri capture of the bar and the clock page; compare with the Geist column of the
  approved preview, section 3. Two captures a second apart: the clock's digits keep their positions.
- [ ] Tell the author: the greeter's installed font under `/usr/local/share/celestina/fonts/` changes
  name, so it needs `contrib/greetd/install.sh` run again (the author's action, with `sudo`) before the next
  greeter update; give the author the command.

### Task 3: QML

- [ ] `CelestinaTheme.qml`: `sansFamily` from the Geist loader; a second `FontLoader` for Geist Mono
  feeding `monoFamily`, `"monospace"` until it is ready. Update `fonts.qrc`, `CMakeLists.txt`, the gallery.
- [ ] `bash celestina-style/scripts/verify-production.sh`; `complete-production.sh` of Cuprita and
  Grafita (the applications resolve the fonts through a symlinked `qml/fonts`).
- [ ] `DESIGN.md` §5.4 and §9.2 say Geist and cite ADR 0014.

---

## IDN-4 · The shell's material

Large. A `CEL-D` row. Reference: the `painter.rs` hunk of the prototype patch.

**Files**
- Modify: `celestina/crates/celestina-paint/src/theme.rs` (`Role`, `Role::ALL` which is `[Role; 33]`,
  `Theme`, `From<&Scheme>`)
- Modify: `celestina/crates/celestina-paint/src/painter.rs` (`haze_layers` at 83, `Painter::haze` at
  535, `haze_path` at 553, tests at 1247-1270), `celestina/crates/celestina-paint/src/haze.rs`
  (`HazePlan::for_` at 34, tests at 342-360)
- Modify: `celestina/crates/celestina-ui/src/view.rs`, `tree.rs`, `paint.rs:97-98`, `slider.rs:221`,
  `highlight.rs`
- Modify: the views that are bar pieces or rows, and the roughly thirty explicit
  `.fill(Role::ControlHover | Role::ControlPressed)` sites under `celestina/src` with the tests that
  pin them (`island/tests/open_piece.rs`, `tray_overflow.rs`, `page_sheets.rs`, `tray_page_card.rs`,
  `bar_tree.rs:508`, `pieces/tray.rs:121,685`, `overview/view.rs:539`, `osd/audio_rows.rs:407`)

**Interfaces**
- Produces (IDN-6 consumes): `Role::PieceHover`, `Role::PiecePressed` (the scheme's `piece_hover`,
  `piece_pressed`), `Role::RowHover`, `Role::RowPressed` (the scheme's `content_hover`,
  `pressed_wash`), `Role::HairlineCard`, `Role::HairlineControl`, `Role::HairlineControlHover`,
  `Role::HairlineFloating`.
- Produces: `pub enum Plate { Control, Piece, Row }` in `celestina-ui`, set on a box view with
  `.plate(Plate)` (default `Control`) and carried to `box_fill(fill, plate, interactive, hovered,
  pressed)` and `box_wash(…)`, which return the plate's hover and pressed roles.
- The shell is all level 3: its `Theme` maps `text_lo` and `text_faint` to the scheme's
  `text_muted_floating`. No new text role; a card inside a floating menu uses the same tone.

### Task 1: Roles, `Plate` and the highlight rule

- [ ] Extend the tests of `highlight.rs`: with `Plate::Piece` a hovered box returns `PieceHover` and a
  pressed one `PiecePressed`; with `Plate::Row`, `RowHover` and `RowPressed`; with `Plate::Control`
  the present roles. From `celestina/`: `cargo test -p celestina-ui highlight`. Expected: fail.
- [ ] Add the roles, grow `Role::ALL`, add `Plate` and thread it from the view to `paint.rs` and
  `slider.rs`. Mark every bar piece `.plate(Plate::Piece)` and every list or menu row `.plate(Plate::Row)`.
- [ ] Go through the explicit `.fill(Role::ControlHover | ControlPressed)` sites: a piece held while
  its sheet is open becomes `PiecePressed`; a row's fixed highlight becomes `RowHover`; anything that
  is a control keeps its role. Update the tests that pin them.
- [ ] `cargo test -p celestina-ui` and `cargo test -p celestina`. Expected: pass, and the bar looks
  as before (the piece roles carry today's 10 % and 22 %).

### Task 2: Hairlines and no grain

- [ ] `haze`: no grain layer; a 1 px inner stroke in `Role::HairlineFloating`, inset 0.5, radius minus
  0.5 (the prototype hunk shows the geometry). Update the layer-count tests in `painter.rs` and `haze.rs`.
- [ ] Cards and controls stroke their hairline role where they are painted; a hovered control uses
  `HairlineControlHover`; a pressed one has none.
- [ ] `cargo test -p celestina-paint -p celestina-ui`.

### Task 3: The open checks, with captures for the author

- [ ] Nested niri, the author's current wallpaper and the whitest one: bar at rest, the Island, a
  notification, the launcher. Compare with boards `InvShell` and `InvShell2`.
- [ ] Shadows (direction §7.5): the same scene with the mockup's shadows (`0 10px 28px` at 30 % under
  a capsule, `0 24px 60px` at 45 % under a menu) and without. A shadow needs room in the layer surface
  and in the blur region; if that costs more than this unit, say so instead of building it. Show both
  to the author and build what the author picks.
- [ ] Level 1 on level 0 (§7.8): read the contrast of a card's edge against the window on the whitest
  wallpaper from IDN-2's capture and record it. Under 3:1 it goes to the author with the capture.
- [ ] `bash scripts/check-architecture-contract.sh`; the shell's smoke as `docs/standards/verification.md`
  sizes it for a visual unit.

---

## IDN-5 · Wallpaper tone, extracted and published

Large. Nothing visible changes. A style row for `[tint]`, stacked under a `CEL-I` row for the rest
(follow how earlier `CEL-I` units that touched `celestina-settings` landed, for example `CEL-I-046`).

**Files**
- Modify: `celestina-style/tokens.toml` (new `[tint]` table); regenerate the two outputs
- Create: `celestina-rs/crates/celestina-tokens/src/tint.rs`; modify `src/lib.rs`
- Create: `celestina-rs/crates/celestina-settings/src/palette.rs`, `src/look.rs`; modify `src/lib.rs`,
  `src/watch.rs`, `src/appearance.rs` (and its struct literals at 517, 534, 559, 612 and in
  `tests/watch.rs:48,112,139`)
- Create: `celestina/src/wallpaper/tone.rs`
- Modify: `celestina/src/providers/wallpaper.rs` (`WallpaperCommand` at 56, `WallpaperEvent::Decoded`
  at 78, the coalescing near 390-410, `handle` near 422, the decode near 512),
  `celestina/src/wallpaper/surface.rs` (`Output` at 103, `Wallpapers` at 162, `apply` at 585)

**Interfaces**
- `gen-tokens.py` emits one module per table, so `[tint]` becomes `generated::tint`. `src/tint.rs` is
  `pub use crate::generated::tint::*;` plus `pub fn wallpaper_tone(mean: [u8; 3]) -> [u8; 3]`; `lib.rs`
  must export this module under the name `tint` and not the generated one twice.
- Generated constants: `LIGHTNESS = 0.72`, `SATURATION_GAIN = 1.3`, `SATURATION_MIN = 0.25`,
  `SATURATION_MAX = 0.70`, `PIECE_HOVER = 0.16`, `PIECE_PRESSED = 0.30`, `CONTROL_HOVER = 0.28`,
  `ROW_HOVER = 0.08`, `ROW_PRESSED = 0.15`.
- `celestina_settings::palette`:
  `#[derive(Clone, Debug, Default, PartialEq, Eq)] pub struct Palette { pub outputs: BTreeMap<String, [u8; 3]>, pub default: Option<[u8; 3]> }`,
  `impl Palette { pub fn with_default(outputs: BTreeMap<String, [u8; 3]>) -> Palette }`,
  `pub fn path() -> PathBuf`, `pub fn load() -> Palette`,
  `pub fn save(value: &Palette) -> Result<(), SettingsError>` (an empty palette removes the file).
- `celestina_settings::Appearance` gains `pub wallpaper_tint: bool`; `Default` is written by hand so
  it is `true`.
- `celestina_settings::look`: `pub struct Look { pub appearance: Appearance, pub tone: Option<[u8; 3]> }`
  where `tone` is the palette's `default` when `wallpaper_tint` is on and `None` otherwise;
  `pub fn follow_look(deliver: impl Fn(Look) + Clone + Send + 'static) -> Follower`.
- `watch.rs` becomes generic over (file, loader) so appearance and palette share one debouncer path.
- `crate::wallpaper::tone::mean(image: &Decoded) -> [u8; 3]`.
- `WallpaperEvent::Decoded` gains `tone: [u8; 3]`; `WallpaperCommand` gains `Publish { palette: Palette }`;
  the worker's `Environment` trait gains `fn write_palette(&mut self, palette: &Palette)`.

### Task 1: The tone function

- [ ] Add `[tint]` to `tokens.toml` with the nine keys, each with its comment; regenerate; `--check`.
- [ ] Failing tests in `tint.rs`:

```rust
#[test]
fn a_grey_wallpaper_gives_the_muted_tone() {
    assert_eq!(wallpaper_tone([128, 128, 128]), [201, 166, 166]);
}
#[test]
fn a_saturated_wallpaper_is_clamped() {
    assert_eq!(wallpaper_tone([0, 0, 255]), [134, 134, 234]);
}
#[test]
fn black_and_white_are_defined() {
    assert_eq!(wallpaper_tone([0, 0, 0]), [201, 166, 166]);
    assert_eq!(wallpaper_tone([255, 255, 255]), [201, 166, 166]);
}
```

- [ ] From `celestina-rs/`: `cargo test -p celestina-tokens tint`. Expected: fail.
- [ ] Implement: sRGB to HSL, saturation `(s * GAIN).clamp(MIN, MAX)`, lightness `LIGHTNESS`, back to
  sRGB, each channel rounded to nearest; hue 0 when there is no chroma. Expected: pass.

### Task 2: The palette file, the setting and `follow_look`

The file, written by hand and parsed by hand like `appearance.rs` (the workspace has no `toml` crate):

```toml
schema_version = 1
default = "#c9baa6"

[outputs]
"DP-1" = "#c9baa6"
```

- [ ] Failing tests in `palette.rs` (a temp dir through the seam `appearance.rs` uses for `load_from`):
  - a missing file loads as `Palette::default()`;
  - `save` then `load` round-trips two outputs and the default, including an output name with a
    space, a quote and a backslash;
  - a file over 64 KiB, text that does not parse, a tone that is not `#rrggbb`, and more than 16
    outputs each load as `Palette::default()`;
  - `with_default`: `{A: x, B: y, C: y}` gives `Some(y)`; `{A: x, B: y}` gives `Some(x)`; empty gives `None`;
  - `save` leaves no temporary file and replaces the target in one rename; `save` of an empty palette
    removes the file and succeeds when there is none.
- [ ] Failing tests in `appearance.rs`: a file without `wallpaper_tint` parses to `true`;
  `wallpaper_tint = false` parses; `rewrite` adds the key and keeps unknown lines; `Appearance::default()`
  has it `true`.
- [ ] Failing tests in `look.rs` (the pattern of `tests/watch.rs`): a palette write delivers a `Look`
  with the new tone; writing `wallpaper_tint = false` delivers `tone == None`; removing the palette
  file delivers `tone == None`.
- [ ] From `celestina-rs/`: `cargo test -p celestina-settings`. Expected: fail. Implement (`path()` is
  `$XDG_STATE_HOME/celestina/palette.toml`, else `$HOME/.local/state/celestina/palette.toml`; a new
  `Known` variant for the key; update the struct literals). Expected: pass.

### Task 3: The shell computes and publishes

`ThumbnailStore` and its `Exporter` in `surface.rs` have the lifecycle this needs (dropped on
fallback, failure, a foreign holder, duty off, output gone): follow them.

- [ ] Failing tests:
  - `tone.rs`: `mean` of a 4 × 2 image, half `(10, 20, 30)` and half `(30, 40, 50)`, is `(20, 30, 40)`;
    of a 1 × 1 image is its pixel.
  - `surface.rs`, in its harness: after `Decoded` for two outputs the `Wallpapers` asks to publish a
    palette with both; after `Fallback`, `Failed` or `Held` for one, after that output is removed, and
    after the duty goes off, the next palette lacks it (empty when none is left); a `Decoded` with a
    stale generation publishes nothing.
  - `providers/wallpaper.rs`: two queued `Publish` commands coalesce to the last; `handle` calls
    `write_palette` once with it (the fake `Environment` records the call).
- [ ] From `celestina/`: `cargo test -p celestina wallpaper`. Expected: fail.
- [ ] Implement. `mean` averages the sRGB bytes of the picture as shown (the bars of `fit` and `center`
  count); on images over 1 M pixels it may sample every second pixel in each direction, never
  coarser. The worker computes it beside `derive(&image)`. `Wallpapers` keeps the tone per `Output`
  and sends `Publish` when the set changes and once on a clean exit with an empty palette, so a
  stopped shell leaves no tone behind. A crash leaves the last file until the next start rewrites it;
  that is accepted. The real `Environment` writes through `palette::save` and logs a failure once.
- [ ] `cargo test -p celestina`. Expected: pass.
- [ ] One nested-niri run **with `XDG_STATE_HOME` set to a scratch directory**: set a wallpaper, `cat`
  the scratch `palette.toml`, `celestina wallpaper next`, `cat` again, stop the shell, show the file is
  gone. Paste the three results into the evidence. Confirm `~/.local/state/celestina/palette.toml`
  was not created.
- [ ] `bash scripts/check-architecture-contract.sh`.

---

## IDN-6 · The shell tints its state fills

Large. A `CEL-D` row; the same commit points the tracks plan's Backlog entry about tinting the bar
pieces (near line 202) at this row. Needs IDN-4 and IDN-5.

The shell has one `Theme` and one `Painter` today (`celestina/src/app.rs:2201` `fn theme()`, sixteen
uses; `app.rs:5101` `Painter::new`; `Painter::set_theme` at `painter.rs:482`), and every module
caches the theme in its tree (`island/mod.rs:1093`, `sheet/body.rs`, `tray/pane.rs`, the session
menu, the screenshot menu, `osd/popup.rs`, `island/menu.rs`), where a theme change can trigger a
relayout. So the tone does not travel as a theme.

**Interfaces**
- Consumes: the roles of IDN-4, the `tint` constants and `Look` of IDN-5, the per-output tone
  `Wallpapers` keeps.
- Produces: `impl Painter { pub fn set_tone(&mut self, tone: Option<[u8; 3]>) }` and
  `impl Theme { pub fn tinted(&self, role: Role, tone: Option<[u8; 3]>) -> Color }`. The painter
  resolves every role through `tinted` with its current tone. Trees and layout never see the tone.

### Task 1: Confirm the seam (before any code)

- [ ] Find where a `Role` becomes a `Color`. If every state fill resolves through the painter's
  theme at paint time, go on. If some colours are baked into trees or display lists before painting,
  list them and report to the author before building: the unit grows.
- [ ] Find how a layer surface knows its output, so the frame loop can call `set_tone` before
  painting each surface.

### Task 2: `tinted` and `set_tone`

- [ ] Failing tests in `theme.rs`:
  - `tinted(role, None)` equals `color(role)` for every role of `Role::ALL`;
  - with `Some([161, 176, 206])`: `PieceHover` is that colour at 0.16, `PiecePressed` at 0.30,
    `ControlHover` at 0.28, `RowHover` at 0.08, `RowPressed` at 0.15;
  - with the same tone every other role equals `color(role)`: in particular `ControlPressed`,
    `ControlFill`, `Accent`, `AccentSoft`, `GlassTint` and the text roles.
- [ ] Failing test in `painter.rs` (its recording backend): a hovered piece painted after
  `set_tone(Some(tone))` fills with the tone at 0.16; after `set_tone(None)`, with white at 10 %.
- [ ] From `celestina/`: `cargo test -p celestina-paint`. Expected: fail. Implement. Expected: pass.

### Task 3: Per output, and the switch

- [ ] The shell follows `Look` where it follows the appearance today (`celestina/src/providers/settings.rs:39`).
  Before painting a surface the frame loop calls `set_tone` with that surface's output's tone when
  `wallpaper_tint` is on, `None` otherwise. A change shows on the next frame, without animation.
- [ ] Test in the shell's surface harness: tint off, a hovered piece is white at 10 %; tint on with a
  tone, the tone at 16 %; a surface on an output without a tone stays white.
- [ ] Nested niri over the bright wallpaper, **scratch `XDG_STATE_HOME`**, with a real pointer (the
  nest recipe in the memory note `celestina-m13c-corner-landing`): a bar piece hovered, a menu open
  (its piece held), a menu row hovered. Compare with section 2, column A of the approved preview and
  with `niri-comparacion.png`. This is the first time pieces and rows are seen tinted in the real
  stack: show the three captures to the author before asking to land.
- [ ] `bash scripts/check-architecture-contract.sh`.

---

## IDN-7 · The Qt applications tint their state fills

Medium. A style row, then one row per application ledger as the repository requires. Needs IDN-2
and IDN-5.

Eight applications follow the appearance file through three adapter shapes: `fluorita`, `grafita`,
`siderita`, `magnetita` and `hematita` in `src/appearance.rs:66`; `calcita` and `selenita` in
`src/appearance.rs:35`; `cuprita` in `src/controller/app.rs:95`. Each exposes cxx-qt properties
(`appearance_reduced_motion` and its neighbours) bound in its root QML.

**Files**
- Modify: `celestina-style/CelestinaAppearance.qml`, `celestina-style/CelestinaTheme.qml`, a test
  under `celestina-style/tests/`
- Modify: each application's adapter, its cxx-qt bridge and its root QML

**Interfaces**
- Consumes: `celestina_settings::follow_look`, `Look::tone`; the generated QML scalars `tintRowHover`
  and `tintControlHover`.
- Produces: `CelestinaAppearance.qml` gains `property color wallpaperTone` (`"transparent"` is "no
  tone"), bound to `CelestinaTheme.wallpaperTone`. With a tone, `CelestinaTheme.contentHover` is the
  tone at `tintRowHover` and `controlHover` the tone at `tintControlHover`. `pressedWash` is **not**
  tinted in QML: the present Qt buttons use it as their pressed fill (`CelestinaButton.qml:161,164`,
  `CelestinaSegmentedControl.qml:136`), and a pressed control is never tinted. A pressed Qt row
  therefore stays grey until the application is ported; that is a known difference from the shell.
- Each bridge gains one property, `appearance_wallpaper_tone: QString` (`""` for none): the switch is
  already folded into `Look::tone`.

### Task 1: The style module

- [ ] QML test: with no tone `contentHover` equals the token; with `#a1b0ce` it equals that colour at
  alpha 0.08 and `controlHover` at 0.28; back to `"transparent"` it equals the token again;
  `pressedWash`, `accent` and `surfaceSelected` never change.
- [ ] `bash celestina-style/scripts/verify-production.sh`. Expected: fail. Implement inside
  `CelestinaTheme.qml` (the style contract forbids alpha arithmetic anywhere else). Expected: pass.
  `bash celestina-style/scripts/check-style-contract.sh`.

### Task 2: Cuprita, then the rest

- [ ] Cuprita: `follow` becomes `follow_look`, the new property reaches `CelestinaAppearance`. Run it
  in nested niri beside the shell over the bright wallpaper, **scratch `XDG_STATE_HOME` for both**;
  one capture with a row hovered. Compare with section 1, scene 1 of the approved preview.
- [ ] The five applications that share the first adapter shape, then `calcita` and `selenita`.
  `complete-production.sh` of each, one at a time.
- [ ] `bash scripts/check-architecture-contract.sh`.

---

## Model table

A heuristic estimate, not a measurement.

| Chunk | Model | Reasoning | Why |
|---|---|---|---|
| IDN-1.1 ADR and documents | Sonnet 5.5 | medium | Careful prose from settled decisions, under a language guard |
| IDN-1.R final review | Opus 5.5 | high | Different from the implementer |
| IDN-2.1 secondary text on a fill, maybe a board | Opus 5.5 | high | A judgement the author decides on |
| IDN-2.2 contrast guard | Opus 5.5 | high | Compositing logic every later check trusts |
| IDN-2.3 tokens, scheme and components | Sonnet 5.5 | medium | A table to apply against coupled tests |
| IDN-2.4 `DESIGN.md` and consumers | Sonnet 5.5 | medium | Prose plus mechanical builds |
| IDN-2.R final review | Fable 5.2 | high | The contract of the whole suite |
| IDN-3.1–3.3 Geist | Sonnet 5.5 | medium | Many small, listed edits |
| IDN-3.R final review | Opus 5.5 | high | Different from the implementer |
| IDN-4.1 roles, `Plate`, thirty call sites | Opus 5.5 | high | Each site needs a judgement: piece, row or control |
| IDN-4.2 hairlines | Opus 5.5 | high | femtovg stroke and path traps |
| IDN-4.3 open checks | Opus 5.5 | high | Visual judgement, captures for the author |
| IDN-4.R final review | Fable 5.2 | high | Different from the implementers |
| IDN-5.1 tone function | Sonnet 5.5 | medium | Pure function, pinned vectors |
| IDN-5.2 palette, setting, `follow_look` | Sonnet 5.5 | medium | Follows the appearance pattern |
| IDN-5.3 shell worker | Opus 5.5 | high | Threads, generations, stale results, lifecycle |
| IDN-5.R final review | Fable 5.2 | high | Different from the implementers |
| IDN-6.1 confirm the seam | Opus 5.5 | high | Architecture reading that sizes the unit |
| IDN-6.2–6.3 tint | Sonnet 5.5 | medium | Pinned interfaces once the seam is confirmed |
| IDN-6.R final review | Fable 5.2 | high | Different from the implementers |
| IDN-7.1 style module | Sonnet 5.5 | medium | One derivation with tests |
| IDN-7.2 eight applications | Sonnet 5.5 | medium | Three adapter shapes, a bridge property each |
| IDN-7.R final review | Opus 5.5 | high | Different from the implementers |

## Self-review notes

- Spec coverage: design §5.1 → IDN-5 T1, IDN-6 T2; §5.2 → IDN-5 T2–T3; §5.3 → IDN-3; §5.4 → IDN-5 T2
  (the key; no screen, by design); §5.5 → IDN-2, IDN-4; §8.1 → IDN-2 T1; §8.2 → IDN-4 T3; §8.3 →
  IDN-2 T2–T3.
- Not covered on purpose: Cuprita's screens, the new controls, `glassHighlight`'s removal, applying
  the strong blur to the author's niri configuration.
- Not verified: anything about the Geist files (family name, `tnum`, axes, release file names); the
  repository's unit-id pattern for new style rows; whether `TRK-1` admits an ADR; how the lock and the
  greeter look with the new tokens (they are only built here, in IDN-2 T3, and seen in IDN-4 T3 only
  if the author asks); no test, guard, build or nest of this plan has been run.
