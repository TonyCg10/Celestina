# Evidence: the approved preview of Selenita in Rust

- **Date:** 2026-12-14
- **Scope:** suite, documents only: the screenshots of the preview that the author approved, as the look reference of deliveries `SEL-RUST-1` to `SEL-RUST-3` of [the plan](../superpowers/plans/2026-12-14-selenita-rust-plan.md)
- **Environment:** the author's real session for the approval; headless Zen browser at 1400 px for the screenshots; no nest, no app run
- **Artifact:** not applicable: documentation only

## Approval

The author approved version 2 of the artifact `https://claude.ai/artifact/K9JFRMcZwyyvpdGphF52jH` on 2026-12-14, with its four recommendations: window variant I, discard by two presses in the capsule, a click on the capsule's time raises Selenita, and the Capture piece stays a camera while recording. Version 1 had been approved with two changes, both in version 2: the recording bar becomes a capsule in the shell's bar left of the Island, icon-only, and the window gives icons the weight. The corner preview, the history actions always visible and the Geist tabular clock come from version 1 unchanged.

## Procedure

Each board was screenshotted from a copy of the page that shows that board alone, with motion turned off so that every element is at rest, opened by the headless browser at 1400 px, then cropped below the board. The Qt captures were taken from the installed Qt Selenita in a nest with its fakes, and copied unchanged.

## Result

The preview is approved and its screenshots are in the repository:

- `preview-lamina-1-escritorio-vivo.png` to `preview-lamina-9-decisiones.png`: the live desk, the capsule in the bar in its six states, the window variants, today beside the proposal, the corner preview, the states, the real sizes, what the page cannot show, and the decisions.
- `qt-*.png`: the Qt window empty, after a capture and recording, the Qt corner preview, and the Qt recording bar.

The page and its sources are in the author's workspace, outside the repository, at `/home/toni/CODIGO/docs/planes/2026-12-14-selenita-preview-artefactos/`. The page is built from `celestina-style/tokens.toml`, its Geist fonts and its icons. It is not linked.

## Limits

The screenshots show the HTML preview at rest, not an app: the glass is imitated with CSS over flat pictures, and no motion is captured. The nests of each delivery prove the real look; the author's real session is checked through `VALIDATION.md`.
