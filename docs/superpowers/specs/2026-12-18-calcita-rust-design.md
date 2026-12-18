# Calcita in Rust: design

- **Status:** approved 2026-12-18 by the author: look (`"apruebo"`, the recommended variants, see Approaches) and spec (approval relayed by the coordinator: the three calls and the `hayro` dependency accepted). Real PDFs: no folder given, so text layer, fonts and scans stay untested on real files until VAL-CAL-RUST-7.
- **Look reference:** preview page `"Calcita en Rust · vista previa"`, <https://claude.ai/artifact/D6nGFEpcvy7xQPCNditPSF>; generator and sources in `/home/toni/CODIGO/docs/planes/2026-12-18-calcita-preview-artefactos/` (outside the repository). Boards: section 1 (A, live), 2 A, 3 S2, 4 (outline), 5 (reading), 6 E2 and its menu, 7 (forms, notes), 8 (states). Rejected: B (floating bar), C (docked outline), S1 (pill under the bar), E1 (bottom pill).
- **Inputs:** app base design [`2026-12-06-app-base-design.md`](2026-12-06-app-base-design.md); Grafita and Fluorita precedents ([`2026-12-18-grafita-rust-design.md`](2026-12-18-grafita-rust-design.md); [`2026-12-18-fluorita-rust-design.md`](2026-12-18-fluorita-rust-design.md): pointer area and second windows with controls); `calcita/AGENTS.md`, `STATUS.md`, `VALIDATION.md`; PDF spike report `/home/toni/CODIGO/docs/informes-spikes/informe-spike-pdf-2026-10-16.md` (addendum 2026-12-18, hayro 0.10) and `/home/toni/.config/Claude/side-session-notes/local_c4cca705-baa3-4494-9693-699f34d395a6/calcita-pdf-probe.md`; code `/home/toni/CODIGO/spikes/pdf-spike`.

## Intent

Calcita is the suite's PDF reader and light annotator: one window per document, continuous pages, search, outline, dark reading, annotations, forms. It is the seventh app of the Rust program. QtPdf and the QML window go; the domain (`calcita-core`: recents, zoom ladder, reading positions, page grammar, search order, annotation model, edits, incremental writer, form) is already Qt-free and stays the owner.

## Goals

- Every flow of the Qt window (STATUS.md) in the approved look on `celestina-app`, rendered by `hayro` (pure Rust).
- Text, search, selection, links and outline without QtPdf: a new pure crate `celestina-rs/crates/calcita-render`.
- Edits show WYSIWYG: the page is rendered from the same bytes the save writes.

## Non-goals

