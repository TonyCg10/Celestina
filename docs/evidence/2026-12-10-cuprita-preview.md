# Evidence: Cuprita's approved preview and revision 1 of the app base plan (CEL-TRACKS-DOCS-34)

- **Date:** 2026-12-10
- **Scope:** `CEL-TRACKS-DOCS-34`, suite, documents only: revision 1 of the app base plan, amendment 1 of its design and the preview's screenshots (the plan's `D2`)
- **Environment:** worktree `suite-CEL-TRACKS-DOCS-34` on `5ba026c3` (`main`); documents and images only, no code, no `tokens.toml`
- **Artifact:** not applicable: documentation only

## The approval

The author approved Cuprita's preview on 2026-12-10 with the words `"Apruebo todo"`, which accept the page's seven recommendations and the minor calls of its section 11. The same day the author approved revision 1 of the plan and its model table. Amendment 1 of [the design](../superpowers/specs/2026-12-06-app-base-design.md) lists the seven decisions.

The preview is a page built from `celestina-style/tokens.toml` and the style's icons. The page, its sources and the prototype's 40 captures with their notes live in the author's workspace, outside the repository, at `/home/toni/CODIGO/docs/planes/2026-12-10-cuprita-preview-artefactos/`. The screenshots below are the reference for units A1 to A3 of [the plan](../superpowers/plans/2026-12-06-app-base-plan.md) and for their reviews.

## Screenshots of the page

One per approved board, taken at the page's scale 1 with the side navigation, the new controls, today's wallpaper and normal motion. Each image includes the board's caption. Where a section offered variants, the image shows the one the author approved.

| Board | Image |
|---|---|
| 1, live window | [01-live-window.png](2026-12-10-cuprita-preview/01-live-window.png) |
| 2, navigation: side list | [02-navigation-side.png](2026-12-10-cuprita-preview/02-navigation-side.png) |
| 2, navigation: icon column in a 622 px window | [02-navigation-side-narrow.png](2026-12-10-cuprita-preview/02-navigation-side-narrow.png) |
| 3, backdrop with the hairline | [03-backdrop-hairline.png](2026-12-10-cuprita-preview/03-backdrop-hairline.png) |
| 3, the same board under the page's 1.5 zoom | [03-backdrop-hairline-zoom-1.5.png](2026-12-10-cuprita-preview/03-backdrop-hairline-zoom-1.5.png) |
| 3, backdrop on a white wallpaper | [03-backdrop-hairline-on-white.png](2026-12-10-cuprita-preview/03-backdrop-hairline-on-white.png) |
| 3, backdrop on a dark wallpaper | [03-backdrop-hairline-on-dark.png](2026-12-10-cuprita-preview/03-backdrop-hairline-on-dark.png) |
| 3, backdrop without blur (the fallback tint) | [03-backdrop-no-blur-fallback.png](2026-12-10-cuprita-preview/03-backdrop-no-blur-fallback.png) |
| 4, screen: network | [04-screen-network.png](2026-12-10-cuprita-preview/04-screen-network.png) |
| 4, screen: network, a failed connection with its notice | [04-screen-network-error-notice.png](2026-12-10-cuprita-preview/04-screen-network-error-notice.png) |
| 4, screen: Bluetooth | [04-screen-bluetooth.png](2026-12-10-cuprita-preview/04-screen-bluetooth.png) |
| 4, screen: audio | [04-screen-audio.png](2026-12-10-cuprita-preview/04-screen-audio.png) |
| 4, screen: appearance, top | [04-screen-appearance.png](2026-12-10-cuprita-preview/04-screen-appearance.png) |
| 4, screen: appearance, scrolled to its end | [04-screen-appearance-lower.png](2026-12-10-cuprita-preview/04-screen-appearance-lower.png) |
| 5, menu under its anchor | [05-menu-under-anchor.png](2026-12-10-cuprita-preview/05-menu-under-anchor.png) |
| 5, menu with a destructive item | [05-menu-destructive.png](2026-12-10-cuprita-preview/05-menu-destructive.png) |
| 5, menu leaving the window | [05-menu-leaves-window.png](2026-12-10-cuprita-preview/05-menu-leaves-window.png) |
| 5, states of a menu row | [05-menu-row-states.png](2026-12-10-cuprita-preview/05-menu-row-states.png) |
| 6, dialog over scrim and blur | [06-dialog-scrim-and-blur.png](2026-12-10-cuprita-preview/06-dialog-scrim-and-blur.png) |
| 6, dialog: confirm a pairing code | [06-dialog-pairing-code.png](2026-12-10-cuprita-preview/06-dialog-pairing-code.png) |
| 7, controls and states | [07-controls-and-states.png](2026-12-10-cuprita-preview/07-controls-and-states.png) |
| 8, sizes: the minimum, 560 × 420 | [08-size-minimum.png](2026-12-10-cuprita-preview/08-size-minimum.png) |
| 8, sizes: the minimum at text scale 1.3 | [08-size-minimum-text-1.3.png](2026-12-10-cuprita-preview/08-size-minimum-text-1.3.png) |
| 8, sizes: half an output with the 720 px column, at 50 % | [08-size-half-output-720-column.png](2026-12-10-cuprita-preview/08-size-half-output-720-column.png) |

