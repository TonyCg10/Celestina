# CelestinaStyle author validation

This queue contains only checks that need the author's real compositor,
perception, input devices or assistive-technology stack. It does not block
[ROADMAP.md](ROADMAP.md).

## VAL-STYLE-13 — The wallpaper tint in the applications

- **Status:** obsolete
- **Obsolete:** 2026-12-20, `QT-RETIRE-1`: the Qt applications it checked are
  retired and no Rust app reads this tint
- **Related implementation:** the suite unit `IDN-7`, recorded in
  [the evidence](../docs/evidence/2026-12-10-idn-7-qt-tint.md)
- **Requires:** the deployed shell and applications on the real session
- **Procedure:** open Cuprita and Siderita; put the pointer on a tonal button
  and on a list row; change the wallpaper to a blue one with the window open;
  set `wallpaper_tint = false` in `~/.config/celestina/appearance.toml`, then
  remove the line
- **Pass condition:** the button and the row take the wallpaper's colour, the
  change arrives without reopening the window, the hovered button is still
  told from a resting one on the blue wallpaper, a selected row stays blue, a
  pressed row and a ghost button take no tone, and with the tint off all
  hovers are grey
- **Result:** not run by hand
- **Evidence:** [QT-RETIRE-1](../docs/evidence/2026-12-20-qt-retire-1.md)

## VAL-STYLE-12 — Geist on the real session

- **Status:** pending
- **Related implementation:** the suite unit `IDN-3`, recorded in
  [the evidence](../docs/evidence/2026-12-09-idn-3-geist.md)
- **Requires:** the deployed shell and applications on the real session, at the
  author's output scale
- **Procedure:** look at the bar, the clock page, the lock and the greeter;
  open Cuprita and Grafita
- **Pass condition:** every one is set in Geist, small text reads sharply, bar
  figures keep their positions as they change, and no label is clipped
- **Result:** not run by hand
- **Evidence:** what the author sees

## VAL-STYLE-11 — The graphite levels in the applications

- **Status:** pending
- **Related implementation:** the suite unit `IDN-2`, recorded in
  [the evidence](../docs/evidence/2026-12-06-idn-2-token-base.md)
- **Requires:** the deployed applications on the real session, over a bright
  wallpaper and over the usual one
- **Procedure:** open Cuprita and Siderita; look at a window, a card, a row
  under the pointer, a pressed row, a selected row, a text field at rest and
  focused, a context menu and a dialog; in Fluorita, look at a pill over a
  bright photograph
- **Pass condition:** the window, the cards and the controls are told apart
  by their fill and their 1 px edge; secondary text reads on every one of
  them, a hovered row included; a row under the pointer is grey and only a
  selected row is blue; nothing shows grain; no opaque plate looks wrong
  where a card became translucent (Siderita's sidebar headers and operation
  callout, the treemap, Cuprita's scale choice, Grafita's document view)
- **Result:** not run by hand
- **Evidence:** what the author sees

## VAL-STYLE-10 — A slow drag selects in a dialog's field

- **Status:** pending
- **Related implementation:** `STYLE-G7-AE`, recorded in
  [the evidence](docs/evidence/2026-10-11-modal-text-drag.md)
- **Requires:** the deployed Siderita on the real session, with the
  author's mouse
- **Procedure:** in a folder listing, open the new-folder prompt, type a
  long name, then press inside the name and drag slowly across it, a few
  pixels at a time; repeat the drag running out of the dialog over the
  files behind it; finally sweep from an empty part of the dialog card
  out over the files
- **Pass condition:** the slow drag selects the text under it as it goes,
  as it does in a field outside a dialog, and the field takes the focus;
  the drag that runs out of the dialog keeps selecting up to the end of the
  name and moves no file; the sweep from the empty card moves no file and
  selects nothing
- **Result:** not run by hand
- **Evidence:** what the author sees

## VAL-STYLE-09 — A wheel notch moves two rows

- **Status:** pending
- **Related implementation:** `STYLE-G7-AD`, recorded in
  [the evidence](docs/evidence/2026-10-11-wheel-notches.md)
- **Requires:** the deployed Siderita, Calcita and Grafita on the real
  session, with the author's mouse
- **Procedure:** in a long folder listing in Siderita, a long document in
  Calcita and a long file in Grafita, turn the wheel one notch at a time,
  then spin it hard
