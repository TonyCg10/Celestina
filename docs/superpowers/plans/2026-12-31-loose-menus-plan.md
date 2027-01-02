# Menus without a box: plan

**Goal:** the shell's menus and the open Island are loose pieces of the current liquid glass over a soft oval (shadow and blur) that fades out. No window box.

**Approved by the author, 2026-12-31**, as version one, on the nest prototype. References outside the repository: `CODIGO/previews/2026-12-30-menus-sin-caja/mezcla.html`, `CODIGO/spikes/menus-sin-caja/` (nest kit, `shell.patch`, `niri.patch`).

## Rules of the look

- Tile where text is needed, round bubble where the icon says it alone. A bubble shows its name on hover.
- A menu's subtitle (icon and name) lies straight on the background, no glass; its buttons sit beside it, each in its own glass.
- The launcher stays as it is.
- Text and icons with no glass under them are heavier: `material.bare` (weight step 200, stroke 3.2). Grade approved by the author on 2026-12-31, with the Cuprita card and the model table below.
- Halo defaults: blur sigma 10, shadow 10 %, reach 210. The person sets the three in Cuprita, Material, card `"Fondo de los menús"`.
- The oval always holds every piece, bare text included, at any setting (author, 2026-12-31): it passes outside the corners of the pieces' box, and the reach only adds to it.
- Entrance: every piece is placed by the first one's progress and grows in turn, so none crosses another. The Island settles its layout while it opens.

## Delivery

One: `CEL-D-056` (`suite:`, kind `maintenance`), worktree `CELESTINA.worktrees/suite-CEL-D-056`. It needs the niri fork's branch `halo` (`falloff-from "shapes"`, `falloff-blur`, `falloff-shadow`, `screen-corners`).

**Order at the end:** niri first, installed and running (new login), then this unit. An older niri refuses the whole configuration when Cuprita writes `falloff-from "shapes"`.

| Chunk | Content | Model | Effort | Why |
|---|---|---|---|---|
| T0 | Prototype on current `main`, halo settings and tokens, Cuprita card, bare weight | this session (Opus 5.6) | — | done, uncleaned |
| T1 | `celestina-ui`: `Tile`, `Tree::pieces` and hover state as a module with tests; no `PROTOTYPE` marks | Sonnet 5.5 | medium | bounded, own tests |
| T2 | Subtitle ink from one screencopy of the menu's region per opening (`src/capture/ink.rs`); no fork change | Opus 5.5 | medium | protocol between two repositories |
| T3 | `src/sheet`: split pieces, entrance and hit testing out of `mod.rs`; remove the old window path and `MENU_SLOW` | Opus 5.5 | medium | every menu passes through it |
| T4 | Island: pieces, page switch, tabs; remove the unused clock and weather code | Sonnet 5.5 | medium | follows T3 |
| T5 | Subtitle for tray menus, submenus, scrolling of long lists | Sonnet 5.5 | medium | not covered by the prototype |
| T6 | Reduced motion, keyboard focus ring on tiles and bubbles, accessible names of bubbles, contrast of bare text | Sonnet 5.5 | medium | not covered by the prototype |
| T7 | `DESIGN.md`, validation rows, screenshots | Sonnet 5.5 | medium | text |
| T8 | Fork: `screen-corners`, curved screen corners (author, 2026-12-31) | this session (Opus 5.6) | — | render order and scanout |
| T9 | Wallpaper brightness per output; Cuprita rows for it and the corners. Preview `CODIGO/previews/2026-12-31-fondo-y-esquinas/` | Sonnet 5.5 | medium | bounded, own tests |
| T10 | Minimized windows as a menu of the Island, no glass (author, 2027-01-01, option B). Preview `CODIGO/previews/2027-01-01-minimizadas-sin-caja/` | this session (Opus 5.6) | — | every layer of the menus |
| T.R | Final review | Sonnet 5.5 | high | differs from the implementer of T2 and T3 |

Heuristic estimate.

## Traps

- The halo ignores shapes that start above `material.halo.from` (9 px): it keeps the bar out. A bar moved or resized by the person can cross it.
- The compositor draws at most 32 shapes; `sheet/silhouette.rs` drops the last ones past that.
- A glass blurred more than the halo makes the compositor blur the sharp picture with 96 samples: measure it.
- Measured in a 1280x800 nest, opening and closing in a loop: 77 ms of GPU per second with the halo, 37 without. Measure at 2560x1440.

## Checks per chunk

`cargo check -p <crate>` and `cargo test -p <crate> <filter>`. Battery once, at the end: `cargo fmt`, then `python3 scripts/session-checks.py suite`.
