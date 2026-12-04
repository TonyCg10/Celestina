# ADR 0027: The mini mission control captures each window once per opening

- **Date:** 2026-11-29
- **Status:** accepted
- **Amends:** the decision of 2026-10-17 in the
  [overview design](../../../docs/superpowers/specs/2026-10-17-cel-2-l-see-the-desktop-design.md),
  section 3, against per-window pictures. The reversal covers the mini mission
  control only.
- **Amended by:** [0028](0028-shelf-pictures.md), for the shelf only;
  [0030](0030-menu-pictures-outlive-their-menu.md), on when a picture is released.

## Context

On 2026-10-17 the author chose to capture the whole output once and show it
as the preview of the active workspace. Window tiles stayed geometry only.
The reason was that niri 26.04 gave no window position on the output and
offered no per-window capture protocol, so a window could not be cropped out.

On 2026-11-28 the author asked for a picture of each window in the tiles of the
mini mission control (`CEL-D-022`), hidden workspaces included. The Melibea fork
of niri now serves `ext-image-copy-capture` with the foreign-toplevel capture
source (unit `U05`), so a window can be captured by itself. The design and plan
were approved on 2026-11-29
(design `docs/superpowers/specs/2026-11-29-celestina-window-thumbnails-design.md`,
plan `docs/superpowers/plans/2026-11-29-celestina-cel-d-023-plan.md`).
Evidence is in
[`2026-11-29-cel-d-023-window-thumbnails.md`](../evidence/2026-11-29-cel-d-023-window-thumbnails.md).

## Decision

1. **Reversed for one menu.** The mini mission control may capture a picture
   of each window it lists. The desktop overview does not change: it keeps
   one output capture per opening and geometry-only tiles. No other surface
   captures a window.
2. **When.** One capture per window per opening, once the motion that brings
   the menu in has ended, in the order of the tiles. A window that appears
   while the menu is open is captured once. A change of title, focus or size
   takes no new capture. Travelling to the list ends the opening; travelling
   back is a new one.
3. **How.** One worker thread with its own Wayland connection for the length
   of one opening, one window at a time, at most one such worker in the
   process. It uses the standard protocol, shared memory, the window's native
   size, and shrinks on the worker thread.
4. **Bounds.** 400 ms per window; at most 64 windows per opening; one frame and
   its read-back copy within 128 MiB, the overview's limit, otherwise the tile
   keeps its icon; the picture is shrunk with the existing box filter to cover
   its tile, longer side at most 640 px. The compositor's numbers are hostile
   input and are checked before a byte is allocated.
5. **Privacy.** Pixels stay in memory. They are not written to disk, to a log
   or to the bus, and `Debug` prints sizes only. No title is logged. When the
   menu starts to close or to travel away the worker is cancelled; the pictures
   stay drawn while the menu is on screen, and each picture and texture is
   released once it is gone (kept as the window's last picture since
   [0030](0030-menu-pictures-outlive-their-menu.md)), or at once if the
   session locks. A reply for an
   earlier opening is dropped.
6. **Failure leaves the icon.** A refused capture, a `stopped` session, a
   timeout, an oversized window or a compositor without the protocol leaves
   that tile as it is today. A failure is one debug line with the window id.
   There is no setting to switch the pictures off.
7. **Permission lists stay the author's.** The compositor refuses windows
   matched by a `block-out-from` rule, of either value, and a locked session.
   The shell adds no permission list and bypasses none.

## Consequences

- **Newly exposed, in the compositor (`U05`, not this shell):** any
  unrestricted Wayland client can now read the content of windows on hidden
  workspaces, with no notice. It could already read the visible outputs with
  `wlr-screencopy`, and a program with niri's socket could already run
  `screenshot-window --id`. Restricted clients do not see the globals. There is
  no rate limit, as with `wlr-screencopy`.
- The shell gains a second capture worker and a picture area in the tile. The
  cost is a compositor pause per window, measured at about 17 ms for a 4K
  window by extrapolation, so a window at a time keeps one pause short.
- A suspended window (M12) gives its last frame sharp, though on screen it is
  blurred. A translucent window looks darker, as the picture is opaque.
- Two outputs with menus open at once share the one worker. The later opening
  takes it and the earlier keeps icons for what it had not received.
- A picture of a window that closes or becomes blocked while the menu is open
  may stay in memory, and on a still-listed tile, until the menu closes.
- A lock by a program other than Celestina's does not free the pictures early;
  the compositor covers the screen and refuses new captures.
- Not shown in the nest: real 4K and several monitors, a frozen window, a lock
  with the menu open, the opening's time cost. They are
  [`VAL-CEL-D-023`](../../VALIDATION.md).

## Revisit when

- A window is seen in a picture it should not be in (a blocked window, a locked
  session), which would reopen the compositor's allowed-window rule.
- The opening shows a hitch on a real 4K or two-monitor session; a smaller
  size or the DMA-BUF route of the design's section 4 would then be weighed.
- A second surface asks for window pictures, which needs its own decision.
- The compositor stops serving the protocol or niri adds its own.
