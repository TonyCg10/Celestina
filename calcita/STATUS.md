# Calcita status

- **Updated:** 2026-12-19
- **Implementation:** no checkpoint is active. `CAL-RUST-2` made the Rust
  build the installed `calcita` and removed the Qt build (QML, C++ bridge,
  QtPdf page provider, CXX-Qt manifest). Earlier closed work: CAL-1 (reading,
  [plan](docs/plans/archive/2026-10-09-cal-1-foundation.md)) and CAL-2
  (editing, [plan](docs/plans/archive/2026-10-11-cal-2-editing.md)), both
  landed in the Qt build; `CAL-RUST-1` added the Rust window beside it
- **Author validation:** VAL-CAL-RUST-1 to -7 pending

## Current checkout truth

- One Rust package `calcita` (`org.celestina.Calcita`, binary `calcita`) on
  `celestina-app`; it renders pages with `calcita-render` over hayro (no
  QtPdf) and keeps the domain in `calcita-core`. Recents
  (`~/.local/share/calcita/recent`) and saved edits are as the Qt build had them.
- The empty window «Sin documento» offers «Abrir…» (the portal's chooser,
  filtered to PDF), the recent documents (right click: «Quitar de recientes»)
  and a drop area. Each document opens in a window of its own in the same
  process; a second launch, `Open` or a drop opens each PDF in its window or
  raises the one already holding it; a non-PDF is refused with a notice.
- Bar: name, the page field «n / N» (a page, `+n`, `-n`, «inicio», «fin»),
  zoom, fit width, fit page, search, outline, reading mode, edit, open.
  Keyboard: PageDown/PageUp, Space/Shift+Space, Home/End, Ctrl+G,
  Ctrl+Plus/Minus/0, Ctrl+1/2, Ctrl+O, Ctrl+F, Enter/Shift+Enter and
  F3/Shift+F3 in a search, F9 outline, Ctrl+I reading mode, Ctrl+E edit,
  Ctrl+C, Escape.
- Search, outline, text selection and copy, internal links, and an external
  link only after «Abrir enlace externo» confirms (`xdg-open`, web and mail
  only). The dark reading mode inverts the page raster and turns its hue; it
  fades over 200 ms, at once under reduced motion.
- Editing (Ctrl+E): text boxes, highlights over the selection and freehand
  strokes; any program's three kinds move, recolour or delete; forms: text
  fields and checkboxes. Saving appends one incremental update: «Guardar
  ambas» lands «… (editado).pdf» beside and the window moves to it; «Guardar
  solo la editada» sends the original to the Trash. Radio buttons, lists,
  signatures and read-only fields are shown and say why they are not filled.
- The desktop entry declares `MimeType=application/pdf;`; the author pins
  Calcita as the PDF handler by hand.
- Rollback: revert the unit's commits and run `scripts/complete-production.sh`
  to build and install the Qt `calcita` again; no Qt release artifact is kept.

## Known gaps

Left by `CAL-RUST-1`; each is open work, not a validation failure.

1. Typing in the page field starts after a click, `Enter`, `Space` or
   `Ctrl+G` on it; a key typed right after `Tab` lands on it does nothing.
2. `hayro-syntax` is built with its `unsafe` feature, accepted by the author
   on 2026-12-18.
3. The JBIG2 memory cap cannot be enforced.
4. Type3 and CID text, and real-world PDFs generally, are untested: only
   generated fixtures ran (`VAL-CAL-RUST-7`).
5. The recents' right click rests on the toolkit's `right_area` routing, which
   no test drives end to end; `VAL-CAL-RUST-1` checks it by hand.
6. A form widget's own rotation (`/MK /R`) is not honoured when Calcita
   redraws a filled text field.

## Deferred

- The bar's menu of the design's §4.3 (the recents and «copy path»); the
  recents live on the empty window's card.

## Blockers

None recorded.
