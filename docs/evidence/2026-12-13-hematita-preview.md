# Evidence: the approved preview of Hematita in Rust

- **Date:** 2026-12-13
- **Scope:** `CEL-TRACKS-DOCS-37`, suite, documents only: the screenshots of the preview that the author approved, as the look reference of units H1 to H5 of [the plan](../superpowers/plans/2026-12-13-hematita-rust-plan.md)
- **Environment:** the author's real session for the approval; headless Zen browser at 1400 px for the screenshots; no nest, no app run
- **Artifact:** not applicable: documentation only

## Approval

The author approved the preview on 2026-12-13, version 2 of the artifact `https://claude.ai/artifact/YBKCirV4CoxcMuPh1eZmRQ`. He changed two things in it, and both are in version 2:

- **Side list:** the navigation is Cuprita's side list, which folds to a column of icons under 720 px (`sidebarWidth` 208, `sidebarRailWidth` 56, `sidebarCollapseBelow` 720), under a fixed top bar. The pill stays only as a comparison.
- **Smooth graph:** the graphs draw a monotone curve, and the glide that slides the curve between samples is kept only if its cost is acceptable. [The design](../superpowers/specs/2026-12-13-hematita-rust-design.md) makes unit AREA measure that cost and decides the glide on the number.

The design and the plan record the rest of what the author approved.

## Procedure

The screenshots of each board came from a copy of the page that hides the other boards, opened by the headless browser at 1400 px, then cropped to the board's height. The Qt captures were copied unchanged.

## Result

The preview is approved and its screenshots are in the repository. The sections below record where the page lives and what the images are.

## Where the page lives

The page, its sources and the prototype captures are in the author's workspace, outside the repository, at `/home/toni/CODIGO/docs/planes/2026-12-13-hematita-preview-artefactos/`. The page is built from `celestina-style/tokens.toml` and the style's icons. It is not linked.

## Screenshots

In [`2026-12-13-hematita-preview/`](2026-12-13-hematita-preview/):

- Seven captures of the installed Qt Hematita 1.3.2 in a nested niri at scale 1, one per section of today's window, copied from the artifact folder's `qt/`: `qt-1-rendimiento.png`, `qt-2-procesos.png`, `qt-3-aplicaciones.png`, `qt-4-sensores.png`, `qt-5-servicios.png`, `qt-6-almacenamiento.png`, `qt-7-almacenamiento-carpeta.png`.
- One capture per board of the preview, `preview-lamina-1-ventana-viva.png` to `preview-lamina-8-decisiones.png`: live window, today beside the proposal, navigation, states, real sizes, motion, what the page cannot show, and the decisions asked. Each is the whole board at 1400 px wide, taken by a headless Zen browser from a copy of the page that shows one board.

Boards 1 and 2 hold the window that the page animates, so a capture shows its first frame.

## Limits

- The captures show a browser's rendering. The page's blur is CSS, its 1.5 scale is a browser zoom and its window shadow approximates niri's. The seven Qt captures are the only images here from the real stack.
- The Qt captures have no wallpaper behind them: the nested niri does not run the shell.
- The captures show no motion. The movement board describes it; the glide's real cost is unit AREA's measurement.
- Not checked: that every control of the live window still works in a capture of it (a capture is a still).
