# Grafita status

- **Updated:** 2026-12-18
- **Implementation:** checkpoints G0-G13 are present and delivered; `GRA-H1`,
  the hardening that follows the 2026-09-26 monorepo audit, closed on
  2026-11-25 with every row, `GRA-H1-A` to `GRA-H1-G`, landed; its
  [plan](docs/plans/archive/2026-09-26-hardening.md) is archived and no
  checkpoint is active
- **Author validation:** the version-1 interaction pass is closed; `VAL-G7`,
  `VAL-GRA-SAVEAS`, `VAL-G8` and `VAL-G9` are requested and intentionally
  excluded coverage is recorded in [VALIDATION.md](VALIDATION.md)

## Current checkout truth

- `GRA-RUST-1` (suite): Grafita in Rust lives in `grafita/rust` as
  `grafita-rust` (`org.celestina.GrafitaRust`) beside the Qt build, which stays
  the installed `grafita` until the author validates `VAL-GRA-RUST-1` to `-5`
  and asks for the switch. Install it with `scripts/run-rust.sh`. It runs on
  `celestina-app` with the editor node, the portal chooser and
  `celestina-syntax`; the document rules stay in `grafita-core`.

- Suite conventions ([ADR 0012](../docs/decisions/0012-suite-conventions.md),
  `CONV-1`): Grafita serves `org.celestina.Grafita` through
  `celestina_core::activation`: a second launch or Siderita's «Abrir en» opens
  a tab in the running window, and a `text/uri-list` drop opens one tab per
  local file, decoded by `celestina_core::file_uri::to_path`. The window
  follows the suite's appearance file (reduced motion, the text scale on the
  font tokens; Grafita's own remembered text size is kept). `VAL-GRA-OPEN` and
  `VAL-GRA-DROP` are the author's checks.
- `CONV-1-E` (suite): files dropped on the window (from Siderita or any
  manager) open as tabs through the same path as `Open`; the bytes decide,
  and a URI that names no local file is ignored with a short notice
  ([evidence](../docs/evidence/2026-10-09-drag-and-drop.md)).
- `CONV-1-A` (suite): the single instance is the suite's shared
  claim-first hand-off, `celestina_core::activation`: `OpenDocument` is
  retired for `org.celestina.Application1` (`Activate()`, `Open(as paths)`);
  a second `grafita RUTA` opens its document in a tab of the running window,
  and a bare second `grafita` now raises it instead of opening a second
  window ([evidence](../docs/evidence/2026-10-09-shared-activation.md)).
- Delivered as `1.2.4`: `FEEDBACK-4-GRA`. The encoding chooser's rows paint
  the shared plate in its Content family; the tabs keep the Control family and
  gain the sink. See
  [the record](../docs/evidence/2026-09-07-two-families-and-a-path-editor.md).

- Delivered as `1.2.3`: `FEEDBACK-1-GRA`. The tab's close button had no role
  and so painted a filled box at rest inside every tab, over the tab's own
  hover; it is Ghost now and the tab paints the shared `CelestinaRowHighlight`
  with a pressed state. The footer's four verbs and the whole find bar are
  glyphs (`undo`/`redo` in one capsule, `save`, `x`, `case-sensitive`,
  `whole-word`, `chevron-up`/`chevron-down`, `replace`, `replace-all`,
  `corner-down-left`) with the words and the bound shortcuts in their
  accessible names; the two search modifiers are `checkable` instead of swapping
  roles; the replace toggle is square both ways so the bar no longer resizes
  under the pointer. The encoding button and the empty page's two verbs keep
  their words behind a leading glyph. The encoding chooser's current row and
  hovered row now differ. Hand check: `VAL-GRA-FEEDBACK`.
- The version is the one in `Cargo.toml`, and
  [the version history](../docs/version-history.tsv) records each delivered
  one; this file does not repeat it, so it cannot fall behind. Siderita
  carries the same core.