## Detail captures of the prototype

Copied from the prototype's folder in the author's workspace. A nested niri 26.04 took them through its IPC on 2026-12-10, with the window rules of the author's session.

| Detail | Image |
|---|---|
| The window's corner: hairline at scale 1, at 1.5, and no hairline at 1.5 | [nest-detail-hairline-x1-x1.5-none.png](2026-12-10-cuprita-preview/nest-detail-hairline-x1-x1.5-none.png) |
| A popup with and without its blur region | [nest-detail-popup-with-and-without-region-x1.png](2026-12-10-cuprita-preview/nest-detail-popup-with-and-without-region-x1.png) |
| The menu outside the window, over a white and a light wallpaper | [nest-detail-menu-outside-white-light-x1.png](2026-12-10-cuprita-preview/nest-detail-menu-outside-white-light-x1.png) |
| The dialog with blur and with the scrim alone | [nest-detail-modal-blur-vs-scrim-only-x1.png](2026-12-10-cuprita-preview/nest-detail-modal-blur-vs-scrim-only-x1.png) |

The text inside every image is product copy or the page's own captions.

## Procedure

```sh
python3 scripts/agent-context.py docs/superpowers/plans/2026-12-06-app-base-plan.md
scripts/worktree.sh open suite CEL-TRACKS-DOCS-34
cp <working copy of the plan> docs/superpowers/plans/2026-12-06-app-base-plan.md
cp <four detail captures of the prototype> docs/evidence/2026-12-10-cuprita-preview/
python3 scripts/check-language-contract.py
bash scripts/check-architecture-contract.sh
```

The session served the page from the workspace folder on `localhost:8802` and captured it in the desktop app's browser pane at a viewport of 800 × 1000 and device pixel ratio 1. A board wider than the viewport was captured as a left and a right part and joined with a script, with no scaling. The session built nothing.

The plan's working copy had one line the language guard refused: its line 620 named two boards of the page in Spanish outside a code span. Both copies now quote the two names as literals in code spans, so the working copy and the repository's file are still the same bytes.

## Result

- **Exit:** 0 for `check-language-contract.py` and `check-architecture-contract.sh`; the landing writes the commit hooks' result below.
- **Observed:** `Language contract: OK (128 legacy file(s) ratcheted)`, `Documentation contract: OK`, `Architecture contract: OK`. 24 screenshots of the page and 4 detail captures, 5.4 MB in all.

## Limits

- The screenshots show a browser's rendering. The page's blur is CSS, its 1.5 scale is a browser zoom, and its window shadow approximates niri's. The four detail captures are the only images here from the real stack.
- The page has 68 boards; 24 are here. The variants the author did not choose, the Qt reconstructions, most state boards and the motion board (section 9) are not copied. Motion needs the live page.
- The popup in `05-menu-leaves-window.png` is cut by the board's own edge, as on the page.
- The prototype's other 36 captures stay in the author's workspace.
- Nothing was built or run beyond the guards.

## Follow-up

Units A1, A2 and A3 of the plan; A2 and A3 wait for the identity program's token unit. Author validation: None for this unit.

## Landing

- **Base revision:** `5ba026c37eba33d6a9c3e155e8e1bfe220f2c585`
- **Tier:** documents (documents only; no production or verification input changed)
- **Check:** documents tier: no production input changed
- **Build:** none
