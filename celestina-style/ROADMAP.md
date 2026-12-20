# CelestinaStyle implementation roadmap

- **Status:** active
- **Active implementation checkpoint:** STYLE-T1
- **Related author validation:** `VAL-STYLE-01` through `VAL-STYLE-03` in
  [VALIDATION.md](VALIDATION.md); they do not block implementation

`STYLE-M1` remains the next settled maintenance checkpoint after `STYLE-G7`
and has no active execution plan.

## STYLE-T1 — Icons for the shell's standing tracks (standing, opened 2026-11-25)

The shell's standing tracks need a new glyph now and then. Each batch is one
unit of [the STYLE-T1 plan](docs/plans/active/2026-11-25-shell-track-icons.md),
vendored from Lucide with the catalogue's recipe. The first batch,
`STYLE-ICONS-1`, adds `calendar`, `lock`, `log-out` and `moon`. The second
batch, `STYLE-ICONS-2`, adds `rotate-ccw-clock`, `arrow-down-a-z`, `globe`
and `calculator` for the launcher tabs and the calculator. The third,
`STYLE-ICONS-3`, adds filled `media-play`, `media-pause`, `media-skip-back`
and `media-skip-forward` for the media controls. The fourth,
`STYLE-ICONS-4`, adds `camera`, `crop`, `pipette`, `ruler` and `video` for the
capture menu. `STYLE-ICONS-6` adds `loader-circle` and `smile` for the
launcher's file search and emoji mode. `STYLE-ICONS-5` adds
`plane` for the airplane mode of the network sheet. `STYLE-ICONS-7` adds
`usb`, `eject`, `package` and `hourglass` for the shell's storage notices and
the updates row.

## STYLE-G7 — Shared reading controls and demonstrated visual primitives (closed 2026-11-25)

Closed on 2026-11-25: every ledger row is done, `STYLE-G7-K` was delivered
by `1e30380a` before it had an inventory, and `STYLE-G7-J` lost its one
consumer with the Qt shell; the plan is archived.

The falsifiable problem: two applications need the same two reading controls —
a scroll position and a line-number column — and the sharing contract admits a
control only once a second consumer proves the same semantics. Grafita built
both locally; Siderita's editor and quick look are that second consumer. Copying
them would leave the suite with two owners of one anatomy.

The tangible outcome is `CelestinaScrollBar` and `CelestinaLineGutter` in the
canonical module, registered in `qmldir` and the QML module, built from semantic
`CelestinaTheme` tokens rather than from a re-skinned `QtQuick.Controls`
template, and consumed through the canonical path by both applications.

Later demonstrated consumers extend the same active checkpoint without moving
application policy into Style. Celestina's compositor-backed contextual
sections require `GlassSurface` to render the canonical material over an
external backdrop while the shell retains protocol and region ownership. Its
reference-backed follow-up adds opt-in semantic roles: a dense matte
`ContentSurface` shared by menu cards and panel capsules, and a nearly
transparent `ContextualVeil` for the menu carrier. Existing consumers retain
the compatible default material.

