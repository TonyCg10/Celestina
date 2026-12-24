# Author validation — Calcita

This queue contains no implementation work and never blocks `ROADMAP.md`.
The Qt build's rows (`VAL-CAL-OPEN` to `VAL-CAL-FORM`) went with it on the switch
(`CAL-RUST-2`); `VAL-CAL-RUST-1` to `-7` cover the same ground on the Rust window.

## VAL-CAL-RUST-1 — Rust window: open

- **Status:** pending
- **Related implementation:** `CAL-RUST-1` (chunks 5, 7, 11), plan
  `docs/superpowers/plans/2026-12-18-calcita-rust-plan.md`
- **Requires:** the installed `calcita` (`complete-production.sh`); the real
  session (niri, scale 1 and 1.5); two real PDFs, a password PDF and an
  encrypted one
- **Procedure:** start `calcita` with no file; right-click a recent row
  and choose `"Quitar de recientes"`; open one PDF with `"Abrir…"`; drop a second PDF and then a non-PDF on the window; launch
  `calcita PATH` from a terminal for a third and again for an open one;
  close a window with no edits; open the password PDF with a wrong then the
  right password; open the encrypted PDF and press `Ctrl+E`
- **Pass condition:** the chooser is the portal's and lists PDFs; every PDF
  opens in a window of its own; a second `Open` of an open path raises that
  window; the chooser opens on the PDF filter; editing a PDF, changing it
  on disk and focusing its window again shows the changed-on-disk notice
  once; the non-PDF shows `"Calcita solo abre documentos PDF."`; the second
  launch opens in the running process; the wrong password keeps the dialog
  and never shows the password; the encrypted PDF refuses edit mode with a
  notice
- **Result:** not run by hand
- **Evidence:** what behaved otherwise, with the window size and scale

## VAL-CAL-RUST-2 — Rust window: reading

- **Status:** pending
- **Related implementation:** `CAL-RUST-1` (chunks 1, 6), plan as
  `VAL-CAL-RUST-1`
- **Requires:** as `VAL-CAL-RUST-1`; a real PDF of 100 pages or more
- **Procedure:** scroll through the whole file with the wheel and the scroll
  bar; zoom with the bar's buttons and `Ctrl`+wheel from the ladder's bottom to
  its top; use fit width and fit page; read the page field while scrolling;
  press `Ctrl+G`, type `12`, `+3`, `fin` and a page past the end, each with
  `Enter`, and `Escape` once; press `Ctrl++`, `Ctrl+-`, `Ctrl+0`, `Ctrl+1` and
  `Ctrl+2`; with no click on the pages press `PageDown`, `PageUp`, `Space`,
  `Shift+Space`, `Home` and `End`; close the window and reopen the document from the recents card
- **Pass condition:** pages are opaque paper over the glass gaps; scrolling
  stays smooth and pages sharpen without a stall; the field reads `"n / N"`;
  each typed page is gone to and the one past the end is marked under the
  field; `Escape` goes nowhere; the keys zoom, fit and turn pages as the bar
  does, with no click first, `Shift+Space` turning back and `Enter` on the
  pages turning nowhere; zoom keeps the centre; the document reopens at its
  page and zoom; at scale 1.5 the text is sharp, not enlarged from 1x
- **Result:** not run by hand
- **Evidence:** what behaved otherwise, with the window size, scale and the
  file's page count

## VAL-CAL-RUST-3 — Rust window: search, selection, outline, links

- **Status:** pending
- **Related implementation:** `CAL-RUST-1` (chunks 2, 3, 8), plan as
  `VAL-CAL-RUST-1`
- **Requires:** as `VAL-CAL-RUST-2`; the PDF has text, an outline, an internal
  link and a web link
- **Procedure:** `Ctrl+F`, type a repeated word, walk the hits with `Enter`,
  `Shift+Enter`, `F3`, `Shift+F3`, `Esc`; `F9`, move through the outline and
  pick a bookmark; drag over a line, a double click and a triple click, then
  `Ctrl+C` and paste into another application; click an internal link; click a
  web link, answer `"Cancelar"`, then `"Abrir"`
- **Pass condition:** hits land on the glyphs, the current one stands out and
  the counter reads `"n de N"`; the outline goes to each place; the pasted
  text is the selection in reading order; the internal link moves the view;
  the web link opens nothing until `"Abrir"`
- **Result:** not run by hand
- **Evidence:** what behaved otherwise

## VAL-CAL-RUST-4 — Rust window: dark reading

