# Calcita

Celestina's PDF viewer: one document per window, read in the suite's glass
grammar instead of the web browser.

## User contract

- Opens a PDF from the launcher, from Siderita's «Abrir en», from a drop or
  from a second launch, which reaches the running process.
- Continuous pages, zoom (fit width, fit page, free), go to a page, search
  with the hits marked, the outline, text selection and copy, internal links,
  a dark reading mode and the recent documents.
- The keyboard: PageDown/PageUp, Space/Shift+Space, Home/End, Ctrl+G (go
  to), Ctrl+Plus/Minus/0, Ctrl+1 (fit width), Ctrl+2 (fit page), Ctrl+O,
  Ctrl+F (search), Enter/Shift+Enter and F3/Shift+F3 (next and previous
  hit), F9 (outline), Ctrl+I (the dark reading mode), Ctrl+C (copy the
  selection), Escape (close the search, the outline or a link's question),
  Ctrl+E (edit), and while editing Ctrl+Z / Ctrl+Shift+Z (undo, redo),
  Supr (delete the selection), Enter (edit a selected text box), and in a
  form's fields Tab / Shift+Tab (the next and previous field) and Space
  (check a checkbox);
  on a recent row of the empty window, Enter or Space opens it and the Menu
  key or Shift+F10 opens its menu («Quitar de recientes»).
- The `application/pdf` handler once the author pins it in `mimeapps.list`
  (the desktop entry declares the type).
- Every annotation a document carries is shown (another program's
  highlights, notes and drawings). Ctrl+E or «Editar» adds text boxes,
  highlights over selected text and freehand drawings, and moves,
  recolours or deletes those of any program, with undo and redo; each is a
  standard PDF annotation written as an incremental update (the original's
  bytes untouched), saved with «Guardar ambas» (a copy beside) or «Guardar
  solo la editada» (the original to the Trash). A form's fields show as
  the document draws them; a click on a text field or a checkbox starts
  editing on it, Tab walks the fields in the form's order, and the values
  are saved the same way (text fields with their appearance redrawn,
  checkboxes with their own on-state); radio buttons, lists and signatures
  are shown but not filled. No signing or printing.

Written in Rust on the suite's toolkit; PDFs are drawn by hayro, not QtPdf.
See the [design](../docs/superpowers/specs/2026-12-18-calcita-rust-design.md)
and the [editing design](docs/specs/2026-10-11-editing-design.md).

## Architecture

| Area | Responsibility |
|---|---|
| `../celestina-rs/crates/calcita-core` | Recents, zoom, reading positions, page input, search order; the annotation model and form fields read with `lopdf`, the conversion between PDF user space and the displayed page, the edits with undo and redo, their appearance streams and their writing as an incremental update, and the form (`annot`, `annot::form`); no window |
| `../celestina-rs/crates/calcita-render` | Opens a PDF over hayro, draws page tiles, and reads text, outline and links |
| `src/` | The window on `celestina-app`: the `App`, one window per document, pages drawn from tiles on a worker per document, search, selection, the outline, links, the dark reading mode, editing and forms, saving beside or instead of the original, and the activation adapter |
| `tests/fixtures/` | The PDFs the tests read (`scripts/make-fixture-pdf.py`) |
| `docs/specs/` | The CAL-2 editing design and its task plan |
| `../celestina-style` | Canonical visual tokens and assets, linked |
| `org.celestina.Calcita.desktop` | Desktop discovery and the `application/pdf` entry |

## Build and use

Calcita is one Rust package (its own workspace root and lockfile) built on the
shell's target. The canonical production workflow is:

```sh
scripts/build-production.sh
scripts/verify-production.sh
scripts/status-production.sh
scripts/complete-production.sh # canonical agent completion; updates ~/.local
```

After completion, launch `calcita` or use the desktop entry.

## Project documents

- [Current status](STATUS.md)
- [Implementation roadmap](ROADMAP.md)
- [Author validation](VALIDATION.md)
- [Local agent delta](AGENTS.md)