Celestina's next demonstrated prototype adds one reusable presentation need:
an `ExternalBackdrop` material can accept an opt-in vector silhouette and paint
the same tint into a shaped membrane. Style owns that generic renderer,
including an optional open stroke path, and keeps the rounded default
compatible. A compatible opt-in edge-decoration switch lets that shaped veil
omit both outline and lit edge without changing its material. Celestina reuses
the existing `ContextualVeil` role for one
continuous edge-to-edge panel backdrop and ordinary rounded `ContentSurface`
for its inset capsules at all times; the veil suppresses outline and lit-edge
layers on rounded and shaped paths, so no apparent edge halo remains. Style
retains only proportional vertical travel. Celestina owns the droplet
membrane: a narrow icon-proportional mouth clinging to the bar seam with a
meniscus, centred on the exact clicked glyph and clamped inside the body's
flat top span, a hanging neck that tension only thins, and a concave swell
landing tangent on the body's top edge inside its ordinary rounded corners.
Celestina also owns the derived path, sampled finite
compositor polygon, live glyph tracking, independent opener placement and menu
lifecycle. These ratios, curve controls and tension calculations remain shell
geometry and introduce no Style token or API. The shell-local lease also keeps
only that opener's ordinary hover feedback visible without adding a Style API.
Neither the capsule nor any dense content surface changes, and no dense bridge
enters the membrane. The 1.4.0 candidate is recorded under `STYLE-G7-J`, and
`STYLE-G7-L` adds the `minus` glyph so the catalogue carries both halves of a
stepper, which the shell's brightness and volume rows consume.
`STYLE-G7-K` follows `STYLE-G7-J` with the 1.5.0 icon corrections: glyphs drawn at the
weight the author asked for without changing any size, and every vendored
icon rasterized at the density it will really be drawn at. The
whole-capsule, glyph-mouth, body-wide icon-scaled and fluid
body-proportional-waist iterations passed their
recorded automated workflows but are explicitly superseded — the last one was
rejected live by the author on 2026-08-11 as a strange hourglass. None of
them verifies the current droplet mouth, neck and tangent landing. For the
current revision, canonical Style
verification passes production-common 29/29, the architecture, contrast and QML
visual guards, `qmllint` with only the pre-existing `CelestinaLineGutter`
warnings, CTest 1/1 and the eight-second smoke. Registered Celestina completion
passes the full Rust suites, CTest 17/17 and its eight-second release smoke,
then reports the deployment current and verified without session activation.
The immutable delivery record, commit and author-visible consumer validation
remain pending.

`STYLE-G7-O` and `STYLE-G7-P` carry the 2026-09-30 design: the phone's Haze
recipe as the one glass material, the desktop token ladder, and the two
components every application's fixed top bar needs, `CelestinaTopBar` and
`CelestinaSegmentedControl`. The radius guard that verifies the ladder's
concentric rule is the suite's `AUD-1-I`, because its baseline is a shared
ratchet every application prefix lowers.

The plan is
[Shared reading controls](docs/plans/archive/2026-08-04-shared-reading-controls.md).
It excludes any further gutter content — diff or breakpoint markers, folding, a
minimap — and any keyboard of the scroll bar's own, because the surfaces it
reports on already reach every position they can.

## STYLE-M1 — Stable token and icon contract

## Hypothesis and tangible outcome

A finite token and icon vocabulary with an enforced compatibility policy can
evolve without silently breaking the Rust consumers. The tangible outcome is a
`tokens.toml` and `icons/` inventory whose renames and removals fail on drift.
Planned, with no execution plan; the QML-era scope (public types, `qmldir`,
motion routes) ended with the Qt retirement on 2026-12-20.

## Scope

- Write and enforce the compatibility/deprecation policy for token names, roles
  and icon filenames.
- Complete the mono-face and fallback policy without depending on an accidental
  host font.
- Reconcile public documentation with `tokens.toml`, `icons/` and real
  consumers.

## Exclusions

- Building speculative controls without demonstrated reusable demand.
- App layout, product workflows or compositor protocol ownership.
- Manual appearance, blur, keyboard and AT-SPI acceptance.

## Build order

| Unit | Status | Dependency | Implementation result | Agent evidence |
|---|---|---|---|---|
| STYLE-M1-A | planned | none | Token and icon compatibility/deprecation contract and inventory test | Inventory guard plus a negative fixture |
| STYLE-M1-C | planned | STYLE-M1-A | Explicit mono and fallback contract | `gen-tokens.py --check` plus affected consumer builds |
| STYLE-M1-D | planned | STYLE-M1-C | One verified production package and affected consumers deployed with it | Style production verify plus each affected deployable consumer's registered completion script |

## Implementation exit

Close `STYLE-M1` when token and icon inventory drift fails automatically, the
font contract is explicit, and the package passes its
`scripts/verify-production.sh` while every affected deployable consumer passes
its registered `complete-production.sh`, placing those exact bytes in the
author's normal test destination. Real compositor and assistive-technology
results remain independent validation rows.

## Closed evidence

The completed S1-S6 migration and later semantic component work are archived in
the [roadmap history](docs/history/roadmap-through-2026-08-03.md).
