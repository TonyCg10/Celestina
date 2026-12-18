# Grafita in Rust: design

- **Status:** approved 2026-12-18 (look: variant A, find F2, `Ctrl+G` go-to-line card).
- **Look reference:** preview page `"Grafita en Rust · vista previa"`, <https://claude.ai/artifact/1c54VwCfB31gNLJYj9bYkN>; generator and sources in `/home/toni/CODIGO/docs/planes/2026-12-17-grafita-preview-artefactos/` (outside the repository). Boards: section 1 (A, live), section 2 board A, section 3 boards F2, F2 with replace, go-to-line, no match; section 4 (states); section 6 (code colours). Rejected: B (documents in the side list), C (Qt layout ported), F1 (find strip).
- **Inputs:** app base design [`2026-12-06-app-base-design.md`](2026-12-06-app-base-design.md) (§7 units `EDITOR`, `DIALOG`, `FOREIGN`); Magnetita precedent [`2026-12-16-magnetita-rust-design.md`](2026-12-16-magnetita-rust-design.md); editor spike report `/home/toni/CODIGO/docs/informes-spikes/informe-spike-editor-2026-10-16.md` (outside the repository; code `/home/toni/CODIGO/editor-spike`); `grafita/AGENTS.md`, `STATUS.md`, `VALIDATION.md`.

## Intent

Grafita is the suite's plain-text editor: one document per tab, no projects. It is the fifth app of the Rust program (Cuprita, Hematita, Selenita, Magnetita done). The Qt window (`grafita/src` CXX-Qt adapter, `grafita/qml`, `grafita/cpp` KSyntaxHighlighting bridge) goes. `grafita-core` stays the one owner of documents; it is already pure Rust and Siderita's Qt embedded editor keeps using it unchanged.

## Goals

- Every flow of the Qt window, in the approved look, on `celestina-app`.
- The base gains what Grafita needs and later apps reuse: a multi-line editor (`EDITOR`), the file chooser through the portal (`DIALOG`) with an exported parent (`FOREIGN`, export half only), and a syntax colourer crate.
- The base takes the code the four Rust apps still copy (Calls made).

## Non-goals

- Siderita: its embedded editor stays Qt over `grafita-core` until Siderita's own program. `grafita-core` changes are additive; Siderita's tests pass unchanged.
- No change to the document contracts (native, imported), encodings, save, recent list or preferences file format.
- No light scheme (`tokens.toml` has only `[scheme.dark]`), no AT-SPI (base `A11Y`), no project features (root `AGENTS.md` scope).

## Anti-goals