- No change to what a save writes (one incremental update, original bytes a prefix; landing beside or replacing with the original to the Trash). No new editing features (no radio buttons, lists, signatures: shown, refused with the core's text).
- No printing, no thumbnails strip, no tabs, no light scheme, no AT-SPI (base `A11Y`).
- Encrypted documents are read (password), never edited (as today).

## Anti-goals

- Blocking the loop thread with a render, a parse or a search.
- A page image or text layer that cannot be freed (unbounded caches).
- `unsafe` or C code in the new path (`hayro` forbids it; `pdfium` stays the documented fallback, not shipped).
- Running the app against the author's live session.

## Constraints

- One code landing, `CAL-RUST-1` (render crate and app together, beside the Qt build); `CAL-RUST-2` (switch, Qt removal) only on the author's word. Landing order of the program: Fluorita, Calcita, Siderita.
- Calcita writes no `celestina/crates/*`. It consumes, from Fluorita (second windows with controls, `WindowInput::Controls`, `App::window_event`, close/raise/set-title) and needs Fluorita's pointer area (`view::pointer_area`, `UiEvent::Pointer`) for the pages canvas.
- No smoke, no nest, no screenshots (author, 2026-12-17). New code lives in `calcita/rust/` and `celestina-rs/crates/calcita-render`, outside the smoke zones.
- Copy is Spanish, from the Qt strings (`calcita/qml`, `calcita-core` `message_es`) unless the preview changed it (listed below).
- Dependencies: `hayro` 0.10 (brings `hayro-syntax`, `hayro-interpret`, `hayro-jbig2`, `hayro-ccitt`, `hayro-jpeg2000`, `hayro-font`, `hayro-cmap`, `vello_cpu`), needs the author's approval; nothing else new.

## Approaches

| Choice | Picked | Rejected and why |
|---|---|---|
| Engine | `hayro` 0.10 in `calcita-render` | `pdfium-render`: C++ `.so`, `unsafe`, global lock; fallback only if a real file fails (spike addendum) |
| Window layout | A: fixed top bar 48 (name, page field, zoom, fit, actions); outline a card that pushes the pages | B floating pill (hides content, against DESIGN §1.1); C docked outline (240 px) |
| Search | S2: floating card 360 top right, tally in the field | S1 pill under the bar (covers page 1) |
| Edit bar | E2: second row 44 under the bar, one `"Guardar"` with a menu | E1 bottom pill (covers the page end, two save buttons) |
| Multiple documents | one window per document, one process, on Fluorita's second windows | tabs (not drawn); one process per document (loses "raise the window that holds it") |
| Page paint | tiles ≤ 1024 px of the CPU raster, uploaded as images, drawn by the app's own pages canvas | one image per page (2048 px upload bound, 8 Mpx at 400 %); a toolkit viewer (Fluorita's stage is one image) |
| Edits on screen | render the page from `apply_to_bytes` of the edit set; overlays only for the selection frame and the live stroke | draw each annotation in the UI tree as the QML did (two renderers of one annotation) |
| Reading mode | CPU matrix on the raster tile (the shader's invert + hue turn is one 3×3 matrix and an offset), 200 ms cross-fade by image alpha | a GPU shader (the painter has none) |

## Design

### Windows

- Main window: the empty page (`"Sin documento"`): card with `"Abre un PDF o suéltalo aquí para leerlo."` and primary `"Abrir…"` (portal chooser, filter `"Documentos PDF (*.pdf *.PDF)"`), section `"Recientes"` card (up to 6, row: `file-text` glyph, name; folder caption at the end is new), row menu (right click, Menu key, `Shift+F10`): `"Quitar de recientes"`. Top bar: `"Calcita"` and `folder-open` `"Abrir…"`. Drop of `text/uri-list` shows the rim and capsule `"Suelta el PDF para abrirlo"` (new); a non-PDF gives notice `"Calcita solo abre documentos PDF."`.
- Document window: 900×760, min 480×320; a second window with controls (Fluorita) per document; a second launch, `Open` or a drop of an open path raises its window. Title: file name. App id `org.celestina.CalcitaRust`, binary `calcita-rust`, until the switch.
- Top bar 48: name (600, middle ellipsis, hidden under 760 px), page field 92 `"n / N"` (grammar of `calcita-core::pagelabel`: `12`, `+3`, `-2`, `inicio`, `fin`; `Ctrl+G` selects it; Escape and Enter return focus to the pages), zoom capsule (`minus` `"Alejar"`, factor, `zoom-in` `"Acercar"`; ladder of `calcita-core::zoom`), segmented `"Ancho"` / `"Página"` (hidden under 760 px), icon buttons `search` `"Buscar"` (`Ctrl+F`), `view-list` `"Índice"` (`F9`), `sun` `"Lectura oscura"`/`"Lectura clara"` (`Ctrl+I`, off while editing), `pencil` `"Editar"` (`Ctrl+E`), `folder-open` `"Abrir…"` (`Ctrl+O`); toggles use `surfaceSelected` + `accentLink`.
- Keys kept: PageDown/PageUp, Space/Shift+Space, Home/End, `Ctrl+`±, `Ctrl+0`, `Ctrl+1`, `Ctrl+2`, Enter/Shift+Enter and F3/Shift+F3 in a search, Escape closes the search, outline or link question, `Ctrl+C`.

### Pages canvas

- Pages stacked with 12 px gaps on the canvas (glass), each on opaque paper `#fbf7ee` (today's `iconSheet`), centred; horizontal offset when wider than the view. Scroll glides as the toolkit's (`Glide`), wheel moves, `Ctrl`+wheel zooms about the pointer. Current page = the page at one third of the view; the field follows. The window restores page, zoom word and reading mode from `calcita-core::reading` and records them on close.
- Fit width and fit page as today (`fitMargin`); the factor after fitting is the base of the next step.
- Tiles: each page is cut into tiles of at most 1024×1024 px at the current scale (device px); a worker owns the document and renders the visible tiles plus one ring, newest request first, stale generations dropped. CPU raster LRU 96 MB, GPU uploads LRU 64 MB; a page larger than 14 400 pt on a side is clamped. While a tile is missing, the paper shows (a ring of 25 % lower scale is drawn first when the cache has one).
- Reading mode: the raster tile goes through the matrix (shader's rows: `(-0.574, 1.430, 0.144)`, `(0.426, 0.430, 0.144)`, `(0.426, 1.430, -0.856)` applied to `1 - rgb`, clamped); the cache keeps unfiltered tiles. Toggle cross-fades both images by alpha in 200 ms, at once under reduced motion.
- Overlays (UI tree, above the images, page points → view by one transform): search hits `accentSoft`, current `accent`; selection `accent` at 35 %; link hover (pointer cursor and `accentSoft` wash); in edit mode the selected annotation's frame with four handles and a form widget's box.

### Text, search, selection, links, outline

- `calcita-render::PageText` per page, built on the worker from `hayro-interpret`'s glyph runs (`Glyph::as_unicode`, char code fallback for simple fonts): chars with view-space rects, lines by baseline, reading order by line then x; rotated pages included. Built lazily for visible pages and in slices (2 ms budget per tick) for a search.
- Search: `calcita-core::search::{SearchRequest, next_hit}` order; hits across pages from the worker in page order; tally `"N de M"`, `"Sin resultados"`; card S2 with `chevron-up` `"Resultado anterior"` (`Shift+F3`), `chevron-down` `"Resultado siguiente"` (`F3`), `x` `"Cerrar la búsqueda"`; placeholder `"Buscar en el documento"`. Case-insensitive, whole substring (as QtPdf).
- Selection: drag selects in reading order, double click a word, triple a line; `Ctrl+C` copies lines joined by `"\n"` (lines of one paragraph by a space when the gap is a normal leading). Cursor `text` over text.
- Links: `Link` annotations through `hayro-syntax` (`/Dest`, named destinations, `/A` GoTo and URI). Internal: scroll to the page and offset. External: only `http`, `https`, `mailto`; a capsule bottom centre `"Abrir enlace externo"` + host, `"Cancelar"`, `"Abrir"` (opens through `xdg-open`, never in the loop thread). Tooltip text: `"Ir a la página N"` for internal.
- Outline: `hayro-syntax` walk of `/Outlines` (`First`/`Next`, `Title`, `Dest` → page index; depth capped at 16, 5 000 items) into a flat list with 16 px indent per level; the card (260 wide) on the list of the app; the current row follows the page; click or Enter goes; empty text `"Este documento no tiene índice."`.

### Annotations and forms

- Shown: hayro draws annotations that carry `/AP`. `calcita-core` gains `view_copy`: the bytes hayro renders = original + appearances synthesised for foreign annotations without `/AP` (Highlight, StrikeOut, Underline, Ink, Square, Circle, Text, FreeText) + the widget stamping of `form::stamped_view` for fields without appearance + `/Group` removed from a Highlight's appearance that uses Multiply (hayro 0.10 hides the text under it; Call 1). All in memory, never saved.
- Edit mode: bar row E2 (`"Seleccionar"`, `"Texto"`, `"Resaltar"`, `"Dibujar"`; six colour swatches `"Azul"`, `"Cian"`, `"Verde"`, `"Violeta"`, `"Coral"`, `"Ámbar"`; three sizes `"Texto pequeño/mediano/grande"` or `"Trazo fino/medio/grueso"`; `undo` `"Deshacer"`, `redo` `"Rehacer"`, `user-trash` `"Eliminar"`; primary `"Guardar"` with menu `"Guardar ambas"` (creates `… (editado).pdf` beside and the window moves to it) and `"Guardar solo la editada"` (original to the Trash; failure keeps it), ghost `"Listo"` (asks when there are changes). The row scrolls sideways when narrow.
- The page renders from `apply_to_bytes(edit set)` of the base (view copy of it); an edit invalidates that page's tiles. Drag of a selected annotation draws a frame ghost, commits `Edit::Move` on release; ink draws its live stroke as an overlay `Line`, commits `Edit::Add` on release; Resaltar takes the text selection's line boxes (`PageText`) into `calcita-core::annot::edit::highlight`.
- Text boxes: Texto then a click makes a box; editing it opens a card anchored at the box with the toolkit editor (multi-line, wraps), commit on Escape/outside click as `SetText`; the box then shows in Helvetica layout (`calcita-core` layout). A character outside WinAnsi gives the core's refusal text. Preview deviation: the preview showed the caret on the page; the real caret is in the card (Call 2).
- Forms: in edit mode a click on a text field or checkbox puts a field control (or the editor for multi-line) on the widget's rect, in the widget's size; Tab/Shift+Tab by form order across pages; Space toggles a checkbox; Escape returns to the pages. Fill goes through `Edit::Fill`. Radio, lists, buttons, signatures and read-only fields show a notice with the core's `ReadOnly::message_es`. Encrypted or unparseable documents refuse edit mode with `"Este documento está cifrado y no se puede editar."`.
- Changed on disk since the edit began: save refuses with `"El documento cambió fuera de Calcita mientras lo editabas; no se guardó."` (checked on window activation and before saving). `saving.rs` logic moves as it is.

### Errors and passwords

- Unreadable: card `"No se pudo abrir el documento"` with the cause line and `"Cerrar"` / `"Abrir otro…"` (new; Qt shows a one-line notice `"No se pudo abrir el documento."`).
- Password (new): modal `"Documento protegido"`, `"«NAME» necesita una contraseña para abrirse."`, password field `"Contraseña"`, `"Cancelar"`, `"Abrir"`; wrong: field edge `danger` and `"La contraseña no es correcta."`, focus kept. `hayro-syntax`'s `PasswordProtected` error drives it; the password lives only in the worker's memory.

## Risks

| Risk | Answer |
|---|---|
| Text layer quality (`as_unicode` gaps, ligatures, Type3) | tests on the fixtures and the spike's 16 files; a font with no mapping contributes char codes; the exit is a measured list in the evidence, not a second engine |
| hayro hides foreign Multiply highlights inside `/Group` | `view_copy` strips the group (Call 1); upstream report text in the evidence |
| Non-embedded non-standard fonts render with the embedded standard 14 only | known limit; `fontdb` would be a new dependency (Call 3) |
| Big scans and malformed files (hayro README: timeouts and OOM open) | worker thread owns the document, a watchdog per render (2 s) drops the tile and shows the paper; JBIG2 `memory_limit` default 1 GiB lowered to 256 MiB; a worker that dies is restarted once, then the window shows the error card |
| Worker restarts lose the password | the app keeps it in memory for the window's life (zeroed on close) to reopen once |
| Pointer area not yet on `main` | chunks written against the contract in the plan; the canvas is host-free and tested on the bench with synthetic pointer events |

## Calls made (1–3 and the `hayro` dependency decided by the author 2026-12-18)

1. **Foreign Multiply highlights:** strip `/Group` from their appearance in the in-memory copy (fix) rather than ship `pdfium`; the preview's decision was pending.
2. **Note editing in a card** over the toolkit editor (monospace), not the typed-on-the-page caret the preview drew; the committed box shows in Helvetica.
3. **Fonts:** only hayro's embedded standard-14 substitutes in v1; a PDF with unembedded CJK or exotic fonts shows blanks there. Adding `fontdb` needs the author's approval.
4. Recents row gets the folder caption; error card, password modal, drop capsule: new copy (listed above).
5. The Qt window's per-document `CalcitaDocument`/`CalcitaEditor` split becomes one `DocState` per window plus a worker; `controller.rs` (recents, `xdg-open`, activation) becomes the app state.
6. `calcita-core` stays on `lopdf` for annotations and forms (it refuses `/Encrypt`); `hayro-syntax` reads outline, links and text so encrypted documents read.

## Left to the builder

- Names of private types; tile size within 512–1024; the exact word-break rule for double click; the watchdog mechanism; how the canvas asks the toolkit for the pointer cursor shape; ordering of the overlays.