- **Pass condition:** every notch moves two rows (`compWheelStep`, the
  height of two list rows, also in Calcita's pages), the same in all three
  applications; a hard spin travels as far as its notches add up to, with
  no inertia after the wheel stops and no brake while it turns
- **Result:** not run by hand
- **Evidence:** what the author feels and sees

## VAL-STYLE-08 — The bar reads as one frame

- **Status:** pending
- **Related implementation:** `STYLE-G7-P`, recorded in
  [the evidence](docs/evidence/2026-09-30-top-bar-and-segments.md)
- **Requires:** the gallery on the real session
- **Procedure:** Tab through the three bars; resize the gallery window under
  700 px
- **Pass condition:** the title elides before any action leaves the bar;
  focus visits segments then actions in reading order; the selected
  segment's plate is concentric with the control at 1× and 2× scale
- **Result:** not run by hand
- **Evidence:** what the author sees

## VAL-STYLE-07 — The same glass as the phone

- **Status:** pending
- **Related implementation:** `STYLE-G7-O`, recorded in
  [the evidence](docs/evidence/2026-09-30-haze-recipe-and-desktop-scale.md)
- **Requires:** the deployed Siderita and Fluorita on the real session, the
  phone with Magnetita open on its tab pill, the gallery's glass page
- **Procedure:** open a context menu over a folder grid in Siderita and the
  floating dock over a bright photograph in Fluorita; hold the phone's pill
  beside them; then compare the gallery's live panel with its σ = 12 reference
- **Pass condition:** menu, dock and pill read as one material — the same
  softness of blur, the same visible grain, the same darkness of tint — with no
  hairline and no lit top edge on the desktop; the gallery's two panels match
  at arm's length
- **Result:** not run by hand
- **Evidence:** which of blur, grain or tint differs, if any, and the
  `glassBlurMax` the author prefers

## VAL-STYLE-06 — Two families of plate, one hue in the middle

- **Status:** pending
- **Related implementation:** the 2026-09-07 feedback delivery (`FEEDBACK-4`),
  recorded in
  [the suite evidence](../docs/evidence/2026-09-07-two-families-and-a-path-editor.md)
- **Requires:** the deployed Siderita and Fluorita on the real session at the
  author's scale, a folder with rows and a grid, a library with cards
- **Procedure:** hover a file row, press it, hold, release; do the same on a
  grid cell, a gallery card and a sidebar row; press a selected row; repeat
  with `CELESTINA_REDUCED_MOTION` on
- **Pass condition:** in the middle of the window the row is a faint blue
  under the pointer, a deeper blue while held, and settles to the selection
  blue on release — never grey at any point; the plate visibly sinks while
  held and returns on release, and in the grid the icon and name sink with
  it; the sidebar row lifts grey under the pointer, takes the blue wash only
  while held, and sinks; pressing a selected row deepens and settles back;
  with reduced motion the sink is instant and the colours are unchanged;
  pressing a tonal button or a floating pill shows the same blue wash as
  pressing a row, never a darker grey
- **Result:** not run by hand
- **Evidence:** the output and scale, and whether 7 % reads as "soft" and
  26 % as "pressed" on this panel, or which value should move

## VAL-STYLE-05 — Press recoil and the one hover circle

- **Status:** pending
- **Related implementation:** the 2026-09-03 feedback delivery (`FEEDBACK-1`)
- **Requires:** any verified consumer on the real session (Siderita's bottom
  pills are the reference, since the recording that opened this came from
  them), a pointer, and `CELESTINA_REDUCED_MOTION` off and then on
- **Procedure:** hover, press and release the sort direction, the view-mode
  glyphs, "Ocultos" and the size glyph; hold a press and drift the pointer a
  few pixels before releasing; open the size popover and click its glyph again;
  repeat with reduced motion on
- **Pass condition:** every glyph shows the same circle on hover; the press
  reads as a slight sink that settles back on release, and the hit box never
  moves; a drifting click still acts; the popover closes on the second click
  and does not reopen; with reduced motion on the sink is instant and nothing
  else changes
- **Result:** not run by hand
- **Evidence:** the output and scale used, and which control, if any, still
  misses a click or shows two highlights at once

## VAL-STYLE-01 — Compositor glass and content-icon review

- **Status:** pending
- **Related implementation:** completed S2/S5 glass, the cumulative
  `STYLE-G7-F` prototype snapshot and `STYLE-G7-J` (obsolete since the Qt
  shell left; the plan was archived on 2026-11-25)
- **Requires:** verified production artifacts on the real Niri/Wayland session
- **Procedure:** inspect regular/strong in-scene glass, then the shell's nearly
  transparent external-backdrop carrier, dense matte contextual cards, matching
  panel capsules and fallback; confirm the carrier remains one blur region and
  its bar, body and membrane paint no shadow, outline, lit edge or apparent
  edge halo. Compare attached menus at real widths 328, 360, 424, 460, 530 and
  620 and confirm vertical travel grows to its bounds. For clicked glyphs of
  different widths and positions, confirm the membrane's only seam contact is
  one narrow droplet mouth centred on the exact clicked glyph, clinging to
  the bar with a meniscus on both sides, and that its swell lands tangent on
  the body's flat top edge inside ordinary rounded top corners; confirm the
  mouth clamps enough to remain inside that flat span near either output
  edge, and that the hanging neck thins with tension without ever reading as
  an hourglass suspended between two wide edges. Confirm the clicked control still places
  the menu, keeps only its ordinary hover-circle feedback while that menu
  remains open, and releases it on dismissal. Every panel capsule and dense
  content card must remain geometrically and materially unchanged, and the
  membrane must be solely `ContextualVeil` with no dense bridge. The neck
  width, curves and opener feedback are shell behavior, not new Style tokens
  or API. Inspect folder/file icons at 20, 24, 48 and 128
  logical px over representative light and dark content
- **Pass condition:** blur is visibly real where advertised, the contextual
  field remains subordinate to the denser content/panel material, fallback
  remains readable, no shadow, border halo or sharp wallpaper leak appears
  around the contextual carrier, no panel capsule changes when a menu attaches,
  no dense material enters the membrane, the tension proportions remain
  legible at every tested width and icons retain recognisable shape/ink
  contrast at every size
- **Result:** the final `STYLE-G7-F` consumer cycle ran at scale 1 in the
  existing nested Niri session. Its dark wallpaper retained fixed light/white
  foregrounds over dense dark matte contextual cards and matching panel
  capsules; the outer contextual field remained visibly subordinate and no
  elevation shadow was observed. This is focused agent evidence, not the
  still-pending author review of every menu, output scale and content icon at
  every listed size. The later whole-capsule/open-edge/dense-bridge,
  glyph-mouth, body-wide icon-scaled and fluid body-proportional-waist
  iterations are explicitly superseded — the last was rejected live by the
  author on 2026-08-11 as a strange hourglass — and supply no author
  validation for the current droplet mouth, meniscus, tangent landing,
  persistent opener feedback or immutable-capsule contract. The
  body-wide icon-scaled revision's Celestina focal QuickTest 210/210, canonical
  Style verification and registered Celestina completion verify only that
  previous geometry. For the current droplet revision, canonical
  Style verification passes production-common 29/29, the architecture,
  contrast and QML visual guards, `qmllint` with only the pre-existing
  `CelestinaLineGutter` warnings, CTest 1/1 and the eight-second smoke.
  Registered Celestina completion passes the full Rust suites, CTest 17/17 and
  its eight-second release smoke, then reports the deployed artifacts current
  and verified without activating a session. Automated evidence cannot replace
  this still-pending perceptual result
- **Evidence:** attach dated captures and note output scale/compositor state

## VAL-STYLE-02 — Keyboard focus and reduced motion

- **Status:** deferred
- **Related implementation:** STYLE-M1
- **Requires:** `STYLE-M1` artifact after its automated exit
- **Procedure:** traverse every finite interactive component by keyboard with
  reduced motion off and on; open/close modal and menu surfaces and return focus
  to the exact invoking control
- **Pass condition:** focus is always visible only for keyboard navigation,
  modal focus cannot escape, restoration is exact and spatial/scale motion is
  absent or instant when reduced motion is enabled
- **Result:** deferred until STYLE-M1 produces its verified artifact
- **Evidence:** dated component matrix and any screen recording needed to show
  motion differences

## VAL-STYLE-03 — Assistive technology and hostile contrast

- **Status:** deferred
- **Related implementation:** STYLE-M1
- **Requires:** real AT-SPI stack and the verified gallery/consumer artifacts
- **Procedure:** inspect roles, names, state and actions for buttons, switches,
  sliders, menus, lists and modal surfaces; review high-risk text/control pairs
  over hostile light/dark artwork or wallpaper
- **Pass condition:** every action is announced and operable, state changes are
  exposed semantically and every tested normal-text pair measures at least
  4.5:1 while every large-text pair measures at least 3:1 in light/dark and all
  enabled, hovered, focused, pressed, selected, disabled and error states
- **Result:** deferred until STYLE-M1 and a real AT-SPI stack are available
- **Evidence:** AT-SPI observations and dated captures

## VAL-STYLE-04 — Shared reading controls at the author's scale

- **Status:** pending
- **Related implementation:** checkpoint STYLE-G7,
  [plan](docs/plans/archive/2026-08-04-shared-reading-controls.md)
- **Requires:** the author's real display scale, compositor and pointer, with
  the verified Grafita and Siderita artifacts that consume both components
- **Procedure:** open a long document in Grafita's window and in Siderita's
  embedded editor and quick look; read the gutter's numerals at the author's
  scale in light and dark; drag each scroll bar, click its empty track and
  leave the pointer away from it
- **Pass condition:** the numerals are legible and right-aligned against the
  text without competing with it, the bar is visible at rest and reaches at
  least 3:1 against the surface behind it, and both look and move identically
  in all three surfaces
  The shared treemap and usage list (`STYLE-G7-G`) are walked in their
  consumers' own passes: Hematita's storage section in `VAL-S3` and Siderita's
  occupation section in `VAL-SID-U1` — Tab into the list and the map, the
  arrows, Enter and Backspace, and a screen reader pointed at a row and a tile,
  which must announce name, size, kind and share
- **Result:** pending
- **Evidence:** dated captures naming the output scale and colour scheme

## Closed historical observations

`VAL-STYLE-BASE` and `VAL-STYLE-BLUR` are preserved in the
[migration evidence](../docs/evidence/2026-08-03-migrated-author-observations.md).

If a row fails, preserve the result here and open a linked corrective
implementation unit; do not place the patch in this file.
