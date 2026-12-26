# Minimize: docked window, no shelf band, hide only when covered

Date: 2026-12-26. Unit: `CEL-D-046`, with a change in the niri fork (`NIRI-MELIBEA`).

Preview approved by the author on 2026-12-26 (variant A, no blur):
`~/CODIGO/docs/planes/2026-12-26-minimizado-preview.html`. It amends section 7 of the
[window shelf design](2026-11-29-celestina-window-shelf-design.md).

## Problems (author, screen recording of 2026-12-26)

| Symptom | Cause |
|---|---|
| Blur zone too large and long | `regions_for` blurs a 250 px full-height band while the column shows over a covered strip: during a drag, `HOLD` (1.2 s) after the drop, and during a peek. |
| Shelf hides when a bar menu opens anywhere on the output | `Shelves::menus` yields for any Island that `wants_catcher`. |
| Shelf hides when a window is widened far from it | The fork reports `covered` for a full-height strip `minimize-shelf width` wide. |
| Drag to the corner is unclear | The drop zone only scales the tile to 0.4 and fades it to 0.6. |

## Behaviour

1. **No band.** The shelf never asks for blur behind the column. The notches keep their blur.
2. **Covered means covered.** A window hides the shelf only when it overlaps the area of the
   column's window thumbnails on that output. A window that does not touch a thumbnail leaves the
   column shown.
3. **Menus.** The shelf leaves its output only when an open page or sheet of the Island overlaps
   the column's area. Under any open menu it takes no pointer, shown or not.
4. **Dock.** When the pointer of an interactive move enters the drop zone, the window travels from
   under the pointer to the gap of the shelf, shrinking to fit it and fading out, while the shelf
   draws the window's picture in the gap. Leaving the zone reverses both. Releasing while docked
   minimizes with no second travel. Without a shelf (no anchor told for the output) the zone
   behaves as before.
5. **Timing.** `HOLD`, the peek rules and the drop zone (radius 200, pull) do not change. The
   dock uses niri's `window-movement` animation, so animations off makes it instant.

## Compatibility

The area is told with a new niri action. A niri without it rejects the action once and the shelf
behaves as today for items 2 and 4; a shell that never tells an area leaves the fork on the
configured strip. Fork and shell can be installed in either order.

## Out of scope

Perspective drawn by the compositor, changes to the user's `config.kdl`, the minimize bind, the
thumbnails' look, and the thumbnails' own falloff blur.
