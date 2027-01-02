# ADR 0034: Minimized windows live in the Island

- **Date:** 2026-12-27
- **Status:** proposed · **Amended:** 2027-01-01
- **Supersedes:** the amendments of 2026-11-29 in
  [record 0003](0003-no-dock.md) and [record 0020](0020-phone-and-bubbles.md)
  (the shelf).
- **Amends:** [record 0028](0028-shelf-pictures.md): its pictures are the
  Island's now, with the sizes and the surface below.

## Context

The shelf of CEL-D-031 kept a column on the left edge of every output, with a
scale when hidden, a drop zone in a corner and three blocks in niri's
configuration. On 2026-12-27 the author approved the live Island (`CEL-D-049`,
[plan](../../../docs/superpowers/plans/2026-12-27-island-live-v1.md)): one
place for everything that is running or waiting.

## Decision

1. **One place.** Minimized windows are one activity of the Island, last in
   priority: a numbered stack, the same on every output. The left shelf, its
   scale, its peek and the corner's drop zone are removed.
2. **A surface only while open.** The thumbnails are a layer surface
   (`celestina-island-scrim`, Top) that exists while they are open, on the
   output whose Island was pressed, with the keyboard on demand. A transparent
   surface under it takes the presses beside the thumbnails.
3. **The compositor owns the blur.** The shell asks for no region; niri's layer
   rule blurs the surface and fades its edges.
4. **The anchor travels with the request.** `celestina bubbles minimize` sends
   the stack's rectangle. The shell no longer sends a drop anchor or a shelf
   area: niri reads them only with the blocks this record retires.
5. **Pictures as before.** Record 0028 holds: one still picture per window,
   asked when it enters the list, dropped on a lock. The box is
   `windows_thumb_w` by `windows_thumb_h` at the highest output scale, without
   perspective; another size in the settings asks again.
6. **Still not a dock.** It shows native minimized state only. A click restores
   a window and a middle click closes it.

## Amendment of 2027-01-01

The thumbnails are a menu of the Island, in its own surface, with no glass
(CEL-D-056). The halo under the menus is one oval around all the pieces of a
surface: from a surface of their own, which started below the Island, it was
cut in a straight line. So point 2's surface and its catcher are gone, the
menu opens, closes and takes the keyboard as the others do, and point 3's rule
is the menus' own. Where niri has no `falloff-from "shapes"`, nothing lies
behind the thumbnails.

## Consequences

- No surface of the shell waits on the left edge, and no space there decides
  what shows.
- Dragging a window to minimize it is gone until the Island takes drops.
- A minimize made by niri itself (`minimize-window`) has no destination: the
  bind must call the shell.
- Pictures of up to 640 x 480 logical px can be asked for in the settings: at
  a high scale 64 of them take far more memory than the shelf's did.

## Revisit when

- The author wants to drag windows, or files, to the Island.
- The stack is missed because three other activities took the sides.