- `G8-A` touches `siderita/src/editor.rs`, because a new `SaveRefusal` variant
  stops the other host compiling until it presents it. The author chose two
  consecutive commits over widening the unit, so one revision in between does
  not build Siderita.

- `grafita-core` owns content-based text acceptance, byte/newline-preserving
  editing, undo/redo, search/replace, indentation, highlighting, conflict
  detection, loss-free save and generation/revision-aware session outcomes.
- The standalone application supports content/path activation, untitled and
  recent documents, multiple tabs in one running instance, reordering, find,
  replace, go-to-line, syntax highlighting and guarded close.
- Siderita's embedded surface consumes the same core for edit, undo/redo, save
  and guarded close while keeping its own bounded Qt/QML adapter.
- The archived evidence records real keyboard/mouse use of both surfaces,
  modal focus containment/restoration, find/tabs and the app icon.
- The standalone editing surface numbers its logical lines, keeps the text
  clear of the frame, reports the caret's line and character column in its
  footer, and shows a scroll bar on whichever axis can move. Text size and
  wrapping come from `$XDG_CONFIG_HOME/grafita/preferences`, moved with
  `Ctrl +` / `Ctrl −` or the `Ctrl` wheel and with `F10` / `Alt + Z`. The
  encoding label is gone; the encoding itself is still a document property the
  core preserves.
- Opening and saving go through the session's file-chooser portal. The process
  selects the `xdgdesktopportal` Qt platform theme when the environment names
  none, because without a theme Qt answers `FileDialog` with a drawing of its
  own instead of asking the desktop. An explicit `QT_QPA_PLATFORMTHEME` still
  wins.
- `grafita-core` owns the mapping from a widget's UTF-16 caret offset to a line
  and a character column, so no host counts columns for itself.
- "Guardar como" obeys the same revision rule as an ordinary save: keystrokes
  that land while the worker writes and syncs keep the document dirty and stop
  a pending close, rather than being marked saved. Its destination is decoded
  by the same `url::local_path` an open uses, an existing symlink is written
  through rather than replaced, and the durability reported is the one the
  directory sync actually produced. A clean document and a state already with
  the worker queue no second write, a dismissed chooser disarms whatever was
  waiting on it, a classify answer survives an open asked for after it, the
  live search is reset when a new document is adopted, and the undo bound
  drops an action whole or not at all. Written under unit `G7-C`, covered by
  `grafita-core` tests, not yet built or deployed.
- Grafita has two kinds of document. A native one is a text file whose bytes it
  reproduces exactly. An imported one is the text inside `.docx`, `.odt`,
  `.epub`, `.rtf`, PDF or gzip, and what it promises is that every part the
  author did not edit is written back as the bytes it already was. The contract
  is [document import](docs/contracts/document-import.md); the two never
  share a save path.
- A container's content counts against the document ceiling as it is
  unpacked, across every ZIP member and PDF filter, and a PDF's structure is
  read with bounded nesting and checked offsets, so a hostile document is a
  typed refusal rather than an abort in Grafita or in Siderita's preview.
  Written under unit `GRA-H1-A`, covered by `grafita-core`'s `hostile` tests,
  not yet built or deployed.
- Syntax colouring is KDE's KSyntaxHighlighting (the `syntax-highlighting`
  package, now a build and run-time dependency), the engine Kate and KWrite
  use: a file is coloured by the definition its name selects — KDL, `.desktop`,
  Markdown, TOML, JSON and several hundred more — then by its first line (a
  shebang), and otherwise stays plain text. Every text style is painted from a
  `CelestinaTheme` token injected from QML; no KSyntaxHighlighting theme is
  loaded. The bracket beside the caret (`()`, `[]`, `{}`) and its partner,
  looked for within 100 000 characters and skipping brackets inside strings and
  comments, are boxed in `accentSoft` behind the text. The hand-written lexer
  in `grafita-core` is gone. Setting the palette re-colours the document once,
  and the highlighter's `target` reads null once the `TextEdit` that owns it
  is gone. Written under unit `GRA-H1-G` at the author's request, covered by
  Grafita's `syntax` tests and the smoke, not yet deployed. The recent-documents list is written by the document worker
  (`Job::RecentChange`, which never `stat`s) and read by it (`Job::RecentList`,
  whose existence checks run on a detached prober and wait at most a second;
  while that prober is stuck on a dead mount the stored list is offered
  unchecked),
  and preferences by a `PreferenceWriter` thread once the changes stop. Grafita's GUI thread therefore writes
  neither, and Siderita's embedded editor no longer writes the recent list
  on its GUI thread either; Siderita's preference adapter still stores there
  and is Siderita's to move. A `file://` URI is read by
  `celestina_core::file_uri`, so a name that is not UTF-8 opens byte for byte
  from a chooser, the command line or another launch. Written under unit
  `GRA-H1-B`, covered by `grafita-core` tests and a stubbed type-check of the
  application crate, not yet built or deployed.
