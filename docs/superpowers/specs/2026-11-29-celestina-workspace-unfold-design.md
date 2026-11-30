# Celestina: a workspace unfolds in the workspaces list

- **Date:** 2026-11-29
- **Unit:** `CEL-D-027`, on the shell's standing plan `CEL-TRACKS`
- **Approved preview:** the workspace unfold preview, version 3, approved by the
  author on 2026-11-29 (height B, the macOS-like arrangement, the soft blur by
  distance, the list growing to 70 % of the output); private artifact
  <https://claude.ai/artifact/GWgUwjnFcBT8KPwqE2ovhn>, source
  `cel-d/preview-pending/d027-space/` in the sessions' notes
- **Status:** approved by preview; implementation by the `CEL-D-027` plan

## 1. Intent

On 2026-11-29 the author right-clicked the rows of the workspaces list and
expected that workspace to open big, showing only its own windows. In his
words, a click on a workspace should make that workspace big and show its
mission control. He then corrected the first preview: it is not a separate
panel. The list itself widens and the chosen row unfolds inside it, with the
windows arranged loosely, as macOS does, not in a line. The other rows stay
visible with a progressive blur, the nearest almost sharp.

The mini mission control of `CEL-D-022` (a right click on the workspaces
piece, every workspace small) does not change.

## 2. Goals, non-goals, anti-goals

- **Goals:**
  - one right click on a row shows that workspace's windows large enough to
    recognise their content;
  - the rest of the list stays readable around it while the screen has room;
  - from there, one click reaches any window of that workspace.
- **Non-goals:**
  - live pictures (the still pictures of `CEL-D-023` are reused);
  - moving or closing windows from the list;
  - changing the mini mission control, the overview or the list's left click.
- **Anti-goals:**
  - the far rows hidden while the screen still has room for them;
  - a blur that already hides the row next to the open one;
  - an arrangement that changes every time the same workspace unfolds.

## 3. What exists

- The workspaces list (`CEL-D-005`) is a capsule menu, 240 px wide, one 40 px
  row per workspace; a left click on a row focuses that workspace.
- The tray's overflow window (`CEL-D-016`) already unfolds a grey card under
  one of its rows and blurs the other rows by distance (`tray/card.rs`:
  `CardSlot`, `blur_level`, `paint_with_row_blur`). A parallel session is
  changing that blur for the tray on 2026-11-29; both menus should share one
  rule.
- `CEL-D-023` captures a still picture of each window when the mini mission
  control opens.
- Every capsule menu lives inside the bar's layer surface, which is 560
  logical px tall, so no menu is taller than 496 px. The surface's input
  region and blur region already follow the shapes drawn, not the whole
  surface. The toolkit has no call that resizes a layer surface after it is
  created.

## 4. Approaches

| | What | Trade-off |
|---|---|---|
| A separate centred panel, like the overview | A layer of its own with tiles 200 or 320 px tall | Shown to the author in version 1 and turned down: he wants it inside the list |
| **Inside the list, the row unfolds (picked by the author)** | The list widens and the row holds a card with the pictures | Needs the bar's surface taller than 560 px while the list is tall |
| The list replaced by the workspace | The list window travels to a one-workspace menu | Loses the other rows, which the author wants to keep in view |

## 5. Behaviour

- **Opening.** A right click on a row of the list whose workspace holds a
  window unfolds that row. A row of an empty workspace does nothing. With a
  focused row, the Menu key or Shift+F10 does the same. A right click on the
  open row, or Escape, folds it. A right click on another row folds one and
  unfolds the other. The left click on any row is unchanged: it focuses that
  workspace and closes the list.
- **Shape.** The list widens from 240 to 780 px. The row's header keeps its
  look and gains the count of windows at its end (caption size, `TextLo`).
  Under it, 4 px lower, a card 330 px tall, radius 12, filled `ControlFill`
  as the tray's card, holds the pictures.
- **Arrangement (macOS-like).** Each window keeps its size relative to the
  others (its tile size on screen). One row of pictures for up to 3 windows,
  two for up to 6, three beyond; the rows are centred, 22 px apart, with 18 px
  padding; one scale for all pictures, the largest that fits, never more than
  0.42 of the window's size. Each picture sits up to 6 px higher or lower than
  its row's middle, by a rule that depends only on its place, so the same
  workspace always unfolds the same way. At most 12 pictures; beyond that the
  first 12 in the list's window order, and the count still says the real
  total.
- **A picture.** The window's picture (`CEL-D-023`), radius 8, the
  application's icon until the picture arrives. Under it, a pill with the
  14 px icon and the title in 12 px, cut with an ellipsis. The focused window
  has the 1.5 px `Accent` outline; the pointer lightens the picture; the
  keyboard ring goes around the picture and its title.
- **The other rows.** The row next to the open one blurs 0.3 px, then each row
  further more, up to 6 px at four rows or more
  (`0.3 + 5.7 * ((d - 1) / 3) ^ 1.6`, capped at 6), and fades to at least 50 %
  opacity (`1 - 0.125 * (d - 1) - 0.02`). Blur and opacity move in 250 ms.
- **Motion.** The list widens and the card unfolds in 350 ms on the open
  spring; the pictures arrive from a 12 px blur, as the tray's card does.
  Reduced motion: at once.
- **Height.** The list is as tall as its content up to 70 % of the output's
  logical height (1008 px on the author's 4K at 1.5); beyond that it scrolls
  as capsule menus do, keeping the open row in view.
- **Actions.** A click on a picture focuses that window, switching workspace,
  and closes the list. A click outside closes the list.
- **Changes while open.** Windows and workspaces update in place. A workspace
  that loses its last window folds.

## 6. The bar's surface

The list may be taller than the 560 px surface. The surface grows while a menu
taller than its room is open, to the height the menu needs, and shrinks back
once the menu has closed. The input region and the blur region keep following
the shapes, so the extra area takes no click and blurs nothing. The exclusive
zone does not change.

This needs a layer surface resize in `celestina-wayland`, which does not exist
yet, and the compositor's configure. The plan's first task is a spike in a
nested compositor. If the resize shows a visible glitch or a lost frame, the
fallback is a permanently taller surface (more memory per output); the author
decides on that fallback before it is built.

## 7. Left to the builder

- How the list body and the tray card share the unfold and the row blur (one
  owner of the blur rule for both menus).
- The exact keys of the new nodes and the tests.
- Whether the pictures of `CEL-D-023` are requested by the list on unfold or
  shared with an open mini mission control.

## 8. Checks

The workspace tests, `clippy`, the three contract guards, the nested
compositor at scales 1.5 and 1.0 against the approved preview, and the full
smoke at landing. The author validates it in his session.
