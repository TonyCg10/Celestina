# ADR 0030: The last picture of each window outlives its menu

- **Date:** 2026-12-03
- **Status:** proposed
- **Amends:** decisions 2 and 5 of [record 0027](0027-window-capture.md), on
  when a picture is released. Capture still happens once per window per
  opening.

## Context

The mini mission control (`CEL-D-022`) and the workspaces list's unfolded row
(`CEL-D-027`) draw a picture of each window. Under record 0027 every opening
captured every window again once the menu had landed, and released every
picture when the menu left the screen. Each opening therefore showed the icons
first and the pictures a moment later. On 2026-12-03 the author asked for the
picture to be there already when the menu shows, and approved keeping the last
picture of each window in memory (unit `CEL-I-039`).

## Decision

1. **Kept.** When a menu leaves the screen, each picture it drew stays in
   memory, on the GPU, as its window's last picture. One per window, at most
   64 per output (the oldest goes first).
2. **Lent.** A menu that opens draws the kept pictures of the windows it
   shows on its first frame. Every tile is still captured once the menu has
   landed, as record 0027 says; the new picture replaces the kept one.
3. **Withdrawn.** A window whose capture gives no picture (refused by a
   `block-out-from` rule, gone, timed out, its connection lost while it was
   being captured) loses its kept picture at once, and its tile shows the
   icon. A kept picture goes when the
   compositor no longer lists its window, and when its tile leaves an open
   menu.
4. **Released.** A lock by Celestina and the removal of the output release
   every kept picture with the menu's. Nothing is written to disk, a log or
   the bus.

## Consequences

- Cost: a mission control picture is about 66 KB (a 64 px tall tile at scale
  1.5); a picture of the list's unfolded row is at most 640 px on its longer
  side, up to 1.6 MB. At most 64 per output: about 4 MB for small tiles, about
  105 MB in the worst case. Estimated from the code, not measured.
- A kept picture can be minutes old until the new one comes; for a moment the
  tile shows how the window looked then.
- A window that becomes blocked between two openings shows its old picture
  until its capture is refused, a fraction of a second after the menu lands.
- A lock by a program other than Celestina's does not release the kept
  pictures, as record 0027 already says for the menu's.
- The first opening after the shell starts still shows icons first.
- When the worker gives up an opening (no protocol, the connection lost
  twice) or a menu lists more than 64 windows, the windows it never captures
  keep their kept picture until the menu closes, as record 0027 already
  allows for a window blocked while the menu is open.

## Revisit when

- An old picture is seen where it should not be (a blocked window, another
  user's content).
- The GPU memory of the kept pictures shows on a real session.
