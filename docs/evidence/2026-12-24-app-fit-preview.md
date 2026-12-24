# Evidence: the approved preview of app fit

- **Date:** 2026-12-24
- **Scope:** suite, documents only: the screenshots of the preview the author approved, the look reference of delivery `FIT-1` ([design](../superpowers/specs/2026-12-24-app-fit-design.md))
- **Environment:** the author's real session for the approval; headless Zen browser at 1400 px for the screenshots; no nest, no app run
- **Artifact:** not applicable: documentation only

## Approval

On 2026-12-24 the author approved the recommended variants: 1B (cards start at the title's line, two columns of at most 760 from 1180 px of content), 2A (window type ladder 11/12/13/14/16/20, titles 600, labels 650 with tracking), 3A (title in the bar, left), 4A (shared full-height nav card with groups and footer), 5A (capsule 36 high, 18 padding, 14 type, a plate on cancel), 6A (label at the row text's x, 8 above its card, 24 from the previous one), P1A (`"Entornos"`), P2A (icon-only cover placeholder, the name below with an ellipsis), P3 (live rows at full ink) and the eight fixes of section 7. On the same day the author chose to apply the ladder to app windows only, not the shell.

Two statements in the approved page are corrected by the design: the code renders every weight at 500 today (row 7.8 said 600), and 4A's footer placement of `"Añadir dispositivo"` wins over 7.2's `"arriba de la lista"`.

## Procedure

The page was opened by a headless Zen browser at 1400×16000 with its default (recommended) variants and the nest background, then cut into eight 1900 px strips.

## Result

`2026-12-24-app-fit-preview/preview-1.jpg` to `preview-8.jpg`: sections 1 to 7, Pirita, and the approval request. Current screens are the nest audit's captures (scale 1.5, each app maximized to 2560×1440 logical) and the author's two Pirita screenshots.

The page and its sources are in the author's workspace, outside the repository, at `/home/toni/CODIGO/previews/2026-12-24-suite-tamanos/`. It is not linked.

## Limits

The screenshots show the HTML preview at rest: the glass is imitated with CSS, only the dark scheme exists, and the strips show the recommended variant of each choice only. The delivery's nests, if the author asks for them, prove the real look; the author's session is checked through `VALIDATION.md`.
