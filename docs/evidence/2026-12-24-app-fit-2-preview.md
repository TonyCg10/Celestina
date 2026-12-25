# Evidence: the approved preview of app fit 2

- **Date:** 2026-12-24
- **Scope:** suite, documents only: the screenshots of the preview the author approved, the look reference of delivery `FIT-2` ([design](../superpowers/specs/2026-12-24-app-fit-2-design.md))
- **Environment:** the author's real session for the approval; the desktop app's built-in browser at 1280×749 for the screenshots; no nest, no app run
- **Artifact:** not applicable: documentation only

## Approval

On 2026-12-24 the author approved:

- 2A: a grid column enters as soon as it fits at the minimum, with the minimum and maximum cell widths of the section 2 table (Pirita 160–220, Fluorita 170–240, Siderita 104–144, Cuprita 176–260).
- 3A: the bar's and the footer's ends inset `max(16, r·(1 − 1/√2) + 8)`.
- Sections 1 (no slide on resize), 4 (Pirita's pages start at the title line, `"Añadir origen"` in its card) and 5 (Berilo's dialogs ask for their size, and the shared dialog clamps its content), as shown.
- The defects table and the layout check.

The author added section 5 the same day, after asking whether Berilo's modal overflow was Berilo's or shared. It is both: Berilo sets fixed widths without a `DialogSize`, and the shared card does not clamp them.

## Procedure

The built preview was served from `127.0.0.1` and opened at its defaults (the recommended variants, the nest background). Each section was scrolled to its heading and captured.

## Result

`2026-12-24-app-fit-2-preview/preview-1.jpg` to `preview-8.jpg` are the header with the approval, sections 1, 2 (two strips), 3, 4 and 5, and the defects table. Current screens are the author's screenshots and the nest audit's captures at scale 1.5.

The page and its sources are in the author's workspace, outside the repository, at `/home/toni/CODIGO/previews/2026-12-24-fit-2/`. It is not linked.

## Limits

The screenshots show the HTML preview at rest. The slide in section 1 is animated in the page and appears here as one frame. The glass is imitated with CSS. Only the dark scheme exists. The corner arc is drawn with the exact geometry, but niri's clip is not reproduced.
