# Grafita author validation

This manual lane does not contain implementation and does not block
[ROADMAP.md](ROADMAP.md).

## VAL-GRA-OPEN — A second file from Siderita into a running Grafita

- **Status:** obsolete
- **Related implementation:** `CONV-1-A`, `CONV-1-D`, recorded in
  [the suite evidence](../docs/evidence/2026-10-09-open-with.md)
- **Requires:** the deployed Grafita and Siderita on the real session
- **Procedure:** open a text file in Grafita; in Siderita, right-click another
  text file and choose «Abrir en» → Grafita; then run `grafita OTHER_FILE`
  from a terminal
- **Pass condition:** no second Grafita window appears; each file opens in a
  new tab of the running window, which comes forward
- **Result:** the Qt window was removed on 2026-12-18 (`GRA-RUST-2`); the Rust window's `VAL-GRA-RUST-5` covers the same area in part
- **Evidence:** [the Qt window's removal and the Rust rows' validation](docs/evidence/2026-12-18-rust-validated.md)

## VAL-GRA-DROP — Files dropped from Siderita

- **Status:** obsolete
- **Related implementation:** `CONV-1-E`, recorded in
  [the suite evidence](../docs/evidence/2026-10-09-drag-and-drop.md)
- **Requires:** the deployed Grafita and Siderita on the real session
- **Procedure:** drag a text file, then two at once, then an image and a
  file whose name is not UTF-8 from Siderita onto Grafita's window
- **Pass condition:** an accent rim shows while dragging over the window;
  each text file opens in its own tab (one already open is focused, not
  duplicated); the image shows the usual refusal; the non-UTF-8 name opens
  the right file
- **Result:** the Qt window was removed on 2026-12-18 (`GRA-RUST-2`); the Rust window's `VAL-GRA-RUST-5` covers the same area in part
- **Evidence:** [the Qt window's removal and the Rust rows' validation](docs/evidence/2026-12-18-rust-validated.md)

## VAL-GRA-FEEDBACK — Tabs, footer and find bar as glyphs

- **Status:** obsolete
- **Related implementation:** `FEEDBACK-1-GRA` (1.2.3), recorded in
  [the suite evidence](../docs/evidence/2026-09-03-apps-feedback-and-icon-first.md)
- **Requires:** the deployed Grafita on the real session, two documents open
- **Procedure:** hover a tab and cross onto its close glyph; press and hold a
  tab; open find (Ctrl+F), toggle case and whole word, step with the chevrons,
  open and close replace with its glyph and with Ctrl+H; undo, redo, save and
  close from the footer
- **Pass condition:** the close glyph paints nothing at rest and one circle
  on hover while the tab stays lit; a held tab darkens and sinks; toggles read
  as Selected while on; the bar does not resize when replace opens; every
  glyph is legible without a label and none paints a hover card
- **Result:** the Qt window was removed on 2026-12-18 (`GRA-RUST-2`); the Rust window's `VAL-GRA-RUST-1 and 4` cover the same area in part
- **Evidence:** [the Qt window's removal and the Rust rows' validation](docs/evidence/2026-12-18-rust-validated.md)

## VAL-G7 — Numbered surface and remembered text size

- **Status:** obsolete
- **Related implementation:** checkpoint G7,
  [plan](docs/plans/archive/2026-08-04-g7-reading-comfort.md)
- **Requires:** the author's own compositor, keyboard layout and display scale
- **Procedure:** open a document long enough to scroll and containing a line
  far wider than the window; scroll to the end and back; drag both scroll bars
  and click their empty track; press `Ctrl +` and `Ctrl −` several times,
  including holding one down; hold `Ctrl` and turn the wheel, then turn it
  without `Ctrl`; press `F10` and `Alt + Z`; close Grafita and open it again
- **Pass condition:** every visible line carries exactly one number, level with
  the row it starts on and unchanged by wrapping; the numbers keep up while
  scrolling and stay pinned when the text scrolls sideways; the first column is
  clear of the frame; the footer's line and column match the caret, including
  on a line with non-ASCII characters; dragging a bar moves the text and a bar
  appears only when its axis can scroll; `Ctrl` and the wheel resize while a
  bare wheel still scrolls; the size shortcuts reach the editor from the
  physical layout and stop at their limits; at least one of the wrap bindings
  survives the compositor; the relaunched window uses the last size and wrap
  mode
