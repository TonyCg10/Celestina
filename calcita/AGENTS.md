# Calcita — local contract

This file inherits the root [`AGENTS.md`](../AGENTS.md) in full. It only adds
Calcita's constraints; it cannot relax the root or grant authority.

## Required context

- [README.md](README.md), [STATUS.md](STATUS.md), [ROADMAP.md](ROADMAP.md), and
  [VALIDATION.md](VALIDATION.md)
- [The design](../docs/superpowers/specs/2026-10-09-reading-and-capture-design.md),
  §1–§4
- [Production artifacts](../docs/contracts/production-artifacts.md)
- [Architecture](../docs/standards/architecture.md)
- [Rust, C++, Qt, and QML](../docs/standards/rust-cpp-qt-qml.md) (its Rust rules)
- [Verification](../docs/standards/verification.md)
- [Visual design](../celestina-style/DESIGN.md) for visual changes

## Local boundary

- `celestina-rs/crates/calcita-core` is the only owner of the domain: recent
  documents, the zoom ladder, reading positions, the page field's grammar,
  the order a search walks its hits in, the annotation model and form
  fields (read with `lopdf`), the one conversion between PDF user space
  and the displayed page (`annot::coords`), what an edit may change with
  its undo and redo (`annot::edit`), the appearance streams and the
  incremental update that write the edits (`annot::{appearance, write}`),
  and the form: its fields, the copy that stamps the widgets the page raster
  does not draw, and what filling a field writes (`annot::form`).
  It has no window.
- `src/` is the window on `celestina-app`: `app.rs` is the one `App`, one
  window per document (`windows.rs`), pages drawn from tiles rendered on a
  worker per document (`worker.rs`, `tiles.rs`, `canvas.rs`), and the
  activation adapter (`activation.rs`). `celestina-rs/crates/calcita-render`
  opens and draws PDFs over hayro and owns text, outline and links; the
  window never parses PDF bytes itself.
- One document per window. Activation goes through
  `celestina_core::activation` (`Open` with paths byte-exact); the appearance
  comes from `celestina-app`, which follows `celestina-settings`. No private
  copy of either.
- No blocking IO on the UI thread: rendering, opening, searching and saving
  run on a document's worker and report back through messages.
- Calcita writes a document only when the person saves an edit: one
  incremental update (the original's bytes a prefix), landed as a copy
  beside it or replacing it with the original sent to the Trash, never in
  place (`save.rs`, over `siderita_ops`). It needs no privilege.
- The Qt shell (`celestina-qt/`, `celestina-shell-core`) was removed from the
  tree (AGENTS.md "Halted projects"); do not recover or reuse its code from
  the Git history.

## Local verification

- `calcita/scripts/build-production.sh`
- `calcita/scripts/verify-production.sh`
- `calcita/scripts/status-production.sh`

Verification exercises the canonical release artifact without touching the
installed binary. Closing a bug or milestone runs
`calcita/scripts/complete-production.sh`. Reading real documents on the
session belongs in `VALIDATION.md`.