- **Status:** pending
- **Related implementation:** `CAL-RUST-1` (chunks 1, 6), plan as
  `VAL-CAL-RUST-1`
- **Requires:** as `VAL-CAL-RUST-2`; a PDF with a colour image
- **Procedure:** toggle the bar's `"Lectura oscura"` button on a few pages and
  off; with reduced motion on in the suite's appearance settings toggle again;
  search and select a word in the dark mode; close and reopen the document
- **Pass condition:** pages turn dark with light text and colours keep their
  hue (images invert, accepted); the gaps, bar and cards do not invert; the
  change fades in about 200 ms, at once with reduced motion; hits and the
  selection stay clearly visible; the mode is remembered
- **Result:** not run by hand
- **Evidence:** what behaved otherwise; whether the look needs a token

## VAL-CAL-RUST-5 — Rust window: annotations and saving

- **Status:** pending
- **Related implementation:** `CAL-RUST-1` (chunks 4, 9), plan as
  `VAL-CAL-RUST-1`
- **Requires:** as `VAL-CAL-RUST-2`; a PDF annotated by another program (a
  highlight, a note, a drawing); a second viewer (Okular or a browser)
- **Procedure:** open the annotated PDF and look at each mark; enter edit
  mode; add a text box, a highlight and a drawing; move, recolour and delete
  one of another program's marks; select another and press `Delete`; undo and
  redo; save with `"Guardar ambas"`;
  edit again and save with `"Guardar solo la editada"`; edit, close the window
  and answer each choice; open the saved files in the other viewer and the
  Trash in Siderita
- **Pass condition:** other programs' marks show in their colour and place,
  also in dark reading; each tool places its mark under the pointer; undo and
  redo walk every step; `"Guardar ambas"` leaves the original and opens the
  copy; `"Guardar solo la editada"` keeps the name and trashes the original,
  restorable; closing with changes asks first; the other viewer shows every
  mark as an annotation; `Delete` on a selected annotation, after a click on
  the pages, deletes it
- **Result:** not run by hand
- **Evidence:** what behaved otherwise

## VAL-CAL-RUST-6 — Rust window: forms

- **Status:** pending
- **Related implementation:** `CAL-RUST-1` (chunk 10), plan as
  `VAL-CAL-RUST-1`
- **Requires:** as `VAL-CAL-RUST-5`; a real fillable PDF with text fields, a
  checkbox, a radio group and a list (a copy kept elsewhere)
- **Procedure:** open the form; fill each text field with accents and the
  euro; check a checkbox with a click and press `Space`; click a radio button and a list; type
  past a field's length; undo and redo; save with `"Guardar ambas"`; open the
  copy in a browser's viewer and in Okular
- **Pass condition:** every field draws as the form does before and after
  filling; the click starts editing on that field; values keep their font and
  size and nothing is lost on saving; radio and list say they are not filled;
  a field refuses characters past its length; the other viewers show and can
  edit the saved values; `Space` toggles a checkbox marked by a click, and
  `Tab` and `Shift+Tab` step through the fields in the form's order
- **Result:** not run by hand
- **Evidence:** what behaved otherwise, with the form's origin

## VAL-CAL-RUST-7 — Rust window: scans and exotic fonts

- **Status:** pending
- **Related implementation:** `CAL-RUST-1` (chunks 1, 2), plan as
  `VAL-CAL-RUST-1`
- **Requires:** as `VAL-CAL-RUST-2`; a scanned PDF (300 dpi, ideally JBIG2), a
  CJK PDF and one with Type3 or exotic fonts
- **Procedure:** open each; scroll, zoom to the top of the ladder and back;
  search and select text where there is any
- **Pass condition:** each page renders; the scan is sharp and its pages arrive
  without freezing the window or exhausting memory; CJK and exotic glyphs show
  or fail without a crash; search and selection land on the glyphs where the
  file has a text layer. Report each page that renders wrongly
- **Result:** not run by hand
- **Evidence:** what rendered wrongly, the file's kind and the memory the
  process reached

## VAL-CAL-FIT-1 — Calcita fits the new window sizes

- **Status:** pending
- **Related implementation:** `FIT-1`
- **Requires:** none
- **Procedure:** open Calcita with no document and then a document
- **Pass condition:** the welcome block's the open button is not stretched; the bar shows the document's name as its title and none when no document is open; type follows the window ladder (body 14, title 20) and nothing is cut at text scale larger
- **Result:** not run by hand
- **Evidence:** a screenshot of anything that looks cramped, cut or off, with the window size