- **Scope:** Grafita's own window only. Siderita shows the same surface and has
  its own row, `VAL-SID-G7`
- **Result:** the Qt window was removed on 2026-12-18 (`GRA-RUST-2`); the Rust window's `VAL-GRA-RUST-1 and 2` cover the same area in part
- **Evidence:** [the Qt window's removal and the Rust rows' validation](docs/evidence/2026-12-18-rust-validated.md)

## VAL-G8 — Legacy encodings, detected automatically

- **Status:** obsolete
- **Related implementation:** checkpoint G8, unit `G8-A` in the
  [plan](docs/plans/archive/2026-08-19-g8-text-already-refused.md), and unit
  `GRA-H1-E` (the author's request to drop the encoding button);
  [evidence](docs/evidence/2026-10-07-automatic-encoding.md)
- **Requires:** the author's own compositor and a real file in a legacy
  encoding — a `windows-1252` note, a subtitle file, or anything a Windows tool
  wrote
- **Procedure:** open that file; read the text; confirm the footer has no
  encoding button and `Ctrl + E` does nothing; type into the document, save it
  and compare the bytes with a copy made before the edit; open a file whose
  language the guess may get wrong
- **Pass condition:** accented letters read as letters rather than as
  mojibake; a file saved after being opened and not edited is byte-identical to
  the copy; a file the detector cannot map to a reversible encoding is refused
  with the honest message instead of being opened lossily; a character the
  encoding cannot carry is refused at save
- **Scope:** Grafita's own window. Siderita's embedded editor reads what the
  core decides
- **Result:** the Qt window was removed on 2026-12-18 (`GRA-RUST-2`); the Rust window's `VAL-GRA-RUST-2` covers the same area in part
- **Evidence:** [the Qt window's removal and the Rust rows' validation](docs/evidence/2026-12-18-rust-validated.md)

## VAL-GRA-SYNTAX — Colour by file type and matching brackets

- **Status:** obsolete
- **Related implementation:** unit `GRA-H1-G` in the
  [plan](docs/plans/archive/2026-09-26-hardening.md);
  [evidence](docs/evidence/2026-10-07-syntax-colouring.md)
- **Requires:** the deployed Grafita on the author's session, and real files:
  `~/.config/niri/config.kdl`, a `.desktop` entry, a Markdown note, a
  `Cargo.toml`, a shell script without an extension
- **Procedure:** open each one and read the colours; put the caret beside an
  opening and a closing brace; switch the session between light and dark if
  it offers both; "Guardar como" a plain `.txt` note as `.md`
- **Pass condition:** each file is coloured as its language (the KDL node
  names, strings, numbers and comments apart from each other); comments read
  as quieter than code; a brace and its partner are boxed together and nothing
  else is; the text never changes and undo has nothing new to undo; the
  renamed note turns Markdown without reopening it
- **Result:** the Qt window was removed on 2026-12-18 (`GRA-RUST-2`); the Rust window's `VAL-GRA-RUST-3` covers the same area in part
- **Evidence:** [the Qt window's removal and the Rust rows' validation](docs/evidence/2026-12-18-rust-validated.md)

## VAL-G9 — The documents Grafita used to refuse

- **Status:** obsolete
- **Related implementation:** checkpoints G9-G13, unit `G9-A` in the
  [plan](docs/plans/archive/2026-08-19-g9-imported-document.md);
  [evidence](docs/evidence/2026-08-19-documents-grafita-used-to-refuse.md)
- **Requires:** the author's own session, and their own documents — a real
  `.docx` or `.odt` with styles and images, an `.epub`, a `.rtf`, a PDF, and a
  PDF form if they have one
- **Procedure:** open each one and read what the footer says (the container's name, as a plain caption); correct one word
  and save; reopen the file in the application that made it and look at what is
  around the correction; in the PDF, correct a word and then try one that needs
  a letter the document never uses; in a form, change a field and reopen it in
  a viewer; try adding a paragraph and read the refusal
- **Pass condition:** the text shown is the document's text, in order, with its
  paragraphs as lines; the original application opens the saved file without
  complaint and every style, image and property is where it was; the PDF shows
  the correction in a viewer and refuses the impossible letter by saying so;
  the form field holds its new value when reopened; the paragraph refusal names
  what it will not do and the file on disk is unchanged
- **Scope:** Grafita's own window. Siderita reads the same core and shows the
  same refusals but gained no gesture here
- **Result:** the Qt window was removed on 2026-12-18 (`GRA-RUST-2`); no Rust row walks imported documents (`.docx`, `.odt`, `.epub`, `.rtf`, PDF, gzip) by hand, and none is pending
- **Evidence:** [the Qt window's removal and the Rust rows' validation](docs/evidence/2026-12-18-rust-validated.md)

## VAL-GRA-SAVEAS — "Guardar como" against the session's file chooser

- **Status:** obsolete
- **Related implementation:** checkpoint G7, unit `G7-C` in the
  [plan](docs/plans/archive/2026-08-04-g7-reading-comfort.md);
  [evidence](docs/evidence/2026-08-05-loss-free-save-as.md)
- **Requires:** the author's own session, its file-chooser portal and whichever
  backend that portal routes to
- **Procedure:** in a document with no file yet, press `Ctrl+S`; in the chooser
  type a name containing `#` and `%`, accept, and look at the folder; repeat
  and dismiss the chooser instead, then keep editing and save normally later;
  with several tabs open, dirty two of them, quit, and dismiss the chooser the
  sweep raises; in a saved document press `Ctrl+S` twice in quick succession;
  save over an existing symlink
- **Pass condition:** the file created carries the literal name that was typed,
  not its percent-encoded form; a dismissed chooser closes no tab then or
  later, and an abandoned quit sweep leaves every tab where it was; two quick
  saves write once and raise no external-change banner; a
  symlinked destination is still a symlink afterwards and the file it names
  holds the new bytes
- **Scope:** Grafita's own window. Siderita's embedded editor has no "save as"
- **Result:** the Qt window was removed on 2026-12-18 (`GRA-RUST-2`); the Rust window's `VAL-GRA-RUST-5` covers the same area in part
- **Evidence:** [the Qt window's removal and the Rust rows' validation](docs/evidence/2026-12-18-rust-validated.md)

## VAL-GRA-RUST-1 — Rust window: tabs, new tab, recents, closing

- **Status:** passed
- **Related implementation:** `GRA-RUST-1` (chunks 7–9), plan
  `docs/superpowers/plans/2026-12-18-grafita-rust-plan.md`
- **Requires:** the real
  session (niri, scale 1 and 1.5)
- **Procedure:** start `grafita` with no file and with three files; open
  tabs with `Ctrl+T` until they shrink, scroll the strip, drag a tab to a new
  place, middle-click one, cycle with `Ctrl+Tab`; on a new tab use `"Abrir archivo…"`,
  `"Documento nuevo"` and a recent row; dirty two tabs and quit,
  answering `"Cancelar"`, `"Descartar"` and `"Guardar"` in
  turn
- **Pass condition:** tabs keep 72 px at the narrowest and the strip scrolls;
  the dirty dot turns into the close mark on hover; recents list only files
  that exist; the quit asks per dirty tab in order and `"Cancelar"` or a dismissed
  chooser leaves every tab open
- **Result:** the author validated it in `grafita-rust` on 2026-12-18 and reported it working
- **Evidence:** [the author's validation record](docs/evidence/2026-12-18-rust-validated.md)

## VAL-GRA-RUST-2 — Rust window: editing

- **Status:** passed
- **Related implementation:** `GRA-RUST-1` (chunks 3–5, 9)
- **Requires:** as `VAL-GRA-RUST-1`; an input method (fcitx5 or ibus)
- **Procedure:** open a CRLF file and a Windows-1252 file; type, press Enter,
  paste two lines, undo everything and save; compose text with the input
  method; select by drag, double and triple click; copy to another app and
  paste from it; open a file of tens of megabytes with very long lines and
  type in a short line
- **Pass condition:** after undoing everything the saved bytes equal the
  original; Enter and paste use the file's own line break; the preedit is
  underlined at the caret and commits as one undo step; text copied out keeps
  the file's line breaks; typing in the large file stays immediate
- **Result:** the author validated it in `grafita-rust` on 2026-12-18 and reported it working
- **Evidence:** [the author's validation record](docs/evidence/2026-12-18-rust-validated.md)

## VAL-GRA-RUST-3 — Rust window: colours and brackets

- **Status:** passed
- **Related implementation:** `GRA-RUST-1` (chunks 2, 9); `celestina-syntax`
- **Requires:** as `VAL-GRA-RUST-1`
- **Procedure:** open `~/.config/niri/config.kdl`, a `.desktop` file, a
  Markdown file, a `Cargo.toml` and a shell script with a shebang and no
  extension; put the caret beside brackets inside and outside strings; type
  `/*` at the top of a Rust file
- **Pass condition:** each file is coloured by its kind with the suite's code
  colours, in light and dark; brackets and their partners are boxed, and
  brackets inside strings or comments are not paired with code; an opening
  comment recolours the visible lines below it
- **Result:** the author validated it in `grafita-rust` on 2026-12-18 and reported it working
- **Evidence:** [the author's validation record](docs/evidence/2026-12-18-rust-validated.md)

## VAL-GRA-RUST-4 — Rust window: find, replace, go to line

- **Status:** passed
- **Related implementation:** `GRA-RUST-1` (chunk 10)
- **Requires:** as `VAL-GRA-RUST-1`
- **Procedure:** `Ctrl+F` and search a word with several matches; step with
  Enter and Shift+Enter; search something absent; `Ctrl+H`, replace one and
  then all, and undo; `Ctrl+G` to a line; Escape
- **Pass condition:** opening the card does not move the text; matches and
  the current one are marked; an absent word marks the field and turns the
  steps off; replace all is undone in one step; Escape gives the keys back to
  the text
- **Result:** the author validated it in `grafita-rust` on 2026-12-18 and reported it working
- **Evidence:** [the author's validation record](docs/evidence/2026-12-18-rust-validated.md)

## VAL-GRA-RUST-5 — Rust window: portal, drop, second launch

- **Status:** passed
- **Related implementation:** `GRA-RUST-1` (chunks 6, 7, 9)
- **Requires:** as `VAL-GRA-RUST-1`; the session's file-chooser portal
- **Procedure:** `"Abrir archivo…"` with two files; save a new document with a
  name holding `#` and `%`, then dismiss the chooser once; drag a text file,
  two files and a web link from Siderita onto the window; run
  `grafita OTHER_FILE` and a bare `grafita` while it runs
- **Pass condition:** the chooser is parented to the window; the saved file
  carries the literal name; a dismissed chooser saves nothing; dropped local
  files open as tabs (an open one is focused) and the link raises the notice
  `"Solo se abren archivos locales…"`; a second launch opens its file in a tab
  of the running window, a bare one raises it
- **Result:** the author validated it in `grafita-rust` on 2026-12-18 and reported it working
- **Evidence:** [the author's validation record](docs/evidence/2026-12-18-rust-validated.md)

## Closed historical observations

`VAL-GRA-EMBEDDED`, `VAL-GRA-STANDALONE` and `VAL-GRA-COMFORT` are preserved in
the [migration evidence](../docs/evidence/2026-08-03-migrated-author-observations.md).

## VAL-GRA-METADATA — Cross-owner and extended-attribute save

- **Status:** deferred
- **Related implementation:** current loss-free save contract
- **Requires:** a disposable real file owned by another user or a non-temporary
  filesystem carrying representative ACLs and extended attributes
- **Procedure:** edit and save through a consuming Grafita surface, then compare
  owner, group, mode, ACL and extended attributes with the original fixture
- **Pass condition:** every declared metadata field survives unchanged, or the
  save refuses before replacing the original
- **Result:** deferred until a relevant filesystem fixture exists
- **Evidence:** none

## Coverage intentionally outside the current plan

IME, AT-SPI and reduced-motion were explicitly set aside in the version-1
record. They are not pending milestones. If the author requests one, add a
bounded `VAL-GRA-*` case here; a failure then opens a separate corrective
implementation unit.

## VAL-GRA-FIT-1 — Grafita fits the new window sizes

- **Status:** pending
- **Related implementation:** `FIT-1`
- **Requires:** none
- **Procedure:** open Grafita with no document
- **Pass condition:** the welcome block shows the title the no-document title, the lead, the main button the open-file button, the new-document button and RECIENTES under them, 560 px wide (640 from 1600 px); type follows the window ladder (body 14, title 20) and nothing is cut at text scale larger
- **Result:** not run by hand
- **Evidence:** a screenshot of anything that looks cramped, cut or off, with the window size