- An imported document never creates structure: adding or removing a paragraph
  is refused, a character the font cannot draw is refused, and a PDF is never
  re-laid-out. A PDF correction is appended as an incremental update, so the
  original file is the literal byte prefix of the saved one.
- `grafita-core` carries thirty single-byte encodings and four multi-byte ones,
  generated from the standards' own mappings, plus unmarked UTF-16 and UTF-32.
  Bytes that are not UTF-8 are guessed with `chardetng` (supplied by the application through `Limits::guess`; `grafita-core` maps the guess in `Encoding::detect`)
  and the guess is kept only if re-encoding reproduces the file exactly;
  `open_with` still reads a file as an encoding a caller names under the same
  rule.
  A document's text can fail to become bytes, so `Document::save_request`
  answers with `SaveIntent` and both hosts present
  `SaveRefusal::Unrepresentable`. In the application the encoding is detected
  automatically; the footer button, the chooser and `Ctrl + E` were removed in
  `GRA-H1-E`. An imported document still shows its container's name as a plain
  footer caption.
- What this does not do is guarantee the right language. The same bytes are
  often valid in two encodings and both write back unchanged; the guarantee is
  that no byte is lost, not that the guess matches what the author wrote.

## Conditional work, not active debt

- Extract a shared visual editor surface only after the author accepts that
  design-system API and all consumers can be validated together.
- Revisit highlighter or large-document architecture only with a measured
  startup, memory or latency failure.

IME, AT-SPI, reduced-motion and cross-user/xattr reproduction are intentionally
outside the current plan. They do not keep implementation open and receive a
validation item only when the author asks to pursue them.

## Evidence boundary

The detailed G0-G6 record and earlier commands are in the
[archived roadmap](docs/history/roadmap-through-2026-08-03.md). On 2026-08-03
the exact canonical release passed app/core format, Clippy, tests, QML lint and
an eight-second isolated smoke. See the suite
[evidence](../docs/evidence/2026-08-03-repository-governance.md). No installed
binary or desktop-handler state was changed.

Also on 2026-08-05, unit `G7-C` corrected the save-as, duplicate-save,
classify-staleness, search-lifetime and undo-bound defects the suite audit
found. Its automated record is the
[loss-free save-as evidence](docs/evidence/2026-08-05-loss-free-save-as.md).
No release was built and no installed binary was replaced: the author asked for
the corrections and their tests, not for the production flow. Two audit items
remain open by decision — the per-keystroke O(n) work (`GRA-M6`), which needs
its own measured unit, and the U+2028 round-trip (`GRA-M7`), which the audit
itself marks speculative and which no static change can settle.

On 2026-08-05 the platform-theme selection was built in release and installed
into `~/.local` with `scripts/run.sh` at the author's request. No desktop
handler or portal route was changed: the process only stops overriding what the
session already routes. That the dialog a real open now shows is Siderita's is
part of `VAL-SID-02`.

## Records

- [Implementation roadmap](ROADMAP.md)
- [Author validation](VALIDATION.md)
- [Content activation contract](../docs/contracts/content-activation.md)
- [Registry entry](../docs/projects.toml)