- A save that can lose bytes, or edits that skip `grafita-core`'s history.
- Blocking IO, grammar loading or a full-file parse on the loop thread.
- A per-keystroke cost that grows with the file (today's `apply_display_text` diff, `GRA-M6`).
- `unsafe`, Oniguruma or any C code in the new path.
- Running the app against the author's live session.

## Constraints

- One code landing, `GRA-RUST-1` (base and app together); `GRA-RUST-2` (switch, Qt removal) only on the author's word after validation.
- No smoke phase, no nest, no screenshots (author's rule of 2026-12-17). The new base code lives in zones the smoke map already claims (`celestina/crates/celestina-ui`, `celestina-paint`, `celestina-wayland`, `celestina-app`) or outside `celestina/` (`celestina-rs/crates/celestina-syntax`), so `scripts/check-smoke-paths.py` needs no new claim.
- Copy is Spanish, from the Qt build's strings unless the preview changed them (listed below).
- Dependencies `syntect` and `two-face` need the author's approval (Calls made); both pure Rust with `regex-fancy`.

## Approaches

| Choice | Picked | Rejected and why |
|---|---|---|
| Window layout | A: tabs in the fixed top bar (48), actions at its end, status line (28) | B side list: 208 px less text; C Qt layout: header and footer cost two rows |
| Find | F2: floating card 360 px top right; `Ctrl+G` card in the same place | F1 strip: reflows the text twice |
| Editor model | spike design A: `cosmic_text::Editor` holds the whole text, `grafita-core` gets every change as `Position` edits | design B (only visible lines in cosmic-text): ~900 lines of editing to rewrite; kept as the measured exit |
| Colouring | own colourer over syntect (`regex-fancy`) with `two-face` grammars plus own `.sublime-syntax` | `SyntaxEditor`: whole-file colouring, 2–3 KB per line, stale cache (spike §2.3); KSyntaxHighlighting: C++ and Qt |
| Where the editor lives | node kind in `celestina-ui` + control in `celestina-app` | own crate: needs the tree's focus, IME and paint walk anyway |
| Where the colourer lives | new pure crate `celestina-rs/crates/celestina-syntax` | in `celestina-app`: every app would link syntect |
| File chooser | `org.freedesktop.portal.FileChooser` over zbus blocking API on a worker | `ashpd`: needs an async executor (shell ADR 0009) |

## Design

### Window (section 1, board A)

- 900×640, min 480×320 (Qt values). App id `org.celestina.GrafitaRust`, binary `grafita-rust`, activation name the same, until the switch; then `org.celestina.Grafita` / `grafita`.
- Top bar 48: tabs from `space.sm`, then icon button `plus` `"Pestaña nueva"` (`Ctrl+T`), a 1×18 `divider`, icon buttons `undo` `"Deshacer"` (`Ctrl+Z`), `redo` `"Rehacer"` (`Ctrl+Shift+Z`), `search` `"Buscar"` (`Ctrl+F`, `accentLink` while open), `save` `"Guardar"` (`Ctrl+S`; `accentLink` when dirty, disabled when clean or saving, label `"Guardando…"` while saving).
- Tab: 32 high, min 72, max 220, radius `md`; file icon 16 (`file-code` when a grammar applies, else `file-text`), name 13 (600 and `text` when current, else `textMuted`), slot 22: `x` `"Cerrar"` (`Ctrl+W`); a dirty tab shows an 8 px `text` dot that turns into the `x` on hover. Hidden slot on a clean tab that is neither current nor hovered. Fills: hover `surfaceHover`, pressed `pressedWash` + recoil, current `surfaceSelected`. Drag to reorder, middle click closes, wheel scrolls the strip; tooltip of a tab: its full path.
- Status line 28, caption 11 `textMuted`: `"Ln N, Col N"` (Geist Mono), then the status or error text (error `danger`, `"Trabajando…"` while busy), at the end the container caption of an imported document with `file-text` 13.
- Keys kept: `Ctrl+S`, `Ctrl+Z`, `Ctrl+Shift+Z`, `Ctrl+F`, `F3`/`Shift+F3`, `Ctrl+H`, `Ctrl+T`, `Ctrl+W`, `Ctrl+Tab`/`Ctrl+Shift+Tab`, `Ctrl+Q`, `Ctrl+`±, `Ctrl` wheel, `F10`/`Alt+Z`. New: `Ctrl+G`.

### Editing surface

- Text Geist Mono, size from `grafita-core` preferences (today's default and limits), line height 1.54. Gutter: logical line numbers right-aligned, width = digits of the line count + 26 px, `textFaint`, the caret's line number `text`; a wrapped line has one number. Current line `surfaceHover` across the width. Selection `accent` with `accentInk` text. Caret 2 px `text`, blinking 1.06 s, steady under reduced motion. Bracket beside the caret and its partner boxed `accentSoft` (rule of `GRA-H1-G`: 100 000 chars, skipping strings and comments). Search matches `accentSoft`, current match `accent` with `accentInk`. Scroll bars as the base's; horizontal only with wrap off and wider text.
- Menu (right click, app `menu`): `scissors` `"Cortar"`, `copy` `"Copiar"` (both off without a selection), `clipboard-paste` `"Pegar"`, separator, `type` `"Seleccionar todo"`; key hints at the end.
- Host rules (spike §5, all tested): Enter and paste insert the dominant terminator (`grafita-core` `newline.rs`); Backspace by grapheme; word motion to the start of the next word; cursors validated on char boundaries; clipboard text built with the real terminators; IME preedit outside the history, commit inside it, cursor rect to `set_text_input_rect`; `MAX_IME_BYTES` applies.
- Long lines: `shape-run-cache` on, trimmed every frame; lines over 10 000 chars are neither coloured nor wrapped.

### Colours (section 6)

| Role | Token |
|---|---|
| keyword | `codeKeyword` |
| function | `glyphAccentBlue` |
| type | `glyphAccentCyan` |
| built-in | `glyphAccentViolet` |
| attribute | `glyphAccentCoral` |
| string | `codeString` |
| escape | `glyphAccentAmber` |
| number | `codeNumber` |
| comment | `codeComment` |
| operator | `textMuted` |
| warning | `warning` |
| error | `danger` |

- Grammar by file name, then first line (shebang), else plain; `two-face` set plus own `.sublime-syntax` for KDL, `.desktop`, systemd units, Meson. Scope selectors per role from the spike's `grammars.rs` `ROLES`.
- Colourer: `ParseState` checkpoints every 256 lines keyed to lines (not indices), start state of visible lines, cascade stops when a line starts with the same context stack, the rest parsed on a worker in slices; the view colours a line when its state arrives.

### Find (section 3, F2)

- Card 360 (max width − 24), 8 below the top bar, `space.md` from the right, `glassTint` + blur + `hairlineFloating` + floating shadow, padding 6, rows 32. Row 1: field `"Buscar"` with the tally inside at its end (`"N de M"`; `"Sin coincidencias"` in `warning`, field edge `danger`), icon toggles `case-sensitive` `"Distinguir mayúsculas"`, `whole-word` `"Solo palabras completas"` (on: `surfaceSelected` + `accentLink`), `chevron-up` `"Anterior"` (`Shift+F3`), `chevron-down` `"Siguiente"` (`F3`), `replace` `"Mostrar reemplazo"` / `"Ocultar reemplazo"` (`Ctrl+H`). Row 2 (replace): field `"Reemplazar por"`, `replace` `"Reemplazar esta coincidencia"`, `replace-all` `"Reemplazar todas"`.
- Enter next, Shift+Enter previous, Escape closes and returns focus to the text; the text never moves.
- `Ctrl+G`: card 236, field `"Línea"` (digits), icon button `corner-down-left` `"Ir a la línea"`.

### Pages and states (section 4)

- New tab: lead `"Grafita abre un documento de texto."` (15, `textMuted`), primary capsule `folder-open` `"Abrir archivo…"`, capsule `file-plus` `"Documento nuevo"`, section `"Recientes"` card ≤ 420 with rows (icon, name, folder in mono 11); no recents → no card. A refused file: danger line under the verbs with the core's text (`"… no es texto, así que Grafita no puede editarlo"`, encoding refusals).
- File changed on disk: card banner over the text with `circle-alert` `warning` and the core's conflict text; a refused save writes its error in the status line.
- Imported document: container caption in the status line.
- Unsaved: app `modal` 360: title `"Cambios sin guardar"` (new), text `"«NAME» tiene cambios sin guardar."`, buttons ghost `"Cancelar"`, danger-text `"Descartar"`, primary `"Guardar"` with focus; Escape and the scrim cancel. Quitting with several dirty tabs asks per tab in order, as today; a dismissed chooser cancels the sweep.
- Drop of `text/uri-list`: `accent` rim and `accentSoft` wash over the window, capsule `files` `"Suelta para abrir N archivo(s)"` (new); each local text file opens a tab (an open one is focused); non-local entries → notice `"Solo se abren archivos locales: %n elemento(s) ignorado(s)"`.
- Narrow window: tabs shrink to 72, the strip scrolls.

### Files and activation

- Open and save-as through the portal: `OpenFile` (multiple) for `"Abrir archivo…"`; `SaveFile` (current name, current folder) for a document without a destination. Parent `wayland:HANDLE` from an `xdg_foreign_unstable_v2` export of the window (niri serves it); `""` when the global is missing. Answers decoded by `celestina_core::file_uri`.
- `grafita-rust PATH…` and `org.celestina.Application1.Open` open tabs in the running window; a bare second launch raises it (`celestina_core::activation`).
- Preferences (text size, wrap) and recents through `grafita-core` as today; `chardetng` stays in the app.

### `grafita-core` additions (additive)

- `Session::edit(&mut self, edits: &[Edit]) -> Outcome` with `Edit::{Insert { at: Position, text: String }, Delete { span: Span }}` in document coordinates: no UTF-16 projection, no whole-text diff.
- `undo`/`redo` outcomes carry the changed span and the text now there, so the editor mirrors them without re-reading the document.
- Siderita's adapter keeps `apply_display_text`; both stay tested.

## Risks

| Risk | Answer |
|---|---|
| Painting never measured on femtovg (spike §4) | frame time logged with `--metrics` for the author's run; bench test: a keystroke on a 50 MB text reshapes one line |
| Two copies of the text (cosmic-text and core) | ~250 MB for a 64 MB file (spike); accepted; design B is the exit |
| Fancy-regex Rust grammar 0.9 MB/s | parse on the worker; visible lines first |
| Grammar loading 75 ms | on a worker at start, plain text until ready |
| A Rust and a Qt Grafita side by side during validation | different app ids and activation names; same preferences and recents files (same format) |

## Calls made (author can overrule)

- Dependencies: `syntect` (default features off, `regex-fancy`, `parsing`, `yaml-load`) and `two-face` (syntax set only, `syntect-fancy`), in `celestina-syntax` only.
- `Ctrl+G` card, dialog title `"Cambios sin guardar"`, drop capsule text: new copy.
- Lifts in the same delivery: the section boilerplate of Cuprita, Hematita and Magnetita (`shortcut_id`, `from_shortcut`, `marker_key`) into `celestina-app-kit` `nav`; the field get/set trait over `AppCx` (Cuprita `Fields`, Magnetita `Cx`) into `celestina-app`; the shared part of the three `args.rs` error wrappers. Only the identical intersection moves; differences stay and are recorded.
- No fake mode: Grafita has no backend to fake; tests drive the bench with temporary files.

## Left to the builder

- Names of private types; the painter call that draws a laid-out buffer's runs with per-glyph colour (no femtovg type in its API); the slice size of background parsing; how bracket matching reads roles.
